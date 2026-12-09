//! WPT-1.1 in its full form (SPEC-02 §1; TASKS.md T-514): ONE client at
//! three reach distances — library calls, a Unix socket, TCP with TLS. The
//! same commands over each leave the same journal: each unit's records, by
//! LSN and by kind. The wire's two legs are `icelatte-client` itself.

#![allow(dead_code)]

#[path = "../../icelatte-tx/tests/common/mod.rs"]
mod common;

include!("support/harness.rs");

use icelatte_client::connect::parse as connection;
use icelatte_client::{Credentials, Options, Request, Stream};
use icelatte_tx::Subject;
use icelatte_validate::RequiredScope;

/// What the journal holds: per unit, each record's LSN and kind.
fn shape(dir: &std::path::Path) -> Vec<Vec<(u64, String)>> {
    let mut out = Vec::new();
    icelatte_storage::journal::recover(&dir.join("journal"), |txn| {
        out.push(
            txn.records
                .iter()
                .filter(|r| r.kind != icelatte_storage::journal::RecordKind::Commit)
                .map(|r| {
                    let kind = format!(
                        "{:?}/{:?}",
                        r.kind,
                        std::mem::discriminant(
                            &Record::decode(r.kind, &r.payload).expect("decodes").data,
                        )
                    );
                    (r.lsn, kind)
                })
                .collect(),
        );
    })
    .expect("the journal recovers");
    out
}

fn client_options() -> Options {
    Options {
        capabilities: icelatte_wire::handshake::Capabilities::WATCH
            | icelatte_wire::handshake::Capabilities::PIPELINE,
        client_max_frame: 64 * 1024,
        budget: Duration::from_secs(10),
        resume: None,
        layout_sockets: None,
    }
}

/// A password's credentials, plain SCRAM.
fn password<'a>(user: &'a str, password: &'a str) -> Credentials<'a> {
    Credentials::Password {
        username: user,
        password,
        binding: None,
    }
}

/// The workload over the wire, by `icelatte-client`.
fn by_wire(mut session: icelatte_client::Session<Stream>) {
    let root =
        Request::create_node(&mut session, "pm", "project", None).expect("the first project");
    session
        .call(Request::AttrSet {
            node: root,
            attr: "title".into(),
            value: Value::str("one").expect("title"),
        })
        .expect("the first title");
    let child =
        Request::create_node(&mut session, "pm", "task", Some(root)).expect("the task under it");
    session
        .call(Request::AttrSet {
            node: child,
            attr: "title".into(),
            value: Value::str("two").expect("title"),
        })
        .expect("the second title");
    session
        .call(Request::Action {
            node: root,
            transition: "start".into(),
            actor: "human".into(),
        })
        .expect("the action");
    assert_eq!(
        session.ping().expect("a PING answered"),
        6,
        "the nonce comes back"
    );
    session.bye().expect("BYE");
}

/// The same workload through library calls.
fn by_library(fx: &Fixture) {
    let mut kernel = opened(fx);
    // The same subject the wire's legs authenticate as, checked against the
    // catalog's grants as every wire session is (SPEC-02 §12.18): the
    // authorization of each command is journaled on both sides.
    let who = Subject::scoped(
        "alice",
        vec![
            RequiredScope::ReadSubtree,
            RequiredScope::WriteStructure,
            RequiredScope::WriteAttribute,
            RequiredScope::InvokeAction,
            RequiredScope::Administer,
        ],
    );
    let create = |kernel: &mut Kernel, parent| match kernel
        .execute(
            0,
            &who,
            &Command::CreateNode {
                graph: key("pm"),
                node_type: key("project"),
                parent,
                attrs: Vec::new(),
            },
        )
        .expect("create")
    {
        icelatte_tx::Reply::Created(id) => id,
        other => panic!("expected Created, got {other:?}"),
    };
    let root = create(&mut kernel, None);
    kernel
        .execute(
            0,
            &who,
            &Command::AttrSet {
                node: root,
                attr: key("title"),
                value: Value::str("one").expect("title"),
            },
        )
        .expect("the first title");
    let child = match kernel
        .execute(
            0,
            &who,
            &Command::CreateNode {
                graph: key("pm"),
                node_type: key("task"),
                parent: Some(root),
                attrs: Vec::new(),
            },
        )
        .expect("create")
    {
        icelatte_tx::Reply::Created(id) => id,
        other => panic!("expected Created, got {other:?}"),
    };
    kernel
        .execute(
            0,
            &who,
            &Command::AttrSet {
                node: child,
                attr: key("title"),
                value: Value::str("two").expect("title"),
            },
        )
        .expect("the second title");
    kernel
        .execute(
            0,
            &who,
            &Command::Action {
                node: root,
                transition: key("start"),
                actor: ActorClass::Human,
                payload: None,
            },
        )
        .expect("the action");
    kernel.close().expect("close");
}

/// The three distances leave the same journal.
#[test]
fn one_client_at_three_reach_distances_leaves_the_same_journal() {
    let library = database("wpt-1-1-library");
    by_library(&library);

    let uds = database("wpt-1-1-uds");
    let handle = start(&uds, Tune::default(), uds_peer_engine(), false);
    let string = connection(&format!("host={} dbname=db", uds.sock.display())).expect("the string");
    let session = icelatte_client::open(&string, &Credentials::Peer, &client_options())
        .expect("the session over the Unix socket");
    by_wire(session);
    handle.shutdown().expect("kernel back");

    let tcp = database("wpt-1-1-tcp");
    let pki = Pki::new();
    let ca = tcp.dir.join("the-ca.pem");
    std::fs::write(&ca, pki.ca.pem()).expect("the CA's file");
    let tune = Tune {
        tls: Some(pki.server_config()),
        ..Tune::default()
    };
    let handle = start(
        &tcp,
        tune,
        scram_engine(&[("alice", "pw")], TlsState::Require),
        true,
    );
    let addr = handle.tcp.expect("a tcp listener");
    let string = connection(&format!(
        "icelatte://localhost:{}/db?tls=verify_full&tls_ca={}",
        addr.port(),
        ca.display()
    ))
    .expect("the string");
    let session = icelatte_client::open(
        &string,
        &Credentials::Password {
            username: "alice",
            password: "pw",
            binding: None,
        },
        &client_options(),
    )
    .expect("the session over TLS");
    by_wire(session);
    handle.shutdown().expect("kernel back");

    let wanted = shape(&library.dir);
    assert!(!wanted.is_empty(), "the library distance wrote a journal");
    assert_eq!(
        shape(&uds.dir),
        wanted,
        "the Unix socket leaves the same journal"
    );
    assert_eq!(
        shape(&tcp.dir),
        wanted,
        "TCP with TLS leaves the same journal"
    );
}

/// The client's refusals are values: a wrong password, a server not trusted,
/// and a database that is not there.
#[test]
fn the_clients_refusals_are_values_that_name_the_reason() {
    let fx = database("wpt-1-1-refusals");
    let handle = start(
        &fx,
        Tune::default(),
        scram_engine(&[("alice", "pw")], TlsState::Any),
        true,
    );
    let addr = handle.tcp.expect("a tcp listener");
    let plain = connection(&format!(
        "icelatte://localhost:{}/db?tls=disable",
        addr.port()
    ))
    .expect("the string");

    // A wrong password: the server's refusal, by code.
    let refused = icelatte_client::open(&plain, &password("alice", "wrong"), &client_options())
        .err()
        .expect("refused");
    assert!(
        refused.is_refused(icelatte_wire::commands::codes::AUTH_FAILED),
        "{refused}"
    );

    // A TLS state without a CA file that exists: said before anything connects.
    let missing = connection(&format!(
        "icelatte://localhost:{}/db?tls=verify_ca&tls_ca={}",
        addr.port(),
        fx.dir.join("no-such-ca.pem").display()
    ))
    .expect("the string");
    let refused = icelatte_client::open(&missing, &password("alice", "pw"), &client_options())
        .err()
        .expect("refused");
    assert!(
        matches!(refused, icelatte_client::ClientError::Config(_)),
        "{refused}"
    );

    // A port nobody listens on: the socket, by name.
    let nowhere = connection("icelatte://localhost:1/db?tls=disable").expect("the string");
    let refused = icelatte_client::open(
        &nowhere,
        &password("alice", "pw"),
        &Options {
            budget: Duration::from_millis(300),
            ..client_options()
        },
    )
    .err()
    .expect("refused");
    assert!(
        matches!(
            refused,
            icelatte_client::ClientError::Io(_) | icelatte_client::ClientError::Idle { .. }
        ),
        "{refused}"
    );
    handle.shutdown().expect("kernel back");
}

/// A session resumes by its token — the same id, no second exchange; a
/// token the host no longer knows is refused by name, and a fresh session
/// follows (§12.24).
#[test]
fn a_session_resumes_by_its_token_or_starts_fresh_by_name() {
    let fx = database("wpt-1-1-resume");
    let pki = Pki::new();
    let ca = fx.dir.join("the-ca.pem");
    std::fs::write(&ca, pki.ca.pem()).expect("the CA's file");
    let tune = Tune {
        tls: Some(pki.server_config()),
        ..Tune::default()
    };
    let handle = start(
        &fx,
        tune,
        scram_engine(&[("alice", "pw")], TlsState::Require),
        true,
    );
    let addr = handle.tcp.expect("a tcp listener");
    let string = connection(&format!(
        "icelatte://localhost:{}/db?tls=verify_full&tls_ca={}",
        addr.port(),
        ca.display()
    ))
    .expect("the string");
    let options = Options {
        capabilities: icelatte_wire::handshake::Capabilities::WATCH
            | icelatte_wire::handshake::Capabilities::PIPELINE
            | icelatte_wire::handshake::Capabilities::RESUME,
        ..client_options()
    };
    let first = icelatte_client::open(&string, &password("alice", "pw"), &options)
        .expect("the first session");
    let id = first.session_id();
    let token = first.token().to_vec();
    assert_eq!(token.len(), 32, "a token: the RESUME capability was asked");
    // No BYE: the host keeps the session for its TTL.
    drop(first);

    let resumed = Options {
        resume: Some(token.clone()),
        ..options
    };
    let again = icelatte_client::open(&string, &password("alice", "pw"), &resumed)
        .expect("the resumed session");
    assert_eq!(again.session_id(), id, "resumed: the same session");
    drop(again);

    let unknown = Options {
        resume: Some(vec![7; 32]),
        ..resumed
    };
    let fresh = icelatte_client::open(&string, &password("alice", "pw"), &unknown)
        .expect("a fresh session after RESUME_EXPIRED");
    assert_ne!(
        fresh.session_id(),
        id,
        "a fresh session, not the one the token named"
    );
    fresh.bye().expect("BYE");
    handle.shutdown().expect("kernel back");
}

/// The three TLS states verify what they say (DEC-43): `verify_full` the
/// name and the chain, `verify_ca` the chain alone, `require` nothing. The
/// host's certificate names `localhost`; by address, only the last two
/// connect.
#[test]
fn the_three_tls_states_verify_what_they_say() {
    let fx = database("wpt-1-1-tls-states");
    let pki = Pki::new();
    let ca = fx.dir.join("the-ca.pem");
    std::fs::write(&ca, pki.ca.pem()).expect("the CA's file");
    let tune = Tune {
        tls: Some(pki.server_config()),
        ..Tune::default()
    };
    let handle = start(
        &fx,
        tune,
        scram_engine(&[("alice", "pw")], TlsState::Require),
        true,
    );
    let addr = handle.tcp.expect("a tcp listener");
    let by_address = |state: &str| {
        connection(&format!(
            "icelatte://127.0.0.1:{}/db?tls={state}&tls_ca={}",
            addr.port(),
            ca.display()
        ))
        .expect("the string")
    };

    let refused = icelatte_client::open(
        &by_address("verify_full"),
        &password("alice", "pw"),
        &client_options(),
    )
    .err()
    .expect("the address is not a name the certificate carries");
    assert!(
        matches!(refused, icelatte_client::ClientError::Tls(_)),
        "{refused}"
    );

    let mut session = icelatte_client::open(
        &by_address("verify_ca"),
        &password("alice", "pw"),
        &client_options(),
    )
    .expect("the chain alone is checked");
    assert!(session.ping().is_ok());
    session.bye().expect("BYE");

    let require = connection(&format!(
        "icelatte://127.0.0.1:{}/db?tls=require",
        addr.port()
    ))
    .expect("the string");
    let session = icelatte_client::open(&require, &password("alice", "pw"), &client_options())
        .expect("nothing is verified");
    session.bye().expect("BYE");
    handle.shutdown().expect("kernel back");
}

/// While nothing is asked, `poll` answers the host's keepalive (§5): the
/// session outlives misses × interval of idleness and still answers.
#[test]
fn poll_answers_the_keepalive_while_nothing_is_asked() {
    let fx = database("wpt-1-1-poll");
    let handle = start(
        &fx,
        Tune {
            keepalive_ms: 50,
            keepalive_misses: 3,
            ..Tune::default()
        },
        uds_peer_engine(),
        false,
    );
    let string = connection(&format!("host={} dbname=db", fx.sock.display())).expect("the string");
    let mut session =
        icelatte_client::open(&string, &Credentials::Peer, &client_options()).expect("the session");
    let began = std::time::Instant::now();
    let mut answered = 0;
    while began.elapsed() < Duration::from_millis(500) {
        answered += session.poll(Duration::from_millis(40)).expect("poll");
    }
    assert!(answered > 0, "the host's PINGs arrived and were answered");
    assert!(session.events().is_empty(), "nothing was watched");
    session
        .ping()
        .expect("the session is alive after 10 intervals of idleness");
    session.bye().expect("BYE");
    handle.shutdown().expect("kernel back");
}

/// Channel binding as DEC-52 says. Under TLS and with nothing said, the
/// bound exchange is offered and the session says it is bound — the host's
/// rule names the plain method alone and takes the bound exchange (binding
/// is optional). Said disabled, the plain exchange is offered. Without TLS
/// there is no channel to bind.
#[test]
fn the_bound_exchange_is_offered_under_tls_unless_disabled() {
    let fx = database("wpt-1-1-bound");
    let pki = Pki::new();
    let ca = fx.dir.join("the-ca.pem");
    std::fs::write(&ca, pki.ca.pem()).expect("the CA's file");
    let tune = Tune {
        tls: Some(pki.server_config()),
        ..Tune::default()
    };
    let handle = start(
        &fx,
        tune,
        scram_engine(&[("alice", "pw")], TlsState::Require),
        true,
    );
    let addr = handle.tcp.expect("a tcp listener");
    let string = connection(&format!(
        "icelatte://localhost:{}/db?tls=verify_full&tls_ca={}",
        addr.port(),
        ca.display()
    ))
    .expect("the string");

    let mut session = icelatte_client::open(&string, &password("alice", "pw"), &client_options())
        .expect("nothing said: the bound exchange completes");
    assert_eq!(
        session.channel_binding(),
        icelatte_client::ChannelBinding::Bound
    );
    session.ping().expect("a PING answered");
    session.bye().expect("BYE");

    let disabled = Credentials::Password {
        username: "alice",
        password: "pw",
        binding: Some(icelatte_client::Binding::Disable),
    };
    let session = icelatte_client::open(&string, &disabled, &client_options())
        .expect("said disabled: the plain exchange completes");
    assert_eq!(
        session.channel_binding(),
        icelatte_client::ChannelBinding::NotBound
    );
    session.bye().expect("BYE");
    handle.shutdown().expect("kernel back");

    let plain = database("wpt-1-1-bound-plain");
    let handle = start(
        &plain,
        Tune::default(),
        scram_engine(&[("alice", "pw")], TlsState::Any),
        true,
    );
    let addr = handle.tcp.expect("a tcp listener");
    let string = connection(&format!(
        "icelatte://localhost:{}/db?tls=disable",
        addr.port()
    ))
    .expect("the string");
    let session = icelatte_client::open(&string, &password("alice", "pw"), &client_options())
        .expect("the session");
    assert_eq!(
        session.channel_binding(),
        icelatte_client::ChannelBinding::NotApplicable,
        "no TLS, no channel to bind"
    );
    session.bye().expect("BYE");
    handle.shutdown().expect("kernel back");
}

/// A binding the host will not run is refused by name, apart from a failed
/// password (DEC-52 D3); the host's frames name what ran (D6).
#[test]
fn a_refused_binding_is_refused_by_name_and_the_frames_name_what_ran() {
    let fx = database("wpt-1-1-binding-refused");
    let pki = Pki::new();
    let ca = fx.dir.join("the-ca.pem");
    std::fs::write(&ca, pki.ca.pem()).expect("the CA's file");
    let tune = Tune {
        tls: Some(pki.server_config()),
        ..Tune::default()
    };
    // The rule admits the bound variant only.
    let mut engine = scram_engine(&[("alice", "pw")], TlsState::Require);
    engine.policy.rules[1].methods = vec![AuthMethod::ScramSha256Plus];
    let handle = start(&fx, tune, engine, true);
    let addr = handle.tcp.expect("a tcp listener");
    let string = connection(&format!(
        "icelatte://localhost:{}/db?tls=verify_full&tls_ca={}",
        addr.port(),
        ca.display()
    ))
    .expect("the string");

    // The plain exchange, offered to a rule that admits only the bound one.
    let plain = Credentials::Password {
        username: "alice",
        password: "pw",
        binding: Some(icelatte_client::Binding::Disable),
    };
    let refused = icelatte_client::open(&string, &plain, &client_options())
        .err()
        .expect("refused by name");
    assert!(
        refused.is_refused(icelatte_wire::commands::codes::CAPABILITY_MISMATCH),
        "{refused}"
    );
    assert!(
        refused.to_string().contains("SCRAM-SHA-256-PLUS"),
        "{refused}"
    );

    // A failed password stays AUTH_FAILED — apart from a refused binding.
    let refused = icelatte_client::open(&string, &password("alice", "wrong"), &client_options())
        .err()
        .expect("refused");
    assert!(
        refused.is_refused(icelatte_wire::commands::codes::AUTH_FAILED),
        "{refused}"
    );

    // The bound exchange is taken, and the host's frames name it.
    let session = icelatte_client::open(&string, &password("alice", "pw"), &client_options())
        .expect("the bound exchange completes");
    assert_eq!(
        session.channel_binding(),
        icelatte_client::ChannelBinding::Bound
    );
    session.bye().expect("BYE");
    let (mut conn, _) = tls_conn(
        addr,
        pki.client_config(None, &icelatte::tls::protocol_versions()),
        PIPELINE | WATCH,
    );
    let mut client = ScramClient::bound("alice", "pw");
    let frames = scram(&mut conn, &mut client);
    let names: Vec<String> = frames
        .iter()
        .filter(|f| f.frame_type == FrameType::Auth)
        .filter_map(|f| decode(f).get_str(AUTH_METHOD).map(str::to_string))
        .collect();
    assert_eq!(
        names,
        ["scram_sha_256_plus", "scram_sha_256_plus"],
        "the server-first and the server-final name the bound variant"
    );
    drop(conn);
    handle.shutdown().expect("kernel back");
}
