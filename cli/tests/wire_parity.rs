//! T-515 (SPEC-02 §12.55, "Tests"; TASKS.md T-515): for each field, what a
//! client reads over the wire through `icelatte-client` equals what the
//! embedded tool prints on the same database — the REAL `icelatte-cli`,
//! `--format json`.
//!
//! The tool is trusted (SPEC-02 §4: library mode is `trust`); a wire session
//! is grant-checked, and each of its commands journals its AUTHZ allow record
//! after the facts. The two legs therefore never share one journal, and the
//! test says where that shows: the ACKs of the writes are compared field for
//! field on two copies of one database, on the fields that name no LSN — and
//! with the references each copy drew for the same creation standing for one
//! another, since a reference is the kernel's to draw (DEC-77); and
//! then ONE database is read by both — by the wire while it is served, by the
//! tool once the listener has stopped — where every field is equal, the LSNs
//! among them: `status`, `read-node`, `snapshot`, a column cursor's pages, a
//! key-aligned cursor's pages and an index kind's.
//!
//! The tool's leg is a script: one open, one session — as a served session
//! is — so what is counted "since open" (`rebuilds`, the index's hits and
//! scans) is counted alike.

#[path = "support/references.rs"]
mod references;
use references::{is_reference, references, translate};

use arrow::array::AsArray;
use arrow::array::types::{Float64Type, Int64Type, UInt8Type, UInt32Type, UInt64Type};
use arrow::datatypes::DataType;
use arrow::record_batch::RecordBatch;
use icelatte::kernel_options::{kernel_options, monotonic_clock};
use icelatte::serve::{ServeHandle, ServeOptions, os_session_secret, serve};
use icelatte_client::read::Snapshot;
use icelatte_client::read::{Answer as ReadAnswer, Read};
use icelatte_client::request::{Ack, Actor, Row, ack_of};
use icelatte_client::{Credentials, Options, Request, Session};
use icelatte_core::value::Value;
use icelatte_tests::evidence;
use icelatte_tx::Kernel;
use icelatte_wire::ack::Appended;
use icelatte_wire::auth::{AuthEngine, AuthMethod, PolicyRule, PolicyTable, TlsState};
use icelatte_wire::frame::FrameType;
use icelatte_wire::operator::Advanced;
use icelatte_wire::operator::{Standing, Txn as StandingTxn};
use icelatte_wire::reads::arrow_tags as at;
use icelatte_wire::reads::read_tags as rt;
use icelatte_wire::tlv::TlvMap;
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::Duration;

const KEY: &str = "parity";

type Stream = icelatte_client::Stream;

// -- the schema -----------------------------------------------------------------

/// A project with tasks: titles and amounts, `log` and `reading` vectors; a
/// spawn, an XOR cancellation and a deadline; one declared index, so REINDEX
/// has a view to count and the index kind is a hit; a role for the wire's
/// subject.
const SCHEMA: &str = "graph create pm \"Parity\"
key-type create ordinal dense ordinal
attr create title string
attr create amount i64
attr create log vector<i64>
attr create reading vector<f64>
set create task_meta scalar title amount
set create task_table table log reading
model create task_flow finalizing --initial open open running done@success failed@failure
transition add start --model task_flow --from open --to running --actor human
transition add fail --model task_flow --from running --to failed --actor human
transition add spawn_sub --model task_flow --from open --to running --actor human --effect spawn:subtask
transition add win --model task_flow --from running --to done --actor human --effect cancel_siblings
transition add escalate --model task_flow --from running --to done --actor human --deadline 20 --on-deadline fail
node-type create project \"Project\" --model task_flow --key-type ordinal --set task_meta
node-type create task \"Task\" --model task_flow --key-type ordinal --parent project --set task_meta --set task_table
node-type create subtask \"Subtask\" --model task_flow --key-type ordinal --parent task --set task_meta --set task_table
index create idx_task_state by-state --type task
role create operator read-subtree write-structure write-attribute invoke-action administer
";

/// The writes and the ops, once each: the tool runs them as one script on
/// its copy, the client sends them in this order on the served one. The
/// nodes are named by their paths — a reference is the kernel's to draw
/// (DEC-77), and each copy draws its own: creation 0 the project · 1 a ·
/// 2 b · 3 c · 5 d; the spawned subtask's is derived from its parent's.
const WORK: &str = r#"create node n1 of type project in graph pm set title P
create node n2 of type task under /pm/n1 in graph pm set title a
create node n3 of type task under /pm/n1 in graph pm set title b
create node n4 of type task under /pm/n1 in graph pm set title c
set node /pm/n1/n3 amount 5
append rows to /pm/n1/n3 in task_table rows ( ( log 100 , reading 0.5 ) , ( 1 , log 101 ) )
append cells to /pm/n1/n2 log values ( 1 , 2 , 3 )
append rows to /pm/n1/n4 in task_table rows ( ( 2 , log 7 ) )
fire start on /pm/n1/n3
fire spawn_sub on /pm/n1/n2
link /pm/n1 to /pm/n1/n2 as xor
link /pm/n1 to /pm/n1/n3 as xor
fire win on /pm/n1/n2
advance time to 10000
create node n5 of type task under /pm/n1 in graph pm set title d
fire start on /pm/n1/n5
advance time to 100000
reindex
reindex
status
checkpoint
"#;

/// The reads, on the served copy once the listener has stopped: `{second}`
/// is the reference the served copy drew for `b`, which only it knows.
const READS: &str = r#"cursor of column log
cursor of key type ordinal showing log , reading
cursor of column title of type task in state failed
status
read node {second}
snapshot
"#;

// -- the tool -------------------------------------------------------------------

/// A scratch directory (TASKS.md T-525): never a name that exists, removed
/// when the test that owns it passes, kept when it fails.
fn scratch(name: &str) -> icelatte_tests::scratch::Scratch {
    icelatte_tests::scratch::Scratch::made(&format!("parity-{name}"))
}

/// A Host directory with one database, and a work directory beside it.
struct Lab {
    /// The tree the lab lives in: removed when the test passes.
    _base: icelatte_tests::scratch::Scratch,
    host: PathBuf,
    work: PathBuf,
}

impl Lab {
    fn new(name: &str) -> Self {
        let base = scratch(name);
        let lab = Self {
            host: base.join("host"),
            work: base.join("work"),
            _base: base,
        };
        std::fs::create_dir_all(&lab.host).expect("host dir");
        std::fs::create_dir_all(&lab.work).expect("work dir");
        lab
    }

    fn h(&self) -> &str {
        self.host.to_str().expect("utf8")
    }

    /// The tool on this Host's database, JSON Lines, stderr's diagnostics.
    fn cli(&self, args: &[&str]) -> (i32, String, String) {
        let mut all: Vec<String> = vec![
            "--host".into(),
            self.h().into(),
            "--profile".into(),
            "dev".into(),
            "--db".into(),
            KEY.into(),
            "--format".into(),
            "json".into(),
        ];
        all.extend(args.iter().map(|s| s.to_string()));
        run(&all)
    }

    fn ok(&self, args: &[&str]) -> String {
        let (code, stdout, stderr) = self.cli(args);
        assert_eq!(code, 0, "{args:?} must succeed; {stderr}");
        stdout
    }

    fn lines(&self, args: &[&str]) -> Vec<Json> {
        json_lines(&self.ok(args))
    }

    /// A script of this Host's database, run in one process: what it printed,
    /// a JSON value a line.
    fn script(&self, name: &str, text: &str) -> Vec<Json> {
        let file = self.work.join(name);
        std::fs::write(&file, text).expect("the script");
        let file = file.to_str().expect("utf8");
        self.lines(&["script", file])
    }

    /// The database's directory.
    fn database(&self) -> PathBuf {
        icelatte::host::Host::open(&self.host)
            .expect("the Host directory")
            .resolve(KEY)
            .expect("the database is registered")
            .1
    }
}

fn run(args: &[String]) -> (i32, String, String) {
    // Through the evidence recorder (TASKS.md T-509): a plain launch unless
    // a report run asks for the pair of this test and the binary's log.
    let mut argv = vec![env!("CARGO_BIN_EXE_icelatte-cli").to_string()];
    argv.extend_from_slice(args);
    let Output {
        status,
        stdout,
        stderr,
    } = evidence::output(&argv, |command: &mut std::process::Command| {
        command.stdin(Stdio::null()).output()
    })
    .expect("the binary spawns");
    // stderr carries the kernel's log lines (ARCHITECTURE §12.1); only the
    // tool's own diagnostics matter here.
    let diagnostics: Vec<String> = String::from_utf8_lossy(&stderr)
        .lines()
        .filter(|line| line.starts_with("icelatte-cli:"))
        .map(str::to_string)
        .collect();
    (
        status.code().unwrap_or(-1),
        String::from_utf8_lossy(&stdout).into_owned(),
        diagnostics.join("\n"),
    )
}

fn json_lines(text: &str) -> Vec<Json> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{line:?}: {e}")))
        .collect()
}

// -- a database served over a Unix socket ---------------------------------------

/// `from`'s database, file for file, in `to`'s place.
fn copy_over(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(to).expect("the destination's entries") {
        let entry = entry.expect("an entry");
        if entry.file_type().expect("a type").is_dir() {
            std::fs::remove_dir_all(entry.path()).expect("remove a directory");
        } else {
            std::fs::remove_file(entry.path()).expect("remove a file");
        }
    }
    copy_dir(from, to);
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the directory");
    for entry in std::fs::read_dir(from).expect("the source's entries") {
        let entry = entry.expect("an entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("a type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("copy a file");
        }
    }
}

fn my_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    let probe = std::env::temp_dir().join(format!("icelatte-parity-uid-{}", std::process::id()));
    std::fs::write(&probe, b"").expect("a probe file");
    let uid = std::fs::metadata(&probe)
        .expect("the probe's metadata")
        .uid();
    let _ = std::fs::remove_file(&probe);
    uid
}

/// The listener over a database, for this process's own user as `alice`.
fn served(dir: &Path, socket: &Path) -> ServeHandle {
    let config = icelatte::config::profiles::load_profile("dev").expect("the dev profile");
    let (kernel, _) = Kernel::open(dir, kernel_options(&config, monotonic_clock()))
        .expect("open the database to serve");
    let mut engine = AuthEngine::new(PolicyTable {
        rules: vec![PolicyRule {
            listener: "uds".into(),
            database: KEY.into(),
            subject_pattern: "*".into(),
            source: "any".into(),
            tls_state: TlsState::Any,
            methods: vec![AuthMethod::UdsPeer],
            scope_bound: vec!["all".into()],
        }],
    });
    engine.uds_map.insert(
        format!("{}:{}", my_uid(), std::process::id()),
        "alice".into(),
    );
    let clock = Arc::new(AtomicU64::new(1_000));
    serve(
        kernel,
        engine,
        ServeOptions {
            uds_path: socket.to_path_buf(),
            tcp: None,
            database: KEY.into(),
            listen_backlog: 64,
            max_frame_bytes: 64 * 1024,
            credit_frames: 64,
            credit_bytes: 1 << 20,
            keepalive_interval_ms: 500,
            keepalive_misses: 3,
            resume_ttl_s: 300,
            session_cap_per_subject: 8,
            queue_bound: 64,
            cursor_window_rows: config.network.cursor_window_rows,
            cursor_window_bytes: config.network.cursor_window_bytes,
            clock: Arc::new(move || clock.fetch_add(1, AtomicOrdering::Relaxed)),
            secret_fn: os_session_secret,
            tls: None,
            admin: None,
            policy_table_path: None,
            verifier_path: None,
            identity_map_path: None,
            proxy_protocol: false,
            lifecycle: None,
        },
    )
    .expect("the listener")
}

fn connect(socket: &Path) -> Session<Stream> {
    let string =
        icelatte_client::connect::parse(&format!("host={} dbname={KEY}", socket.display()))
            .expect("the connection string");
    icelatte_client::open(
        &string,
        &Credentials::Peer,
        &Options {
            capabilities: icelatte_wire::handshake::Capabilities::WATCH
                | icelatte_wire::handshake::Capabilities::PIPELINE
                | icelatte_wire::handshake::Capabilities::ARROW,
            client_max_frame: 64 * 1024,
            budget: Duration::from_secs(10),
            resume: None,
            layout_sockets: None,
        },
    )
    .unwrap_or_else(|e| panic!("the session: {e}"))
}

// -- what the wire answered, as the tool prints it ------------------------------

fn text(value: &str) -> Value {
    Value::str(value).expect("a string")
}

fn value_json(value: &Value) -> Json {
    match value {
        Value::I64(v) => Json::from(*v),
        Value::F64(v) => Json::from(*v),
        Value::Str(s) => Json::String(s.to_string()),
        other => panic!("the fixture's cells are i64, f64 and strings: {other:?}"),
    }
}

fn cell_json(array: &dyn arrow::array::Array, row: usize) -> Json {
    assert!(!array.is_null(row), "a cell that is not");
    match array.data_type() {
        DataType::Int64 => Json::from(array.as_primitive::<Int64Type>().value(row)),
        DataType::Float64 => Json::from(array.as_primitive::<Float64Type>().value(row)),
        DataType::Utf8 => Json::String(array.as_string::<i32>().value(row).to_string()),
        other => panic!("the fixture's columns are i64, f64 and strings: {other:?}"),
    }
}

fn names(batch: &RecordBatch) -> Vec<String> {
    let schema = batch.schema();
    schema
        .fields()
        .iter()
        .map(|field| field.name().to_string())
        .collect()
}

fn u32_at(batch: &RecordBatch, column: usize, row: usize) -> u32 {
    batch.column(column).as_primitive::<UInt32Type>().value(row)
}

/// The reference at a row of a node column: 16 bytes (SPEC-02 §12.64 (c)).
fn node_at(batch: &RecordBatch, column: usize, row: usize) -> String {
    icelatte_wire::handle::decode_reference(batch.column(column).as_fixed_size_binary().value(row))
        .expect("a reference")
        .text()
}

fn u64_at(batch: &RecordBatch, column: usize, row: usize) -> u64 {
    batch.column(column).as_primitive::<UInt64Type>().value(row)
}

/// Every page of a cursor, drained and closed.
fn pages(session: &mut Session<Stream>, open: TlvMap) -> Vec<RecordBatch> {
    let reply = session
        .request(FrameType::CursorOpen, open)
        .expect("CURSOR_OPEN");
    let cursor = TlvMap::decode(&reply.payload)
        .expect("TLV")
        .get_u64(rt::CURSOR_ID)
        .expect("a cursor id");
    let mut out = Vec::new();
    loop {
        let mut fetch = TlvMap::new();
        fetch.put_u64(rt::CURSOR_ID, cursor);
        let frame = session
            .request(FrameType::CursorFetch, fetch)
            .expect("CURSOR_FETCH");
        let (header, batches) = icelatte_client::read::arrow_of(&frame).expect("a page");
        assert_eq!(batches.len(), 1, "one stream a page");
        out.push(batches[0][0].clone());
        if header.get(at::MORE) != Some(&[1][..]) {
            break;
        }
    }
    let mut close = TlvMap::new();
    close.put_u64(rt::CURSOR_ID, cursor);
    session
        .request(FrameType::CursorClose, close)
        .expect("CURSOR_CLOSE");
    out
}

/// A column cursor's rows as the tool prints them: `node`, `k`, `lsn`, `value`.
fn column_rows(pages: &[RecordBatch]) -> Vec<Json> {
    pages
        .iter()
        .flat_map(|batch| {
            assert_eq!(names(batch)[3], "lsn", "the LSN after the attribute");
            (0..batch.num_rows())
                .map(|row| {
                    json!({
                        "node": node_at(batch, 0, row),
                        "k": u64_at(batch, 1, row),
                        "lsn": u64_at(batch, 3, row),
                        "value": cell_json(batch.column(2), row),
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A key-aligned cursor's rows: `node`, `k`, then each attribute's
/// `{lsn, value}` or null.
fn aligned_rows(pages: &[RecordBatch]) -> Vec<Json> {
    pages
        .iter()
        .flat_map(|batch| {
            assert_eq!(
                names(batch),
                vec![
                    "node_id",
                    "k",
                    "log",
                    "log.lsn",
                    "reading",
                    "reading.lsn"
                ]
            );
            (0..batch.num_rows())
                .map(|row| {
                    let mut json = json!({"node": node_at(batch, 0, row), "k": u64_at(batch, 1, row)});
                    for (index, attr) in ["log", "reading"].iter().enumerate() {
                        let value = batch.column(2 + 2 * index);
                        let lsn = batch.column(3 + 2 * index);
                        assert_eq!(value.is_null(row), lsn.is_null(row));
                        json[attr] = if value.is_null(row) {
                            Json::Null
                        } else {
                            json!({"lsn": lsn.as_primitive::<UInt64Type>().value(row), "value": cell_json(value, row)})
                        };
                    }
                    json
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A node's detail as the tool prints it.
fn node_json(read: &icelatte_client::read::NodeRead) -> Json {
    json!({
        "node": read.node.text(),
        "path": read.path,
        "graph": read.graph,
        "type": read.type_key,
        "state": read.state,
        "epoch": read.epoch,
        "parent": read.parent.map(|p| p.text()),
        "scalars": read
            .scalars
            .iter()
            .map(|(attr, value)| (attr.clone(), value_json(value)))
            .collect::<serde_json::Map<String, Json>>(),
        "vectors": read
            .vectors
            .iter()
            .map(|vector| {
                json!({
                    "attr": vector.attr,
                    "count": vector.count,
                    "first_k": vector.first_k,
                    "last_k": vector.last_k,
                    "head": vector.head.iter().map(|(k, value)| json!([k, value_json(value)])).collect::<Vec<_>>(),
                    "tail": vector.tail.iter().map(|(k, value)| json!([k, value_json(value)])).collect::<Vec<_>>(),
                })
            })
            .collect::<Vec<_>>(),
    })
}

/// The database's standing as the tool prints it.
fn status_json(standing: &Standing, server_version: &str) -> Json {
    json!({
        "key": KEY,
        "version": server_version,
        "database_id": standing.database_id,
        "generation": standing.generation,
        "snapshot_id": standing.snapshot_id,
        "schema_epoch": standing.schema_epoch,
        "last_lsn": standing.last_lsn,
        "logical_us": standing.logical_us,
        "journal_bytes_since_checkpoint": standing.journal_bytes_since_checkpoint,
        "auto_checkpoints": standing.auto_checkpoints,
        "checkpoint_failures": standing.checkpoint_failures,
        "cursors_open": standing.cursors_open,
        "index_hits": standing.index_hits,
        "index_scans": standing.index_scans,
        "in_txn": standing.txn == StandingTxn::Open,
    })
}

/// A snapshot as the tool prints it: the header, then the node rows, the
/// edge rows and the scalars rows — the long form of the scalars batch,
/// each vector's span beside its cell (SPEC-02 §12.55: `cell_lsns`,
/// `vector_spans`).
fn snapshot_json(snapshot: &Snapshot) -> (Json, Vec<Json>, Vec<Json>, Vec<Json>) {
    let nodes = &snapshot.nodes;
    assert_eq!(
        names(nodes),
        vec!["node_id", "graph", "type", "state", "parent", "epoch"]
    );
    let mut node_rows: Vec<Json> = (0..nodes.num_rows())
        .map(|row| {
            let text = |column: usize| {
                if nodes.column(column).is_null(row) {
                    Json::Null
                } else {
                    Json::String(
                        nodes
                            .column(column)
                            .as_string::<i32>()
                            .value(row)
                            .to_string(),
                    )
                }
            };
            json!({
                "kind": "node",
                "node": node_at(nodes, 0, row),
                "graph": text(1),
                "type": text(2),
                "state": text(3),
                "epoch": u64_at(nodes, 5, row),
                "parent": if nodes.column(4).is_null(row) {
                    Json::Null
                } else {
                    Json::String(node_at(nodes, 4, row))
                },
            })
        })
        .collect();
    node_rows.sort_by_key(|row| row["node"].as_str().expect("a node").to_string());

    let edges = &snapshot.edges;
    assert_eq!(
        names(edges),
        vec!["edge_id", "src", "dst", "kind", "aux", "kind_id"]
    );
    let mut edge_rows: Vec<Json> = (0..edges.num_rows())
        .map(|row| {
            json!({
                "kind": "edge",
                "edge": u64_at(edges, 0, row),
                "src": node_at(edges, 1, row),
                "dst": node_at(edges, 2, row),
                "kind_id": edges.column(5).as_primitive::<UInt8Type>().value(row),
                "aux": u32_at(edges, 4, row),
            })
        })
        .collect();
    edge_rows.sort_by_key(|row| row["edge"].as_u64().expect("an edge"));

    // The long form: every scalar cell with the LSN that wrote it, every
    // vector with its span — a vector no node holds at `k = 0` included.
    let spans = &snapshot.vector_spans;
    assert_eq!(
        names(spans),
        vec!["node_id", "attr", "count", "first_k", "last_k"]
    );
    let spans: BTreeMap<(String, String), (u64, u64, u64)> = (0..spans.num_rows())
        .map(|row| {
            (
                (
                    node_at(spans, 0, row),
                    spans.column(1).as_string::<i32>().value(row).to_string(),
                ),
                (
                    u64_at(spans, 2, row),
                    u64_at(spans, 3, row),
                    u64_at(spans, 4, row),
                ),
            )
        })
        .collect();
    let cell_lsns = &snapshot.cell_lsns;
    assert_eq!(names(cell_lsns), vec!["node_id", "attr", "lsn"]);
    let cell_lsns: BTreeMap<(String, String), u64> = (0..cell_lsns.num_rows())
        .map(|row| {
            (
                (
                    node_at(cell_lsns, 0, row),
                    cell_lsns
                        .column(1)
                        .as_string::<i32>()
                        .value(row)
                        .to_string(),
                ),
                u64_at(cell_lsns, 2, row),
            )
        })
        .collect();
    let scalars = &snapshot.scalars;
    let scalars_schema = scalars.schema();
    let columns: BTreeMap<&str, usize> = scalars_schema
        .fields()
        .iter()
        .enumerate()
        .skip(1)
        .map(|(index, field)| (field.name().as_str(), index))
        .collect();
    let row_of: BTreeMap<String, usize> = (0..scalars.num_rows())
        .map(|row| (node_at(scalars, 0, row), row))
        .collect();
    let mut keys: BTreeSet<(String, String)> = cell_lsns.keys().cloned().collect();
    keys.extend(spans.keys().cloned());
    let scalar_rows: Vec<Json> = keys
        .into_iter()
        .map(|(node, attr)| {
            let value = columns.get(attr.as_str()).and_then(|column| {
                let row = *row_of.get(&node)?;
                (!scalars.column(*column).is_null(row))
                    .then(|| cell_json(scalars.column(*column), row))
            });
            let span = spans.get(&(node.clone(), attr.clone()));
            let mut json = json!({
                "kind": if span.is_some() { "vector" } else { "scalar" },
                "node": node,
                "attr": attr,
                "k": value.as_ref().map(|_| Json::from(0)),
                "lsn": cell_lsns
                    .get(&(node.clone(), attr.clone()))
                    .copied()
                    .map(Json::from),
                "value": value,
            });
            if let Some((count, first_k, last_k)) = span {
                json["count"] = Json::from(*count);
                json["first_k"] = Json::from(*first_k);
                json["last_k"] = Json::from(*last_k);
            }
            json
        })
        .collect();
    (
        json!({"kind": "snapshot", "epoch": snapshot.epoch}),
        node_rows,
        edge_rows,
        scalar_rows,
    )
}

// -- the test -------------------------------------------------------------------

#[test]
fn every_field_the_tool_prints_is_what_the_wire_answers() {
    // Two copies of one database: the tool's, and the one that will be served.
    let tool = Lab::new("tool");
    tool.ok(&["create", "database", KEY]);
    let schema = tool.work.join("schema.txt");
    std::fs::write(&schema, SCHEMA).expect("the schema file");
    tool.ok(&["apply", "schema", schema.to_str().expect("utf8")]);
    // The wire's subject holds every scope at the database — said by the
    // trusted tool, on both copies.
    tool.ok(&["grant", "operator", "to", "alice", "on", "database"]);
    let wire_lab = Lab::new("wire");
    wire_lab.ok(&["create", "database", KEY]);
    copy_over(&tool.database(), &wire_lab.database());

    // The tool's leg: one script, one open, on its copy.
    let tool_lines = tool.script("work.txt", WORK);
    assert_eq!(tool_lines.len(), 21, "one record a command: {tool_lines:?}");

    // The client's leg: one session on the served copy.
    let base = scratch("socket");
    let socket = base.join("parity.sock");
    let handle = served(&wire_lab.database(), &socket);
    let mut session = connect(&socket);
    let server_version = session
        .params()
        .server_version
        .clone()
        .expect("PARAMS says the product's version");
    assert_eq!(
        server_version,
        env!("CARGO_PKG_VERSION"),
        "the tool's `version` is the host's own"
    );

    // The writes, step by step: the tool's record beside the client's ACK.
    let mut said = Said::over(tool_lines);
    let project = create(&mut session, "project", None, "P");
    said.next(json!({"node": project.text()}));
    let first = create(&mut session, "task", Some(project), "a");
    said.next(json!({"node": first.text()}));
    let second = create(&mut session, "task", Some(project), "b");
    said.next(json!({"node": second.text()}));
    let third = create(&mut session, "task", Some(project), "c");
    said.next(json!({"node": third.text()}));
    // Each is a reference the served copy drew: of its own, in version 4's
    // layout (SPEC-01 §19 DEC-70 (1), DEC-77).
    for (i, one) in [&project, &first, &second, &third].iter().enumerate() {
        assert!(is_reference(&one.text()), "{}: {one}", one.text());
        assert!(
            ![&project, &first, &second, &third][..i].contains(one),
            "{one} is a reference of its own"
        );
    }

    let ack = call(
        &mut session,
        Request::AttrSet {
            node: second.into(),
            attr: "amount".into(),
            value: Value::I64(5),
        },
    );
    said.next(json!({"node": second.text(), "set": true}));
    assert_eq!(ack.node, Some(second));

    let ack = call(
        &mut session,
        Request::RowAppend {
            node: second.into(),
            table_set: "task_table".into(),
            rows: vec![
                Row {
                    k_skip: 0,
                    cells: vec![
                        ("log".into(), Value::I64(100)),
                        ("reading".into(), Value::F64(0.5)),
                    ],
                },
                Row {
                    k_skip: 1,
                    cells: vec![("log".into(), Value::I64(101))],
                },
            ],
        },
    );
    said.next(json!({"node": second.text(), "first_k": 0, "count": 2}));
    assert_eq!(
        (ack.node, ack.appended),
        (
            Some(second),
            Some(Appended {
                first_k: 0,
                count: 2
            })
        ),
        "the first key written and how many rows (DEC-45)"
    );

    let ack = call(
        &mut session,
        Request::CellsAppend {
            node: first.into(),
            attr: "log".into(),
            cells: vec![(0, Value::I64(1)), (1, Value::I64(2)), (2, Value::I64(3))],
        },
    );
    said.next(json!({"node": first.text(), "set": true}));
    assert_eq!(ack.node, Some(first));

    // A vector no node holds a cell of at `k = 0` (ED-93).
    let ack = call(
        &mut session,
        Request::RowAppend {
            node: third.into(),
            table_set: "task_table".into(),
            rows: vec![Row {
                k_skip: 2,
                cells: vec![("log".into(), Value::I64(7))],
            }],
        },
    );
    said.next(json!({"node": third.text(), "first_k": 2, "count": 1}));
    assert_eq!(
        ack.appended,
        Some(Appended {
            first_k: 2,
            count: 1
        })
    );

    let ack = action(&mut session, second, "start");
    said.next(json!({"node": second.text(), "from": "open", "to": "running", "spawned": [], "cancelled": 0}));
    assert_action(&ack, second, "running", "open", &[], &[]);

    // A spawn's reference is derived from its parent's (SPEC-01 §19 DEC-70
    // (1)): known by the answer, and the tool's record says it as text.
    let ack = action(&mut session, first, "spawn_sub");
    let spawned = ack.acted.as_ref().expect("the spawn").spawned[0];
    assert!(
        spawned.is_version4(),
        "a spawn's reference is derived, in version 4's layout"
    );
    said.next(json!({"node": first.text(), "from": "open", "to": "running", "spawned": [spawned.text()], "cancelled": 0}));
    assert_action(&ack, first, "running", "open", &[spawned], &[]);

    for (index, task) in [first, second].into_iter().enumerate() {
        let ack = call(
            &mut session,
            Request::Link {
                src: project.into(),
                dst: task.into(),
                kind: icelatte_engine::dispatch::kinds::XOR,
                aux: 0,
                guard: None,
            },
        );
        said.next(json!({"edge": index}));
        assert_eq!(ack.edge, Some(index as u64));
    }

    let ack = action(&mut session, first, "win");
    said.next(json!({"node": first.text(), "from": "running", "to": "done", "spawned": [], "cancelled": 1}));
    assert_action(
        &ack,
        first,
        "done",
        "running",
        &[],
        &[(
            second,
            // The reason names the acting node by its reference (§12.64).
            format!("cancel_siblings: superseded by {first}"),
        )],
    );

    // An operator's word on journal time: nothing is due at 10 ms…
    let ack = call(&mut session, Request::AdvanceTime { to_us: 10_000 });
    said.next(json!({"to_us": 10000, "fired": 0, "firings": []}));
    assert_eq!(
        ack.advanced,
        Some(Advanced {
            to_us: 10_000,
            fired: vec![],
        })
    );
    // …and a task started at 10 ms has its deadline at 30 ms: on the way to
    // 100 ms it fires, in the word's own unit.
    let fourth = create(&mut session, "task", Some(project), "d");
    said.next(json!({"node": fourth.text()}));
    assert!(is_reference(&fourth.text()) && fourth != first && fourth != second);
    let ack = action(&mut session, fourth, "start");
    said.next(json!({"node": fourth.text(), "from": "open", "to": "running", "spawned": [], "cancelled": 0}));
    assert_action(&ack, fourth, "running", "open", &[], &[]);
    let ack = call(&mut session, Request::AdvanceTime { to_us: 100_000 });
    said.next(json!({"to_us": 100000, "fired": 1, "firings": [format!("{}:fail", fourth.text())]}));
    assert_eq!(
        ack.advanced,
        Some(Advanced {
            to_us: 100_000,
            fired: vec![(fourth, "fail".to_string())],
        })
    );

    // Each REINDEX is one rebuild on an open that has seen the same past.
    let client_first = session.reindex().expect("REINDEX");
    let client_second = session.reindex().expect("REINDEX");
    let tool_first = said.alone("the tool's first REINDEX");
    let tool_second = said.alone("the tool's second REINDEX");
    assert_eq!(client_first.views, 1, "one IndexDef is declared");
    assert_eq!(
        client_first.views,
        tool_first["views"].as_u64().expect("views")
    );
    assert_eq!(
        client_second.views,
        tool_second["views"].as_u64().expect("views")
    );
    assert_eq!(
        client_second.rebuilds,
        client_first.rebuilds + 1,
        "the client's leg"
    );
    assert_eq!(
        tool_second["rebuilds"].as_u64().expect("rebuilds"),
        tool_first["rebuilds"].as_u64().expect("rebuilds") + 1,
        "the tool's leg"
    );
    assert_eq!(
        (client_first.rebuilds, client_second.rebuilds),
        (
            tool_first["rebuilds"].as_u64().expect("rebuilds"),
            tool_second["rebuilds"].as_u64().expect("rebuilds")
        ),
        "both opened the same past"
    );

    // STATUS before the checkpoint: each leg's own standing. The two name
    // different LSNs — the client's commands each journaled their allow
    // record — and the same everything else.
    let tool_status = said.alone("the tool's STATUS");
    let wire_status = session.status().expect("STATUS");
    let tool_before = tool_status.clone();
    let report = session.checkpoint().expect("CHECKPOINT");
    let tool_report = said.alone("the tool's CHECKPOINT");
    said.ended("the script's last record");
    assert_eq!(tool_report["generation"], Json::from(report.generation));
    assert_eq!(tool_report["snapshot_id"], Json::from(report.snapshot_id));
    assert_eq!(tool_report["parts"], Json::from(report.parts));
    assert_eq!(tool_report["cells"], Json::from(report.cells));
    assert_eq!(
        tool_report["created_lsn"], tool_before["last_lsn"],
        "the tool's checkpoint folded in its own last LSN"
    );
    assert_eq!(
        Json::from(report.created_lsn),
        status_json(&wire_status, &server_version)["last_lsn"],
        "the client's, its own"
    );
    for field in [
        "key",
        "version",
        "database_id",
        "generation",
        "snapshot_id",
        "schema_epoch",
        "logical_us",
        "auto_checkpoints",
        "checkpoint_failures",
        "cursors_open",
        "index_hits",
        "index_scans",
        "in_txn",
    ] {
        assert_eq!(
            tool_before[field],
            status_json(&wire_status, &server_version)[field],
            "STATUS's `{field}` on two copies of one database"
        );
    }

    // ONE database, read by both. The client reads it while it is served.
    let mut open = TlvMap::new();
    open.put_str(rt::ATTR, "log");
    let wire_rows = column_rows(&pages(&mut session, open));
    let mut open = TlvMap::new();
    open.put(rt::INDEX, vec![2]);
    open.put_str(rt::KEY_TYPE, "ordinal");
    open.put(
        rt::ATTRS,
        icelatte_wire::tlv::encode_list(&[b"log".to_vec(), b"reading".to_vec()]),
    );
    let wire_aligned = aligned_rows(&pages(&mut session, open));
    let mut open = TlvMap::new();
    open.put_str(rt::ATTR, "title");
    open.put(rt::INDEX, vec![0]);
    open.put_str(rt::TYPE_KEY, "task");
    open.put_str(rt::STATE, "failed");
    let wire_by_state = column_rows(&pages(&mut session, open));
    // What was read, by hand: `a`'s three cells of `log`, `b`'s two (at 0
    // and 2), `c`'s one (at 2) — six rows in the column and six aligned
    // keys; two failed tasks (`b`, cancelled; `d`, its deadline met).
    assert_eq!(wire_rows.len(), 6, "{wire_rows:?}");
    assert_eq!(wire_aligned.len(), 6, "{wire_aligned:?}");
    assert_eq!(wire_by_state.len(), 2, "{wire_by_state:?}");
    assert!(
        wire_rows
            .iter()
            .any(|row| row["lsn"].as_u64().is_some_and(|lsn| lsn > 0)),
        "a cell's LSN is a committed unit's"
    );
    let wire_standing = session.status().expect("STATUS");
    // The index kind was served from the declared view — a hit, never a scan.
    assert_eq!(
        (wire_standing.index_hits, wire_standing.index_scans),
        (1, 0)
    );
    let wire_node = match session
        .read(Read::Node {
            node: second.into(),
        })
        .expect("NODE_READ")
    {
        ReadAnswer::Node(read) => read,
        other => panic!("NODE_READ answered {other:?}"),
    };
    let wire_snapshot = match session
        .read(Read::Snapshot {
            scope: icelatte_client::read::Scope::All,
            at_epoch: None,
        })
        .expect("SNAPSHOT")
    {
        ReadAnswer::Snapshot(snapshot) => snapshot,
        other => panic!("SNAPSHOT answered {other:?}"),
    };
    session.bye().expect("BYE");
    drop(handle.shutdown().expect("the database back"));

    // …and the tool reads the same database once the listener has stopped.
    let reads = READS.replace("{second}", &second.text());
    let mut tool = wire_lab.script("reads.txt", &reads).into_iter();
    assert_eq!(
        tool.by_ref().take(wire_rows.len()).collect::<Vec<_>>(),
        wire_rows
    );
    assert_eq!(
        tool.by_ref().take(wire_aligned.len()).collect::<Vec<_>>(),
        wire_aligned,
        "each attribute's cell with its LSN; null where it is absent"
    );
    assert_eq!(
        tool.by_ref().take(wire_by_state.len()).collect::<Vec<_>>(),
        wire_by_state
    );
    assert_eq!(
        tool.next(),
        Some(status_json(&wire_standing, &server_version)),
        "STATUS, every field, the LSNs among them"
    );
    assert_eq!(tool.next(), Some(node_json(&wire_node)));
    let (header, nodes, edges, scalars) = snapshot_json(&wire_snapshot);
    // Six nodes — the project, four tasks, the spawned subtask —, two XOR
    // edges, and ten rows of the scalars section: five titles, `b`'s amount,
    // its `log` and `reading` at `k = 0`, and the spans of `a`'s and `c`'s
    // `log`, which no node holds at `k = 0` (ED-93).
    assert_eq!(nodes.len(), 6, "{nodes:?}");
    assert_eq!(edges.len(), 2, "{edges:?}");
    assert_eq!(scalars.len(), 10, "{scalars:?}");
    assert!(
        scalars
            .iter()
            .any(|row| row["kind"] == "vector" && row["k"].is_null()),
        "a vector no node holds at k = 0 is listed by its span: {scalars:?}"
    );
    assert_eq!(tool.next(), Some(header));
    let mut tool_nodes = tool.by_ref().take(nodes.len()).collect::<Vec<_>>();
    let mut tool_edges = tool.by_ref().take(edges.len()).collect::<Vec<_>>();
    let mut tool_scalars: Vec<Json> = tool.collect();
    assert_eq!(tool_scalars.len(), scalars.len(), "{tool_scalars:?}");
    tool_nodes.sort_by_key(|row| row["node"].as_str().expect("a node").to_string());
    tool_edges.sort_by_key(|row| row["edge"].as_u64().expect("an edge"));
    let by_key = |row: &Json| {
        (
            row["node"].as_str().expect("a node").to_string(),
            row["attr"].as_str().expect("an attribute").to_string(),
        )
    };
    tool_scalars.sort_by_key(by_key);
    assert_eq!((tool_nodes, tool_edges), (nodes, edges));
    let mut wire_scalars = scalars;
    wire_scalars.sort_by_key(by_key);
    assert_eq!(tool_scalars, wire_scalars);
}

fn call(session: &mut Session<Stream>, request: Request) -> Ack {
    let what = format!("{request:?}");
    let reply = request
        .send_with(session)
        .unwrap_or_else(|e| panic!("{what}: {e}"));
    ack_of(&reply).expect("an ACK")
}

fn action(
    session: &mut Session<Stream>,
    node: icelatte_core::ids::NodeRef,
    transition: &str,
) -> Ack {
    call(
        session,
        Request::Action {
            node: node.into(),
            transition: transition.into(),
            actor: Actor::Human,
            payload: None,
        },
    )
}

/// A creation of the script: the wire's leg sends what the tool's sentence
/// says — no reference, the kernel draws it (DEC-77) — and answers the one
/// the served copy drew.
fn create(
    session: &mut Session<Stream>,
    node_type: &str,
    parent: Option<icelatte_core::ids::NodeRef>,
    title: &str,
) -> icelatte_core::ids::NodeRef {
    call(
        session,
        Request::CreateNode {
            graph: "pm".into(),
            node_type: node_type.into(),
            parent: parent.map(icelatte_client::Node::from),
            name: None,
            attrs: vec![("title".into(), text(title))],
        },
    )
    .node
    .expect("the node")
}

/// The tool's records beside the wire's answers. The two copies drew their
/// own references for the same creations (DEC-77), so a record of the
/// tool's is read with each of its references standing for the wire's —
/// learned where the two first speak of the nodes alike, and the same from
/// then on: a name made of a reference with it.
struct Said {
    records: std::vec::IntoIter<Json>,
    table: std::collections::BTreeMap<String, String>,
}

/// Every reference in the tool's value beside the one in the wire's, at the
/// same place of the same shape.
fn pair(tool: &Json, wire: &Json, pairs: &mut Vec<(String, String)>) {
    match (tool, wire) {
        (Json::Object(mine), Json::Object(theirs)) => {
            assert_eq!(mine.len(), theirs.len(), "{tool} beside {wire}");
            for (key, mine) in mine {
                let theirs = theirs
                    .get(key)
                    .unwrap_or_else(|| panic!("the wire's answer has no `{key}`: {wire}"));
                pair(mine, theirs, pairs);
            }
        }
        (Json::Array(mine), Json::Array(theirs)) => {
            assert_eq!(mine.len(), theirs.len(), "{tool} beside {wire}");
            for (mine, theirs) in mine.iter().zip(theirs) {
                pair(mine, theirs, pairs);
            }
        }
        (Json::String(mine), Json::String(theirs)) => {
            let (mine, theirs) = (references(mine), references(theirs));
            assert_eq!(mine.len(), theirs.len(), "{mine:?} beside {theirs:?}");
            pairs.extend(mine.into_iter().zip(theirs));
        }
        _ => {}
    }
}

impl Said {
    fn over(records: Vec<Json>) -> Self {
        Self {
            records: records.into_iter(),
            table: std::collections::BTreeMap::new(),
        }
    }

    /// The tool's next record beside the wire's answer to the same command:
    /// the same, once the tool's references stand for the wire's.
    fn next(&mut self, wire: Json) {
        let tool = self.alone("the tool's record");
        let mut pairs = Vec::new();
        pair(&tool, &wire, &mut pairs);
        for (mine, theirs) in pairs {
            match self.table.get(&mine) {
                Some(known) => assert_eq!(
                    known, &theirs,
                    "the tool's `{mine}` is the wire's `{theirs}` in every record"
                ),
                None => {
                    assert!(
                        !self.table.values().any(|known| *known == theirs),
                        "two of the tool's references stand for one of the wire's: `{theirs}`"
                    );
                    self.table.insert(mine, theirs);
                }
            }
        }
        let read = translate(&tool.to_string(), &self.table);
        let read: Json = serde_json::from_str(&read).expect("a record");
        assert_eq!(read, wire, "the tool's record beside the wire's answer");
    }

    /// The tool's next record, with no answer of the wire's beside it.
    fn alone(&mut self, what: &str) -> Json {
        self.records
            .next()
            .unwrap_or_else(|| panic!("no record: {what}"))
    }

    /// No record left.
    fn ended(&mut self, what: &str) {
        assert!(self.records.next().is_none(), "{what}: a record is left");
    }
}

/// What an ACTION's ACK says, beside what the tool prints for it.
fn assert_action(
    ack: &Ack,
    node: icelatte_core::ids::NodeRef,
    to: &str,
    from: &str,
    spawned: &[icelatte_core::ids::NodeRef],
    cancelled: &[(icelatte_core::ids::NodeRef, String)],
) {
    assert_eq!(ack.node, Some(node));
    assert_eq!(ack.state.as_deref(), Some(to));
    let acted = ack.acted.as_ref().expect("where it came from, what it did");
    assert_eq!(acted.from, from);
    assert_eq!(acted.spawned, spawned);
    assert_eq!(acted.cancelled, cancelled);
}
