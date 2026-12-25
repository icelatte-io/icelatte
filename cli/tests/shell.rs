//! T-519 acceptance (SPEC-02 §5, §6, §9; BACKLOG ED-77): interactive `shell`
//! over a network connection or an embedded data directory — a session held
//! open, live server-pushed `watch` events printing as they happen, multi-line
//! transactions, page-by-page cursor fetching, keepalive while idle, error
//! resilience, and `.help`. Piped throughout: stdin is a pipe, so stdout is
//! what a consumer reads, byte for byte.
//!
//! On a terminal (TASKS.md T-427) the same shell edits its lines: the tests
//! at the end drive it through a pseudo-terminal (`icelatte_tests::pty`) and
//! read what the terminal shows — the keys, the history kept across
//! sessions, completion, a watch event printed above the line being edited,
//! the continued line, the table's rule and the timing footer.

use icelatte::config::profiles::load_profile;
use icelatte::kernel_options::{kernel_options, monotonic_clock};
use icelatte::serve::{ServeHandle, ServeOptions, os_session_secret, serve};
use icelatte_tests::alone::alone;
use icelatte_tests::evidence;
use icelatte_tests::piped;
use icelatte_tests::pty::{self, BACKSPACE, DELETE, DOWN, END, HOME, LEFT, Pty, RIGHT, TAB, UP};
use icelatte_tx::Kernel;
use icelatte_wire::auth::{AuthEngine, AuthMethod, PolicyRule, PolicyTable, TlsState};

#[path = "support/references.rs"]
mod references;
use references::is_reference;
use serde_json::Value as Json;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const KEY: &str = "pm";
const STEP_TIMEOUT: Duration = Duration::from_secs(5);

const SCHEMA: &str = "\
graph create pm \"Project management\"
key-type create ordinal dense ordinal
attr create title string
attr create amount i64
attr create log vector<i64>
set create meta scalar title amount
set create task_table table log
model create flow finalizing --initial open open running done@success failed@failure
transition add start --model flow --from open --to running --actor human
transition add finish --model flow --from running --to done --actor human
transition add fail --model flow --from running --to failed --actor human
node-type create project \"Project\" --model flow --key-type ordinal --set meta
node-type create task \"Task\" --model flow --key-type ordinal --parent project --set meta --set task_table
role create owner read-subtree write-structure write-attribute invoke-action administer
";

fn scratch(label: &str) -> icelatte_tests::scratch::Scratch {
    icelatte_tests::scratch::Scratch::made(&format!("t519-{label}"))
}

/// A reference no node was ever given.
const R_MISSING: &str = "ffffffff-ffff-4fff-8fff-ffffffffffff";

/// The node a JSON answer names: a reference the kernel drew (DEC-77), of
/// its own in the database.
fn drawn(answer: &Json) -> String {
    let node = answer["node"]
        .as_str()
        .expect("the answer names its node")
        .to_string();
    assert!(is_reference(&node), "{node} is a reference");
    node
}

/// The reference of the node at `path`, read through a one-shot command on
/// the connection words `on` — as the kernel drew it (DEC-77).
fn reference_of(on: &[&str], path: &str) -> String {
    let mut all: Vec<String> = vec!["--format".into(), "json".into()];
    all.extend(on.iter().map(|w| (*w).to_string()));
    all.extend(["read".into(), "node".into(), path.into()]);
    let (code, out, err) = run_cli(&all);
    assert_eq!(code, 0, "read {path}: {err}");
    drawn(&serde_json::from_str::<Json>(out.trim()).expect("json"))
}

/// The reference a JSON reply line names its node by (SPEC-02 §12.64 (c)).
fn node_in(line: &str) -> String {
    const FIELD: &str = "\"node\":\"";
    let at = line
        .find(FIELD)
        .unwrap_or_else(|| panic!("no node field: {line:?}"));
    let rest = &line[at + FIELD.len()..];
    rest[..rest.find('"').expect("the field's end")].to_string()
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

fn setup_db(host_dir: &Path) {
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

    let schema_file = host_dir.parent().expect("parent").join("t519.lschema");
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

fn serve_peer(db_dir: &Path, socket: &Path, keepalive_ms: u64, misses: u32) -> ServeHandle {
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
            keepalive_interval_ms: keepalive_ms,
            keepalive_misses: misses,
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

/// The shell under test: a session the test drives line by line, whose
/// whole stdout is kept as its transcript (`icelatte_tests::piped`).
struct ShellProc(piped::Session);

impl ShellProc {
    fn spawn(args: &[String]) -> Self {
        let mut argv = vec![env!("CARGO_BIN_EXE_icelatte-cli").to_string()];
        argv.extend_from_slice(args);
        Self(piped::Session::start(&argv, |cmd: &mut Command| cmd.spawn()).expect("spawn shell"))
    }

    fn send(&mut self, line: &str) {
        self.0
            .send(line)
            .unwrap_or_else(|e| panic!("write stdin: {e}"));
    }

    /// The next line the shell wrote, within `wait`.
    fn next_line(&self, wait: Duration) -> Result<String, mpsc::RecvTimeoutError> {
        self.0
            .next_line(wait)
            .ok_or(mpsc::RecvTimeoutError::Timeout)
    }

    fn recv_line(&self, context: &str) -> String {
        self.next_line(STEP_TIMEOUT)
            .unwrap_or_else(|e| panic!("timed out waiting for shell output ({context}): {e}"))
    }

    fn recv_json(&self, context: &str) -> Json {
        let line = self.recv_line(context);
        serde_json::from_str(&line)
            .unwrap_or_else(|e| panic!("bad JSON line ({context}): {line:?}: {e}"))
    }

    /// Receive JSON lines until `pred` matches one, returning all collected lines.
    fn recv_json_until(&self, context: &str, pred: impl Fn(&Json) -> bool) -> Vec<Json> {
        let deadline = Instant::now() + STEP_TIMEOUT;
        let mut seen = Vec::new();
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self
                .next_line(left)
                .unwrap_or_else(|e| panic!("timed out waiting for ({context}); saw {seen:?}: {e}"));
            let val: Json = serde_json::from_str(&line)
                .unwrap_or_else(|e| panic!("bad JSON ({context}): {line:?}: {e}"));
            let matched = pred(&val);
            seen.push(val);
            if matched {
                return seen;
            }
        }
    }

    /// Assert no stdout line arrives within `wait`.
    fn assert_quiet(&self, wait: Duration, context: &str) {
        if let Some(line) = self.0.next_line(wait) {
            panic!("expected quiet stdout ({context}), but got: {line:?}");
        }
    }

    /// The shell's end: its exit code, and its stderr — the refusals it
    /// logged. The transcript is whole and handed to the recorder here.
    fn wait_exit(self, close_stdin: bool) -> (i32, String) {
        let ended = self
            .0
            .finish(close_stdin, STEP_TIMEOUT)
            .unwrap_or_else(|e| panic!("the shell did not end within {STEP_TIMEOUT:?}: {e}"));
        (
            ended.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&ended.log).into_owned(),
        )
    }
}

#[test]
fn shell_client_live_watch_pushes_events_while_idle_plus_txn_cursor_and_help() {
    let _g = alone();
    let base = scratch("client");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);

    let sock = base.path().join("shell.sock");
    let handle = serve_peer(&host_dir.join(KEY), &sock, 500, 3);
    let connect = format!("host={} dbname={KEY}", sock.display());

    let mut shell = ShellProc::spawn(&[
        "--connect".into(),
        connect.clone(),
        "--format".into(),
        "json".into(),
        "shell".into(),
    ]);

    // 1. `.help` lists dot-commands and session verbs, then session stays open.
    shell.send(".help\n");
    let mut help_lines = Vec::new();
    // Collect help text until a subsequent `status` JSON record arrives.
    shell.send("status\n");
    loop {
        let line = shell.recv_line(".help + status");
        if line.starts_with('{') {
            let status: Json = serde_json::from_str(&line).expect("status json");
            assert_eq!(status["key"], KEY);
            break;
        }
        help_lines.push(line);
    }
    let help = help_lines.join("\n");
    for needle in [
        ".help",
        ".quit",
        ".format",
        ".watches",
        "watch",
        "end watch",
        "begin txn",
        "open cursor",
        "fetch cursor",
        "create node",
        "snapshot",
    ] {
        assert!(
            help.contains(needle),
            "missing `{needle}` in .help:\n{help}"
        );
    }

    // 2. Subscribe to a LIVE watch.
    shell.send(
        r#"watch kinds state , attr , struct , action
"#,
    );
    let sub = shell.recv_json("watch");
    assert_eq!(sub["subscribed"], true, "{sub}");
    let watch_id = sub["watch_id"].as_u64().expect("watch_id");
    assert!(watch_id >= 1, "{sub}");

    // 3. While the shell sits IDLE (no input sent!), a SECOND client commits
    //    writes and an action — the server pushes events that print LIVE!
    let client_b = |args: &[&str]| {
        let mut all = vec!["--connect".to_string(), connect.clone()];
        all.extend(args.iter().map(|s| (*s).to_string()));
        let (code, _, err) = run_cli(&all);
        assert_eq!(code, 0, "client B {:?}: {err}", args);
    };
    client_b(&[
        "create", "node", "n1", "of", "type", "project", "in", "graph", "pm", "set", "title",
        "RemoteP",
    ]);
    // The nodes by the references the kernel drew for them (DEC-77).
    let project = reference_of(&["--connect", connect.as_str()], "/pm/n1");
    let pushed_p = shell.recv_json_until("live pushed project event", |v| {
        v["event"] == "watch" && v["kind"] == "struct" && v["node"] == project
    });
    assert!(
        pushed_p.iter().all(|v| v["watch_id"] == watch_id),
        "all events belong to watch {watch_id}: {pushed_p:?}"
    );

    client_b(&[
        "create", "node", "n2", "of", "type", "task", "under", "/pm/n1", "in", "graph", "pm",
        "set", "title", "RemoteT",
    ]);
    let task = reference_of(&["--connect", connect.as_str()], "/pm/n1/n2");
    assert_ne!(task, project);
    client_b(&["fire", "start", "on", "/pm/n1/n2"]);
    let pushed_act = shell.recv_json_until("live pushed action event", |v| {
        v["event"] == "watch"
            && v["kind"] == "action"
            && v["node"] == task
            && v["transition"] == "start"
    });
    assert!(
        pushed_act
            .iter()
            .any(|v| { v["event"] == "watch" && v["kind"] == "state" && v["node"] == task }),
        "state event also pushed live: {pushed_act:?}"
    );

    // 4. `.watches` lists active watch 1.
    shell.send(".watches\n");
    let listed = shell.recv_json_until(".watches", |v| {
        v.get("watch_id").is_some() && v.get("event").is_none()
    });
    let wrow = listed.last().expect("row");
    assert_eq!(wrow["watch_id"], watch_id);

    // 5. Unsubscribe from watch 1; subsequent remote writes push NOTHING.
    shell.send(&format!(
        r#"end watch {watch_id}
"#
    ));
    let unsub = shell.recv_json_until("end watch", |v| v["unsubscribed"] == true);
    assert_eq!(unsub.last().expect("unsub")["watch_id"], watch_id);

    client_b(&["set", "node", "/pm/n1", "title", "SilentAfterUnsub"]);
    shell.assert_quiet(Duration::from_millis(200), "after watch unsub");

    // 6. Transaction spanning multiple lines in the shell.
    shell.send(
        r#"begin txn
"#,
    );
    assert_eq!(shell.recv_json("begin txn")["txn"], "open");
    shell.send(
        r#"create node n3 of type task under /pm/n1 in graph pm set title ShellTxn
"#,
    );
    drawn(&shell.recv_json("txn create-node"));
    shell.send(
        r#"set node /pm/n1/n3 amount 77
"#,
    );
    assert_eq!(shell.recv_json("txn set-attr")["set"], true);
    shell.send(
        r#"commit txn
"#,
    );
    let committed = shell.recv_json("commit txn");
    assert_eq!(committed["txn"], "committed", "{committed}");

    // 7. Error resilience + DEC-53 recovery inside an interactive shell:
    //    a failing command inside a txn prints on stderr, keeps shell open,
    //    `txn rollback` clears it, syntax error & unknown dot-command keep shell open.
    shell.send(
        r#"begin txn
"#,
    );
    assert_eq!(shell.recv_json("txn2 begin")["txn"], "open");
    shell.send(
        r#"fire nosuch_transition on /pm/n1/n3
"#,
    );
    shell.send(
        r#"rollback txn
"#,
    );
    assert_eq!(shell.recv_json("txn2 rollback")["txn"], "rolled_back");
    shell.send("set node /pm/n1/n3 title \"unterminated\n");
    shell.send(".nonexistent\n");
    shell.send(
        r#"read node /pm/n1/n3
"#,
    );
    let n2 = shell.recv_json("read-node 2 after errors");
    assert_eq!(n2["scalars"]["amount"], 77);
    assert_eq!(n2["scalars"]["title"], "ShellTxn");

    // 8. Cursor paged page by page inside the shell.
    shell.send(
        r#"append rows to /pm/n1/n2 in task_table rows ( ( log 10 ) , ( log 20 ) , ( log 30 ) , ( log 40 ) , ( log 50 ) )
"#,
    );
    let appended = shell.recv_json("append-rows");
    assert_eq!(appended["count"], 5);

    shell.send(
        r#"open cursor of column log
"#,
    );
    let cur_id = shell.recv_json("cursor open")["cursor"]
        .as_u64()
        .expect("cursor id");

    shell.send(&format!(
        r#"fetch cursor {cur_id} rows 2
"#
    ));
    let r0 = shell.recv_json("page 1 row 0");
    let r1 = shell.recv_json("page 1 row 1");
    assert_eq!(
        (r0["k"].as_u64(), r0["value"].as_i64()),
        (Some(0), Some(10))
    );
    assert_eq!(
        (r1["k"].as_u64(), r1["value"].as_i64()),
        (Some(1), Some(20))
    );

    shell.send(&format!(
        r#"fetch cursor {cur_id} rows 2
"#
    ));
    let r2 = shell.recv_json("page 2 row 0");
    let r3 = shell.recv_json("page 2 row 1");
    assert_eq!(
        (r2["k"].as_u64(), r2["value"].as_i64()),
        (Some(2), Some(30))
    );
    assert_eq!(
        (r3["k"].as_u64(), r3["value"].as_i64()),
        (Some(3), Some(40))
    );

    shell.send(&format!(
        r#"fetch cursor {cur_id} rows 2
"#
    ));
    let r4 = shell.recv_json("page 3 row 0");
    assert_eq!(
        (r4["k"].as_u64(), r4["value"].as_i64()),
        (Some(4), Some(50))
    );

    shell.send(&format!(
        r#"close cursor {cur_id}
"#
    ));
    assert_eq!(shell.recv_json("close cursor")["closed"], true);

    // 9. `.format` live toggle inside the shell.
    shell.send(".format text\n");
    assert!(shell.recv_line(".format text").contains("text"));
    shell.send(
        r#"read node /pm/n1
"#,
    );
    shell.send(".format json\n");
    let mut saw_title = false;
    loop {
        let l = shell.recv_line("text read-node + format json");
        if l.starts_with('{') {
            let fmt_back: Json = serde_json::from_str(&l).expect("format json");
            assert_eq!(fmt_back["format"], "json");
            break;
        }
        if l.contains("SilentAfterUnsub") {
            saw_title = true;
        }
    }
    assert!(saw_title, "switched to text output live");

    // 10. Clean exit via `.quit` while stdin is still open.
    shell.send(".quit\n");
    let (code, err) = shell.wait_exit(false);
    assert_eq!(code, 0, "clean .quit exit: {err}");
    assert!(
        err.contains("nosuch_transition"),
        "refusal logged to stderr: {err}"
    );
    assert!(
        err.contains("never closed"),
        "syntax error logged to stderr: {err}"
    );
    assert!(
        err.contains(".nonexistent"),
        "unknown dot-command logged: {err}"
    );

    drop(handle.shutdown().expect("shutdown"));
}

#[test]
fn shell_embedded_session_txn_cursor_live_watch_and_eof_exit() {
    let _g = alone();
    let base = scratch("embedded");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);

    let mut shell = ShellProc::spawn(&[
        "--dir".into(),
        host_dir.display().to_string(),
        "--profile".into(),
        "dev".into(),
        "--db".into(),
        KEY.into(),
        "--format".into(),
        "json".into(),
        "shell".into(),
    ]);

    // Live watch in embedded mode fires immediately after own writes.
    shell.send(
        r#"watch kinds struct , attr
"#,
    );
    let sub = shell.recv_json("embedded watch sub");
    assert_eq!(sub["subscribed"], true);
    let wid = sub["watch_id"].as_u64().expect("wid");

    shell.send(
        r#"create node n4 of type project in graph pm set title EmbRoot
"#,
    );
    let n4 = drawn(&shell.recv_json("embedded create-node"));
    let evs = shell.recv_json_until("embedded watch struct event", |v| {
        v["event"] == "watch" && v["watch_id"] == wid && v["kind"] == "struct" && v["node"] == n4
    });
    let create_lsn = evs
        .last()
        .and_then(|v| v["lsn"].as_u64())
        .expect("create lsn");

    // A second write must advance cursor_lsn and NOT re-emit the earlier struct event.
    shell.send(&format!(
        r#"set node {} title EmbRoot2
"#,
        n4
    ));
    let after_set = shell.recv_json_until("embedded second write attr event", |v| {
        v["event"] == "watch"
            && v["watch_id"] == wid
            && v["kind"] == "attr"
            && v["node"] == n4
            && v["lsn"].as_u64().is_some_and(|l| l > create_lsn)
    });
    assert!(
        !after_set
            .iter()
            .any(|v| v["event"] == "watch" && v["kind"] == "struct"),
        "cursor_lsn advanced so earlier struct event is not re-emitted: {after_set:?}"
    );

    shell.send(&format!(
        r#"end watch {wid}
"#
    ));
    let unsub = shell.recv_json_until("embedded watch unsub", |v| v["unsubscribed"] == true);
    assert_eq!(unsub.last().expect("unsub")["watch_id"], wid);

    // Multi-line txn + cursor pagination in embedded shell.
    shell.send(
        r#"begin txn
"#,
    );
    assert_eq!(shell.recv_json("emb txn begin")["txn"], "open");
    shell.send(
        r#"create node n5 of type task under /pm/n4 in graph pm set title EmbTask
"#,
    );
    let n5 = drawn(&shell.recv_json("emb txn node"));
    assert_ne!(n5, n4);
    shell.send(
        r#"append cells to /pm/n4/n5 log values ( 100 , 200 , 300 )
"#,
    );
    assert_eq!(shell.recv_json("emb append-cells")["set"], true);
    shell.send(
        r#"commit txn
"#,
    );
    assert_eq!(shell.recv_json("emb txn commit")["txn"], "committed");

    shell.send(
        r#"open cursor of column log
"#,
    );
    let cid = shell.recv_json("emb cursor open")["cursor"]
        .as_u64()
        .expect("cid");
    shell.send(&format!(
        r#"fetch cursor {cid} rows 2
"#
    ));
    assert_eq!(shell.recv_json("emb page 1 row 0")["value"], 100);
    assert_eq!(shell.recv_json("emb page 1 row 1")["value"], 200);
    shell.send(&format!(
        r#"fetch cursor {cid} rows 2
"#
    ));
    assert_eq!(shell.recv_json("emb page 2 row 0")["value"], 300);
    shell.send(&format!(
        r#"close cursor {cid}
"#
    ));
    assert_eq!(shell.recv_json("emb cursor close")["closed"], true);

    // Refusal keeps embedded shell open; unknown watch unsub & `database list` keep it open;
    // `watch sub --since 0` delivers backlog immediately; EOF exits cleanly.
    shell.send(
        r#"delete node {R_MISSING}
"#,
    );
    shell.send(
        r#"end watch 999
"#,
    );
    shell.send(
        r#"list databases
"#,
    );
    shell.send(
        r#"watch since 0 kinds struct
"#,
    );
    let sub2 = shell.recv_json("embedded backlog watch sub");
    assert_eq!(sub2["subscribed"], true);
    let wid2 = sub2["watch_id"].as_u64().expect("wid2");
    let backlog = shell.recv_json_until("embedded backlog event", |v| {
        v["event"] == "watch" && v["watch_id"] == wid2 && v["kind"] == "struct" && v["node"] == n5
    });
    assert!(
        backlog.iter().any(|v| v["node"] == n4),
        "backlog includes the earlier root too: {backlog:?}"
    );
    shell.send("status\n");
    let st = shell.recv_json("emb status after refusal");
    assert_eq!(st["key"], KEY);

    let (code, err) = shell.wait_exit(true);
    assert_eq!(code, 0, "clean EOF exit: {err}");
    assert!(err.contains("NOT_FOUND"), "refusal on stderr: {err}");
    assert!(err.contains("unknown watch 999"), "unknown watch: {err}");
    assert!(
        err.contains("Host registry"),
        "embedded database guard: {err}"
    );

    // Verify persistence after embedded shell exited.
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
        "/pm/n4/n5".into(),
    ]);
    assert_eq!(code, 0, "{err}");
    let n1: Json = serde_json::from_str(out.trim()).expect("json");
    assert_eq!(n1["scalars"]["title"], "EmbTask");
}

#[test]
fn shell_client_answers_keepalive_while_idle_and_exits_on_server_shutdown() {
    let _g = alone();
    let base = scratch("keepalive");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);

    let sock = base.path().join("ka.sock");
    // Short keepalive: server sends PING every 120 ms, disconnects after 2 misses (~240 ms).
    let handle = serve_peer(&host_dir.join(KEY), &sock, 120, 2);
    let connect = format!("host={} dbname={KEY}", sock.display());

    let mut shell = ShellProc::spawn(&[
        "--connect".into(),
        connect,
        "--format".into(),
        "json".into(),
        "shell".into(),
    ]);

    shell.send("status\n");
    assert_eq!(shell.recv_json("initial status")["key"], KEY);

    // Sit completely idle for 600 ms (> 2× keepalive timeout); shell MUST answer PINGs.
    thread::sleep(Duration::from_millis(600));
    shell.send("status\n");
    assert_eq!(shell.recv_json("status after idle keepalive")["key"], KEY);

    // Shut down the server while the shell is open and stdin stays open:
    // shell MUST detect the closed connection and exit 3 immediately.
    drop(handle.shutdown().expect("shutdown"));
    let (code, err) = shell.wait_exit(false);
    assert_eq!(code, 3, "server disconnect exits 3: {err}");
    assert!(
        err.contains("ended the stream"),
        "disconnect reason reported: {err}"
    );
}

#[test]
fn shell_text_live_watch_and_mode_guards() {
    let _g = alone();
    let base = scratch("text");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);

    let sock = base.path().join("text.sock");
    let handle = serve_peer(&host_dir.join(KEY), &sock, 500, 3);
    let connect = format!("host={} dbname={KEY}", sock.display());

    // Guard: a subscription's words are refused outside a shell (one-shot exit 2).
    let (code, _, err) = run_cli(&[
        "--connect".into(),
        connect.clone(),
        "list".into(),
        "watches".into(),
    ]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("shell"), "{err}");

    // Guard: `shell` takes no positional arguments.
    let (code, _, err) = run_cli(&[
        "--connect".into(),
        connect.clone(),
        "shell".into(),
        "extra".into(),
    ]);
    assert_eq!(code, 2, "{err}");

    // Text-mode live watch prints compact single-line `[watch <id>] ...` on push.
    let mut shell = ShellProc::spawn(&[
        "--connect".into(),
        connect.clone(),
        "--format".into(),
        "text".into(),
        "shell".into(),
    ]);
    shell.send(
        r#"watch kinds struct
"#,
    );
    let mut saw_sub = false;
    for _ in 0..4 {
        let line = shell.recv_line("text watch sub");
        if line.contains("subscribed") && line.contains("true") {
            saw_sub = true;
            break;
        }
    }
    assert!(saw_sub);

    let (code, out, err) = run_cli(&[
        "--connect".into(),
        connect,
        "--format".into(),
        "json".into(),
        "create".into(),
        "node".into(),
        "n6".into(),
        "of".into(),
        "type".into(),
        "project".into(),
        "in".into(),
        "graph".into(),
        "pm".into(),
        "set".into(),
        "title".into(),
        "TextPush".into(),
    ]);
    assert_eq!(code, 0, "{err}");
    let pushed = drawn(&serde_json::from_str::<Json>(out.trim()).expect("json"));

    let event_line = shell.recv_line("text pushed event");
    assert!(
        event_line.starts_with("[watch 1]")
            && event_line.contains("kind=struct")
            && event_line.contains(&format!("node={pushed}")),
        "compact text watch line: {event_line:?}"
    );

    // Text-mode cursor exhaustion note `(end of cursor)` when 0 rows remain.
    shell.send(
        r#"open cursor of column title
"#,
    );
    let open_line = shell.recv_line("text cursor open");
    assert!(open_line.contains("cursor"), "{open_line}");
    let cid: u64 = open_line
        .split_whitespace()
        .last()
        .expect("id")
        .parse()
        .expect("u64");
    shell.send(&format!(
        r#"fetch cursor {cid} rows 10
"#
    ));
    let _hdr = shell.recv_line("cursor hdr");
    let _row = shell.recv_line("cursor row");
    shell.send(&format!(
        r#"fetch cursor {cid} rows 10
"#
    ));
    assert_eq!(shell.recv_line("cursor end note"), "(end of cursor)");
    shell.send(&format!(
        r#"close cursor {cid}
"#
    ));
    let _ = shell.recv_line("close 1");
    let _ = shell.recv_line("close 2");

    // `schema apply -` inside shell is refused cleanly and keeps the shell open.
    shell.send(
        r#"apply schema -
"#,
    );
    shell.send("status\n");
    let st_line = shell.recv_line("status after schema - refusal");
    assert!(
        st_line.contains("database") || st_line.contains(KEY),
        "{st_line}"
    );

    shell.send(".exit\n");
    let (code, err) = shell.wait_exit(false);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("stdin"), "schema - refusal on stderr: {err}");

    drop(handle.shutdown().expect("shutdown"));
}

// ---- on a terminal (TASKS.md T-427) ------------------------------------------

const PROMPT: &str = "icelatte(pm)> ";

/// The shell's arguments on an embedded database, in one output format.
fn shell_args(host_dir: &Path, format: &str, extra: &[&str]) -> Vec<String> {
    let mut args: Vec<String> = extra.iter().map(|word| (*word).to_string()).collect();
    args.extend([
        "--dir".to_string(),
        host_dir.display().to_string(),
        "--profile".to_string(),
        "dev".to_string(),
        "--db".to_string(),
        KEY.to_string(),
        "--format".to_string(),
        format.to_string(),
        "shell".to_string(),
    ]);
    args
}

/// The shell on a test's terminal: its three streams are the terminal's
/// slave side. With `colour` the launch says the terminal may show colour;
/// without, `NO_COLOR` refuses it — whatever the run's environment holds.
struct TtyShell {
    pty: Pty,
    child: Option<evidence::Spawned>,
}

/// The columns of a terminal a test types a node's reference on: a line
/// with one is longer than a terminal of 80 columns holds.
const WIDE_COLUMNS: usize = 160;

impl TtyShell {
    fn spawn(args: &[String], env: &[(&str, &str)], colour: bool) -> Self {
        let (pty, slave) = Pty::open().expect("a terminal");
        Self::spawn_on(pty, slave, args, env, colour)
    }

    /// The shell on a terminal wide enough for a line that names a node.
    fn spawn_wide(args: &[String], env: &[(&str, &str)], colour: bool) -> Self {
        let (pty, slave) = Pty::open_with(WIDE_COLUMNS, 24).expect("a wide terminal");
        Self::spawn_on(pty, slave, args, env, colour)
    }

    fn spawn_on(
        pty: Pty,
        slave: std::os::fd::OwnedFd,
        args: &[String],
        env: &[(&str, &str)],
        colour: bool,
    ) -> Self {
        let mut argv = vec![env!("CARGO_BIN_EXE_icelatte-cli").to_string()];
        argv.extend_from_slice(args);
        let child = evidence::start(&argv, |cmd: &mut Command| {
            let opened = slave.try_clone().expect("the terminal again");
            let command = cmd
                .stdin(Stdio::from(opened))
                .stdout(Stdio::from(slave.try_clone().expect("the terminal again")))
                .stderr(Stdio::from(slave))
                .envs(env.iter().map(|(key, value)| (*key, *value)));
            if colour {
                command.env_remove("NO_COLOR")
            } else {
                command.env("NO_COLOR", "1")
            }
            .spawn()
        })
        .expect("spawn the shell on a terminal");
        Self {
            pty,
            child: Some(child),
        }
    }

    /// The signal a terminal sends its session — the one of a resize.
    fn signal(&self, signal: libc::c_int) {
        if let Some(child) = &self.child {
            // SAFETY: `kill` takes a process id and a signal number.
            let _ = unsafe { libc::kill(child.id() as libc::c_int, signal) };
        }
    }

    /// Leave by `.quit`; the exit code. The terminal's transcript — every
    /// line that ended — is what the recorder keeps for this launch.
    fn quit(self) -> i32 {
        self.pty.type_text(".quit");
        self.pty.press(pty::ENTER);
        self.end()
    }

    fn end(mut self) -> i32 {
        let mut child = self.child.take().expect("the shell");
        let by = Instant::now() + STEP_TIMEOUT;
        let status = loop {
            if let Some(status) = child.try_wait().expect("ask the shell") {
                break status;
            }
            if Instant::now() >= by {
                let screen = self.pty.screen();
                let _ = child.kill();
                let _ = child.wait();
                panic!("the shell did not end; the screen:\n{screen}");
            }
            thread::sleep(Duration::from_millis(10));
        };
        self.pty.settle();
        let transcript = self.pty.transcript();
        assert_eq!(
            child.settle_both(Some(status), &[], transcript.as_bytes()),
            evidence::handed(&[], transcript.as_bytes()),
            "the recorder kept the terminal's transcript"
        );
        status.code().unwrap_or(-1)
    }
}

impl Drop for TtyShell {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[test]
fn on_a_terminal_the_shell_edits_the_line_and_keeps_what_was_entered() {
    let _g = alone();
    let base = scratch("tty-edit");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);
    let state = base.path().join("state");
    let state_s = state.display().to_string();
    let history = state.join("icelatte/shell_history");
    let args = shell_args(&host_dir, "json", &[]);
    assert!(!history.exists(), "no history before the first session");

    let shell = TtyShell::spawn(&args, &[("XDG_STATE_HOME", state_s.as_str())], false);
    shell.pty.expect(PROMPT);
    shell.pty.type_text("sts");
    shell.pty.expect("icelatte(pm)> sts");
    // Where the cursor is drawn: after the last character, then one left.
    shell.pty.settle();
    assert_eq!(shell.pty.column(), 17, "the cursor after `sts`");
    shell.pty.press(LEFT);
    shell.pty.settle();
    assert_eq!(
        shell.pty.column(),
        16,
        "one character left, between `s` and `s`"
    );
    shell.pty.press(RIGHT);
    shell.pty.settle();
    assert_eq!(shell.pty.column(), 17, "and back");
    // A left, then three characters in the middle: `status`.
    shell.pty.press(&format!("{LEFT}atu{END}"));
    shell.pty.expect("icelatte(pm)> status");
    // The start, the character under the cursor deleted, one typed in its place.
    shell.pty.press(&format!("{HOME}{DELETE}"));
    shell.pty.expect("icelatte(pm)> tatus");
    shell.pty.type_text("s");
    shell.pty.expect("icelatte(pm)> status");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("\"key\":\"pm\"");
    shell.pty.expect(PROMPT);
    // Ctrl-A, a right, a delete; Ctrl-W the word before the cursor; Ctrl-U.
    shell.pty.type_text("xx status");
    shell
        .pty
        .press(&format!("{}{RIGHT}{DELETE}", pty::control('a')));
    shell.pty.expect("icelatte(pm)> x status");
    shell.pty.press(&format!("{}{}", pty::control('w'), END));
    shell.pty.expect("icelatte(pm)> status");
    shell.pty.press(&pty::control('u'));
    shell.pty.expect(PROMPT);
    // A backspace in the middle, then the rest of the line killed.
    shell.pty.type_text("in the middle");
    shell.pty.press(HOME);
    shell.pty.press(&RIGHT.repeat(7));
    shell.pty.press(BACKSPACE);
    shell.pty.expect("icelatte(pm)> in themiddle");
    shell.pty.press(&pty::control('k'));
    shell.pty.expect("icelatte(pm)> in the");
    shell.pty.press(&pty::control('u'));
    // The history: the line entered before, recalled by the arrow and run.
    let ran = |shell: &TtyShell| {
        shell
            .pty
            .lines()
            .iter()
            .filter(|line| line.contains("\"database_id\":1,"))
            .count()
    };
    let before = ran(&shell);
    shell.pty.press(UP);
    shell.pty.expect("icelatte(pm)> status");
    shell.pty.press(pty::ENTER);
    shell.pty.settle();
    assert_eq!(ran(&shell), before + 1, "the recalled line ran once more");
    shell.pty.expect(PROMPT);

    assert_eq!(shell.quit(), 0, "left by .quit");
    assert_eq!(
        std::fs::read_to_string(&history).expect("the history file"),
        "status\n"
    );

    // The next session recalls it from the file; Ctrl-C drops the line, Ctrl-D leaves.
    let shell = TtyShell::spawn(&args, &[("XDG_STATE_HOME", state_s.as_str())], false);
    shell.pty.expect(PROMPT);
    shell.pty.press(UP);
    shell.pty.expect("icelatte(pm)> status");
    shell.pty.press(&pty::control('c'));
    shell.pty.expect_line("^C");
    shell.pty.expect(PROMPT);
    shell.pty.press(&pty::control('l'));
    shell.pty.expect(PROMPT);
    shell.pty.press(&pty::control('d'));
    assert_eq!(shell.end(), 0, "Ctrl-D on an empty line leaves");
    assert_eq!(
        std::fs::read_to_string(&history).expect("the history file"),
        "status\n",
        "a dropped line is not history"
    );

    // Without XDG_STATE_HOME the history lives under HOME.
    let home = base.path().join("home");
    let shell = TtyShell::spawn(
        &args,
        &[("HOME", home.display().to_string().as_str())],
        false,
    );
    shell.pty.expect(PROMPT);
    shell.pty.type_text("status");
    shell.pty.press(pty::ENTER);
    shell.pty.settle();
    assert_eq!(shell.quit(), 0);
    assert_eq!(
        std::fs::read_to_string(home.join(".local/state/icelatte/shell_history"))
            .expect("the history under HOME"),
        "status\n"
    );
}

/// T-430.13 (the third audit's human gate, H2): Down walks the history toward
/// the newer entry and gives the draft back at the newest. The audit's probe,
/// replayed: seven entries, Up five times, then Down — each press a newer
/// entry, and the draft at the end; never the older entry, never a cleared
/// line in the middle of the walk.
#[test]
fn on_a_terminal_the_history_walks_forward_and_the_draft_comes_back() {
    let _g = alone();
    let base = scratch("tty-history-forward");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);
    let state = base.path().join("state");
    let history = state.join("icelatte/shell_history");
    std::fs::create_dir_all(history.parent().expect("the state's directory")).expect("mkdir");
    // The audit's ground truth, oldest first.
    std::fs::write(
        &history,
        r#"status
list bundles
plan schema /tmp/schema.txt
status fd fgdfg
help
--help
status --help
"#,
    )
    .expect("the history file");
    let args = shell_args(&host_dir, "json", &[]);
    let shell = TtyShell::spawn(
        &args,
        &[("XDG_STATE_HOME", state.display().to_string().as_str())],
        false,
    );
    shell.pty.expect(PROMPT);
    let row = |shell: &TtyShell| {
        shell.pty.settle();
        shell.pty.row()
    };

    // Down at a fresh prompt clears nothing that was typed.
    shell.pty.type_text("dra");
    shell.pty.expect("icelatte(pm)> dra");
    let before = row(&shell);
    shell.pty.press(DOWN);
    assert_eq!(row(&shell), before, "Down with nothing being viewed");

    // Up five times: the newest five, newest first.
    for shown in [
        "icelatte(pm)> status --help",
        "icelatte(pm)> --help",
        "icelatte(pm)> help",
        "icelatte(pm)> status fd fgdfg",
        "icelatte(pm)> plan schema /tmp/schema.txt",
    ] {
        shell.pty.press(UP);
        assert_eq!(row(&shell), shown, "Up");
    }
    // Down five times: back toward the newer — the audit's table, corrected —
    // and the draft at the end.
    for shown in [
        "icelatte(pm)> status fd fgdfg",
        "icelatte(pm)> help",
        "icelatte(pm)> --help",
        "icelatte(pm)> status --help",
        "icelatte(pm)> dra",
    ] {
        shell.pty.press(DOWN);
        assert_eq!(row(&shell), shown, "Down");
    }
    // Past the newest, Down changes nothing; Up is the newest again.
    let before = row(&shell);
    shell.pty.press(DOWN);
    assert_eq!(row(&shell), before, "past the newest");
    shell.pty.press(UP);
    assert_eq!(
        row(&shell),
        "icelatte(pm)> status --help",
        "the newest again"
    );

    // Left by the draft, which is not history.
    shell.pty.press(&pty::control('c'));
    shell.pty.expect_line("^C");
    shell.pty.expect(PROMPT);
    shell.pty.press(&pty::control('d'));
    assert_eq!(shell.end(), 0, "Ctrl-D on an empty line leaves");
    assert_eq!(
        std::fs::read_to_string(&history).expect("the history file"),
        r#"status
list bundles
plan schema /tmp/schema.txt
status fd fgdfg
help
--help
status --help
"#,
        "a walk writes nothing to the history"
    );
}

/// T-430.14 (the presentation design, W3): the shell reads the width before
/// each answer — on the test's terminal of 80 columns the quickstart's plan
/// is cards: no header, each op with what it uses, nothing of the old
/// wrapped-by-the-terminal table.
#[test]
fn on_a_terminal_the_shell_lays_the_plan_out_for_its_width() {
    let _g = alone();
    let base = scratch("tty-plan-cards");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);
    let schema = host_dir.parent().expect("parent").join("plan.lschema");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the workspace");
    std::fs::copy(root.join("examples/quickstart/schema.txt"), &schema)
        .expect("the quickstart's schema");
    let args = shell_args(&host_dir, "text", &[]);
    let shell = TtyShell::spawn(&args, &[], false);
    shell.pty.expect(PROMPT);
    shell
        .pty
        .type_text(&format!("plan schema {}", schema.display()));
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("accepted");
    shell.pty.settle();
    let screen = shell.pty.screen();
    assert!(
        !screen.lines().any(|line| line.starts_with("op  what")),
        "no header in cards:\n{screen}"
    );
    assert!(
        screen
            .lines()
            .any(|line| line.trim_start().starts_with("uses: ")),
        "an op says what it uses:\n{screen}"
    );
    shell.pty.expect(PROMPT);
    assert_eq!(shell.quit(), 0, "left by .quit");
}

/// T-430.14.1 (W3 of the presentation design): a resize reaches the editor —
/// the line being edited is drawn again at the new width, whole, and the next
/// answer is laid out for it; a hundred resizes of an idle line write nothing
/// but the prompt; a resize while an answer is being written leaves it whole.
#[test]
fn on_a_terminal_the_line_is_drawn_again_at_the_new_width() {
    let _g = alone();
    let base = scratch("tty-resize");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the workspace");
    let short = host_dir.parent().expect("parent").join("short.lschema");
    let quickstart =
        std::fs::read_to_string(root.join("examples/quickstart/schema.txt")).expect("the schema");
    let two: Vec<&str> = quickstart
        .lines()
        .filter(|line| !line.starts_with('#'))
        .take(2)
        .collect();
    std::fs::write(&short, two.join("\n")).expect("a short schema");
    let state = base.path().join("state");
    let history = state.join("icelatte/shell_history");
    let args = shell_args(&host_dir, "text", &[]);
    let shell = TtyShell::spawn(
        &args,
        &[("XDG_STATE_HOME", state.display().to_string().as_str())],
        false,
    );
    shell.pty.expect(PROMPT);

    // A hundred resizes of an empty line: the prompt alone stays on the screen.
    // A test's terminal has no controlling session to tell: the signal of a
    // resize is sent as the kernel sends it.
    for _ in 0..100 {
        shell.pty.resize(60, 24);
        shell.signal(libc::SIGWINCH);
        shell.pty.resize(80, 24);
        shell.signal(libc::SIGWINCH);
    }
    shell.pty.settle();
    let screen = shell.pty.screen();
    assert_eq!(
        screen.matches("icelatte(pm)>").count(),
        1,
        "an idle line is one prompt after a hundred resizes:\n{screen}"
    );

    // A line of 90 characters, then a resize: the text is whole and editing
    // continues — a word at the start and one at the end, and the line as it
    // was submitted is the line in the history file.
    // The resize alone makes the tool draw the line again — before any key:
    // what it writes after the resize is one erasure, the prompt and the text.
    shell.pty.type_text(&"x".repeat(90));
    shell.pty.settle();
    let before = shell.pty.written();
    shell.pty.resize(40, 24);
    shell.signal(libc::SIGWINCH);
    shell.pty.settle();
    let written = shell.pty.written();
    assert!(
        written > before,
        "a resize draws the line again before any key"
    );
    let again = &shell.pty.raw()[before as usize..];
    assert_eq!(
        (
            again.matches("\x1b[J").count(),
            again.matches("icelatte(pm)>").count()
        ),
        (1, 1),
        "one erasure and one drawing:\n{again:?}"
    );
    assert_eq!(
        again.chars().filter(|c| *c == 'x').count(),
        90,
        "the whole line, once:\n{again:?}"
    );
    shell.pty.press(&pty::control('a'));
    shell.pty.type_text("BEGIN");
    shell.pty.press(&pty::control('e'));
    shell.pty.type_text("END");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("unknown command");
    shell.pty.expect(PROMPT);
    let history = std::fs::read_to_string(&history).expect("the history file");
    assert_eq!(
        history.trim_end(),
        format!("BEGIN{}END", "x".repeat(90)),
        "the line survived the resize, with the edits at its start and its end"
    );

    // The next answer is laid out for the new width: the short plan was rows
    // at 80 and is cards at 40.
    shell.pty.resize(80, 24);
    shell.pty.settle();
    shell
        .pty
        .type_text(&format!("plan schema {}", short.display()));
    shell.pty.press(pty::ENTER);
    shell.pty.settle();
    let screen = shell.pty.screen();
    assert!(
        screen.lines().any(|line| line.starts_with("op  what")),
        "at 80 the short plan is the table:\n{screen}"
    );
    shell.pty.expect(PROMPT);
    shell.pty.resize(40, 24);
    shell.signal(libc::SIGWINCH);
    shell.pty.settle();
    shell.pty.press(UP);
    shell.pty.expect_line("plan schema");
    shell.pty.press(pty::ENTER);
    shell.pty.settle();
    let screen = shell.pty.screen();
    // The screen keeps the first answer above: one header from it, none from
    // the second — and the net effect said twice.
    let headers = screen
        .lines()
        .filter(|line| line.starts_with("op  what"))
        .count();
    let nets = screen
        .lines()
        .filter(|line| line.trim_start().starts_with("net effect:"))
        .count();
    assert_eq!((headers, nets), (1, 2), "and at 40 it is cards:\n{screen}");
    shell.pty.expect(PROMPT);
    assert_eq!(shell.quit(), 0, "left by .quit");
}

/// T-430.15 (the third audit's human gate, H3 and H4-a/b/c/e/f): in a session
/// help is a word and every refusal speaks of the session. The audit's probes,
/// replayed: `help`, `?`, `-h`, `--help` and `.help` print the session's list;
/// `help <command>`, `<command> --help` and `.help <command>` print the usage
/// of one command; `exit` and `quit` leave; an unknown command names the
/// nearest; a line that begins with a dash is refused as a flag of the
/// one-shot tool; the verbs that stay on the Host's files say where they run;
/// and no refusal carries the one-shot's phrases. A scan of the sources holds
/// the last for every refusal a session can print.
#[test]
fn in_the_shell_help_is_a_word_and_the_refusals_speak_of_the_session() {
    let _g = alone();
    let base = scratch("session-words");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);
    let mut args = shell_args(&host_dir, "text", &[]);
    args.pop();
    args.push("shell".into());
    let mut shell = ShellProc::spawn(&args);
    // What the session wrote before `status` answered: a command's own answer.
    fn answer(shell: &mut ShellProc) -> String {
        shell.send("status\n");
        let mut shown = String::new();
        loop {
            let line = shell.recv_line("a line of the answer");
            if line.starts_with("key") {
                return shown;
            }
            shown.push_str(&line);
            shown.push('\n');
        }
    }

    // The session's list, by every road.
    for word in ["help", "?", "-h", "--help", ".help"] {
        shell.send(&format!("{word}\n"));
        let shown = answer(&mut shell);
        assert!(
            shown.contains("THE SESSION")
                && shown.contains("exit | quit")
                && shown.contains("help <command>")
                && shown.contains("SHELL COMMANDS"),
            "`{word}` prints the session's list: {shown}"
        );
    }
    // The usage of one command, by every road — and the same lines.
    let mut roads = Vec::new();
    for word in ["help status", "status --help", ".help status"] {
        shell.send(&format!("{word}\n"));
        roads.push(answer(&mut shell));
    }
    assert!(
        roads[0].contains("status — the open database's live facts"),
        "{roads:?}"
    );
    assert_eq!(roads[0], roads[1], "`status --help` is `help status`");
    assert_eq!(roads[0], roads[2], "and `.help status`");
    shell.send("help begin txn\n");
    let shown = answer(&mut shell);
    assert!(
        shown.contains("begin txn — open the session's explicit transaction"),
        "{shown}"
    );

    // The refusals, as the audit met them.
    for probe in [
        "foobar",
        "STATUS",
        "statu",
        "hlep",
        "--version",
        "--config x.toml",
        "-x",
        "script",
        "shell",
        "list users",
        "create user probe-user",
        "export audit from /tmp/a.log to /tmp/audit.txt",
        "help nothere",
        ".help a b",
        "help status extra",
    ] {
        shell.send(&format!("{probe}\n"));
    }
    shell.send(".quit\n");
    let (code, stderr) = shell.wait_exit(false);
    assert_eq!(code, 0, "left by .quit");
    for needle in [
        "unknown command `foobar` in the session; no command is near it — `.help` lists the commands",
        "unknown command `STATUS` in the session; the nearest is `status`",
        "unknown command `statu` in the session; the nearest is `status`",
        "unknown command `hlep` in the session; the nearest is `help`",
        "the session takes no flags before a command: `--version` is a flag of the one-shot tool",
        "the session takes no flags before a command: `--config` is a flag of the one-shot tool",
        "the session takes no flags before a command: `-x` is a flag of the one-shot tool",
        "`script` and `shell` start a session of `icelatte-cli` at the Host's prompt — this is one",
        "`create user` works on the Host's files: it is a one-shot command run on the Host",
        "`export audit` works on the Host's files: it is a one-shot command run on the Host",
        "unknown command `nothere`",
        "unknown command `a b`",
        "unknown command `status extra`",
    ] {
        assert!(
            stderr.contains(needle),
            "the refusal says {needle:?}:\n{stderr}"
        );
    }
    for banned in [
        "try --help",
        "global flags come before",
        "takes no argument",
        "`script` / `shell`",
    ] {
        assert!(
            !stderr.contains(banned),
            "a session never says {banned:?}:\n{stderr}"
        );
    }

    // `exit` and `quit` are words of the session: they leave, with 0.
    for word in ["exit", "quit"] {
        let mut shell = ShellProc::spawn(&args);
        shell.send(&format!("{word}\n"));
        let (code, _) = shell.wait_exit(false);
        assert_eq!(code, 0, "`{word}` leaves the session");
    }

    // The one-shot and a script: `<command> --help` is the usage there too.
    let (code, shown, err) = run_cli(&[
        "--dir".into(),
        host_dir.display().to_string(),
        "--profile".into(),
        "dev".into(),
        "--db".into(),
        KEY.into(),
        "status".into(),
        "--help".into(),
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(
        shown.contains("status — the open database's live facts"),
        "{shown}"
    );

    // Every refusal a session can print: the sources carry none of the
    // one-shot's phrases for it.
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut sources = String::new();
    for name in [
        "shell.rs",
        "command.rs",
        "read.rs",
        "write.rs",
        "ops.rs",
        "lineedit.rs",
    ] {
        sources.push_str(&std::fs::read_to_string(src.join(name)).expect("a source"));
    }
    assert!(
        !sources.contains("try --help"),
        "no refusal points a session at --help"
    );
}

#[test]
fn on_a_terminal_tab_completes_verbs_dot_commands_and_the_live_catalog() {
    let _g = alone();
    let base = scratch("tty-complete");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);
    let shell = TtyShell::spawn_wide(&shell_args(&host_dir, "json", &[]), &[], false);
    shell.pty.expect(PROMPT);

    // A verb's first word, then its noun where it has one, then the words
    // the table introduces its slots by, then a value by its slot (SPEC-02
    // §12.67: completion comes from the grammar).
    shell.pty.type_text("cre");
    shell.pty.press(TAB);
    shell.pty.expect("icelatte(pm)> create ");
    shell.pty.press(TAB);
    shell.pty.expect_line("database  node  user");
    shell.pty.type_text("n");
    shell.pty.press(TAB);
    shell.pty.expect("icelatte(pm)> create node ");
    shell.pty.type_text("alpha ");
    shell.pty.press(TAB);
    shell.pty.expect("icelatte(pm)> create node alpha of ");
    shell.pty.press(TAB);
    shell.pty.expect("icelatte(pm)> create node alpha of type ");
    // Two node types: listed above the line, which does not move.
    shell.pty.press(TAB);
    shell.pty.expect_line("project  task");
    shell.pty.expect("icelatte(pm)> create node alpha of type ");
    shell.pty.type_text("proj");
    shell.pty.press(TAB);
    shell
        .pty
        .expect("icelatte(pm)> create node alpha of type project ");
    // What may come next: the introducers of the slots not given; then the
    // graph's key out of the catalog — a root is made `in graph <graph>`.
    shell.pty.press(TAB);
    shell.pty.expect_line("in  set  under  with");
    shell.pty.type_text("in");
    shell.pty.press(TAB);
    shell
        .pty
        .expect("icelatte(pm)> create node alpha of type project in ");
    shell.pty.press(TAB);
    shell
        .pty
        .expect("icelatte(pm)> create node alpha of type project in graph ");
    shell.pty.press(TAB);
    shell
        .pty
        .expect("icelatte(pm)> create node alpha of type project in graph pm ");
    // The cells: an attribute's key out of the catalog.
    shell.pty.type_text("set ");
    shell.pty.press(TAB);
    shell.pty.expect_line("amount  log  title");
    shell.pty.type_text("ti");
    shell.pty.press(TAB);
    shell
        .pty
        .expect("icelatte(pm)> create node alpha of type project in graph pm set title ");
    shell.pty.type_text("FromTab");
    shell.pty.press(pty::ENTER);
    shell.pty.settle();
    // The reply names the node by the reference the kernel drew for it; the
    // lines that follow name it so (SPEC-02 §12.64).
    let node = node_in(
        &shell
            .pty
            .lines()
            .iter()
            .find(|line| line.contains("\"node\":\""))
            .expect("the creation's answer")
            .clone(),
    );

    // Two attribute sets after the word that takes one: listed, then one of them.
    shell.pty.expect(PROMPT);
    shell.pty.type_text("append");
    shell.pty.press(TAB);
    shell.pty.expect("icelatte(pm)> append ");
    shell.pty.press(TAB);
    shell.pty.expect_line("cells  rows");
    shell.pty.type_text("r");
    shell.pty.press(TAB);
    shell.pty.expect("icelatte(pm)> append rows ");
    shell.pty.press(TAB);
    shell.pty.expect("icelatte(pm)> append rows to ");
    shell.pty.type_text(&format!("{node} "));
    shell.pty.press(TAB);
    shell
        .pty
        .expect(&format!("icelatte(pm)> append rows to {node} in "));
    shell.pty.press(TAB);
    shell.pty.expect_line("meta  task_table");
    shell
        .pty
        .expect(&format!("icelatte(pm)> append rows to {node} in "));
    shell.pty.type_text("task");
    shell.pty.press(TAB);
    shell.pty.expect(&format!(
        "icelatte(pm)> append rows to {node} in task_table "
    ));
    shell.pty.press(&pty::control('u'));

    // A transition, from the catalog, after its verb; then its node.
    shell.pty.expect(PROMPT);
    shell.pty.type_text("fire ");
    shell.pty.press(TAB);
    shell.pty.expect_line("fail  finish  start");
    shell.pty.type_text("sta");
    shell.pty.press(TAB);
    shell.pty.expect("icelatte(pm)> fire start ");
    shell.pty.press(TAB);
    shell.pty.expect("icelatte(pm)> fire start on ");
    shell.pty.type_text(&node);
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("\"to\":\"running\"");

    // A list of kinds, value by value.
    shell.pty.expect(PROMPT);
    shell.pty.type_text("watch kinds s");
    shell.pty.press(TAB);
    shell.pty.expect_line("state  struct");
    // What matches is offered, and the line takes the part they share.
    shell.pty.expect("icelatte(pm)> watch kinds st");
    shell.pty.type_text("ate,ac");
    shell.pty.press(TAB);
    shell.pty.expect("icelatte(pm)> watch kinds state,action ");
    shell.pty.press(BACKSPACE);
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("\"subscribed\":true");

    // The dot-commands; one that matches nothing rings, and changes nothing.
    shell.pty.expect(PROMPT);
    shell.pty.type_text(".zz");
    shell.pty.press(TAB);
    shell.pty.expect("icelatte(pm)> .zz");
    shell.pty.press(&pty::control('u'));
    shell.pty.type_text(".tim");
    shell.pty.press(TAB);
    shell.pty.expect("icelatte(pm)> .timing ");
    shell.pty.type_text("on");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("\"timing\":true");
    assert_eq!(shell.quit(), 0);
}

#[test]
fn on_a_terminal_a_pushed_watch_prints_above_the_line_being_edited() {
    let _g = alone();
    let base = scratch("tty-watch");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);
    let sock = base.path().join("tty.sock");
    let handle = serve_peer(&host_dir.join(KEY), &sock, 500, 3);
    let connect = format!("host={} dbname={KEY}", sock.display());
    let shell = TtyShell::spawn_wide(
        &[
            "--connect".to_string(),
            connect.clone(),
            "--format".to_string(),
            "json".to_string(),
            "shell".to_string(),
        ],
        &[],
        false,
    );
    shell.pty.expect(PROMPT);
    shell.pty.type_text("watch kinds struct");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("\"subscribed\":true");
    shell.pty.expect(PROMPT);
    shell.pty.type_text("read node ");
    shell.pty.expect("icelatte(pm)> read node ");

    // While that line waits, another client writes: the event lands above it.
    let before = shell.pty.lines().len();
    let (code, out, err) = run_cli(&[
        "--connect".to_string(),
        connect.clone(),
        "--format".to_string(),
        "json".to_string(),
        "create".to_string(),
        "node".to_string(),
        "n7".to_string(),
        "of".to_string(),
        "type".to_string(),
        "project".to_string(),
        "in".to_string(),
        "graph".to_string(),
        "pm".to_string(),
        "set".to_string(),
        "title".to_string(),
        "Pushed".to_string(),
    ]);
    assert_eq!(code, 0, "the write that is watched: {err}");
    let pushed = drawn(&serde_json::from_str::<Json>(out.trim()).expect("json"));
    shell.pty.expect_line("\"kind\":\"struct\"");
    shell.pty.settle();
    let pushed_at = shell.pty.lines()[before..]
        .iter()
        .position(|line| line.contains("\"event\":\"watch\""))
        .expect("the pushed event, as a line that ended");
    assert!(
        shell.pty.lines()[before + pushed_at].contains(&format!("\"node\":\"{pushed}\"")),
        "the event names the node: {:?}",
        &shell.pty.lines()[before..]
    );
    shell.pty.expect("icelatte(pm)> read node ");

    // The line is still the one being typed: it runs as it stood.
    shell.pty.type_text("/pm/n7");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("\"title\":\"Pushed\"");
    let lines = shell.pty.lines();
    let read_at = lines[before..]
        .iter()
        .position(|line| line.contains("\"scalars\""))
        .expect("the read's answer, after the event");
    assert!(
        pushed_at < read_at,
        "the event printed above the line, the line's answer after it"
    );
    shell.pty.expect(PROMPT);
    assert_eq!(shell.quit(), 0);
    drop(handle.shutdown().expect("shutdown"));
}

#[test]
fn on_a_terminal_a_line_ending_in_a_backslash_continues_on_the_next() {
    let _g = alone();
    let base = scratch("tty-continue");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);
    let state = base.path().join("state");
    let shell = TtyShell::spawn(
        &shell_args(&host_dir, "json", &[]),
        &[("XDG_STATE_HOME", state.display().to_string().as_str())],
        false,
    );
    shell.pty.expect(PROMPT);
    shell
        .pty
        .type_text("create node two_lines of type project in graph pm \\");
    shell
        .pty
        .expect("icelatte(pm)> create node two_lines of type project in graph pm \\");
    shell.pty.press(pty::ENTER);
    shell.pty.expect("…> ");
    shell.pty.type_text("set title \\");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("…> set title");
    shell.pty.type_text("TwoLines");
    shell.pty.press(pty::ENTER);
    shell.pty.settle();
    let node = node_in(
        &shell
            .pty
            .lines()
            .iter()
            .find(|line| line.contains("\"node\":\""))
            .expect("the creation's answer")
            .clone(),
    );
    shell.pty.expect(PROMPT);
    // A backslash inside an open quote is an escape, not a continuation: the
    // line is submitted, and refused as it always was.
    shell
        .pty
        .type_text(&format!("set node {node} title \"open\\"));
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("never closed");
    shell.pty.expect(PROMPT);
    assert_eq!(shell.quit(), 0);
    // The continued line is one line of history, as it ran.
    assert_eq!(
        std::fs::read_to_string(state.join("icelatte/shell_history")).expect("the history"),
        format!(
            "create node two_lines of type project in graph pm set title TwoLines\nset node {node} title \"open\\\n"
        )
    );
}

#[test]
fn on_a_terminal_the_prompt_names_the_transaction_and_the_timing_follows() {
    let _g = alone();
    let base = scratch("tty-timing");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);
    let shell = TtyShell::spawn(&shell_args(&host_dir, "text", &[]), &[], false);
    shell.pty.expect(PROMPT);
    shell.pty.type_text("status");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("schema_epoch");
    shell.pty.expect(PROMPT);
    assert!(
        !shell
            .pty
            .lines()
            .iter()
            .any(|line| line.starts_with("Time:")),
        "no timing until it is asked for"
    );
    shell.pty.type_text(".timing on");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("timing  true");
    shell.pty.type_text("status");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("Time: ");
    // The prompt names an open transaction, and one that failed.
    shell.pty.type_text("begin txn");
    shell.pty.press(pty::ENTER);
    shell.pty.expect("icelatte(pm) (txn)> ");
    // A node that is not there: the kernel's refusal aborts the transaction.
    shell.pty.type_text(&format!("delete node {R_MISSING}"));
    shell.pty.press(pty::ENTER);
    shell.pty.expect("icelatte(pm) (aborted)> ");
    shell.pty.type_text("rollback txn");
    shell.pty.press(pty::ENTER);
    shell.pty.expect(PROMPT);
    shell.pty.type_text(".timing off");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("timing  false");
    let timed = shell
        .pty
        .lines()
        .iter()
        .filter(|line| line.starts_with("Time:"))
        .count();
    shell.pty.type_text("status");
    shell.pty.press(pty::ENTER);
    shell.pty.expect(PROMPT);
    shell.pty.settle();
    assert_eq!(
        shell
            .pty
            .lines()
            .iter()
            .filter(|line| line.starts_with("Time:"))
            .count(),
        timed,
        "off: nothing more"
    );
    assert_eq!(shell.quit(), 0);
}

#[test]
fn on_a_terminal_tables_have_a_rule_and_colour_unless_it_is_refused() {
    let _g = alone();
    let base = scratch("tty-theme");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);

    // Colour allowed: the header of a table in bold over a rule.
    let shell = TtyShell::spawn(&shell_args(&host_dir, "text", &[]), &[], true);
    shell.pty.expect(PROMPT);
    shell.pty.type_text("watch kinds struct");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("current_epoch");
    shell.pty.type_text(".watches");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("──────");
    let lines = shell.pty.lines();
    let header = lines
        .iter()
        .position(|line| line.starts_with("watch_id  kinds"))
        .expect("the header");
    assert!(
        lines[header + 1].starts_with('─'),
        "the rule under the header"
    );
    assert!(
        lines[header + 2].starts_with("1  "),
        "the row under the rule"
    );
    // Without the column names there is no rule either.
    shell.pty.type_text(".headers off");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("headers  false");
    let shown = shell.pty.lines().len();
    shell.pty.type_text(".watches");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("struct  all");
    assert!(
        !shell.pty.lines()[shown..]
            .iter()
            .any(|line| line.starts_with('─') || line.starts_with("watch_id")),
        "no names, no rule: {:?}",
        &shell.pty.lines()[shown..]
    );
    shell.pty.type_text(".theme");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("theme  color");
    shell.pty.type_text(".theme plain");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("theme  plain");
    let shown = shell.pty.lines().len();
    shell.pty.type_text(".headers on");
    shell.pty.press(pty::ENTER);
    shell.pty.type_text(".watches");
    shell.pty.press(pty::ENTER);
    shell.pty.settle();
    assert!(
        !shell.pty.lines()[shown..]
            .iter()
            .any(|line| line.starts_with('─')),
        "the plain theme has no rule"
    );
    assert_eq!(shell.quit(), 0);

    // NO_COLOR: colour is refused by name, with the way out.
    let shell = TtyShell::spawn(&shell_args(&host_dir, "text", &[]), &[], false);
    shell.pty.expect(PROMPT);
    shell.pty.type_text(".theme color");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("colour is off for this session");
    shell.pty.expect_line("`.theme plain` is in force");
    shell.pty.type_text(".theme");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("theme  plain");
    assert_eq!(shell.quit(), 0);

    // --no-color says the same, on a terminal that may show colour.
    let shell = TtyShell::spawn(&shell_args(&host_dir, "text", &["--no-color"]), &[], true);
    shell.pty.expect(PROMPT);
    shell.pty.type_text(".theme");
    shell.pty.press(pty::ENTER);
    shell.pty.expect_line("theme  plain");
    assert_eq!(shell.quit(), 0);
}

#[test]
fn through_a_pipe_the_shell_writes_what_it_wrote_before_the_theme() {
    let _g = alone();
    let base = scratch("pipe-plain");
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    setup_db(&host_dir);
    let script = r#"watch kinds struct
.watches
.timing on
.theme color
.theme
.format json
.theme
.watches
.quit
"#;
    let mut answers = Vec::new();
    for (extra, env) in [
        (vec![], vec![("NO_COLOR", "1")]),
        (vec!["--no-color"], vec![]),
        (vec![], vec![]),
    ] {
        let mut argv = vec![env!("CARGO_BIN_EXE_icelatte-cli").to_string()];
        argv.extend(shell_args(&host_dir, "text", &extra));
        let mut session = piped::Session::start(&argv, |cmd: &mut Command| {
            cmd.envs(env.iter().copied()).spawn()
        })
        .expect("the piped shell");
        session.send(script).expect("the script");
        let ended = session.finish(true, STEP_TIMEOUT).expect("it ends");
        assert_eq!(
            ended.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&ended.log)
        );
        let text = String::from_utf8_lossy(&ended.transcript).into_owned();
        assert!(
            !text.contains('\x1b') && !text.contains('─'),
            "plain through a pipe, colour asked or not: {text}"
        );
        assert!(
            text.contains("watch_id  kinds   subtree\n1         struct  all\n"),
            "the table as it always was: {text}"
        );
        assert!(
            text.contains("theme  plain\n") && text.contains("{\"theme\":\"plain\"}\n"),
            "the theme shown through a pipe is the plain one, colour asked or not: {text}"
        );
        assert!(
            String::from_utf8_lossy(&ended.log).contains("colour is off for this session"),
            "a theme asked for through a pipe is refused by name, with the way out: {}",
            String::from_utf8_lossy(&ended.log)
        );
        assert!(
            String::from_utf8_lossy(&ended.log).contains("`.timing` shows on a terminal"),
            "timing through a pipe says why it shows nothing: {}",
            String::from_utf8_lossy(&ended.log)
        );
        answers.push(text);
    }
    assert_eq!(answers[0], answers[1]);
    assert_eq!(answers[0], answers[2]);
}
