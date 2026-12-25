//! T-520 (SPEC-02 §12.16; BACKLOG ED-77): `script <file> | script -` runs
//! line-by-line as input arrives — flushing each command's output before
//! reading the next line, keeping transactions across lines, and stopping
//! immediately on failure while preserving everything committed before it.

use icelatte::config::profiles::load_profile;
use icelatte::host::Host;
use icelatte::kernel_options::{kernel_options, monotonic_clock};
use icelatte::serve::{ServeHandle, ServeOptions, os_session_secret, serve};
use icelatte_tests::alone::alone;
use icelatte_tests::evidence;
use icelatte_tests::piped;
use icelatte_tx::Kernel;
use icelatte_wire::auth::{AuthEngine, AuthMethod, PolicyRule, PolicyTable, TlsState};
use serde_json::Value as Json;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

const KEY: &str = "pm";
#[path = "support/references.rs"]
mod references;
use references::{is_reference, references};

const STEP_TIMEOUT: Duration = Duration::from_secs(5);

fn scratch(label: &str) -> icelatte_tests::scratch::Scratch {
    icelatte_tests::scratch::Scratch::made(&format!("t520-{label}"))
}

fn my_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    let dir = scratch("uid");
    std::fs::metadata(dir.path()).expect("metadata").uid()
}

fn run_cli(args: &[String]) -> (i32, String, String) {
    let mut argv = vec![env!("CARGO_BIN_EXE_icelatte-cli").to_string()];
    argv.extend_from_slice(args);
    let Output {
        status,
        stdout,
        stderr,
    } = evidence::output(&argv, |cmd: &mut Command| {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
    })
    .expect("spawn icelatte-cli");
    (
        status.code().unwrap_or(-1),
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

const SCHEMA: &str = "\
graph create pm \"Project management\"
key-type create ordinal dense ordinal
attr create title string
attr create amount i64
set create meta scalar title amount
model create flow finalizing --initial open open running done@success failed@failure
transition add start --model flow --from open --to running --actor human
transition add finish --model flow --from running --to done --actor human
transition add fail --model flow --from running --to failed --actor human
node-type create project \"Project\" --model flow --key-type ordinal --set meta
node-type create task \"Task\" --model flow --key-type ordinal --parent project --set meta
role create owner read-subtree write-structure write-attribute invoke-action administer
";

fn setup_tracker_db(host_dir: &Path) {
    let dir_s = host_dir.display().to_string();
    let (code, _, err) = run_cli(&[
        "--dir".into(),
        dir_s.clone(),
        "--profile".into(),
        "dev".into(),
        "create".into(),
        "database".into(),
        KEY.into(),
    ]);
    assert_eq!(code, 0, "create db: {err}");

    let schema_file = host_dir.parent().expect("parent").join("t520.lschema");
    std::fs::write(&schema_file, SCHEMA).expect("write schema");
    let (code, _, err) = run_cli(&[
        "--dir".into(),
        dir_s.clone(),
        "--profile".into(),
        "dev".into(),
        "--db".into(),
        KEY.into(),
        "apply".into(),
        "schema".into(),
        schema_file.display().to_string(),
    ]);
    assert_eq!(code, 0, "apply schema: {err}");

    let (code, _, err) = run_cli(&[
        "--dir".into(),
        dir_s,
        "--profile".into(),
        "dev".into(),
        "--db".into(),
        KEY.into(),
        "grant".into(),
        "owner".into(),
        "to".into(),
        "alice".into(),
        "on".into(),
        "database".into(),
    ]);
    assert_eq!(code, 0, "grant owner: {err}");
}

fn serve_peer(db_dir: &Path, socket: &Path) -> ServeHandle {
    let config = load_profile("dev").expect("dev profile");
    let (kernel, _) =
        Kernel::open(db_dir, kernel_options(&config, monotonic_clock())).expect("open db");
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
    engine.uds_map.insert(my_uid().to_string(), "alice".into());
    let clock = Arc::new(AtomicU64::new(1_000));
    serve(
        kernel,
        engine,
        ServeOptions {
            uds_path: socket.to_path_buf(),
            tcp: None,
            database: KEY.into(),
            listen_backlog: 64,
            max_frame_bytes: 16 * 1024 * 1024,
            credit_frames: 64,
            credit_bytes: 8 * 1024 * 1024,
            keepalive_interval_ms: 500,
            keepalive_misses: 3,
            resume_ttl_s: 300,
            session_cap_per_subject: 8,
            queue_bound: 64,
            cursor_window_rows: config.network.cursor_window_rows,
            cursor_window_bytes: config.network.cursor_window_bytes,
            clock: Arc::new(move || clock.fetch_add(1, Ordering::Relaxed)),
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
    .expect("serve")
}

/// The piped script under test: a session the test drives line by line,
/// whose whole stdout is kept as its transcript (`icelatte_tests::piped`).
struct PipedScript(piped::Session);

impl PipedScript {
    fn spawn(args: &[String]) -> Self {
        let mut argv = vec![env!("CARGO_BIN_EXE_icelatte-cli").to_string()];
        argv.extend_from_slice(args);
        Self(
            piped::Session::start(&argv, |cmd: &mut Command| cmd.spawn())
                .expect("spawn piped script"),
        )
    }

    fn send(&mut self, text: &str) {
        self.send_bytes(text.as_bytes());
    }

    fn send_bytes(&mut self, bytes: &[u8]) {
        self.0
            .send_bytes(bytes)
            .unwrap_or_else(|e| panic!("write stdin: {e}"));
    }

    /// The next line the script wrote, within `wait`.
    fn next_line(&self, wait: Duration) -> Result<String, mpsc::RecvTimeoutError> {
        self.0
            .next_line(wait)
            .ok_or(mpsc::RecvTimeoutError::Timeout)
    }

    fn close_stdin(&mut self) {
        self.0.close_stdin();
    }

    fn recv_json(&self, context: &str) -> Json {
        let line = self
            .next_line(STEP_TIMEOUT)
            .unwrap_or_else(|e| panic!("timed out waiting for streamed output ({context}): {e}"));
        serde_json::from_str(&line)
            .unwrap_or_else(|e| panic!("bad JSON line ({context}): {line:?}: {e}"))
    }

    fn recv_line(&self, context: &str) -> String {
        self.next_line(STEP_TIMEOUT)
            .unwrap_or_else(|e| panic!("timed out waiting for streamed line ({context}): {e}"))
    }

    /// The script's end: its exit code, and its stderr. The transcript is
    /// whole and handed to the recorder here.
    fn wait_bounded(self, keep_stdin_open: bool) -> (i32, String) {
        let ended = self
            .0
            .finish(!keep_stdin_open, STEP_TIMEOUT)
            .unwrap_or_else(|e| panic!("the script did not end within {STEP_TIMEOUT:?}: {e}"));
        (
            ended.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&ended.log).into_owned(),
        )
    }
}

fn verify_streaming_session(args: &[String]) {
    let mut proc = PipedScript::spawn(args);

    // Line 1: auto-commit write MUST produce its output BEFORE stdin closes.
    // The node is named by the reference the kernel drew for it — the answer
    // says which (SPEC-02 §12.64 (c)) — and the lines that follow name it so.
    proc.send(
        r#"create node n1 of type project in graph pm set title Streamed
"#,
    );
    let n0 = proc.recv_json("line 1 create-node before EOF");
    let project = n0["node"]
        .as_str()
        .expect("the node's reference")
        .to_string();
    assert!(
        icelatte_core::ids::NodeRef::parse_text(&project).is_some_and(|r| r.is_version4()),
        "a reference in version 4's layout: {n0}"
    );

    // Blank lines and comments produce nothing and keep the session open.
    proc.send("\n   # comment while stdin stays open\n");

    // Multi-line explicit transaction spanning lines, streaming each step.
    proc.send(
        r#"begin txn
"#,
    );
    let began = proc.recv_json("txn begin before EOF");
    assert_eq!(began["txn"], "open", "{began}");

    proc.send(&format!(
        r#"create node n2 of type task under {project} in graph pm set title InTxn
"#
    ));
    let n1 = proc.recv_json("create-node inside txn before EOF");
    let task = n1["node"]
        .as_str()
        .expect("the node's reference")
        .to_string();
    assert_ne!(task, project, "another node, another reference: {n1}");

    // A node the open transaction made is named by the lines that follow it
    // in the same transaction.
    proc.send(&format!(
        r#"set node {task} amount 42
"#
    ));
    let set = proc.recv_json("set-attr inside txn before EOF");
    assert_eq!(set["set"], true, "{set}");
    assert_eq!(set["node"], task, "{set}");

    proc.send(
        r#"commit txn
"#,
    );
    let committed = proc.recv_json("txn commit before EOF");
    assert_eq!(committed["txn"], "committed", "{committed}");
    assert!(
        committed["first_lsn"].as_u64().unwrap_or(0) > 0,
        "{committed}"
    );
    assert!(
        committed["last_lsn"].as_u64().unwrap_or(0) >= committed["first_lsn"].as_u64().unwrap_or(0),
        "{committed}"
    );

    // Read back inside the same open session before closing stdin.
    proc.send(&format!(
        r#"read node {task}
"#
    ));
    let read = proc.recv_json("read-node before EOF");
    assert_eq!(read["node"], task, "{read}");
    assert_eq!(read["scalars"]["amount"], 42, "{read}");
    assert_eq!(read["scalars"]["title"], "InTxn", "{read}");

    proc.close_stdin();
    let (code, err) = proc.wait_bounded(false);
    assert_eq!(code, 0, "clean EOF exit: {err}");
}

#[test]
fn piped_script_streams_output_before_stdin_ends_embedded() {
    let _g = alone();
    let base = scratch("emb-stream");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_tracker_db(&host_dir);

    verify_streaming_session(&[
        "--dir".into(),
        host_dir.display().to_string(),
        "--profile".into(),
        "dev".into(),
        "--db".into(),
        KEY.into(),
        "--format".into(),
        "json".into(),
        "script".into(),
        "-".into(),
    ]);

    // Verify persistence after the script closed.
    let (code, out, err) = run_cli(&[
        "--format".into(),
        "json".into(),
        "--dir".into(),
        host_dir.display().to_string(),
        "--profile".into(),
        "dev".into(),
        "--db".into(),
        KEY.into(),
        "read".into(),
        "node".into(),
        "/pm/n1/n2".into(),
    ]);
    assert_eq!(code, 0, "{err}");
    let node: Json = serde_json::from_str(out.trim()).expect("json");
    assert_eq!(node["scalars"]["amount"], 42);
}

#[test]
fn piped_script_streams_output_before_stdin_ends_client() {
    let _g = alone();
    let base = scratch("cli-stream");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_tracker_db(&host_dir);

    let sock = base.path().join("t520.sock");
    let handle = serve_peer(&host_dir.join(KEY), &sock);
    let connect = format!("host={} dbname={KEY}", sock.display());

    verify_streaming_session(&[
        "--connect".into(),
        connect.clone(),
        "--format".into(),
        "json".into(),
        "script".into(),
        "-".into(),
    ]);

    let (code, out, err) = run_cli(&[
        "--format".into(),
        "json".into(),
        "--connect".into(),
        connect,
        "read".into(),
        "node".into(),
        "/pm/n1/n2".into(),
    ]);
    assert_eq!(code, 0, "{err}");
    let node: Json = serde_json::from_str(out.trim()).expect("json");
    assert_eq!(node["scalars"]["amount"], 42);

    drop(handle.shutdown().expect("stop server"));
}

/// The same, answering the reference the kernel drew for the node that
/// was kept.
fn verify_failure_keeps_prior_and_stops_without_eof(args: &[String]) -> String {
    let mut proc = PipedScript::spawn(args);

    proc.send(
        r#"create node n3 of type project in graph pm set title Kept
"#,
    );
    let n0 = proc.recv_json("line 1 kept");
    let kept = n0["node"]
        .as_str()
        .expect("the node's reference")
        .to_string();
    assert!(is_reference(&kept), "a reference of its own: {n0}");

    proc.send(
        r#"begin txn
"#,
    );
    assert_eq!(proc.recv_json("line 2 txn begin")["txn"], "open");

    proc.send(
        r#"create node n4 of type task under /pm/n3 in graph pm set title Aborted
"#,
    );
    let aborted = proc.recv_json("line 3 inside txn");
    assert!(
        aborted["node"].as_str().is_some_and(is_reference) && aborted["node"] != kept,
        "a reference of its own: {aborted}"
    );

    // Line 4 fails: process MUST stop and exit WITHOUT waiting for stdin EOF.
    proc.send(
        r#"fire nosuch_transition on /pm/n3/n4
"#,
    );
    let (code, err) = proc.wait_bounded(true);
    assert_eq!(code, 1, "refused exit code: {err}");
    assert!(err.contains("-: line 4"), "line number in stderr: {err}");
    assert!(
        err.contains("NOT_FOUND") && err.contains("nosuch_transition"),
        "refusal detail: {err}"
    );
    kept
}

#[test]
fn piped_script_failure_stops_without_eof_and_keeps_prior_commits_both_modes() {
    let _g = alone();

    // Embedded mode
    let base_e = scratch("emb-fail");
    let host_e = base_e.path().join("host");
    std::fs::create_dir_all(&host_e).expect("mkdir");
    setup_tracker_db(&host_e);
    let kept = verify_failure_keeps_prior_and_stops_without_eof(&[
        "--dir".into(),
        host_e.display().to_string(),
        "--profile".into(),
        "dev".into(),
        "--db".into(),
        KEY.into(),
        "--format".into(),
        "json".into(),
        "script".into(),
        "-".into(),
    ]);
    let (code, out, err) = run_cli(&[
        "--format".into(),
        "json".into(),
        "--dir".into(),
        host_e.display().to_string(),
        "--profile".into(),
        "dev".into(),
        "--db".into(),
        KEY.into(),
        "snapshot".into(),
    ]);
    assert_eq!(code, 0, "{err}");
    let nodes: Vec<Json> = out
        .lines()
        .map(|l| serde_json::from_str::<Json>(l).expect("json"))
        .filter(|v| v["kind"] == "node")
        .collect();
    assert_eq!(nodes.len(), 1, "only node 0 kept, txn aborted: {nodes:?}");
    assert_eq!(nodes[0]["node"], kept);

    // Client mode
    let base_c = scratch("cli-fail");
    let host_c = base_c.path().join("host");
    std::fs::create_dir_all(&host_c).expect("mkdir");
    setup_tracker_db(&host_c);
    let sock = base_c.path().join("fail.sock");
    let handle = serve_peer(&host_c.join(KEY), &sock);
    let connect = format!("host={} dbname={KEY}", sock.display());
    let kept = verify_failure_keeps_prior_and_stops_without_eof(&[
        "--connect".into(),
        connect.clone(),
        "--format".into(),
        "json".into(),
        "script".into(),
        "-".into(),
    ]);
    let (code, out, err) = run_cli(&[
        "--format".into(),
        "json".into(),
        "--connect".into(),
        connect,
        "snapshot".into(),
    ]);
    assert_eq!(code, 0, "{err}");
    let nodes: Vec<Json> = out
        .lines()
        .map(|l| serde_json::from_str::<Json>(l).expect("json"))
        .filter(|v| v["kind"] == "node")
        .collect();
    assert_eq!(nodes.len(), 1, "only node 0 kept over wire: {nodes:?}");
    assert_eq!(nodes[0]["node"], kept);
    drop(handle.shutdown().expect("stop"));
}

#[test]
fn script_syntax_error_keeps_prior_commits_and_stops_without_eof() {
    let _g = alone();
    let base = scratch("syntax");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_tracker_db(&host_dir);

    let mut proc = PipedScript::spawn(&[
        "--dir".into(),
        host_dir.display().to_string(),
        "--profile".into(),
        "dev".into(),
        "--db".into(),
        KEY.into(),
        "--format".into(),
        "json".into(),
        "script".into(),
        "-".into(),
    ]);

    proc.send(
        r#"create node n5 of type project in graph pm set title BeforeSyntax
"#,
    );
    let n0 = proc.recv_json("line 1 committed");
    assert!(
        n0["node"].as_str().is_some_and(is_reference),
        "a reference of its own: {n0}"
    );

    // Unterminated quote on line 2: exits 2 immediately without waiting for EOF.
    proc.send("set-attr /pm/n5 title \"unterminated\n");
    let (code, err) = proc.wait_bounded(true);
    assert_eq!(code, 2, "syntax error is usage exit 2: {err}");
    assert!(
        err.contains("-: line 2") && err.contains("never closed"),
        "{err}"
    );

    // Line 1's commit stands.
    let (code, out, err) = run_cli(&[
        "--format".into(),
        "json".into(),
        "--dir".into(),
        host_dir.display().to_string(),
        "--profile".into(),
        "dev".into(),
        "--db".into(),
        KEY.into(),
        "read".into(),
        "node".into(),
        "/pm/n5".into(),
    ]);
    assert_eq!(code, 0, "{err}");
    let node: Json = serde_json::from_str(out.trim()).expect("json");
    assert_eq!(node["scalars"]["title"], "BeforeSyntax");
}

/// A FILE has its whole input already: a line that does not tokenize refuses
/// it before line 1 runs — nothing half-applies. Only `script -` streams.
#[test]
fn a_script_file_with_a_bad_line_runs_nothing_unlike_piped_stdin() {
    let _g = alone();
    let base = scratch("file-vs-stdin");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_tracker_db(&host_dir);
    let common = [
        "--dir".to_string(),
        host_dir.display().to_string(),
        "--profile".to_string(),
        "dev".to_string(),
        "--db".to_string(),
        KEY.to_string(),
        "--format".to_string(),
        "json".to_string(),
    ];

    let text = "create node n6 of type project in graph pm set title Never
set-attr /pm/n6 title \"unterminated
";

    // From a file: exit 2, NOTHING printed, nothing committed.
    let file = base.path().join("broken.lcli");
    std::fs::write(&file, text).expect("write script");
    let mut args = common.to_vec();
    args.extend(["script".into(), file.display().to_string()]);
    let (code, out, err) = run_cli(&args);
    assert_eq!(code, 2, "{err}");
    assert!(out.is_empty(), "a bad file prints nothing: {out}");
    assert!(
        err.contains("line 2") && err.contains("never closed"),
        "{err}"
    );

    // The same bytes piped: line 1 RAN (it arrived first), then line 2 stops it.
    let mut args = common.to_vec();
    args.extend(["script".into(), "-".into()]);
    let mut proc = PipedScript::spawn(&args);
    proc.send(
        r#"create node n7 of type project in graph pm set title StreamedFirst
"#,
    );
    let first = proc.recv_json("line 1 before the bad line");
    assert!(
        first["node"].as_str().is_some_and(is_reference),
        "a reference of its own: {first}"
    );
    proc.send("set-attr /pm/n7 title \"unterminated\n");
    let (code, err) = proc.wait_bounded(true);
    assert_eq!(code, 2, "{err}");
    assert!(
        err.contains("-: line 2") && err.contains("never closed"),
        "{err}"
    );

    // The file committed nothing; the pipe committed its first line.
    let mut read = common.to_vec();
    read.extend(["read".into(), "node".into(), "/pm/n7".into()]);
    let (code, out, err) = run_cli(&read);
    assert_eq!(code, 0, "{err}");
    let node: Json = serde_json::from_str(out.trim()).expect("json");
    assert_eq!(node["scalars"]["title"], "StreamedFirst");
}

#[test]
fn script_edge_cases_empty_stdin_conflict_and_schema_plan_flush() {
    let _g = alone();
    let base = scratch("edges");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_tracker_db(&host_dir);

    let common = [
        "--dir".to_string(),
        host_dir.display().to_string(),
        "--profile".to_string(),
        "dev".to_string(),
        "--db".to_string(),
        KEY.to_string(),
    ];

    // 1. Empty / comments-only piped script exits 2 naming "-: no command".
    {
        let mut args = common.to_vec();
        args.extend(["script".into(), "-".into()]);
        let mut proc = PipedScript::spawn(&args);
        proc.send("# just a comment\n   \n");
        let (code, err) = proc.wait_bounded(false);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("-: no command"), "{err}");
    }

    // 2. Nonexistent file fails with exit 2 before opening anything.
    {
        let mut args = common.to_vec();
        args.extend([
            "script".into(),
            base.path().join("missing.lcli").display().to_string(),
        ]);
        let (code, _, err) = run_cli(&args);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("missing.lcli"), "{err}");
    }

    // 3. `schema apply -` and `schema plan -` inside `script -` are refused cleanly.
    for sub in ["apply", "plan"] {
        let mut args = common.to_vec();
        args.extend(["script".into(), "-".into()]);
        let mut proc = PipedScript::spawn(&args);
        proc.send(&format!("schema {sub} -\n"));
        let (code, err) = proc.wait_bounded(true);
        assert_eq!(code, 2, "{err}");
        assert!(
            err.contains("-: line 1") && err.contains("stdin"),
            "stdin conflict named for `schema {sub} -`: {err}"
        );
    }

    // 4. `schema plan <failing_file>` inside `script -` flushes its plan table
    //    to stdout before stopping with exit 1.
    let bad_schema = base.path().join("reject.lschema");
    std::fs::write(&bad_schema, "graph create pm \"duplicate\"\n").expect("write schema");
    {
        let mut args = common.to_vec();
        args.extend([
            "--format".into(),
            "text".into(),
            "script".into(),
            "-".into(),
        ]);
        let mut proc = PipedScript::spawn(&args);
        proc.send(&format!(
            r#"plan schema {}
"#,
            bad_schema.display()
        ));
        let header = proc.recv_line("plan schema header");
        let row = proc.recv_line("plan schema rejection");
        assert!(
            header.contains("op") && header.contains("accepted"),
            "{header}"
        );
        assert!(row.contains("false"), "rejected op row: {row}");
        let (code, err) = proc.wait_bounded(true);
        assert_eq!(code, 1, "{err}");
        assert!(err.contains("-: line 1"), "{err}");
    }

    // 5. CRLF lines and TEXT format stream immediately; an uncommitted txn at
    //    EOF is discarded cleanly; non-UTF-8 on a later line exits 2 naming the
    //    line while keeping earlier commits.
    {
        let mut args = common.to_vec();
        args.extend([
            "--format".into(),
            "text".into(),
            "script".into(),
            "-".into(),
        ]);
        let mut proc = PipedScript::spawn(&args);
        proc.send(
            r#"create node n8 of type project in graph pm set title CrlfText
"#,
        );
        let l1 = proc.recv_line("text line 1");
        assert!(
            l1.contains("node") && references(&l1).len() == 1,
            "the line names the node by its reference: {l1}"
        );
        proc.send(
            r#"begin txn
"#,
        );
        let t1 = proc.recv_line("txn open text");
        assert!(t1.contains("txn") && t1.contains("open"), "{t1}");
        proc.send(
            r#"create node n9 of type task under /pm/n8 in graph pm set title Uncommitted
"#,
        );
        let u1 = proc.recv_line("uncommitted node");
        assert!(
            u1.contains("node") && references(&u1).len() == 1,
            "the line names the node by its reference: {u1}"
        );
        proc.close_stdin();
        let (code, err) = proc.wait_bounded(false);
        assert_eq!(code, 0, "clean EOF with open txn: {err}");
    }
    {
        let mut args = common.to_vec();
        args.extend([
            "--format".into(),
            "json".into(),
            "script".into(),
            "-".into(),
        ]);
        let mut proc = PipedScript::spawn(&args);
        proc.send(
            r#"set node /pm/n8 title KeptBeforeUtf8
"#,
        );
        let _ = proc.recv_json("line 1 before invalid utf8");
        proc.send_bytes(&[0xff, 0xfe, b'\n']);
        let (code, err) = proc.wait_bounded(true);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("-: line 2: not UTF-8"), "{err}");
    }
    // Verify node 0 has KeptBeforeUtf8 and node 1 (uncommitted) does not exist.
    {
        let mut args = common.to_vec();
        args.extend(["--format".into(), "json".into(), "snapshot".into()]);
        let (code, out, err) = run_cli(&args);
        assert_eq!(code, 0, "{err}");
        let lines: Vec<Json> = out
            .lines()
            .map(|l| serde_json::from_str::<Json>(l).expect("json"))
            .collect();
        let nodes: Vec<&Json> = lines.iter().filter(|v| v["kind"] == "node").collect();
        assert_eq!(
            nodes.len(),
            1,
            "uncommitted node was not persisted: {nodes:?}"
        );
        assert!(
            lines
                .iter()
                .any(|v| v["attr"] == "title" && v["value"] == "KeptBeforeUtf8"),
            "title kept before non-utf8 line: {lines:?}"
        );
    }

    // Check Host still opens cleanly with no stale lock.
    let host = Host::open(&host_dir).expect("host open");
    assert_eq!(host.list().len(), 1);
}
