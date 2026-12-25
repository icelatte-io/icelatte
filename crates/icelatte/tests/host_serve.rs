//! T-319: `icelatte serve` — the Host process over its registry
//! (ARCHITECTURE §4, §8; SPEC-02 §10, §12.26; SPEC-03 §9.12). A real Host
//! directory with two registered databases, real auth files, the listener
//! over both, a clock loop per database — and the binary itself, stopped by
//! SIGTERM. And T-515's last step (SPEC-02 §12.54, §12.56 — DEC-44, DEC-54):
//! the database lifecycle over the wire, read through `icelatte-client` from
//! a real Host — the registry as the embedded tool reads it, a database
//! created over the wire owned and served at once, DROP closing what the
//! Host serves and refusing under a session, every refusal by its code and
//! the embedded refusal's own words.

#[path = "../../icelatte-tx/tests/common/mod.rs"]
mod common;

use common::{key, schema_ops, subject};
use icelatte::config::{HostConfig, profiles::load_profile};
use icelatte::host::{Host, HostError};
use icelatte::host_serve::{
    HostServeError, RunningHost, SERVE_USAGE, ServeCommand, THREADS_SESSION_CEILING,
    load_auth_engine, parse_args, start,
};
use icelatte::kernel_options::{kernel_options, monotonic_clock};
use icelatte_client::request::ack_of;
use icelatte_client::{ClientError, Credentials, Options, Request};
use icelatte_core::ids::NodeRef;
use icelatte_core::value::Value;
use icelatte_schema::entities::*;
use icelatte_schema::txn::SchemaOp;
use icelatte_storage::journal::{self, RecordKind};
use icelatte_storage::manifest;
use icelatte_tests::alone::alone;
use icelatte_tx::codes;
use icelatte_tx::{Kernel, KernelOptions, Record, RecordData};
type Command = icelatte_tx::Command<icelatte_core::ids::NodeId>;
use icelatte_wire::control::operator_tags as op;
use icelatte_wire::control::tags::{ERROR_CODE, ERROR_DETAIL, ERROR_HINT};
use icelatte_wire::frame::{Frame, FrameType};
use icelatte_wire::handshake::{Capabilities, WIRE_PROTOCOL_VERSION};
use icelatte_wire::operator;
use icelatte_wire::secrets::SecretsFile;
use icelatte_wire::tlv::TlvMap;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

// -- the wire contract, as SPEC-02 numbers it ------------------------------------

const REQUEST_ID: u16 = 0x0001;
const DATABASE: u16 = 0x0002;
const PROTOCOL_VERSION: u16 = 0x0010;
const CAPABILITIES: u16 = 0x0011;
const MAX_FRAME: u16 = 0x0012;
const SESSION_ID: u16 = 0x0024;
const AUTH_METHOD: u16 = 0x0080;
const AUTH_STEP: u16 = 0x0081;
const GRAPH: u16 = 0x0010;
const TYPE_KEY: u16 = 0x0011;
const NODE: u16 = 0x0090;
const WATCH_ID: u16 = 0x0070;
const EVENT_TRANSITION: u16 = 0x0079;
const PIPELINE: u64 = 1 << 6;
const WATCH: u64 = 1 << 3;

/// A scratch directory (TASKS.md T-525): never a name that exists,
/// removed when the test that owns it passes, kept when it fails.
fn test_host(name: &str) -> icelatte_tests::scratch::Scratch {
    icelatte_tests::scratch::Scratch::made(&format!("host-serve-{name}"))
}

fn my_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    let probe =
        std::env::temp_dir().join(format!("icelatte-host-serve-uid-{}", std::process::id()));
    std::fs::write(&probe, b"").expect("probe file");
    let uid = std::fs::metadata(&probe).expect("probe metadata").uid();
    let _ = std::fs::remove_file(&probe);
    uid
}

/// The Host's auth files, as the dev profile names them (relative to the
/// Host directory): a `uds_peer` policy for every database, a secrets file
/// with one SCRAM subject, an identity map naming this user.
fn write_auth_files(dir: &Path) {
    std::fs::write(
        dir.join("policies.toml"),
        "# every database, every source: the kernel's credentials for a UDS peer\n\
         [[rules]]\n\
         listener = \"uds\"\n\
         database = \"any\"\n\
         subject = \"*\"\n\
         source = \"any\"\n\
         tls = \"any\"\n\
         method = \"uds_peer\"\n\
         scope = [\"all\"]\n",
    )
    .expect("policy table");
    let mut secrets = SecretsFile::default();
    secrets
        .set_password("alice", "s3cret", &[0x42; 16])
        .expect("the verifier");
    secrets
        .save(&dir.join("secrets.toml"))
        .expect("secrets file");
    std::fs::write(
        dir.join("identity.toml"),
        format!(
            "# who a credential names (SPEC-02 §12.29)\n[uds]\n\"{}\" = \"alice\"\n",
            my_uid()
        ),
    )
    .expect("identity map");
}

fn role(k: &str, scopes: &[Scope]) -> SchemaOp {
    SchemaOp::CreateRole(Role {
        key: key(k),
        scopes: scopes.to_vec(),
    })
}

const ALL: [Scope; 5] = [
    Scope::ReadSubtree,
    Scope::WriteStructure,
    Scope::WriteAttribute,
    Scope::InvokeAction,
    Scope::Administer,
];

/// `approve` within 20 ms of journal time in `pending`, else the engine
/// fires `expire` — the journal_clock fixture's deadline.
fn deadline_schema() -> Vec<SchemaOp> {
    let state = |k: &str, name: &str, success: bool, failure: bool| State {
        key: key(k),
        name: name.into(),
        success_terminal: success,
        failure_terminal: failure,
    };
    let transition = |k: &str, from: &str, to: &str, actors: Vec<ActorClass>, timing| {
        SchemaOp::AddTransition(
            Transition::new(
                key(k),
                key("order_flow"),
                key(from),
                key(to),
                Vec::new(),
                actors,
                None,
                timing,
                Vec::new(),
            )
            .expect("shape"),
        )
    };
    vec![
        SchemaOp::CreateGraph(GraphSchema {
            key: key("g"),
            display_name: "G".into(),
            created_at_us: 0,
        }),
        SchemaOp::CreateKeyType(KeyTypeDef {
            key: key("ordinal"),
            density: Density::Dense,
            axis: AxisKind::Ordinal,
        }),
        SchemaOp::CreateStateModel(
            StateModel::new(
                key("order_flow"),
                ModelClass::Finalizing,
                vec![
                    state("pending", "Pending", false, false),
                    state("approved", "Approved", true, false),
                    state("expired", "Expired", false, true),
                ],
                key("pending"),
            )
            .expect("model"),
        ),
        SchemaOp::CreateNodeType(NodeType {
            key: key("order"),
            display_name: "Order".into(),
            parent_type: None,
            state_model: key("order_flow"),
            attribute_sets: Vec::new(),
            key_type: key("ordinal"),
            state_locks: Vec::new(),
        }),
        transition(
            "approve",
            "pending",
            "approved",
            vec![ActorClass::Human],
            TransitionTiming {
                lag_ms: None,
                deadline_ms: Some(20),
                on_deadline: Some(key("expire")),
            },
        ),
        transition(
            "expire",
            "pending",
            "expired",
            Vec::new(),
            TransitionTiming::default(),
        ),
        role("all_scopes", &ALL),
    ]
}

/// `alpha` carries the deadline; `beta` the kernel fixture.
fn two_databases(dir: &Path, options: &KernelOptions) {
    let mut host = Host::open(dir).expect("the Host");
    host.create_database("alpha", options)
        .expect("create alpha");
    host.create_database("beta", options).expect("create beta");
    let mut ops = schema_ops();
    ops.push(role("all_scopes", &ALL));
    for (name, ops) in [("alpha", deadline_schema()), ("beta", ops)] {
        let (mut kernel, _) = host.open_database(name, options.clone()).expect("open");
        kernel
            .execute_slots(0, &subject(), &Command::SchemaTxn { ops })
            .expect("schema");
        kernel
            .execute_slots(
                0,
                &subject(),
                &Command::Grant {
                    grant: Grant {
                        role: key("all_scopes"),
                        subject: "alice".into(),
                        target: GrantTarget::Database,
                    },
                },
            )
            .expect("grant");
        kernel.close().expect("close");
    }
}

/// The Host directory's sibling `*.run/`: the socket's directory — runtime
/// is not data, and never `/tmp` itself (SPEC-02 §12.49).
/// The Host's run directory: beside its data — never inside it (SPEC-02
/// §12.49) — and gone with it (TASKS.md T-525).
fn run_dir(dir: &icelatte_tests::scratch::Scratch) -> PathBuf {
    let run = PathBuf::from(format!("{}.run", dir.path().display()));
    dir.also_removes(run.clone());
    run
}

/// The command for a Host directory whose configuration is the profile
/// with its paths placed for this test: the auth files beside the data (as
/// `write_auth_files` writes them), the socket in the run directory.
fn command_for(
    config: &HostConfig,
    dir: &icelatte_tests::scratch::Scratch,
    databases: &[&str],
) -> ServeCommand {
    let mut config = config.clone();
    config.host.data_dir = ".".into();
    config.network.listen_uds = run_dir(dir).join("icelatte.sock").display().to_string();
    config.auth.policy_table_path = "policies.toml".into();
    config.auth.verifier_path = "secrets.toml".into();
    config.auth.identity_map_path = "identity.toml".into();
    ServeCommand {
        located: icelatte::locate::Located::from_parts(config, dir.path(), dir.path()),
        databases: databases.iter().map(|d| d.to_string()).collect(),
    }
}

// -- a wire client ---------------------------------------------------------------

fn tlv(pairs: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut t = TlvMap::new();
    for (tag, value) in pairs {
        t.put(*tag, value.clone());
    }
    t.encode()
}

struct Client {
    conn: UnixStream,
    next: u64,
}

impl Client {
    fn send(&mut self, ft: FrameType, payload: Vec<u8>) {
        self.conn
            .write_all(&Frame::new(ft, payload).encode())
            .expect("send");
    }

    fn recv(&mut self) -> Frame {
        let mut header = [0u8; 5];
        self.conn.read_exact(&mut header).expect("a frame");
        let len = u32::from_le_bytes([header[1], header[2], header[3], header[4]]) as usize;
        let mut payload = vec![0u8; len];
        self.conn.read_exact(&mut payload).expect("the body");
        Frame::new(
            FrameType::from_byte(header[0]).expect("a known type"),
            payload,
        )
    }

    fn request(&mut self, ft: FrameType, payload: Vec<u8>) -> Frame {
        let mut t = TlvMap::decode(&payload).expect("tlv");
        t.put_u64(REQUEST_ID, self.next);
        self.next += 1;
        self.send(ft, t.encode());
        self.recv()
    }

    /// HELLO naming the database, PARAMS, AUTH (`uds_peer`), READY.
    fn connect(socket: &Path, database: &str) -> Self {
        let conn = UnixStream::connect(socket).expect("connect to the Host");
        conn.set_read_timeout(Some(Duration::from_secs(10)))
            .expect("timeout");
        let mut client = Client { conn, next: 1 };
        client.send(
            FrameType::Hello,
            tlv(&[
                (REQUEST_ID, 1u64.to_le_bytes().to_vec()),
                (DATABASE, database.as_bytes().to_vec()),
                (
                    PROTOCOL_VERSION,
                    WIRE_PROTOCOL_VERSION.to_le_bytes().to_vec(),
                ),
                (CAPABILITIES, (PIPELINE | WATCH).to_le_bytes().to_vec()),
                (MAX_FRAME, (64 * 1024u64).to_le_bytes().to_vec()),
            ]),
        );
        let params = client.recv();
        assert_eq!(
            params.frame_type,
            FrameType::Params,
            "PARAMS for `{database}`"
        );
        client.send(
            FrameType::Auth,
            tlv(&[
                (REQUEST_ID, 2u64.to_le_bytes().to_vec()),
                (AUTH_METHOD, b"uds_peer".to_vec()),
                (AUTH_STEP, vec![1]),
            ]),
        );
        let ready = client.recv();
        assert_eq!(ready.frame_type, FrameType::Ready, "READY for `{database}`");
        let t = TlvMap::decode(&ready.payload).expect("tlv");
        assert!(t.get_u64(SESSION_ID).is_some(), "a session id");
        client
    }

    /// The node CREATE_NODE's ACK names: its reference (SPEC-02 §12.64 (b)).
    fn create(&mut self, graph: &str, node_type: &str) -> NodeRef {
        let ack = self.request(
            FrameType::CreateNode,
            tlv(&[
                (GRAPH, graph.as_bytes().to_vec()),
                (TYPE_KEY, node_type.as_bytes().to_vec()),
            ]),
        );
        assert_eq!(ack.frame_type, FrameType::Ack, "{ack:?}");
        let t = TlvMap::decode(&ack.payload).expect("tlv");
        icelatte_wire::handle::decode_reference(t.get(NODE).expect("the node's reference"))
            .expect("a reference")
    }
}

// -- the tests -------------------------------------------------------------------

/// A deadline fires under the served Host: the clock loop advances journal
/// time on the profile's tick, the engine fires `expire`, and the session
/// that subscribed is woken — with no command of any client's. Both
/// registered databases are served, each on its own kernel; `stop` closes
/// them and the journal shows the firing.
#[test]
fn a_deadline_fires_under_the_served_host_clock() {
    let _alone = alone();
    let dir = test_host("deadline");
    let config = load_profile("dev").expect("dev profile");
    let options = kernel_options(&config, monotonic_clock());
    two_databases(&dir, &options);
    write_auth_files(&dir);
    let host = start(&command_for(&config, &dir, &[])).expect("the Host starts");
    assert_eq!(
        host.databases(),
        vec!["alpha".to_string(), "beta".to_string()],
        "every registered database, in key order"
    );
    assert_eq!(host.socket(), run_dir(&dir).join("icelatte.sock"));

    let mut on_beta = Client::connect(host.socket(), "beta");
    assert!(
        on_beta.create("pm", "project").is_version4(),
        "beta's first node"
    );
    let mut on_alpha = Client::connect(host.socket(), "alpha");
    let sub = on_alpha.request(FrameType::WatchSub, TlvMap::new().encode());
    assert_eq!(sub.frame_type, FrameType::Ack, "{sub:?}");
    let watch = TlvMap::decode(&sub.payload)
        .ok()
        .and_then(|t| t.get_u64(WATCH_ID))
        .expect("the watch id");
    let order = on_alpha.create("g", "order");
    assert!(order.is_version4(), "alpha's first node: another kernel");

    // The deadline is 20 ms of journal time away; the dev tick is 10 ms.
    // Nothing is sent on this connection until the event arrives.
    let by = Instant::now() + Duration::from_secs(10);
    let mut fired = None;
    while fired.is_none() {
        assert!(Instant::now() < by, "the deadline never fired");
        let left = by
            .saturating_duration_since(Instant::now())
            .min(Duration::from_secs(1));
        on_alpha.conn.set_read_timeout(Some(left)).expect("timeout");
        let Some(frame) = on_alpha.recv_opt() else {
            continue;
        };
        // The creation's events come first; a keepalive PING may come too.
        if frame.frame_type != FrameType::Event {
            continue;
        }
        let t = TlvMap::decode(&frame.payload).expect("tlv");
        if t.get_u64(WATCH_ID) == Some(watch) && t.get_str(EVENT_TRANSITION) == Some("expire") {
            fired = Some(frame);
        }
    }
    host.stop().expect("the Host stops cleanly");
    // Closed by the Host: both reopen at once, and the journal shows it.
    let (alpha, _) = Kernel::open(&dir.join("alpha"), options.clone()).expect("alpha closed");
    assert_eq!(
        alpha
            .state()
            .machine()
            .state_key_of(alpha.slot_of(&order).expect("the order"))
            .expect("state"),
        key("expired"),
        "the deadline fired and was journaled"
    );
    assert!(
        alpha.logical_us() > 0,
        "journal time moved under the served clock"
    );
    alpha.close().expect("close");
    let (beta, _) = Kernel::open(&dir.join("beta"), options).expect("beta closed");
    assert_eq!(beta.state().arrays().len(), 1);
    beta.close().expect("close");
}

impl Client {
    /// A frame if one arrives before the read times out.
    fn recv_opt(&mut self) -> Option<Frame> {
        let mut header = [0u8; 5];
        match self.conn.read_exact(&mut header) {
            Ok(()) => {}
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                return None;
            }
            Err(e) => panic!("read: {e}"),
        }
        let len = u32::from_le_bytes([header[1], header[2], header[3], header[4]]) as usize;
        let mut payload = vec![0u8; len];
        self.conn.read_exact(&mut payload).expect("the body");
        Some(Frame::new(
            FrameType::from_byte(header[0]).expect("a known type"),
            payload,
        ))
    }
}

/// Committed units of a database's journal: the decoded records of each,
/// the commit record left out.
fn journal_units(dir: &Path) -> Vec<Vec<RecordData>> {
    let mut out = Vec::new();
    journal::recover(&dir.join("journal"), |txn| {
        out.push(
            txn.records
                .iter()
                .filter(|r| r.kind != RecordKind::Commit)
                .map(|r| Record::decode(r.kind, &r.payload).expect("decodes").data)
                .collect(),
        );
    })
    .expect("the journal recovers");
    out
}

fn standing_of(client: &mut Client) -> operator::Standing {
    let reply = client.request(FrameType::Status, TlvMap::new().encode());
    assert_eq!(reply.frame_type, FrameType::Ack, "{reply:?}");
    operator::decode_standing(&reply.payload).expect("STATUS's ACK")
}

/// An operator's `ADVANCE_TIME` over the wire (SPEC-02 §12.54, DEC-44). A
/// session holding `administer` moves journal time by its word; a deadline
/// on the way fires in the word's own unit, and the ACK lists exactly what
/// the journal holds for that unit. The Host's clock does not stop behind
/// the word: its next tick lands behind the journal, the clock follows, and
/// a deadline armed after the word still fires under the Host's ticks —
/// with no command of any client's.
#[test]
fn an_operators_advance_time_moves_journal_time_and_the_host_clock_follows() {
    let _alone = alone();
    let dir = test_host("operator-time");
    let config = load_profile("dev").expect("dev profile");
    let options = kernel_options(&config, monotonic_clock());
    two_databases(&dir, &options);
    write_auth_files(&dir);
    let host = start(&command_for(&config, &dir, &[])).expect("the Host starts");
    let mut on_alpha = Client::connect(host.socket(), "alpha");

    // A pending order, its deadline 20 ms of journal time away.
    let early = on_alpha.create("g", "order");
    // The operator's word: an hour of journal time, far ahead of the Host's
    // young clock.
    let hour = 3_600_000_000u64;
    let ack = on_alpha.request(
        FrameType::AdvanceTime,
        tlv(&[(op::TO_US, hour.to_le_bytes().to_vec())]),
    );
    assert_eq!(ack.frame_type, FrameType::Ack, "{ack:?}");
    let advanced = operator::decode_advanced(&ack.payload).expect("ADVANCE_TIME's ACK");
    assert_eq!(advanced.to_us, hour, "the time reached");
    // STATUS says journal time is where the word left it.
    assert_eq!(standing_of(&mut on_alpha).logical_us, hour);

    // Armed after the word: a second pending order, its deadline 20 ms from
    // the hour. The Host's next tick would land an hour behind the journal:
    // the clock follows the operator, and time passes the deadline with no
    // command of any client's.
    let late = on_alpha.create("g", "order");
    let by = Instant::now() + Duration::from_secs(10);
    loop {
        let now = standing_of(&mut on_alpha).logical_us;
        if now >= hour + 20_000 {
            break;
        }
        assert!(
            Instant::now() < by,
            "the Host's clock stopped at the operator's word: journal time is {now} µs"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    host.stop().expect("the Host stops cleanly");
    let (alpha, _) = Kernel::open(&dir.join("alpha"), options).expect("alpha closed");
    let state = |reference: &NodeRef| {
        let node = alpha
            .slot_of(reference)
            .expect("the node the reference names");
        alpha
            .state()
            .machine()
            .state_key_of(node)
            .expect("the node has a state")
    };
    assert_eq!(
        state(&early),
        key("expired"),
        "the deadline on the way fired"
    );
    assert_eq!(
        state(&late),
        key("expired"),
        "a deadline armed after the word fired under the Host's clock"
    );
    assert!(
        alpha.logical_us() >= hour + 20_000,
        "journal time passed the second deadline: {}",
        alpha.logical_us()
    );
    alpha.close().expect("close");

    // The ACK's `fired` is what the journal holds for the word's own unit:
    // whether the Host's tick or the operator's word met the first deadline
    // is the race of a live clock, and either way the reply is the journal's.
    let units = journal_units(&dir.join("alpha"));
    let unit = units
        .iter()
        .find(|unit| {
            matches!(
                unit.first(),
                Some(RecordData::AdvanceTime { to_us }) if *to_us == hour
            )
        })
        .expect("the operator's unit is journaled");
    let timer_fired = |unit: &[RecordData]| -> Vec<(NodeRef, String)> {
        unit.iter()
            .filter_map(|record| match record {
                RecordData::Action {
                    node,
                    transition,
                    actor: ActorClass::Timer,
                    ..
                } => Some((*node, transition.to_string())),
                _ => None,
            })
            .collect()
    };
    assert_eq!(advanced.fired, timer_fired(unit));
    // And under an operator the word's record keeps the LSN a trusted
    // subject's would have had: the allow's record closes the unit.
    assert!(matches!(
        unit.last(),
        Some(RecordData::Authz { allow: true, .. })
    ));
}

/// The command line: the arguments it takes, the refusals it names.
#[test]
fn the_command_line_is_strict() {
    let _alone = alone();
    let a = |s: &str| s.to_string();
    let usage = |r: Result<ServeCommand, HostServeError>| match r {
        Err(HostServeError::Usage(text)) => text,
        other => panic!("a usage error, got {other:?}"),
    };
    // A search whose places are under a scratch directory: the machine's
    // own configuration — a real installation on the machine that runs the
    // suite — is never taken through it.
    let scratch = icelatte_tests::scratch::Scratch::new("host-serve-search");
    let search = icelatte::locate::Search {
        env_config: None,
        candidates: vec![(
            icelatte::config::ConfigSource::System(scratch.join("etc/icelatte/config.toml")),
            scratch.join("etc/icelatte/config.toml"),
        )],
    };
    let parse = |args: &[String]| icelatte::host_serve::parse_args_in(args, &search);
    // With no flag and no variable, the search order finds nothing there:
    // every place tried is named, with the way out.
    assert!(
        usage(parse(&[])).contains("no configuration found"),
        "nothing to take through a search that holds nothing"
    );
    assert!(usage(parse(&[a("--host"), a("/h")])).contains("icelatte init"));
    assert!(
        usage(parse_args(&[
            a("--host"),
            a("/h"),
            a("--profile"),
            a("dev"),
            a("--config"),
            a("c.toml")
        ]))
        .contains("alternatives")
    );
    assert!(
        usage(parse_args(&[
            a("--host"),
            a("/h"),
            a("--profile"),
            a("nope"),
            a("--wat"),
            a("x")
        ]))
        .contains("unknown argument `--wat`")
    );
    assert!(usage(parse_args(&[a("--host")])).contains("takes a value"));
    let ok = parse_args(&[
        a("--host"),
        a("/h"),
        a("--profile"),
        a("laptop"),
        a("--database"),
        a("one"),
        a("-d"),
        a("two"),
    ])
    .expect("a command");
    assert_eq!(ok.located.data_dir, PathBuf::from("/h"));
    assert_eq!(ok.located.data_source, icelatte::locate::DataSource::Flag);
    assert_eq!(
        *ok.located.config(),
        load_profile("laptop").expect("profile")
    );
    assert_eq!(ok.databases, vec!["one".to_string(), "two".to_string()]);
    // `--dir` is the flag's name; `--host` its older one; both is one too many.
    let both = usage(parse_args(&[
        a("--host"),
        a("/h"),
        a("--dir"),
        a("/other"),
        a("--profile"),
        a("dev"),
    ]));
    assert!(both.contains("names the data directory once"), "{both}");
    assert!(SERVE_USAGE.contains("--database <key>"));
    assert_eq!(THREADS_SESSION_CEILING, 4096);
}

/// SPEC-02 §12.26: a profile above the threads ceiling is refused by name —
/// never served below its target; an unregistered key and a missing policy
/// file are refused by name too.
#[test]
fn a_profile_above_the_ceiling_an_unknown_key_and_a_missing_file_are_refused() {
    let _alone = alone();
    let dir = test_host("refusals");
    let mut config = load_profile("dev").expect("dev profile");
    config.network.session_target = THREADS_SESSION_CEILING + 1;
    config.validate().expect("still a legal config");
    match start(&command_for(&config, &dir, &[])).map(|_| ()) {
        Err(HostServeError::SessionTarget { target, ceiling }) => {
            assert_eq!(
                (target, ceiling),
                (THREADS_SESSION_CEILING + 1, THREADS_SESSION_CEILING)
            );
            let text = HostServeError::SessionTarget { target, ceiling }.to_string();
            assert!(text.contains("§12.24") && text.contains("§12.26"), "{text}");
        }
        other => panic!("refused by §12.26, got {other:?}"),
    }

    let config = load_profile("dev").expect("dev profile");
    let options = kernel_options(&config, monotonic_clock());
    match start(&command_for(&config, &dir, &["ghost"])).map(|_| ()) {
        Err(HostServeError::Host(text)) => {
            assert!(text.contains("`ghost` is not registered"), "{text}")
        }
        other => panic!("refused by name, got {other:?}"),
    }
    two_databases(&dir, &options);
    write_auth_files(&dir);
    std::fs::remove_file(dir.join("policies.toml")).expect("no policy table");
    match start(&command_for(&config, &dir, &[])).map(|_| ()) {
        Err(HostServeError::Config(text)) => {
            assert!(text.contains("auth.policy_table_path"), "{text}")
        }
        other => panic!("the missing file is named, got {other:?}"),
    }
    // The identity map is read too: an empty subject is refused.
    write_auth_files(&dir);
    std::fs::write(dir.join("identity.toml"), "[uds]\n\"1\" = \"\"\n").expect("a bad map");
    match start(&command_for(&config, &dir, &[])).map(|_| ()) {
        Err(HostServeError::Config(text)) => assert!(text.contains("identity map"), "{text}"),
        other => panic!("the identity map is validated, got {other:?}"),
    }
    // An identity map naming this user lets the Host up; a bad one is
    // refused before any listener starts.
    write_auth_files(&dir);
    let host = start(&command_for(&config, &dir, &["beta"])).expect("one database only");
    assert_eq!(host.databases(), vec!["beta".to_string()]);
    host.stop().expect("stop");
}

/// The auth files reach the engine: the identity map names this user as
/// `alice`, whose grant admits a write; the secrets file's subject is a
/// verifier, never a password; the threshold and the cooldown are the
/// config's.
#[test]
fn the_identity_map_and_the_secrets_file_reach_the_engine() {
    let _alone = alone();
    let config = load_profile("dev").expect("dev profile");
    // The engine alone: the files are all it reads.
    let files = test_host("auth-files-engine");
    write_auth_files(&files);
    // The auth files this test wrote beside the data, as the configuration
    // names them: relative, so relative to the file's directory (§12.49).
    let mut config = config;
    config.auth.policy_table_path = "policies.toml".into();
    config.auth.verifier_path = "secrets.toml".into();
    config.auth.identity_map_path = "identity.toml".into();
    let located = icelatte::locate::Located::from_parts(config.clone(), &files, &files);
    let engine = load_auth_engine(&located, &config).expect("the engine from the files");
    assert_eq!(
        engine
            .uds_map
            .get(&my_uid().to_string())
            .map(String::as_str),
        Some("alice"),
        "the identity map, by uid"
    );
    let verifier = engine
        .scram_verifiers
        .get("alice")
        .expect("the secrets file's subject");
    assert!(
        !format!("{verifier:?}").contains("s3cret"),
        "a verifier, never the password"
    );
    assert_eq!(engine.failure_threshold, config.auth.failure_threshold);
    assert_eq!(engine.failure_cooldown_ms, config.auth.failure_cooldown_ms);
    // T-422 (DEC-61): a missing secrets file is refused by name, never an
    // empty subject set.
    std::fs::remove_file(files.join("secrets.toml")).expect("no secrets");
    let err = load_auth_engine(&located, &config)
        .err()
        .expect("missing secrets refused");
    let shown = err.to_string();
    assert!(
        shown.contains("auth.verifier_path") && shown.contains("secrets.toml"),
        "names the key and the file: {shown}"
    );

    // Through the listener: the identity map names this user `alice`, whose
    // grant in `beta` admits a write.
    let dir = test_host("auth-files-served");
    two_databases(&dir, &kernel_options(&config, monotonic_clock()));
    write_auth_files(&dir);
    let host = start(&command_for(&config, &dir, &[])).expect("the Host starts");
    let mut alice = Client::connect(host.socket(), "beta");
    assert!(
        alice.create("pm", "project").is_version4(),
        "alice's grant admits the write"
    );
    host.stop().expect("stop");
}

/// The binary: `icelatte serve` opens the registry, serves, and SIGTERM
/// ends it with status 0 — the write is in the journal and the database's
/// lock is released; with no arguments it prints its usage and fails.
#[test]
fn the_binary_serves_and_stops_on_sigterm() {
    let _alone = alone();
    let dir = test_host("binary");
    let config = load_profile("dev").expect("dev profile");
    let options = kernel_options(&config, monotonic_clock());
    two_databases(&dir, &options);
    write_auth_files(&dir);

    // Through the evidence recorder (TASKS.md T-509): the binary's own log is
    // kept beside this test when a report run asks for it.
    // The portable layout on the binary: `--dir` names the data and the
    // configuration beside it is taken (SPEC-02 §12.49).
    let config = command_for(&config, &dir, &[]).located;
    std::fs::write(
        dir.join("config.toml"),
        config.config().to_toml().expect("the file"),
    )
    .expect("the configuration beside the data");
    let argv = [
        env!("CARGO_BIN_EXE_icelatte").to_string(),
        "serve".to_string(),
        "--dir".to_string(),
        dir.to_string_lossy().into_owned(),
    ];
    let child = icelatte_tests::evidence::start(&argv, |command| {
        command
            .env("NO_COLOR", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    })
    .expect("the binary");
    let socket = run_dir(&dir).join("icelatte.sock");
    let by = Instant::now() + Duration::from_secs(30);
    let mut client = loop {
        if let Ok(conn) = UnixStream::connect(&socket) {
            conn.set_read_timeout(Some(Duration::from_secs(10)))
                .expect("timeout");
            let mut client = Client { conn, next: 1 };
            client.send(
                FrameType::Hello,
                tlv(&[
                    (REQUEST_ID, 1u64.to_le_bytes().to_vec()),
                    (DATABASE, b"beta".to_vec()),
                    (
                        PROTOCOL_VERSION,
                        WIRE_PROTOCOL_VERSION.to_le_bytes().to_vec(),
                    ),
                    (CAPABILITIES, (PIPELINE | WATCH).to_le_bytes().to_vec()),
                    (MAX_FRAME, (64 * 1024u64).to_le_bytes().to_vec()),
                ]),
            );
            if client.recv().frame_type == FrameType::Params {
                client.send(
                    FrameType::Auth,
                    tlv(&[
                        (REQUEST_ID, 2u64.to_le_bytes().to_vec()),
                        (AUTH_METHOD, b"uds_peer".to_vec()),
                        (AUTH_STEP, vec![1]),
                    ]),
                );
                let ready = client.recv();
                assert_eq!(ready.frame_type, FrameType::Ready, "READY from the binary");
                break client;
            }
        }
        assert!(Instant::now() < by, "the binary never listened");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(
        client.create("pm", "project").is_version4(),
        "a reference in version 4's layout"
    );

    // SIGTERM: a clean stop.
    let rc = unsafe { libc::kill(i32::try_from(child.id()).expect("a pid"), libc::SIGTERM) };
    assert_eq!(rc, 0, "the signal was sent");
    let out = child.wait_with_output().expect("the binary ends");
    assert!(
        out.status.success(),
        "status {:?}\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("serving alpha, beta"), "{stdout}");
    assert!(stdout.contains("icelatte.sock"), "{stdout}");
    assert!(!socket.exists(), "the socket goes with the Host");

    let (beta, _) = Kernel::open(&dir.join("beta"), options).expect("the lock was released");
    assert_eq!(
        beta.state().arrays().len(),
        1,
        "the write is in the journal"
    );
    beta.close().expect("close");

    let out =
        icelatte_tests::evidence::output(&[env!("CARGO_BIN_EXE_icelatte"), "serve"], |command| {
            command.output()
        })
        .expect("the binary");
    assert!(!out.status.success(), "no arguments: a failure");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("no configuration found") && stderr.contains("icelatte init"),
        "every place tried and the way out: {stderr}"
    );
}

/// §12.41: `network.listen_admin` starts the admin plane over the data
/// plane's own TLS files with a client certificate mandatory — a missing
/// certificate or client CA file names its key, and the Host does not
/// start; with the files the listener is there, and it is absent when the
/// key is empty.
#[test]
fn the_admin_listener_follows_the_config_and_needs_the_tls_files() {
    let _alone = alone();
    fn write_tls_files(dir: &Path) -> (&'static str, &'static str, &'static str) {
        use rcgen::{CertificateParams, ExtendedKeyUsagePurpose, KeyPair};
        let key = KeyPair::generate().expect("a server key");
        let mut params = CertificateParams::new(vec!["localhost".to_string()]).expect("params");
        params
            .extended_key_usages
            .push(ExtendedKeyUsagePurpose::ServerAuth);
        let cert = params.self_signed(&key).expect("a self-signed certificate");
        std::fs::write(dir.join("server-cert.pem"), cert.pem()).expect("the certificate");
        std::fs::write(dir.join("server-key.pem"), key.serialize_pem()).expect("the key");
        std::fs::write(dir.join("client-ca.pem"), cert.pem()).expect("the CA");
        ("server-cert.pem", "server-key.pem", "client-ca.pem")
    }

    let dir = test_host("admin-listener");
    let config = load_profile("dev").expect("dev profile");
    let options = kernel_options(&config, monotonic_clock());
    two_databases(&dir, &options);
    write_auth_files(&dir);
    let mut config = config;
    config.network.listen_admin = "127.0.0.1:0".into();
    match start(&command_for(&config, &dir, &[])).map(|_| ()) {
        Err(HostServeError::Config(text)) => {
            assert!(text.contains("auth.tls_cert_file"), "{text}")
        }
        other => panic!("the missing certificate is named, got {other:?}"),
    }

    // A certificate without the client CA: the admin listener never starts
    // weaker than mTLS.
    let (cert, key, ca) = write_tls_files(&dir);
    config.auth.tls_cert_file = cert.into();
    config.auth.tls_key_file = key.into();
    match start(&command_for(&config, &dir, &[])).map(|_| ()) {
        Err(HostServeError::Config(text)) => {
            assert!(text.contains("auth.tls_ca_file"), "{text}")
        }
        other => panic!("the missing client CA is named, got {other:?}"),
    }

    config.auth.tls_ca_file = ca.into();
    let running =
        start(&command_for(&config, &dir, &[])).expect("the Host starts with its admin listener");
    assert!(running.admin_address().is_some(), "the admin plane listens");
    running.stop().expect("stop");

    config.network.listen_admin.clear();
    let running =
        start(&command_for(&config, &dir, &[])).expect("the Host starts without an admin plane");
    assert!(running.admin_address().is_none(), "no key, no listener");
    running.stop().expect("stop");
}

// -- the database lifecycle over the wire (SPEC-02 §12.54, §12.56) -----------------

/// The auth files of a Host whose every database admits two SCRAM subjects
/// on the UDS listener: `alice`, granted every scope on `alpha` and `beta`
/// by `two_databases`, and `bob`, granted nothing.
fn write_scram_auth(dir: &Path) {
    std::fs::write(
        dir.join("policies.toml"),
        "# every database, by SCRAM: the ceiling is the rule's, the right is the grant's\n\
         [[rules]]\n\
         listener = \"uds\"\n\
         database = \"any\"\n\
         subject = \"*\"\n\
         source = \"any\"\n\
         tls = \"any\"\n\
         method = \"scram_sha_256\"\n\
         scope = [\"all\"]\n",
    )
    .expect("policy table");
    let mut secrets = SecretsFile::default();
    for user in ["alice", "bob"] {
        secrets
            .set_password(user, "s3cret", &[0x42; 16])
            .expect("the verifier");
    }
    secrets
        .save(&dir.join("secrets.toml"))
        .expect("secrets file");
    std::fs::write(dir.join("identity.toml"), "[uds]\n").expect("identity map");
}

fn alice() -> Credentials<'static> {
    Credentials::Password {
        username: "alice",
        password: "s3cret",
        binding: None,
    }
}

fn bob() -> Credentials<'static> {
    Credentials::Password {
        username: "bob",
        password: "s3cret",
        binding: None,
    }
}

fn connection_string(socket: &Path, database: &str) -> String {
    format!("host={} dbname={database}", socket.display())
}

/// A session on `database` of the Host at `socket`, as `who`.
fn session(
    socket: &Path,
    database: &str,
    who: &Credentials<'_>,
) -> icelatte_client::Session<icelatte_client::Stream> {
    let string = icelatte_client::connect::parse(&connection_string(socket, database))
        .expect("the connection string");
    let options = Options {
        capabilities: Capabilities::PIPELINE | Capabilities::WATCH,
        client_max_frame: 64 * 1024,
        budget: Duration::from_secs(10),
        resume: None,
        layout_sockets: None,
    };
    icelatte_client::open(&string, who, &options).expect("the session")
}

/// A running Host over `alpha` and `beta` — both `alice`'s — serving
/// `serve` (none named: every database that is present).
fn serving(
    name: &str,
    serve: &[&str],
) -> (icelatte_tests::scratch::Scratch, KernelOptions, RunningHost) {
    let dir = test_host(name);
    let config = load_profile("dev").expect("dev profile");
    let options = kernel_options(&config, monotonic_clock());
    two_databases(&dir, &options);
    write_scram_auth(&dir);
    let host = start(&command_for(&config, &dir, serve)).expect("the Host starts");
    (dir, options, host)
}

/// A refusal as `(code, hint, detail)`; anything else is not one.
fn refused<T>(outcome: Result<T, ClientError>) -> (u16, String, String) {
    match outcome {
        Err(ClientError::Refused { code, hint, detail }) => (code, hint, detail),
        Err(e) => panic!("not a refusal: {e}"),
        Ok(_) => panic!("not refused"),
    }
}

/// The refusal the outcome ended in, borrowed.
fn denial(outcome: Option<&ClientError>) -> (u16, &str, &str) {
    match outcome {
        Some(ClientError::Refused { code, hint, detail }) => (*code, hint, detail),
        Some(e) => panic!("not a refusal: {e}"),
        None => panic!("not refused"),
    }
}

/// Ask for the drop until the session that holds the database is gone —
/// the kernel thread hears of a BYE after the client sent it.
fn dropped_when_closed(
    session: &mut icelatte_client::Session<icelatte_client::Stream>,
    key: &str,
) -> operator::Dropped {
    let by = Instant::now() + Duration::from_secs(10);
    loop {
        match session.database_drop(key) {
            Ok(dropped) => return dropped,
            Err(e) if e.is_refused(codes::IN_USE) => {
                assert!(
                    Instant::now() < by,
                    "`{key}` still has a session open on it after 10 s: {e}"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("DROP `{key}`: {e}"),
        }
    }
}

/// DATABASE_LIST and DATABASE_STATUS read the registry as the embedded tool
/// reads it: every database in key order — served or not — its key, id, the
/// registry's own path and whether it is present; present, what its
/// MANIFEST says. A refusal carries its code and the embedded refusal's own
/// words; a registered database with no directory unregisters.
#[test]
fn the_registry_is_read_over_the_wire_as_the_embedded_tool_reads_it() {
    let _alone = alone();
    let dir = test_host("lifecycle-list");
    let config = load_profile("dev").expect("dev profile");
    let options = kernel_options(&config, monotonic_clock());
    two_databases(&dir, &options);
    // Registered, and no directory: the entry a hand-made mess leaves.
    Host::open(&dir)
        .expect("the Host")
        .create_database("ghost", &options)
        .expect("ghost");
    std::fs::remove_dir_all(dir.join("ghost")).expect("the directory goes by hand");
    write_scram_auth(&dir);
    let host = start(&command_for(&config, &dir, &[])).expect("the Host starts");
    assert_eq!(
        host.databases(),
        vec!["alpha".to_string(), "beta".to_string()],
        "an absent database is not served"
    );

    let mut on_alpha = session(host.socket(), "alpha", &alice());
    let listed = on_alpha.database_list().expect("DATABASE_LIST");
    let embedded = Host::open(&dir).expect("the Host").list();
    assert_eq!(listed.len(), embedded.len(), "every database, once");
    for (wire, tool) in listed.iter().zip(&embedded) {
        assert_eq!(wire.key, tool.key);
        assert_eq!(wire.database_id, tool.database_id);
        assert_eq!(wire.path, tool.path.display().to_string());
        assert_eq!(wire.present, tool.present);
    }
    assert_eq!(
        listed.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(),
        vec!["alpha", "beta", "ghost"],
        "in key order, served or not"
    );
    assert!(!listed[2].present, "ghost is registered and absent");

    // A MANIFEST that says something: a node with a cell written on `beta`,
    // and a checkpoint taken over the wire — the last checkpoint's standing
    // is what DATABASE_STATUS reads, field for field, as the tool reads it.
    let mut on_beta = session(host.socket(), "beta", &alice());
    let node = Request::CreateNode {
        name: None,
        graph: "pm".into(),
        node_type: "project".into(),
        parent: None,
        attrs: vec![("title".into(), Value::str("P").expect("a string"))],
    }
    .send_with(&mut on_beta)
    .expect("a node with a cell");
    assert_eq!(node.frame_type, FrameType::Ack);
    on_beta.checkpoint().expect("CHECKPOINT");
    for key in ["alpha", "beta"] {
        let status = on_alpha.database_status(key).expect("DATABASE_STATUS");
        assert_eq!(status.key, key);
        assert_eq!(
            status.path, key,
            "the registry's path: relative to the Host"
        );
        assert!(status.present());
        let said = status.manifest.expect("present: its MANIFEST's fields");
        let tool =
            manifest::read_manifest(&dir.join(key)).expect("the MANIFEST, as the tool reads it");
        assert_eq!(
            (
                said.generation,
                said.snapshot_id,
                said.schema_epoch,
                said.journal_offset,
                said.parts
            ),
            (
                tool.generation,
                tool.snapshot_id,
                tool.schema_epoch,
                tool.journal_offset,
                tool.parts.len() as u64
            )
        );
    }
    let beta = on_alpha
        .database_status("beta")
        .expect("DATABASE_STATUS")
        .manifest
        .expect("present");
    assert_eq!(
        (beta.generation, beta.snapshot_id),
        (2, 2),
        "one checkpoint"
    );
    assert!(beta.parts > 0, "the cell is in a part: {beta:?}");
    assert!(beta.journal_offset > 0, "{beta:?}");
    assert!(beta.schema_epoch > 0, "{beta:?}");
    on_beta.bye().expect("BYE");

    let ghost = on_alpha.database_status("ghost").expect("DATABASE_STATUS");
    assert_eq!((ghost.database_id, ghost.present()), (3, false));
    assert_eq!(ghost.manifest, None, "absent: no MANIFEST's fields");

    // An unknown key: `NOT_FOUND`, the known databases in the hint, the
    // embedded refusal's own sentence as the detail.
    let tool = Host::open(&dir)
        .expect("the Host")
        .resolve("nope")
        .expect_err("the embedded refusal");
    let (code, hint, detail) = refused(on_alpha.database_status("nope"));
    assert_eq!(code, codes::NOT_FOUND);
    assert_eq!(hint, "known databases: alpha, beta, ghost");
    assert_eq!(detail, tool.to_string());
    assert_eq!(
        detail, "unknown database `nope`; registered: alpha, beta, ghost",
        "the hint law: an unknown key lists what is registered"
    );

    // A registered database with no directory unregisters and answers
    // dropped: nothing is there to lock or to remove.
    let dropped = on_alpha.database_drop("ghost").expect("DROP ghost");
    assert_eq!((dropped.key.as_str(), dropped.database_id), ("ghost", 3));
    let left: Vec<String> = Host::open(&dir)
        .expect("the Host")
        .list()
        .into_iter()
        .map(|d| d.key)
        .collect();
    assert_eq!(left, vec!["alpha", "beta"]);
    assert!(!dir.join("ghost").exists());

    on_alpha.bye().expect("BYE");
    host.stop().expect("the Host stops cleanly");
}

/// A database created over the wire is born owned and served at once: its
/// creator's session declares its schema and writes where a subject with no
/// grant on it is refused; the Host lists it; the first grant is in its
/// journal. The refusals are the embedded create's, by code and by words,
/// and a refused create writes nothing.
#[test]
fn a_database_created_over_the_wire_is_owned_and_served_at_once() {
    let _alone = alone();
    let (dir, options, host) = serving("lifecycle-create", &[]);
    let mut on_alpha = session(host.socket(), "alpha", &alice());
    assert_eq!(on_alpha.database_list().expect("DATABASE_LIST").len(), 2);

    let created = on_alpha.database_create("gamma").expect("DATABASE_CREATE");
    assert_eq!(
        created,
        operator::Created {
            key: "gamma".into(),
            database_id: 3,
            path: "gamma".into(),
        },
        "the registry's path, and the next id"
    );
    assert_eq!(
        host.databases(),
        vec!["alpha".to_string(), "beta".to_string(), "gamma".to_string()],
        "served at once"
    );

    // Served at once, and owned: alice does on it what an owner does.
    let mut on_gamma = session(host.socket(), "gamma", &alice());
    assert_eq!(on_gamma.status().expect("STATUS").database_id, 3);
    let reply = Request::SchemaTxn { ops: schema_ops() }
        .send_with(&mut on_gamma)
        .expect("the owner declares a schema");
    assert_eq!(
        ack_of(&reply).expect("the ACK").schema_epoch,
        Some(3),
        "the first grant raised the catalog to epoch 2 before: the role, and the grant"
    );
    let project =
        Request::create_node(&mut on_gamma, "pm", "project", None).expect("the owner writes");
    assert!(
        project.is_version4(),
        "a database of its own: its first node"
    );
    // bob holds no grant on it: the database is alice's.
    let mut bob = session(host.socket(), "gamma", &bob());
    let denied = Request::create_node(&mut bob, "pm", "project", None)
        .expect_err("nothing of gamma is bob's");
    assert!(denied.is_refused(codes::FORBIDDEN), "{denied}");

    // The refusals: the embedded create's own words, each with its code.
    let mut tool = Host::open(&dir).expect("the Host");
    let again = tool
        .create_database("gamma", &options)
        .expect_err("the embedded refusal");
    let (code, _, detail) = refused(on_alpha.database_create("gamma"));
    assert_eq!(
        (code, detail.as_str()),
        (codes::ALREADY_EXISTS, again.to_string().as_str())
    );
    let bad_key = tool
        .create_database("Bad-Key", &options)
        .expect_err("the embedded refusal");
    let (code, hint, detail) = refused(on_alpha.database_create("Bad-Key"));
    assert_eq!(
        (code, hint.as_str(), detail.as_str()),
        (codes::INVALID_KEY, "", bad_key.to_string().as_str())
    );
    assert!(
        detail.starts_with("database key `Bad-Key` is not a valid key"),
        "{detail}"
    );
    // An unregistered directory in the way.
    std::fs::create_dir(dir.join("stale")).expect("a directory put there by hand");
    let occupied = tool
        .create_database("stale", &options)
        .expect_err("the embedded refusal");
    let (code, _, detail) = refused(on_alpha.database_create("stale"));
    assert_eq!(
        (code, detail.as_str()),
        (codes::ALREADY_EXISTS, occupied.to_string().as_str())
    );
    assert!(detail.contains("exists but is not registered"), "{detail}");
    // Nothing was written by a refusal: no id burned, nothing registered.
    assert_eq!(tool.next_database_id(), 4, "only gamma's id was issued");
    assert_eq!(tool.list().len(), 3);
    assert!(
        !dir.join("Bad-Key").exists() && !dir.join("stale").join("MANIFEST").exists(),
        "a refused create makes no database"
    );

    // A request without the key its frame carries is refused before
    // anything is authorized.
    let id = on_alpha
        .send(FrameType::DatabaseCreate, &mut TlvMap::new())
        .expect("sent");
    let reply = on_alpha.reply_frame().expect("the reply");
    assert_eq!(reply.frame_type, FrameType::Error);
    let t = TlvMap::decode(&reply.payload).expect("TLV");
    assert_eq!(t.get_u64(REQUEST_ID), Some(id), "the id echoes");
    assert_eq!(
        t.get(ERROR_CODE),
        Some(codes::INVALID_KEY.to_le_bytes().as_slice())
    );
    assert_eq!(t.get_str(ERROR_HINT), Some("DATABASE_CREATE"));
    assert_eq!(
        t.get_str(ERROR_DETAIL),
        Some("the request carries no `key`: it names the database")
    );

    on_alpha.bye().expect("BYE");
    on_gamma.bye().expect("BYE");
    bob.bye().expect("BYE");
    host.stop().expect("the Host stops cleanly");

    // The first grant is in the journal: the role `owner`, every scope,
    // granted to alice on the whole database — and to nobody else.
    let (gamma, _) = Kernel::open(&dir.join("gamma"), options).expect("gamma closed");
    let catalog = &gamma.state().schema.catalog;
    let owner = catalog.roles.get(&key("owner")).expect("the owner role");
    assert_eq!(
        owner.scopes,
        vec![
            Scope::ReadSubtree,
            Scope::WriteStructure,
            Scope::WriteAttribute,
            Scope::InvokeAction,
            Scope::Administer
        ]
    );
    assert!(
        catalog.grants.iter().any(|grant| grant.role == key("owner")
            && grant.subject == "alice"
            && grant.target == GrantTarget::Database),
        "{:?}",
        catalog.grants
    );
    assert!(
        !catalog.grants.iter().any(|grant| grant.subject == "bob"),
        "nobody else was granted"
    );
    assert_eq!(gamma.state().arrays().len(), 1, "the owner's node is there");
    gamma.close().expect("close");
}

/// DROP closes what the Host serves — its kernel and the writer lock with
/// it — and removes the directory; it is refused under a session, by name
/// with how many are open, and the asking session's own database is among
/// the refused. The rest of the Host lives on, and an id is never reissued.
#[test]
fn drop_closes_what_the_host_serves_and_refuses_under_a_session() {
    let _alone = alone();
    let (dir, options, host) = serving("lifecycle-drop", &[]);
    assert_eq!(host.clock_loops(), 2, "one a database");
    let mut on_alpha = session(host.socket(), "alpha", &alice());
    let mut on_beta = session(host.socket(), "beta", &alice());
    let also_on_beta = session(host.socket(), "beta", &bob());

    // Not under a session: other connections' — both named by their count...
    let (code, hint, detail) = refused(on_alpha.database_drop("beta"));
    assert_eq!(code, codes::IN_USE);
    assert_eq!(hint, "");
    assert_eq!(
        detail,
        "database `beta` has 2 sessions open on it; close them first — nothing is dropped \
         from under a session"
    );
    assert_eq!(
        on_beta.status().expect("served on, untouched").database_id,
        2
    );
    // ... nor the asking session's own.
    let (code, _, detail) = refused(on_alpha.database_drop("alpha"));
    assert_eq!(code, codes::IN_USE);
    assert_eq!(
        detail,
        "database `alpha` has 1 session open on it — this session among them: a session \
         cannot drop the database it is connected to; close the other sessions and drop it \
         from a session on another database"
    );
    assert_eq!(
        host.databases(),
        vec!["alpha".to_string(), "beta".to_string()],
        "nothing was dropped"
    );

    on_beta.bye().expect("BYE");
    also_on_beta.bye().expect("BYE");
    let dropped = dropped_when_closed(&mut on_alpha, "beta");
    assert_eq!((dropped.key.as_str(), dropped.database_id), ("beta", 2));
    assert!(!dir.join("beta").exists(), "the directory went with it");
    assert_eq!(host.databases(), vec!["alpha".to_string()]);
    assert_eq!(host.clock_loops(), 1, "beta's clock loop ended with it");
    let registered: Vec<String> = Host::open(&dir)
        .expect("the Host")
        .list()
        .into_iter()
        .map(|d| d.key)
        .collect();
    assert_eq!(registered, vec!["alpha"], "unregistered");
    // HELLO names a database that is gone.
    let string = icelatte_client::connect::parse(&connection_string(host.socket(), "beta"))
        .expect("the connection string");
    let gone = match icelatte_client::open(
        &string,
        &alice(),
        &Options {
            capabilities: Capabilities::PIPELINE,
            client_max_frame: 64 * 1024,
            budget: Duration::from_secs(10),
            resume: None,
            layout_sockets: None,
        },
    ) {
        Ok(_) => panic!("a session on a database that was dropped"),
        Err(e) => e,
    };
    assert!(gone.is_refused(codes::NOT_FOUND), "{gone}");
    let (code, _, detail) = refused(on_alpha.database_status("beta"));
    assert_eq!(
        (code, detail.as_str()),
        (
            codes::NOT_FOUND,
            "unknown database `beta`; registered: alpha"
        )
    );

    // The listener lives on: the other session works, commits 0 LSNs while
    // idle (DEC-57), and its own clock loop still fires an armed deadline.
    let idle_before = on_alpha.status().expect("STATUS");
    std::thread::sleep(Duration::from_millis(60));
    let idle_after = on_alpha.status().expect("STATUS");
    assert_eq!(
        idle_after.last_lsn, idle_before.last_lsn,
        "idle alpha commits zero LSNs"
    );
    let order = Request::create_node(&mut on_alpha, "g", "order", None).expect("armed order");
    let before = on_alpha.status().expect("STATUS").logical_us;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let now = on_alpha.status().expect("STATUS").logical_us;
        if now >= before + 20_000 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "alpha's clock loop is not beta's: did not fire 20 ms deadline on order {order}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    // An id is never reissued; an unknown key names what is registered.
    let again = on_alpha.database_create("beta").expect("created again");
    assert_eq!(again.database_id, 3, "the dropped id 2 stays retired");
    assert_eq!(host.clock_loops(), 2, "served at once, under a clock");
    let (code, _, detail) = refused(on_alpha.database_drop("nope"));
    assert_eq!(code, codes::NOT_FOUND);
    assert_eq!(
        detail, "unknown database `nope`; registered: alpha, beta",
        "the hint law"
    );

    on_alpha.bye().expect("BYE");
    host.stop().expect("the Host stops cleanly");
    let (alpha, _) = Kernel::open(&dir.join("alpha"), options.clone()).expect("alpha closed");
    assert!(
        alpha.logical_us() > 0,
        "alpha's journal time ran under its clock all along"
    );
    alpha.close().expect("close");
    let (beta, _) = Kernel::open(&dir.join("beta"), options).expect("the new beta closed");
    assert_eq!(beta.database_id(), 3);
    assert_eq!(
        beta.state().arrays().len(),
        0,
        "a database of its own: the old one is gone"
    );
    beta.close().expect("close");
}

/// A drop whose directory will not go is refused, and leaves what the
/// embedded leaves: unregistered first, the directory still there — visible,
/// and named by a re-create — with the refusal saying why (SPEC-02 §12.56).
#[test]
fn a_drop_whose_directory_will_not_go_is_refused_and_unregisters() {
    let _alone = alone();
    let (dir, options, host) = serving("lifecycle-stuck", &[]);
    let mut on_alpha = session(host.socket(), "alpha", &alice());
    // Every directory under `beta` is made read-only to its owner while the
    // Host serves it: nothing inside can be unlinked.
    let mut stuck = vec![dir.join("beta")];
    let mut queue = vec![dir.join("beta")];
    while let Some(at) = queue.pop() {
        for entry in std::fs::read_dir(&at).expect("read_dir").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stuck.push(path.clone());
                queue.push(path);
            }
        }
    }
    for at in &stuck {
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o500))
            .expect("read-only to its owner");
    }
    let outcome = on_alpha.database_drop("beta");
    for at in &stuck {
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o700))
            .expect("writable again");
    }
    let (code, hint, detail) = refused(outcome);
    assert_eq!((code, hint.as_str()), (codes::INTERNAL, ""));
    assert!(
        detail.starts_with("host i/o: "),
        "the removal's own failure: {detail}"
    );
    assert!(
        !detail.contains("does not serve it"),
        "unregistered: there is nothing to serve again — {detail}"
    );

    // Unregistered first, the directory there: what `database drop` leaves.
    assert!(dir.join("beta").is_dir(), "the directory stays");
    let registered: Vec<String> = Host::open(&dir)
        .expect("the Host")
        .list()
        .into_iter()
        .map(|d| d.key)
        .collect();
    assert_eq!(registered, vec!["alpha"], "the entry went first");
    assert_eq!(
        host.databases(),
        vec!["alpha".to_string()],
        "and the Host does not serve what is not registered"
    );
    assert_eq!(host.clock_loops(), 1, "its clock loop ended with it");
    let (code, _, detail) = refused(on_alpha.database_status("beta"));
    assert_eq!(
        (code, detail.as_str()),
        (
            codes::NOT_FOUND,
            "unknown database `beta`; registered: alpha"
        )
    );
    // The leftover is refused by name on a re-create, with the way out.
    let (code, _, detail) = refused(on_alpha.database_create("beta"));
    assert_eq!(code, codes::ALREADY_EXISTS);
    assert!(
        detail.contains("exists but is not registered")
            && detail.contains("remove it, then create again"),
        "{detail}"
    );

    on_alpha.bye().expect("BYE");
    host.stop().expect("the Host stops cleanly");
    let (alpha, _) = Kernel::open(&dir.join("alpha"), options).expect("alpha closed");
    alpha.close().expect("close");
}

/// A database the Host does not serve — `--database` left it out — is
/// dropped by the embedded rules alone: refused `IN_USE` while another
/// writer holds it, by the embedded refusal's own words, and dropped once
/// that writer closes it.
#[test]
fn a_database_the_host_does_not_serve_is_dropped_by_the_embedded_rules() {
    let _alone = alone();
    let (dir, options, host) = serving("lifecycle-narrowed", &["alpha"]);
    assert_eq!(
        host.databases(),
        vec!["alpha".to_string()],
        "narrowed to alpha"
    );
    let mut on_alpha = session(host.socket(), "alpha", &alice());
    assert_eq!(
        on_alpha.database_list().expect("DATABASE_LIST").len(),
        2,
        "the registry is read whole, served or not"
    );

    let holder = Host::open(&dir)
        .expect("the Host")
        .open_database("beta", options.clone())
        .expect("the test process opens beta")
        .0;
    let (code, hint, detail) = refused(on_alpha.database_drop("beta"));
    assert_eq!((code, hint.as_str()), (codes::IN_USE, ""));
    assert_eq!(
        detail,
        HostError::InUse {
            key: "beta".into(),
            path: dir.join("beta"),
            held_by: Some(std::process::id()),
        }
        .to_string()
    );
    assert!(
        dir.join("beta").join("MANIFEST").exists(),
        "not dropped from under its writer"
    );
    assert!(on_alpha.database_status("beta").is_ok(), "still registered");
    holder.close().expect("the writer closes it");

    let dropped = on_alpha.database_drop("beta").expect("no writer: dropped");
    assert_eq!((dropped.key.as_str(), dropped.database_id), ("beta", 2));
    assert!(!dir.join("beta").exists());

    on_alpha.bye().expect("BYE");
    host.stop().expect("the Host stops cleanly");
}

/// A session without `administer` — here by its grant — is refused on all
/// four by the kernel's own gate, and each denial is journaled: an `AUTHZ`
/// record naming the verb, a unit of its own. Nothing of it happened.
#[test]
fn a_session_without_administer_is_refused_on_the_lifecycle_and_the_denials_are_journaled() {
    let _alone = alone();
    let (dir, options, host) = serving("lifecycle-refused", &[]);
    let mut on_alpha = session(host.socket(), "alpha", &bob());
    let asked: [(&str, Option<ClientError>); 4] = [
        ("DATABASE_LIST", on_alpha.database_list().err()),
        ("DATABASE_STATUS", on_alpha.database_status("alpha").err()),
        ("DATABASE_CREATE", on_alpha.database_create("gamma").err()),
        ("DATABASE_DROP", on_alpha.database_drop("beta").err()),
    ];
    for (verb, outcome) in &asked {
        let (code, hint, detail) = denial(outcome.as_ref());
        assert_eq!(code, codes::FORBIDDEN, "{verb}");
        assert!(hint.contains("`administer`"), "{verb}: {hint} — {detail}");
        assert!(
            detail.contains("no grant covering"),
            "{verb} does not say it is the grant: {detail}"
        );
    }
    // Nothing of it happened.
    assert!(!dir.join("gamma").exists());
    assert_eq!(
        host.databases(),
        vec!["alpha".to_string(), "beta".to_string()]
    );
    on_alpha.bye().expect("BYE");
    host.stop().expect("the Host stops cleanly");

    let denies: Vec<Vec<RecordData>> = journal_units(&dir.join("alpha"))
        .into_iter()
        .filter(|unit| matches!(unit.first(), Some(RecordData::Authz { allow: false, .. })))
        .collect();
    assert_eq!(denies.len(), 4, "one unit of one record per refusal");
    for (unit, (verb, _)) in denies.iter().zip(&asked) {
        assert_eq!(unit.len(), 1);
        let RecordData::Authz {
            subject,
            allow,
            command,
            scopes,
            targets,
            missing,
        } = &unit[0]
        else {
            panic!("{unit:?}")
        };
        assert!(!*allow);
        assert_eq!((subject.as_str(), command.as_str()), ("bob", *verb));
        assert_eq!(scopes, &vec!["administer".to_string()]);
        assert_eq!(targets, &vec!["the database".to_string()]);
        assert_eq!(missing.as_deref(), Some("administer"));
    }
    let (alpha, _) = Kernel::open(&dir.join("alpha"), options).expect("alpha closed");
    alpha.close().expect("close");
}

/// ED-52 / T-527: a database created over the wire is served at once; a
/// database registered by the embedded tool under a running Host is refused by
/// name (not as an unknown database) with `host.database_unserved` logged on
/// the Host, and is served after the Host restarts. The test name carries
/// `t527` so the deferred registry-write trigger flips the until-restart half.
#[test]
fn t527_wire_create_serves_at_once_while_embedded_registration_waits_for_restart() {
    let _alone = alone();
    let dir = test_host("t527-unserved");
    let mut config = load_profile("dev").expect("dev profile");
    config.observability.log_format = icelatte::config::LogFormat::Json;
    let options = kernel_options(&config, monotonic_clock());
    two_databases(&dir, &options);
    write_scram_auth(&dir);
    let cmd = command_for(&config, &dir, &[]);
    std::fs::write(
        dir.join("config.toml"),
        cmd.located.config().to_toml().expect("the file"),
    )
    .expect("config beside data");

    let argv = [
        env!("CARGO_BIN_EXE_icelatte").to_string(),
        "serve".to_string(),
        "--dir".to_string(),
        dir.to_string_lossy().into_owned(),
    ];
    let child = icelatte_tests::evidence::start(&argv, |command| {
        command
            .env("NO_COLOR", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    })
    .expect("the Host binary");
    let socket = run_dir(&dir).join("icelatte.sock");
    let client_options = Options {
        capabilities: Capabilities::PIPELINE | Capabilities::WATCH,
        client_max_frame: 64 * 1024,
        budget: Duration::from_secs(10),
        resume: None,
        layout_sockets: None,
    };
    let by = Instant::now() + Duration::from_secs(30);
    let mut on_alpha = loop {
        let string = icelatte_client::connect::parse(&connection_string(&socket, "alpha"))
            .expect("connection string");
        if let Ok(session) = icelatte_client::open(&string, &alice(), &client_options) {
            break session;
        }
        assert!(Instant::now() < by, "the Host never listened");
        std::thread::sleep(Duration::from_millis(20));
    };

    // Wire create: served at once.
    let created = on_alpha.database_create("wire_db").expect("wire create");
    assert_eq!(created.key, "wire_db");
    let mut on_wire = session(&socket, "wire_db", &alice());
    assert_eq!(
        on_wire.status().expect("STATUS").database_id,
        created.database_id
    );
    on_wire.bye().expect("BYE");

    // Embedded registration while the Host runs: present, and absent directory.
    let mut embedded = Host::open(&dir).expect("the Host");
    let tool_created = embedded
        .create_database_owned("tool_db", &options, "alice")
        .expect("embedded create");
    embedded
        .create_database_owned("ghost_db", &options, "alice")
        .expect("embedded ghost");
    std::fs::remove_dir_all(dir.join("ghost_db")).expect("remove ghost dir");

    let refused_open = |db: &str| {
        let string =
            icelatte_client::connect::parse(&connection_string(&socket, db)).expect("string");
        match icelatte_client::open(&string, &alice(), &client_options) {
            Err(ClientError::Refused { code, hint, detail }) => (code, hint, detail),
            Ok(_) => panic!("expected refusal for `{db}`"),
            Err(other) => panic!("expected server refusal for `{db}`, got {other}"),
        }
    };

    let (code, hint, detail) = refused_open("tool_db");
    assert_eq!(code, codes::NOT_FOUND);
    assert_eq!(
        hint, "registered, not served; restart the Host to serve it",
        "registered database is named, not misreported as unknown"
    );
    assert_eq!(detail, "tool_db");

    let (code, hint, detail) = refused_open("ghost_db");
    assert_eq!(code, codes::NOT_FOUND);
    assert_eq!(hint, "registered, not served; its directory is missing");
    assert_eq!(detail, "ghost_db");

    let (code, hint, detail) = refused_open("nope");
    assert_eq!(code, codes::NOT_FOUND);
    assert_eq!(hint, "unknown database");
    assert_eq!(detail, "nope");

    on_alpha.bye().expect("BYE");
    let rc = unsafe { libc::kill(i32::try_from(child.id()).expect("a pid"), libc::SIGTERM) };
    assert_eq!(rc, 0, "SIGTERM sent");
    let out = child.wait_with_output().expect("the Host stops");
    assert!(
        out.status.success(),
        "status {:?}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    let unserved: Vec<serde_json::Value> = stderr
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|v| v["event"] == "host.database_unserved")
        .collect();
    assert!(
        unserved
            .iter()
            .any(|v| v["database"] == "tool_db" && v["present"] == true),
        "Host logs host.database_unserved for tool_db: {stderr}"
    );
    assert!(
        unserved
            .iter()
            .any(|v| v["database"] == "ghost_db" && v["present"] == false),
        "Host logs host.database_unserved for ghost_db: {stderr}"
    );
    assert!(
        !unserved.iter().any(|v| v["database"] == "nope"),
        "truly unknown database does not log host.database_unserved: {stderr}"
    );

    // After a restart, the embedded-registered database is served.
    let restarted = start(&command_for(&config, &dir, &[])).expect("Host restarts");
    assert!(
        restarted.databases().contains(&"tool_db".to_string()),
        "served after restart: {:?}",
        restarted.databases()
    );
    let mut on_tool = session(restarted.socket(), "tool_db", &alice());
    assert_eq!(
        on_tool.status().expect("STATUS").database_id,
        tool_created.database_id
    );
    on_tool.bye().expect("BYE");
    restarted.stop().expect("Host stops cleanly");
}

/// DEC-56 (SQ-82, T-529): under the `server` profile's 1 ms clock loop,
/// multi-round-trip explicit transactions spanning many quiet Host clock ticks
/// commit cleanly on the first attempt with zero retries, while journal time
/// visibly advances underneath them.
#[test]
fn dec_56_explicit_txn_commits_without_retry_under_server_1ms_clock() {
    let _alone = alone();
    let dir = test_host("dec56-server-1ms");
    let mut config = load_profile("server").expect("server profile");
    assert_eq!(config.engine.timer_wheel_tick_ms, 1, "1 ms clock loop");
    // `server` defaults to a file log; send it to stderr in the test scratch.
    config.observability.log_dest = "stderr".into();
    let options = kernel_options(&config, monotonic_clock());
    two_databases(&dir, &options);
    write_scram_auth(&dir);
    let host = start(&command_for(&config, &dir, &["beta"])).expect("server Host starts");

    let mut client = session(host.socket(), "beta", &alice());
    let project = Request::create_node(&mut client, "pm", "project", None).expect("project");

    let time_before = client.status().expect("status before").logical_us;
    for i in 0..10u64 {
        let begin = Request::Txn(icelatte_client::request::Txn::Begin)
            .send_with(&mut client)
            .expect("TXN_BEGIN");
        assert_eq!(begin.frame_type, FrameType::Ack);
        let set1 = Request::AttrSet {
            node: project.into(),
            attr: "title".into(),
            value: Value::str(format!("step-{i}-a")).expect("str"),
        }
        .send_with(&mut client)
        .expect("write 1 inside txn");
        assert_eq!(set1.frame_type, FrameType::Ack);
        // Let several 1 ms Host clock ticks land while the explicit txn is open.
        std::thread::sleep(Duration::from_millis(8));
        let set2 = Request::AttrSet {
            node: project.into(),
            attr: "title".into(),
            value: Value::str(format!("step-{i}-b")).expect("str"),
        }
        .send_with(&mut client)
        .expect("write 2 inside txn");
        assert_eq!(set2.frame_type, FrameType::Ack);
        // Zero retries: must commit on the first attempt!
        let commit = Request::Txn(icelatte_client::request::Txn::Commit)
            .send_with(&mut client)
            .unwrap_or_else(|e| panic!("txn {i} failed under 1 ms clock loop: {e}"));
        assert_eq!(commit.frame_type, FrameType::Ack);
    }
    let time_after = client.status().expect("status after").logical_us;
    assert!(
        time_after > time_before,
        "the 1 ms Host clock loop actually ticked while the txns ran ({time_before} -> {time_after})"
    );
    client.bye().expect("BYE");
    host.stop().expect("Host stops cleanly");

    let (beta, _) = Kernel::open(&dir.join("beta"), options).expect("reopen beta");
    assert_eq!(beta.state().arrays().len(), 1);
    beta.close().expect("close");
}

#[test]
fn t421_hot_reload_secrets_and_identity_without_restart() {
    let _alone = alone();
    let dir = test_host("t421-hot-reload");
    let mut config = load_profile("dev").expect("dev profile");
    config.observability.log_dest = "stderr".into();
    config.auth.failure_threshold = 50;
    let options = kernel_options(&config, monotonic_clock());
    two_databases(&dir, &options);

    std::fs::write(
        dir.join("policies.toml"),
        "[[rules]]\n\
         listener = \"uds\"\n\
         database = \"any\"\n\
         subject = \"*\"\n\
         source = \"any\"\n\
         tls = \"any\"\n\
         method = [\"scram_sha_256\", \"uds_peer\"]\n\
         scope = [\"all\"]\n",
    )
    .expect("policy table");

    let secrets_path = dir.join("secrets.toml");
    let mut secrets = SecretsFile::default();
    secrets
        .set_password("alice", "s3cret", &[0x42; 16])
        .expect("alice verifier");
    secrets.save(&secrets_path).expect("initial secrets");

    let uid = {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(&secrets_path).expect("meta").uid()
    };
    let identity_path = dir.join("identity.toml");
    std::fs::write(&identity_path, format!("[uds]\n\"{uid}\" = \"alice\"\n"))
        .expect("initial identity map");

    let host = start(&command_for(&config, &dir, &["beta"])).expect("Host starts");
    let try_open = |who: &Credentials<'_>| {
        let string = icelatte_client::connect::parse(&connection_string(host.socket(), "beta"))
            .expect("connection string");
        let opts = Options {
            capabilities: Capabilities::PIPELINE | Capabilities::WATCH,
            client_max_frame: 64 * 1024,
            budget: Duration::from_secs(10),
            resume: None,
            layout_sockets: None,
        };
        icelatte_client::open(&string, who, &opts)
    };

    let s = try_open(&alice()).expect("alice authenticates initially");
    s.bye().expect("bye");
    assert_eq!(refused(try_open(&bob())).0, codes::AUTH_FAILED);

    secrets
        .set_password("bob", "bob-pw-1", &[0x43; 16])
        .expect("bob verifier");
    secrets.save(&secrets_path).expect("save with bob");
    let bob_v1 = Credentials::Password {
        username: "bob",
        password: "bob-pw-1",
        binding: None,
    };
    let s = try_open(&bob_v1).expect("bob authenticates immediately without restart");
    s.bye().expect("bye");

    secrets
        .set_password("bob", "bob-pw-2", &[0x44; 16])
        .expect("bob updated verifier");
    secrets.save(&secrets_path).expect("save bob pw 2");
    assert_eq!(refused(try_open(&bob_v1)).0, codes::AUTH_FAILED);
    let bob_v2 = Credentials::Password {
        username: "bob",
        password: "bob-pw-2",
        binding: None,
    };
    let s = try_open(&bob_v2).expect("bob new password works without restart");
    s.bye().expect("bye");

    // Malformed TOML replacement must keep previous verifiers intact.
    let bad_tmp = dir.join("secrets.bad.tmp");
    std::fs::write(&bad_tmp, "[subjects.broken\nnot valid toml\n").expect("write bad toml");
    std::fs::set_permissions(&bad_tmp, std::fs::Permissions::from_mode(0o600)).expect("0600");
    std::fs::rename(&bad_tmp, &secrets_path).expect("replace with malformed");
    let s = try_open(&bob_v2).expect("previous bob verifier survives malformed replacement");
    s.bye().expect("bye");
    let s = try_open(&alice()).expect("previous alice verifier survives malformed replacement");
    s.bye().expect("bye");

    // Too-open permissions (0644) on a fresh inode carrying a new subject
    // must be rejected: the new subject is refused and previous verifiers stay.
    let mut open_secrets = secrets.clone();
    open_secrets
        .set_password("eve", "eve-pw", &[0x45; 16])
        .expect("eve verifier");
    let open_tmp = dir.join("secrets.open.tmp");
    std::fs::write(&open_tmp, open_secrets.to_text().expect("text")).expect("write too-open copy");
    std::fs::set_permissions(&open_tmp, std::fs::Permissions::from_mode(0o644))
        .expect("chmod 0644");
    std::fs::rename(&open_tmp, &secrets_path).expect("replace with too-open copy");
    let eve = Credentials::Password {
        username: "eve",
        password: "eve-pw",
        binding: None,
    };
    assert_eq!(
        refused(try_open(&eve)).0,
        codes::AUTH_FAILED,
        "subject from a 0644 secrets file must not be loaded"
    );
    let s = try_open(&bob_v2).expect("previous verifier survives too-open secrets file");
    s.bye().expect("bye");

    // Deleting secrets.toml while serving must keep previous verifiers intact.
    std::fs::remove_file(&secrets_path).expect("remove secrets");
    let s = try_open(&bob_v2).expect("previous verifier survives deleted secrets file");
    s.bye().expect("bye");

    // Restoring secrets.toml with bob dropped takes effect immediately.
    assert!(secrets.remove("bob"));
    secrets.save(&secrets_path).expect("save without bob");
    assert_eq!(refused(try_open(&bob_v2)).0, codes::AUTH_FAILED);
    let s = try_open(&alice()).expect("alice still works after bob dropped");
    s.bye().expect("bye");

    // Hot reload of identity.toml for UDS peer credentials.
    let mut peer = try_open(&Credentials::Peer).expect("uds peer maps to alice initially");
    let created = Request::create_node(&mut peer, "pm", "project", None).expect("alice can write");
    peer.bye().expect("bye");

    // Remap our uid to `bob` (who has no grants on beta) via atomic replace.
    let id_tmp = dir.join("identity.tmp");
    std::fs::write(&id_tmp, format!("[uds]\n\"{uid}\" = \"bob\"\n")).expect("write id tmp");
    std::fs::rename(&id_tmp, &identity_path).expect("replace identity");
    let mut peer_bob = try_open(&Credentials::Peer).expect("uds peer now maps to bob");
    let err = Request::create_node(&mut peer_bob, "pm", "project", None)
        .expect_err("bob has no write grant on alpha");
    assert!(
        err.is_refused(codes::FORBIDDEN),
        "expected FORBIDDEN: {err}"
    );
    peer_bob.bye().expect("bye");

    // Malformed identity.toml must keep the previous mapping (`bob`) intact.
    std::fs::write(&identity_path, "[uds\nnot valid toml = = =\n").expect("write bad identity");
    let mut peer_still_bob = try_open(&Credentials::Peer).expect("previous bob identity survives");
    let err = Request::create_node(&mut peer_still_bob, "pm", "project", None)
        .expect_err("still mapped to bob after malformed identity.toml");
    assert!(
        err.is_refused(codes::FORBIDDEN),
        "expected FORBIDDEN: {err}"
    );
    peer_still_bob.bye().expect("bye");

    // Remap back to `alice` (atomic replace) and confirm writes succeed again.
    std::fs::write(&id_tmp, format!("[uds]\n\"{uid}\" = \"alice\"\n")).expect("restore id tmp");
    std::fs::rename(&id_tmp, &identity_path).expect("restore identity");
    let mut peer_alice = try_open(&Credentials::Peer).expect("uds peer back to alice");
    let second =
        Request::create_node(&mut peer_alice, "pm", "project", None).expect("alice writes again");
    assert_ne!(created, second);
    peer_alice.bye().expect("bye");

    // A replacement that keeps the file's length and its modification time
    // — a deploy that preserves mtimes — is still seen: the file itself is
    // another one (`alice` and `carol` are the same length).
    let before = std::fs::metadata(&identity_path)
        .expect("the map's metadata")
        .modified()
        .expect("the map's mtime");
    let same_time_tmp = dir.join("identity.sametime.tmp");
    std::fs::write(&same_time_tmp, format!("[uds]\n\"{uid}\" = \"carol\"\n"))
        .expect("write the carol map");
    let handle = std::fs::OpenOptions::new()
        .write(true)
        .open(&same_time_tmp)
        .expect("open the carol map");
    handle.set_modified(before).expect("the same mtime");
    drop(handle);
    std::fs::rename(&same_time_tmp, &identity_path).expect("swap in the carol map");
    let after = std::fs::metadata(&identity_path).expect("the new map's metadata");
    assert_eq!(
        after.modified().expect("mtime"),
        before,
        "the test kept the mtime: only the file's identity differs"
    );
    let mut peer_carol = try_open(&Credentials::Peer).expect("uds peer now maps to carol");
    let err = Request::create_node(&mut peer_carol, "pm", "project", None)
        .expect_err("carol has no grant on beta");
    assert!(
        err.is_refused(codes::FORBIDDEN),
        "expected FORBIDDEN: {err}"
    );
    peer_carol.bye().expect("bye");

    host.stop().expect("Host stops cleanly");
}

/// T-422 (audit S2 + S5; DEC-61; WPT-4.5): a copied config whose relative
/// `auth.verifier_path` points to a missing file refuses to start by name
/// (never silent empty), and every `AUTH_FAILED` refusal carries the exact
/// same uniform non-oracle hint `"authentication failed"`.
#[test]
fn t422_missing_secrets_refuses_and_auth_failed_hint_is_uniform() {
    let _alone = alone();
    let dir = test_host("t422-missing-and-hint");
    let mut config = load_profile("dev").expect("dev profile");
    config.observability.log_dest = "stderr".into();
    config.auth.failure_threshold = 50;
    let options = kernel_options(&config, monotonic_clock());
    two_databases(&dir, &options);
    write_scram_auth(&dir);

    // Copied config in a separate directory: relative `secrets.toml` is absent
    // there (DEC-49 D4 preserved), so `start` refuses by name.
    let copied_cfg_dir = test_host("t422-copied-cfg");
    std::fs::copy(
        dir.join("policies.toml"),
        copied_cfg_dir.join("policies.toml"),
    )
    .expect("copy policies");
    std::fs::copy(
        dir.join("identity.toml"),
        copied_cfg_dir.join("identity.toml"),
    )
    .expect("copy identity");
    let mut relocated = config.clone();
    relocated.host.data_dir = dir.path().display().to_string();
    relocated.network.listen_uds = run_dir(&dir).join("icelatte.sock").display().to_string();
    relocated.auth.policy_table_path = "policies.toml".into();
    relocated.auth.verifier_path = "secrets.toml".into();
    relocated.auth.identity_map_path = "identity.toml".into();
    let relocated_cmd = ServeCommand {
        located: icelatte::locate::Located::from_parts(
            relocated,
            copied_cfg_dir.path(),
            dir.path(),
        ),
        databases: vec!["beta".into()],
    };
    let err = match start(&relocated_cmd) {
        Ok(running) => {
            let _ = running.stop();
            panic!("copied config without secrets.toml must refuse to start");
        }
        Err(e) => e,
    };
    let msg = err.to_string();
    assert!(
        msg.contains("auth.verifier_path")
            && msg.contains(&copied_cfg_dir.join("secrets.toml").display().to_string()),
        "refusal names the key and missing resolved path: {msg}"
    );
    assert!(
        !copied_cfg_dir.join("secrets.toml").exists(),
        "serve never creates a missing secrets file"
    );

    // Uniform non-oracle AUTH_FAILED hint across unknown user, wrong password,
    // policy mismatch (unmapped/disallowed method), and unknown peer cred.
    let host = start(&command_for(&config, &dir, &["beta"])).expect("Host starts");
    let try_open = |who: &Credentials<'_>| {
        let string = icelatte_client::connect::parse(&connection_string(host.socket(), "beta"))
            .expect("connection string");
        let opts = Options {
            capabilities: Capabilities::PIPELINE | Capabilities::WATCH,
            client_max_frame: 64 * 1024,
            budget: Duration::from_secs(10),
            resume: None,
            layout_sockets: None,
        };
        icelatte_client::open(&string, who, &opts)
    };

    let unknown_user = refused(try_open(&Credentials::Password {
        username: "nobody",
        password: "wrong",
        binding: None,
    }));
    let wrong_password = refused(try_open(&Credentials::Password {
        username: "alice",
        password: "wrong-password",
        binding: None,
    }));
    let policy_mismatch = refused(try_open(&Credentials::Peer));

    for (label, got) in [
        ("unknown user", &unknown_user),
        ("wrong password", &wrong_password),
        ("policy mismatch", &policy_mismatch),
    ] {
        assert_eq!(got.0, codes::AUTH_FAILED, "{label}: {got:?}");
        assert_eq!(
            got.1, "authentication failed",
            "{label} must carry the uniform non-empty hint: {got:?}"
        );
        assert!(got.2.is_empty(), "{label} detail stays empty: {got:?}");
    }
    assert_eq!(
        unknown_user, wrong_password,
        "WPT-4.5: unknown user and wrong password refusals are byte-identical"
    );
    assert_eq!(
        unknown_user, policy_mismatch,
        "WPT-4.5: policy mismatch refusal is identical to credential failure"
    );

    host.stop().expect("Host stops cleanly");
}

/// T-424 (audit S6; ED-102; SPEC-03 §9.16 DEC-57): an idle served Host under
/// both `dev` (10 ms) and `server` (1 ms) profiles commits ZERO LSNs over 2 s.
#[test]
fn t424_idle_server_commits_zero_lsns_under_dev_and_server_profiles() {
    let _alone = alone();
    for profile in ["dev", "server"] {
        let dir = test_host(&format!("t424-idle-{profile}"));
        let mut config = load_profile(profile).expect("profile");
        config.observability.log_dest = "stderr".into();
        let options = kernel_options(&config, monotonic_clock());
        two_databases(&dir, &options);
        write_scram_auth(&dir);
        let host = start(&command_for(&config, &dir, &["beta"])).expect("Host starts");

        let mut client = session(host.socket(), "beta", &alice());
        let before = client.status().expect("status before idle");
        std::thread::sleep(Duration::from_secs(2));
        let after = client.status().expect("status after 2 s idle");
        assert_eq!(
            after.last_lsn, before.last_lsn,
            "{profile} profile must commit 0 LSNs while idle over 2 s"
        );
        assert_eq!(
            after.logical_us, before.logical_us,
            "{profile} profile must not advance journal time while idle"
        );
        client.bye().expect("BYE");
        host.stop().expect("Host stops cleanly");

        let (beta, _) = Kernel::open(&dir.join("beta"), options).expect("reopen beta");
        assert_eq!(
            beta.last_lsn(),
            before.last_lsn,
            "{profile}: journal stayed untouched across 2 s idle"
        );
        beta.close().expect("close");
    }
}

/// T-424 (audit S6; ED-102; DEC-57): under the demand-driven journal clock,
/// armed deadlines fire on time, transition lags gate until elapsed,
/// `EpochGte` and `written_us` advance lazily on time-sensitive commands,
/// idle windows commit 0 LSNs, and post-reopen replay matches live state.
///
/// Every budget the test must outrun — the deadline a node is started
/// inside, the lag that holds a finish back, the age a freshly written title
/// has not reached — is more than a second wide: a loaded runner spent 40 ms
/// on two round trips (`T-430.25.3`), and the test failed on a node already
/// `expired`.
#[test]
fn t424_demand_driven_clock_preserves_deadlines_lags_written_us_and_epoch_gte() {
    use icelatte_client::read::{Answer as ReadAnswer, Read as WireRead};
    use icelatte_client::request::Actor;

    let _alone = alone();
    let dir = test_host("t424-demand-clock");
    let mut config = load_profile("dev").expect("dev profile");
    config.observability.log_dest = "stderr".into();
    let options = kernel_options(&config, monotonic_clock());

    let mut h = Host::open(&dir).expect("Host");
    h.create_database("timed", &options).expect("create timed");
    let (mut kernel, _) = h.open_database("timed", options.clone()).expect("open");
    let ops = vec![
        SchemaOp::CreateGraph(GraphSchema {
            key: key("g"),
            display_name: "Timed".into(),
            created_at_us: 0,
        }),
        SchemaOp::CreateKeyType(KeyTypeDef {
            key: key("ordinal"),
            density: Density::Dense,
            axis: AxisKind::Ordinal,
        }),
        SchemaOp::CreateAttribute(AttributeDef {
            key: key("title"),
            attr_type: AttrType::Scalar(ScalarType::String),
            required: false,
            default: None,
            codec_override: None,
            monotonicity: Monotonicity::None,
            write_scope: None,
            unique: icelatte_schema::entities::UniqueScope::None,
        }),
        SchemaOp::CreateAttributeSet(AttributeSet {
            key: key("meta"),
            kind: SetKind::ScalarSet,
            members: vec![key("title")],
            write_scope: None,
        }),
        SchemaOp::CreateStateModel(
            StateModel::new(
                key("flow"),
                ModelClass::Finalizing,
                vec![
                    State {
                        key: key("open"),
                        name: "Open".into(),
                        success_terminal: false,
                        failure_terminal: false,
                    },
                    State {
                        key: key("running"),
                        name: "Running".into(),
                        success_terminal: false,
                        failure_terminal: false,
                    },
                    State {
                        key: key("done"),
                        name: "Done".into(),
                        success_terminal: true,
                        failure_terminal: false,
                    },
                    State {
                        key: key("expired"),
                        name: "Expired".into(),
                        success_terminal: false,
                        failure_terminal: true,
                    },
                ],
                key("open"),
            )
            .expect("model"),
        ),
        SchemaOp::CreateRule(NamedRule {
            key: key("title_stale"),
            form: PredicateForm::EpochGte {
                attr: key("title"),
                age_us: 1_500_000,
            },
        }),
        SchemaOp::AddTransition(
            Transition::new(
                key("start"),
                key("flow"),
                key("open"),
                key("running"),
                vec![],
                vec![ActorClass::Human],
                None,
                TransitionTiming::default(),
                vec![],
            )
            .expect("start"),
        ),
        SchemaOp::AddTransition(
            Transition::new(
                key("kickoff"),
                key("flow"),
                key("open"),
                key("running"),
                vec![],
                vec![],
                None,
                TransitionTiming {
                    lag_ms: None,
                    deadline_ms: Some(1_000),
                    on_deadline: Some(key("expire")),
                },
                vec![],
            )
            .expect("kickoff"),
        ),
        SchemaOp::AddTransition(
            Transition::new(
                key("expire"),
                key("flow"),
                key("open"),
                key("expired"),
                vec![],
                vec![],
                None,
                TransitionTiming::default(),
                vec![],
            )
            .expect("expire"),
        ),
        SchemaOp::AddTransition(
            Transition::new(
                key("lag_finish"),
                key("flow"),
                key("running"),
                key("done"),
                vec![],
                vec![ActorClass::Human],
                None,
                TransitionTiming {
                    lag_ms: Some(1_500),
                    deadline_ms: None,
                    on_deadline: None,
                },
                vec![],
            )
            .expect("lag_finish"),
        ),
        SchemaOp::AddTransition(
            Transition::new(
                key("stale_finish"),
                key("flow"),
                key("running"),
                key("done"),
                vec![key("title_stale")],
                vec![ActorClass::Human],
                None,
                TransitionTiming::default(),
                vec![],
            )
            .expect("stale_finish"),
        ),
        SchemaOp::CreateNodeType(NodeType {
            key: key("task"),
            display_name: "Task".into(),
            parent_type: None,
            state_model: key("flow"),
            attribute_sets: vec![key("meta")],
            key_type: key("ordinal"),
            state_locks: vec![],
        }),
        SchemaOp::CreateRole(Role {
            key: key("owner"),
            scopes: vec![
                Scope::ReadSubtree,
                Scope::WriteStructure,
                Scope::WriteAttribute,
                Scope::InvokeAction,
                Scope::Administer,
            ],
        }),
    ];
    kernel
        .execute_slots(0, &subject(), &Command::SchemaTxn { ops })
        .expect("schema");
    kernel
        .execute_slots(
            0,
            &subject(),
            &Command::Grant {
                grant: Grant {
                    role: key("owner"),
                    subject: "alice".into(),
                    target: GrantTarget::Database,
                },
            },
        )
        .expect("grant");
    kernel.close().expect("close");
    write_scram_auth(&dir);

    let host = start(&command_for(&config, &dir, &["timed"])).expect("Host starts");
    let mut client = session(host.socket(), "timed", &alice());
    let state_of =
        |c: &mut icelatte_client::Session<icelatte_client::Stream>, node: NodeRef| match c
            .read(WireRead::Node { node: node.into() })
            .expect("node_read")
        {
            ReadAnswer::Node(view) => view.state.unwrap_or_default(),
            other => panic!("expected node view: {other:?}"),
        };

    // 1. Deadline auto-fires under Case 1 (`clock_loop` due timer), then idle
    //    window commits 0 LSNs. The deadline is 1 s from the creation.
    let deadline_node =
        Request::create_node(&mut client, "g", "task", None).expect("deadline_node");
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if state_of(&mut client, deadline_node) == "expired" {
            break;
        }
        assert!(Instant::now() < until, "deadline did not fire");
        std::thread::sleep(Duration::from_millis(10));
    }
    let after_deadline = client.status().expect("status after deadline");
    std::thread::sleep(Duration::from_millis(150));
    let after_idle = client.status().expect("status after idle");
    assert_eq!(
        after_idle.last_lsn, after_deadline.last_lsn,
        "0 LSNs committed while idle after deadline cleared"
    );

    // 2. Lag cooling-off gate: refused while the 1.5 s lag holds, allowed
    //    once it has elapsed.
    let lag_node = Request::create_node(&mut client, "g", "task", None).expect("lag_node");
    let start_ack = Request::Action {
        node: lag_node.into(),
        transition: "start".into(),
        actor: Actor::Human,
        payload: None,
    }
    .send_with(&mut client)
    .expect("start lag_node");
    assert_eq!(start_ack.frame_type, FrameType::Ack);
    let early = Request::Action {
        node: lag_node.into(),
        transition: "lag_finish".into(),
        actor: Actor::Human,
        payload: None,
    }
    .send_with(&mut client)
    .expect_err("lag blocks immediate finish");
    assert!(early.is_refused(codes::ORDER_CONFLICT), "{early}");
    std::thread::sleep(Duration::from_millis(1_600));
    let done_ack = Request::Action {
        node: lag_node.into(),
        transition: "lag_finish".into(),
        actor: Actor::Human,
        payload: None,
    }
    .send_with(&mut client)
    .expect("lag elapsed -> finish succeeds");
    assert_eq!(done_ack.frame_type, FrameType::Ack);
    assert_eq!(state_of(&mut client, lag_node), "done");

    // 3. `EpochGte` + `written_us` with a COMPLETELY EMPTY timer wheel. Two
    //    timers `stale_node` armed are left to elapse — its deadline, which
    //    fires on a node that has left `open` (SPEC-01 §9: the transition is
    //    refused, the node stays), and `lag_finish`'s lag, 1.5 s from
    //    entering `running`; then `title` is written, 0 LSNs commit while it
    //    ages past the rule's 1.5 s, and lazy Case 2 clock sync right before
    //    `Action` satisfies `EpochGte(1.5 s)`.
    let stale_node = Request::create_node(&mut client, "g", "task", None).expect("stale_node");
    Request::Action {
        node: stale_node.into(),
        transition: "start".into(),
        actor: Actor::Human,
        payload: None,
    }
    .send_with(&mut client)
    .expect("start stale_node");
    std::thread::sleep(Duration::from_millis(1_600));
    Request::AttrSet {
        node: stale_node.into(),
        attr: "title".into(),
        value: Value::str("fresh").expect("str"),
    }
    .send_with(&mut client)
    .expect("set title");
    let too_fresh = Request::Action {
        node: stale_node.into(),
        transition: "stale_finish".into(),
        actor: Actor::Human,
        payload: None,
    }
    .send_with(&mut client)
    .expect_err("title is not 1.5 s old yet");
    assert!(
        too_fresh.is_refused(codes::REQUIREMENTS_UNMET),
        "{too_fresh}"
    );

    let lsn_before_stale_wait = client.status().expect("status before wait").last_lsn;
    std::thread::sleep(Duration::from_millis(1_600));
    assert_eq!(
        client.status().expect("status after wait").last_lsn,
        lsn_before_stale_wait,
        "wheel is empty during EpochGte wait: 0 idle LSNs committed"
    );
    let stale_ok = Request::Action {
        node: stale_node.into(),
        transition: "stale_finish".into(),
        actor: Actor::Human,
        payload: None,
    }
    .send_with(&mut client)
    .expect("EpochGte passes solely via lazy Case 2 clock sync");
    assert_eq!(stale_ok.frame_type, FrameType::Ack);
    assert_eq!(state_of(&mut client, stale_node), "done");

    let final_status = client.status().expect("final status");
    client.bye().expect("BYE");
    host.stop().expect("Host stops cleanly");

    // 4. Reopen and verify replay reproduces every node state and logical_us.
    let (reopened, _) = Kernel::open(&dir.join("timed"), options).expect("reopen timed");
    assert_eq!(reopened.logical_us(), final_status.logical_us);
    assert_eq!(
        reopened
            .state()
            .machine()
            .state_key_of(reopened.slot_of(&deadline_node).expect("deadline_node"))
            .expect("deadline_node state"),
        key("expired")
    );
    assert_eq!(
        reopened
            .state()
            .machine()
            .state_key_of(reopened.slot_of(&lag_node).expect("lag_node"))
            .expect("lag_node state"),
        key("done")
    );
    assert_eq!(
        reopened
            .state()
            .machine()
            .state_key_of(reopened.slot_of(&stale_node).expect("stale_node"))
            .expect("stale_node state"),
        key("done")
    );
    reopened.close().expect("close");
}

/// T-424 (DEC-57): an operator `ADVANCE_TIME` that jumps close to an ALREADY
/// armed future deadline re-anchors the Host clock immediately so the deadline
/// fires on the remaining delta with zero subsequent client writes.
#[test]
fn t424_operator_advance_time_re_anchors_clock_for_already_armed_deadline() {
    use icelatte_client::read::{Answer as ReadAnswer, Read as WireRead};

    let _alone = alone();
    let dir = test_host("t424-reanchor-armed");
    let mut config = load_profile("dev").expect("dev profile");
    config.observability.log_dest = "stderr".into();
    let options = kernel_options(&config, monotonic_clock());

    let mut h = Host::open(&dir).expect("Host");
    h.create_database("long", &options).expect("create long");
    let (mut kernel, _) = h.open_database("long", options.clone()).expect("open");
    let ops = vec![
        SchemaOp::CreateGraph(GraphSchema {
            key: key("g"),
            display_name: "Long".into(),
            created_at_us: 0,
        }),
        SchemaOp::CreateKeyType(KeyTypeDef {
            key: key("ordinal"),
            density: Density::Dense,
            axis: AxisKind::Ordinal,
        }),
        SchemaOp::CreateStateModel(
            StateModel::new(
                key("flow"),
                ModelClass::Finalizing,
                vec![
                    State {
                        key: key("open"),
                        name: "Open".into(),
                        success_terminal: false,
                        failure_terminal: false,
                    },
                    State {
                        key: key("done"),
                        name: "Done".into(),
                        success_terminal: true,
                        failure_terminal: false,
                    },
                    State {
                        key: key("expired"),
                        name: "Expired".into(),
                        success_terminal: false,
                        failure_terminal: true,
                    },
                ],
                key("open"),
            )
            .expect("model"),
        ),
        SchemaOp::AddTransition(
            Transition::new(
                key("finish"),
                key("flow"),
                key("open"),
                key("done"),
                vec![],
                vec![ActorClass::Human],
                None,
                TransitionTiming {
                    lag_ms: None,
                    deadline_ms: Some(10_000),
                    on_deadline: Some(key("expire")),
                },
                vec![],
            )
            .expect("finish"),
        ),
        SchemaOp::AddTransition(
            Transition::new(
                key("expire"),
                key("flow"),
                key("open"),
                key("expired"),
                vec![],
                vec![],
                None,
                TransitionTiming::default(),
                vec![],
            )
            .expect("expire"),
        ),
        SchemaOp::CreateNodeType(NodeType {
            key: key("task"),
            display_name: "Task".into(),
            parent_type: None,
            state_model: key("flow"),
            attribute_sets: vec![],
            key_type: key("ordinal"),
            state_locks: vec![],
        }),
        SchemaOp::CreateRole(Role {
            key: key("owner"),
            scopes: vec![
                Scope::ReadSubtree,
                Scope::WriteStructure,
                Scope::WriteAttribute,
                Scope::InvokeAction,
                Scope::Administer,
            ],
        }),
    ];
    kernel
        .execute_slots(0, &subject(), &Command::SchemaTxn { ops })
        .expect("schema");
    kernel
        .execute_slots(
            0,
            &subject(),
            &Command::Grant {
                grant: Grant {
                    role: key("owner"),
                    subject: "alice".into(),
                    target: GrantTarget::Database,
                },
            },
        )
        .expect("grant");
    kernel.close().expect("close");
    write_scram_auth(&dir);

    let host = start(&command_for(&config, &dir, &["long"])).expect("Host starts");
    let mut client = session(host.socket(), "long", &alice());

    // Arm a 10 s deadline at `armed_us`.
    let node = Request::create_node(&mut client, "g", "task", None).expect("task");
    let armed_us = client.status().expect("status").logical_us;
    // Operator jumps to 30 ms BEFORE the 10 s deadline; no subsequent write!
    let jump_to = armed_us + 9_970_000;
    let adv = client.advance_time(jump_to).expect("operator advance_time");
    assert!(adv.fired.is_empty(), "30 ms left before deadline");

    // Host clock must fire the deadline within 1 s (NOT wait 10 s!).
    let by = Instant::now() + Duration::from_secs(1);
    loop {
        let state = match client
            .read(WireRead::Node { node: node.into() })
            .expect("node_read")
        {
            ReadAnswer::Node(view) => view.state.unwrap_or_default(),
            other => panic!("unexpected: {other:?}"),
        };
        if state == "expired" {
            break;
        }
        assert!(
            Instant::now() < by,
            "Host clock failed to re-anchor on operator ADVANCE_TIME: still `{state}` after 1 s"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    client.bye().expect("BYE");
    host.stop().expect("Host stops cleanly");
}
