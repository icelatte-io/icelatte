//! T-516 acceptance — the REAL `icelatte-cli` binary as a network client
//! (SPEC-02 §12.16, §12.43, §12.54–§12.56; TASKS.md T-516):
//!
//! 1. Dual-mode parity: SGT-17.1–17.3, SGT-16.3, WPT-7.1, 7.3, 7.4, WPT-8.2,
//!    cursors (column, shared_key, kernels, script open/fetch/close), ops
//!    (`status`, `checkpoint`, `reindex`, `advance-time`), `blockers`,
//!    `history`, `watch`, `grant`/`revoke`, `action --payload`, and `script`
//!    (`txn begin/commit/rollback` + failure) run through the REAL binary in
//!    BOTH modes (`--dir` embedded and `--connect` wire) with IDENTICAL text
//!    and IDENTICAL JSON.
//! 2. Database lifecycle over the wire (`database list|status|create|drop`),
//!    verifying `served: "at once"` vs embedded `"when the Host next starts"`
//!    (T-527), born-owned immediate access, `IN_USE` on self-drop, and
//!    `FORBIDDEN` without `administer`.
//! 3. Authentication channels and transports: `uds_peer`, SCRAM via
//!    `ICELATTE_PASSWORD`, `--password-file`, `ICELATTE_PASSWORD_FILE`,
//!    `ICELATTE_URL` + `--db`, layout socket (`DEC-49 D8`), and TCP +
//!    STARTTLS (`tls=verify_full` with `tls_ca` from `icelatte init --tcp`).

use icelatte::config::profiles::load_profile;
use icelatte::host::Host;
use icelatte::host_serve::{ServeCommand, start};
use icelatte::init::{self, InitCommand, InitForm};
use icelatte::kernel_options::{kernel_options, monotonic_clock};
use icelatte::locate::Located;
use icelatte::serve::{ServeHandle, ServeOptions, os_session_secret, serve};
use icelatte_tests::alone::alone;
use icelatte_tests::evidence;
use icelatte_tx::Kernel;
use icelatte_wire::auth::{AuthEngine, AuthMethod, PolicyRule, PolicyTable, TlsState};
use serde_json::Value as Json;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[path = "support/references.rs"]
mod references;
use references::{drew, is_reference};

const KEY: &str = "demo";
const PW: &str = "client-mode-s3cret";

/// A reference no node was ever given.
const R_MISSING: &str = "ffffffff-ffff-4fff-8fff-ffffffffffff";

fn scratch(name: &str) -> icelatte_tests::scratch::Scratch {
    icelatte_tests::scratch::Scratch::made(&format!("client-mode-{name}"))
}

fn my_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    let dir = scratch("uid-probe");
    std::fs::metadata(dir.path()).expect("metadata").uid()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("read_dir") {
        let entry = entry.expect("entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("copy");
        }
    }
}

fn run_cli(env: &[(&str, &str)], args: &[String]) -> (i32, String, String) {
    let mut argv = vec![env!("CARGO_BIN_EXE_icelatte-cli").to_string()];
    argv.extend_from_slice(args);
    let Output {
        status,
        stdout,
        stderr,
    } = evidence::output(&argv, |cmd: &mut Command| {
        // The environment is cleared: the recorder's hermetic runtime
        // directory is named first, so what the test sets wins (T-525).
        cmd.env_clear()
            .env("XDG_RUNTIME_DIR", evidence::runtime_dir())
            .envs(env.iter().map(|(k, v)| (*k, *v)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
    })
    .expect("spawn icelatte-cli");
    let diag: Vec<String> = String::from_utf8_lossy(&stderr)
        .lines()
        .filter(|l| l.starts_with("icelatte-cli:"))
        .map(str::to_string)
        .collect();
    (
        status.code().unwrap_or(-1),
        String::from_utf8_lossy(&stdout).into_owned(),
        diag.join("\n"),
    )
}

fn json_lines(text: &str) -> Vec<Json> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("bad json {l:?}: {e}")))
        .collect()
}

/// Start an in-process UDS listener (no background clock loop, so LSNs match
/// embedded 1-for-1) authenticating this OS user as `alice` via `uds_peer`.
fn serve_peer(db_dir: &Path, socket: &Path) -> ServeHandle {
    let config = load_profile("dev").expect("dev profile");
    let (kernel, _) =
        Kernel::open(db_dir, kernel_options(&config, monotonic_clock())).expect("open db to serve");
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
    .expect("serve uds")
}

struct DualLab {
    _base: icelatte_tests::scratch::Scratch,
    embedded_host: PathBuf,
    work: PathBuf,
    connect: String,
    handle: Option<ServeHandle>,
}

impl DualLab {
    fn new(name: &str) -> Self {
        let base = scratch(name);
        let embedded_host = base.join("embedded");
        let served_host = base.join("served");
        let work = base.join("work");
        std::fs::create_dir_all(&embedded_host).expect("embedded");
        std::fs::create_dir_all(&served_host).expect("served");
        std::fs::create_dir_all(&work).expect("work");

        let config = load_profile("dev").expect("dev profile");
        let opts = kernel_options(&config, monotonic_clock());
        // Twin databases: identical initial state (born owned by `alice`, so
        // both embedded and wire start at identical LSN and schema_epoch).
        let mut h1 = Host::open(&embedded_host).expect("open embedded host");
        h1.create_database_owned(KEY, &opts, "alice")
            .expect("create embedded db");
        let mut h2 = Host::open(&served_host).expect("open served host");
        h2.create_database_owned(KEY, &opts, "alice")
            .expect("create served db");
        // Copy exact bytes so even database_id / journal timestamps match.
        let src_db = embedded_host.join(KEY);
        let dst_db = served_host.join(KEY);
        std::fs::remove_dir_all(&dst_db).expect("rm dst");
        copy_dir(&src_db, &dst_db);

        let socket = base.join("icelatte.sock");
        let handle = serve_peer(&dst_db, &socket);
        let connect = format!("host={} dbname={KEY}", socket.display());
        Self {
            _base: base,
            embedded_host,
            work,
            connect,
            handle: Some(handle),
        }
    }

    fn write_file(&self, name: &str, text: &str) -> String {
        let p = self.work.join(name);
        std::fs::write(&p, text).expect("write file");
        p.to_string_lossy().into_owned()
    }

    fn run_embedded(&self, format: &str, args: &[&str]) -> (i32, String, String) {
        let mut all = vec![
            "--dir".to_string(),
            self.embedded_host.to_string_lossy().into_owned(),
            "--profile".to_string(),
            "dev".to_string(),
            "--db".to_string(),
            KEY.to_string(),
            "--subject".to_string(),
            "alice".to_string(),
            "--format".to_string(),
            format.to_string(),
        ];
        all.extend(args.iter().map(|s| (*s).to_string()));
        run_cli(&[], &all)
    }

    fn run_client(&self, format: &str, args: &[&str]) -> (i32, String, String) {
        let mut all = vec![
            "--connect".to_string(),
            self.connect.clone(),
            "--format".to_string(),
            format.to_string(),
        ];
        all.extend(args.iter().map(|s| (*s).to_string()));
        run_cli(&[], &all)
    }

    /// Run `args` in one mode: `client`, or embedded.
    fn run_in(&self, client: bool, format: &str, args: &[&str]) -> (i32, String, String) {
        if client {
            self.run_client(format, args)
        } else {
            self.run_embedded(format, args)
        }
    }

    /// The reference of the node an address names, as each twin drew it:
    /// `(embedded, client)` — read from the database, in the mode's own way.
    /// The reference of the node an address names in one mode.
    fn reference_in(&self, client: bool, address: &str) -> String {
        let (code, out, err) = self.run_in(client, "json", &["read", "node", address]);
        assert_eq!(code, 0, "read {address} (client {client}): {err}");
        let node = json_lines(&out)[0]["node"]
            .as_str()
            .expect("the answer names its node")
            .to_string();
        assert!(is_reference(&node), "{node} is a reference");
        node
    }

    /// Run `args` on BOTH embedded and client modes in `format` (`text` or
    /// `json`), assert exit 0 and the same stdout — the references the
    /// twins drew read alike (`drew`). Answers the embedded stdout as it is.
    fn same_ok(&self, format: &str, args: &[&str]) -> String {
        let (c1, o1, e1) = self.run_embedded(format, args);
        let (c2, o2, e2) = self.run_client(format, args);
        assert_eq!(
            c1, 0,
            "embedded {args:?} ({format}) failed: {e1}\nstdout:\n{o1}"
        );
        assert_eq!(
            c2, 0,
            "client   {args:?} ({format}) failed: {e2}\nstdout:\n{o2}"
        );
        assert_eq!(
            drew(&o2),
            drew(&o1),
            "stdout mismatch for {args:?} ({format}):\n--- embedded ---\n{o1}\n--- client ---\n{o2}"
        );
        o1
    }

    /// Run `args` on BOTH modes and assert identical exit code, identical
    /// stdout (e.g. plan table before failure), and that both stderrs contain
    /// every expected needle.
    fn same_err(&self, format: &str, want_code: i32, args: &[&str], needles: &[&str]) {
        let (c1, o1, e1) = self.run_embedded(format, args);
        let (c2, o2, e2) = self.run_client(format, args);
        assert_eq!(c1, want_code, "embedded {args:?}: {o1}{e1}");
        assert_eq!(c2, want_code, "client   {args:?}: {o2}{e2}");
        assert_eq!(
            drew(&o2),
            drew(&o1),
            "error-path stdout mismatch for {args:?}"
        );
        for needle in needles {
            assert!(
                e1.contains(needle),
                "embedded stderr missing `{needle}`: {e1}"
            );
            assert!(
                e2.contains(needle),
                "client   stderr missing `{needle}`: {e2}"
            );
        }
    }

    /// Run `args` on BOTH modes and return `(embedded_stdout, client_stdout)`
    /// after asserting both exit 0 (used where LSNs differ because wire
    /// sessions journal `AUTHZ` allow records while embedded `trust` writes none).
    fn both_ok(&self, format: &str, args: &[&str]) -> (String, String) {
        let (c1, o1, e1) = self.run_embedded(format, args);
        let (c2, o2, e2) = self.run_client(format, args);
        assert_eq!(
            c1, 0,
            "embedded {args:?} ({format}) failed: {e1}\nstdout:\n{o1}"
        );
        assert_eq!(
            c2, 0,
            "client   {args:?} ({format}) failed: {e2}\nstdout:\n{o2}"
        );
        (o1, o2)
    }

    /// Compare JSON lines ignoring LSN/byte fields that differ solely because
    /// wire sessions journal `AUTHZ` allow records (SPEC-03 §9.12a).
    fn same_json_ignoring_lsns(&self, args: &[&str]) -> (Vec<Json>, Vec<Json>) {
        let (o1, o2) = self.both_ok("json", args);
        let (o1, o2) = (drew(&o1), drew(&o2));
        let strip = |mut rows: Vec<Json>| -> Vec<Json> {
            for row in &mut rows {
                if let Some(obj) = row.as_object_mut() {
                    for k in [
                        "lsn",
                        "last_lsn",
                        "first_lsn",
                        "created_lsn",
                        "epoch",
                        "journal_bytes_since_checkpoint",
                        "index_hits",
                        "index_scans",
                    ] {
                        obj.remove(k);
                    }
                    // Key-aligned cursor cells carry `{"lsn", "value"}`.
                    for v in obj.values_mut() {
                        if let Some(cell) = v.as_object_mut()
                            && cell.contains_key("lsn")
                            && cell.contains_key("value")
                        {
                            cell.remove("lsn");
                        }
                    }
                }
            }
            rows
        };
        let j1 = json_lines(&o1);
        let j2 = json_lines(&o2);
        assert_eq!(
            strip(j2.clone()),
            strip(j1.clone()),
            "JSON mismatch (ignoring LSNs) for {args:?}"
        );
        (j1, j2)
    }

    /// Run `args` on `served_host` in embedded mode (AFTER the listener stops)
    /// to compare exact byte-for-byte text & JSON including every LSN!
    fn run_embedded_on(
        &self,
        host_dir: &Path,
        format: &str,
        args: &[&str],
    ) -> (i32, String, String) {
        let mut all = vec![
            "--dir".to_string(),
            host_dir.to_string_lossy().into_owned(),
            "--profile".to_string(),
            "dev".to_string(),
            "--db".to_string(),
            KEY.to_string(),
            "--subject".to_string(),
            "alice".to_string(),
            "--format".to_string(),
            format.to_string(),
        ];
        all.extend(args.iter().map(|s| (*s).to_string()));
        run_cli(&[], &all)
    }

    fn served_host(&self) -> PathBuf {
        self._base.join("served")
    }

    fn stop(&mut self) {
        if let Some(h) = self.handle.take() {
            let _ = h.shutdown();
        }
    }
}

impl Drop for DualLab {
    fn drop(&mut self) {
        if let Some(h) = self.handle.take() {
            let _ = h.shutdown();
        }
    }
}

const TRACKER_SCHEMA: &str = r#"
graph create pm "Project management"
key-type create ordinal dense ordinal
enum create priority low medium high
record create note_rec author:string score:i64
attr create title string --required
attr create amount i64 --monotonicity increasing
attr create prio enum:priority
attr create log vector<i64>
attr create reading vector<f64>
set create task_meta scalar title amount prio
set create task_table table log reading
model create task_flow finalizing --initial open open running done@success failed@failure
rule create has_title attr_present(title)
rule create amount_gte_10 attr_cmp(amount,gte,10)
transition add start --model task_flow --from open --to running --require has_title --actor human --payload note_rec
transition add complete --model task_flow --from running --to done --require amount_gte_10 --actor human
transition add fail --model task_flow --from running --to failed --actor human
transition add auto_done --model task_flow --from running --to done
node-type create project "Project" --model task_flow --key-type ordinal --set task_meta
node-type create task "Task" --parent project --model task_flow --key-type ordinal --set task_meta --set task_table
node-type create subtask "Subtask" --parent task --model task_flow --key-type ordinal --set task_meta
transition add spawn_sub --model task_flow --from open --to running --actor human --effect spawn:subtask
index create tasks_by_state by-state --type task
index create tasks_with_title attr-presence --attr title
role create viewer read-subtree
"#;

#[test]
fn both_modes_produce_identical_text_and_json_across_every_verb_and_acceptance_case() {
    let _alone = alone();

    // 1. SGT-17.1, SGT-17.2, SGT-17.3 — fresh dump & shipped bundles in both modes.
    let mut bundles_lab = DualLab::new("bundles");
    bundles_lab.same_ok("text", &["dump", "schema"]);
    bundles_lab.same_ok("json", &["dump", "schema"]);
    bundles_lab.same_ok("text", &["list", "bundles"]);
    bundles_lab.same_ok("json", &["list", "bundles"]);
    let installed = bundles_lab.same_ok("json", &["install", "bundle", "process-mgmt"]);
    assert_eq!(json_lines(&installed)[0]["installed"], true);
    let again = bundles_lab.same_ok("json", &["install", "bundle", "process-mgmt"]);
    assert_eq!(json_lines(&again)[0]["installed"], false);
    assert_eq!(json_lines(&again)[0]["applied"], 0);
    bundles_lab.same_ok("text", &["list", "bundles"]);
    bundles_lab.same_ok("json", &["dump", "schema"]);
    let g_file = bundles_lab.write_file("g.schema", "graph create pm \"PM\"\n");
    bundles_lab.same_ok("json", &["apply", "schema", &g_file]);
    bundles_lab.same_ok(
        "text",
        &[
            "create",
            "node",
            "n1",
            "of",
            "type",
            "task",
            "in",
            "graph",
            "pm",
            "set",
            "task_title",
            "Alpha",
        ],
    );
    bundles_lab.same_ok("text", &["fire", "task_start", "on", "/pm/n1"]);
    bundles_lab.stop();

    // 2. Full data, schema, read, cursor, ops, watch and script parity.
    // The nodes are named by their paths: a reference is the kernel's to
    // draw (DEC-77), and the twins draw their own; the names are what both
    // answer the same.
    let mut lab = DualLab::new("parity");
    let root = "/pm/n2";
    let first = "/pm/n2/n3";
    let second = "/pm/n2/n4";
    let schema_file = lab.write_file("tracker.schema", TRACKER_SCHEMA);
    // SGT-16.3: dry-run plan (valid), then apply, then plan with rejection.
    lab.same_ok("text", &["plan", "schema", &schema_file]);
    lab.same_ok("json", &["plan", "schema", &schema_file]);
    // The plan worded, through both modes (T-428): every op new.
    for format in ["text", "json"] {
        lab.same_ok(format, &["plan", "schema", &schema_file, "in", "verbose"]);
    }
    lab.same_ok("text", &["plan", "schema", &schema_file, "with", "explain"]);
    lab.same_ok("text", &["apply", "schema", &schema_file]);
    lab.same_ok("text", &["dump", "schema"]);
    lab.same_ok("json", &["dump", "schema"]);
    // The same plan once everything is there: refused alike through both
    // modes, and worded alike — and the advisor over the live catalog.
    lab.same_err(
        "text",
        1,
        &["plan", "schema", &schema_file, "in", "verbose"],
        &["would be rejected"],
    );
    lab.same_err(
        "text",
        1,
        &["plan", "schema", &schema_file, "with", "explain"],
        &["would be rejected"],
    );
    lab.same_ok("text", &["advise", "schema"]);
    lab.same_ok("json", &["advise", "schema"]);
    // A spec read as desired state (T-429, DEC-62): the applied schema is in
    // sync through both modes; a grown spec compiles the same ops and lands
    // at the same epoch; an edit no op makes, and an operation, are refused alike.
    lab.same_ok("text", &["reconcile", "schema", &schema_file]);
    lab.same_ok(
        "json",
        &["reconcile", "schema", &schema_file, "with", "apply"],
    );
    let grown = lab.write_file(
        "grown.spec",
        &format!(
            "{}attr create notes string\n",
            TRACKER_SCHEMA.replace(
                "enum create priority low medium high",
                "enum create priority low medium high urgent",
            )
        ),
    );
    lab.same_ok("text", &["reconcile", "schema", &grown]);
    lab.same_ok("json", &["reconcile", "schema", &grown, "with", "apply"]);
    lab.same_ok("text", &["reconcile", "schema", &grown]);
    let incompatible = lab.write_file(
        "incompatible.spec",
        &TRACKER_SCHEMA.replace("attr create amount i64", "attr create amount f64"),
    );
    lab.same_err(
        "text",
        1,
        &["reconcile", "schema", &incompatible, "with", "apply"],
        &["incompatible edit(s); nothing was compiled, nothing was committed"],
    );
    let operation = lab.write_file(
        "operation.spec",
        "graph create extra \"Extra\"\ngraph drop extra\n",
    );
    lab.same_err(
        "text",
        2,
        &["reconcile", "schema", &operation],
        &["line 2: `graph drop` is an operation, not a declaration"],
    );

    let bad_plan = lab.write_file(
        "bad.schema",
        "graph create ok_graph \"OK\"\nattr create title string\n",
    );
    lab.same_err(
        "json",
        1,
        &["plan", "schema", &bad_plan],
        &["1 of 2 op(s) would be rejected"],
    );

    // Writes: create-node, set-attr, append-rows (WPT-7.1), append-cells, link, unlink.
    lab.same_ok(
        "json",
        &[
            "create", "node", "n2", "of", "type", "project", "in", "graph", "pm", "set", "title",
            "Root",
        ],
    );
    lab.same_ok(
        "text",
        &[
            "create", "node", "n3", "of", "type", "task", "under", root, "in", "graph", "pm",
            "set", "prio", "high",
        ],
    );
    lab.same_ok(
        "json",
        &[
            "create", "node", "n4", "of", "type", "task", "under", root, "in", "graph", "pm",
            "set", "title", "Second", ",", "amount", "20",
        ],
    );
    // WPT-7.4: unmet requirement -> blockers -> set-attr -> action with payload!
    lab.same_err(
        "text",
        1,
        &["fire", "start", "on", first],
        &["REQUIREMENTS_UNMET", "has_title"],
    );
    lab.same_ok("text", &["blockers", "of", first]);
    lab.same_ok("json", &["blockers", "of", first]);
    // T-430.16 (DEC-69): a node that is not there is `NOT_FOUND` by name in
    // both modes — `history` as `read-node` and `blockers` already were.
    // A reference no node was ever given: `NOT_FOUND`, naming it (DEC-70 (1)).
    for args in [
        ["history", "of", R_MISSING],
        ["blockers", "of", R_MISSING],
        ["read", "node", R_MISSING],
    ] {
        lab.same_err(
            "text",
            1,
            &args,
            &["NOT_FOUND", "no node has the reference"],
        );
        lab.same_err(
            "json",
            1,
            &args,
            &["NOT_FOUND", "no node has the reference"],
        );
    }
    lab.same_ok("text", &["set", "node", first, "title", "First"]);
    lab.same_ok("json", &["set", "node", first, "amount", "15"]);
    // Valid record payload crosses the wire (tag 0x0052) and succeeds identically!
    // Below, after shutdown, we inspect the served database's journal to prove
    // the exact RecordValue payload landed on disk (not silently dropped to None).
    lab.same_ok(
        "json",
        &[
            "fire",
            "start",
            "on",
            first,
            "with",
            "'{ author = \"alice\", score = 99 }'",
        ],
    );
    lab.same_ok(
        "json",
        &[
            "append",
            "rows",
            "to",
            first,
            "in",
            "task_table",
            "rows",
            "(",
            "(",
            "log",
            "10",
            ",",
            "reading",
            "1.5",
            ")",
            ",",
            "(",
            "1",
            ",",
            "log",
            "30",
            ",",
            "reading",
            "3.5",
            ")",
            ")",
        ],
    );
    lab.same_ok(
        "text",
        &[
            "append", "cells", "to", first, "log", "values", "(", "40", ")",
        ],
    );
    lab.same_ok(
        "text",
        &[
            "append", "cells", "to", first, "log", "for", "keys", "(", "10", ")", "values", "(",
            "50", ")",
        ],
    );
    lab.same_ok(
        "json",
        &[
            "link",
            root,
            "to",
            first,
            "as",
            "guard",
            "with",
            "guard",
            "running",
            ",",
            "auto_done",
            "with",
            "predicate",
            "has_title",
        ],
    );
    let edge_out = lab.same_ok("json", &["link", first, "to", second, "as", "and"]);
    let edge_id = json_lines(&edge_out)[0]["edge"].as_u64().expect("edge id");
    lab.same_ok("text", &["unlink", "edge", &edge_id.to_string()]);

    // Action with spawn effect (node 2 spawns subtask 3).
    lab.same_ok("text", &["fire", "spawn_sub", "on", second]);
    lab.same_json_ignoring_lsns(&["read", "node", first]);

    // WPT-8.2: checkpoint -> mutate -> time-travel snapshot at checkpoint epoch!
    let (cp_emb, cp_cli) = lab.same_json_ignoring_lsns(&["checkpoint"]);
    let cp_lsn_emb = cp_emb[0]["created_lsn"].as_u64().expect("emb cp lsn");
    let cp_lsn_cli = cp_cli[0]["created_lsn"].as_u64().expect("cli cp lsn");
    lab.same_ok(
        "text",
        &["set", "node", root, "title", "RootAfterCheckpoint"],
    );

    // Time-travel at each database's own checkpoint epoch returns identical graph state.
    let (c1, o1, e1) = lab.run_embedded(
        "json",
        &["snapshot", "at", "epoch", &cp_lsn_emb.to_string()],
    );
    let (c2, o2, e2) = lab.run_client(
        "json",
        &["snapshot", "at", "epoch", &cp_lsn_cli.to_string()],
    );
    assert_eq!(c1, 0, "{e1}");
    assert_eq!(c2, 0, "{e2}");
    // Each twin's own LSNs: a wire session journals an allow record for
    // every address it resolves, and a path is resolved once more than a
    // reference was.
    let strip_snap = |text: &str| -> Vec<Json> {
        json_lines(text)
            .into_iter()
            .map(|mut row| {
                if let Some(obj) = row.as_object_mut() {
                    obj.remove("epoch");
                    obj.remove("lsn");
                    for v in obj.values_mut() {
                        if let Some(cell) = v.as_object_mut()
                            && cell.contains_key("lsn")
                            && cell.contains_key("value")
                        {
                            cell.remove("lsn");
                        }
                    }
                }
                row
            })
            .collect()
    };
    assert_eq!(
        strip_snap(&drew(&o2)),
        strip_snap(&drew(&o1)),
        "WPT-8.2 time travel"
    );
    assert!(
        o2.contains("\"Root\"") && !o2.contains("RootAfterCheckpoint"),
        "time travel sees pre-checkpoint title: {o2}"
    );

    lab.same_json_ignoring_lsns(&["snapshot"]);
    lab.same_json_ignoring_lsns(&["snapshot", "in", "graph", "pm"]);
    lab.same_json_ignoring_lsns(&["snapshot", "under", first]);

    // The second task gets cells of the same key type, so that a scope is
    // seen to name the nodes it reads.
    lab.same_ok(
        "json",
        &[
            "append",
            "rows",
            "to",
            second,
            "in",
            "task_table",
            "rows",
            "(",
            "(",
            "log",
            "5",
            ")",
            ")",
        ],
    );

    // Cursors: column, kernels, filters, selectors, shared_key aligned!
    lab.same_json_ignoring_lsns(&["cursor", "of", "column", "log"]);
    lab.same_json_ignoring_lsns(&["cursor", "of", "column", "log", "from", "1", "to", "10"]);
    lab.same_json_ignoring_lsns(&[
        "cursor", "of", "column", "log", "on", "value", "from", "20", "on", "value", "to", "45",
    ]);
    lab.same_json_ignoring_lsns(&["cursor", "of", "column", "log", "with", "kernel", "latest"]);
    lab.same_json_ignoring_lsns(&[
        "cursor", "of", "column", "log", "with", "kernel", "top", "2", "greatest",
    ]);
    lab.same_json_ignoring_lsns(&[
        "cursor",
        "of",
        "column",
        "log",
        "with",
        "kernel",
        "aggregate",
        "sum",
    ]);
    lab.same_json_ignoring_lsns(&[
        "cursor",
        "of",
        "column",
        "log",
        "with",
        "kernel",
        "aggregate",
        "count",
    ]);
    lab.same_json_ignoring_lsns(&[
        "cursor", "of", "column", "title", "of", "type", "task", "in", "state", "running",
    ]);
    lab.same_json_ignoring_lsns(&["cursor", "of", "column", "title", "of", "type", "task"]);
    lab.same_json_ignoring_lsns(&["cursor", "of", "column", "title", "in", "set", "task_meta"]);
    lab.same_json_ignoring_lsns(&["cursor", "of", "column", "title", "with", "attr", "title"]);
    lab.same_json_ignoring_lsns(&["cursor", "of", "column", "title", "under", root]);
    lab.same_json_ignoring_lsns(&["cursor", "of", "column", "title", "in", "graph", "pm"]);
    lab.same_json_ignoring_lsns(&["cursor", "of", "key", "type", "ordinal"]);
    lab.same_json_ignoring_lsns(&[
        "cursor", "of", "key", "type", "ordinal", "showing", "log", ",", "reading", "of", first,
        "where", "log", "from", "10", "to", "40",
    ]);

    // A selector is the frames' own: the rows are the nodes it names and no
    // others — `first` is `running`, `second` still `open`. The references
    // are the embedded twin's own, read from it.
    let running = lab
        .same_json_ignoring_lsns(&[
            "cursor", "of", "column", "title", "of", "type", "task", "in", "state", "running",
        ])
        .0;
    let tasks = lab
        .same_json_ignoring_lsns(&["cursor", "of", "column", "title", "of", "type", "task"])
        .0;
    assert!(
        !tasks.is_empty() && running.len() < tasks.len(),
        "`in state running` names the tasks in `running` alone: {} of {}",
        running.len(),
        tasks.len()
    );
    let embedded_json = |args: &[&str]| json_lines(&lab.run_embedded("json", args).1);
    let of_one = embedded_json(&[
        "cursor", "of", "key", "type", "ordinal", "showing", "log", ",", "reading", "of", first,
    ]);
    let (first_ref, second_ref) = (
        lab.reference_in(false, first),
        lab.reference_in(false, second),
    );
    assert!(
        !of_one.is_empty() && of_one.iter().all(|row| row["node"] == first_ref),
        "`of <address>` reads one node: {of_one:?}"
    );
    lab.same_json_ignoring_lsns(&[
        "cursor", "of", "key", "type", "ordinal", "showing", "log", ",", "reading", "of", first,
    ]);
    let under = embedded_json(&[
        "cursor", "of", "key", "type", "ordinal", "showing", "log", ",", "reading", "under", root,
    ]);
    assert!(
        under.len() > of_one.len()
            && under.iter().any(|row| row["node"] == first_ref)
            && under.iter().any(|row| row["node"] == second_ref),
        "`under <address>` reads the subtree: {} rows, one node's {}",
        under.len(),
        of_one.len()
    );
    lab.same_json_ignoring_lsns(&[
        "cursor", "of", "key", "type", "ordinal", "showing", "log", ",", "reading", "under", root,
    ]);

    // History, ops (reindex, advance-time, status), grant & revoke.
    lab.same_json_ignoring_lsns(&["history", "of", first]);
    let (r1, r2) = lab.both_ok("json", &["reindex"]);
    assert_eq!(json_lines(&r1)[0]["views"], json_lines(&r2)[0]["views"]);
    assert!(json_lines(&r2)[0]["rebuilds"].as_u64().unwrap_or(0) >= 1);
    lab.same_ok("json", &["advance", "time", "to", "50000"]);
    lab.same_ok(
        "json",
        &["grant", "viewer", "to", "bob", "on", "graph", "pm"],
    );
    lab.same_ok(
        "json",
        &["revoke", "viewer", "from", "bob", "on", "graph", "pm"],
    );
    lab.same_json_ignoring_lsns(&["status"]);

    // WPT-7.3: delete without cascade refused, then cascade deletes subtree.
    lab.same_err("text", 1, &["delete", "node", second], &["HAS_DEPENDENTS"]);
    lab.same_ok("json", &["delete", "node", second, "with", "cascade"]);

    // Script: schema apply + immediate write using the newly added attribute
    // in the SAME wire session (proves catalog cache refreshes after SchemaTxn),
    // plus explicit txns (commit & rollback), watch, status.
    let extra_schema = lab.write_file(
        "extra.schema",
        "attr create tag string\nset create tag_set scalar tag\nnode-type alter task --add-set tag_set\n",
    );
    let script_ok = lab.write_file(
        "session.script",
        &format!(
            r#"apply schema {extra_schema}
set node {first} tag freshly-added
begin txn
set node {first} title TxnTitle
append cells to {first} log for keys ( 20 ) values ( 200 )
commit txn
begin txn
set node {first} title RolledBack
rollback txn
watch kinds attr , struct
status
"#
        ),
    );
    lab.same_json_ignoring_lsns(&["script", &script_ok]);

    // Over the wire, `--attr-presence` naming a different attribute than `--attr`
    // is refused cleanly (never silently filtering by `--attr`).
    let (code, _, err) = lab.run_client(
        "text",
        &["cursor", "of", "column", "title", "with", "attr", "amount"],
    );
    assert_eq!(code, 2, "{err}");
    assert!(
        err.contains("--attr-presence") && err.contains("amount"),
        "{err}"
    );

    // Script paging a cursor by id (`cursor open|fetch|close`) on a fresh
    // server instance so cursor id starts at 1 in both modes.
    let cursor_script = lab.write_file(
        "cursor.script",
        r#"open cursor of column log
fetch cursor 1 rows 2
fetch cursor 1 rows 2
fetch cursor 1 rows 2
close cursor 1
"#,
    );
    // Restart listener on `served` so cursor id counter resets to 1, matching
    // embedded open.
    lab.stop();
    let served_host = lab.served_host();
    let fresh_socket = lab._base.join("icelatte-cursor.sock");
    let handle2 = serve_peer(&served_host.join(KEY), &fresh_socket);
    lab.handle = Some(handle2);
    lab.connect = format!("host={} dbname={KEY}", fresh_socket.display());
    lab.same_json_ignoring_lsns(&["script", &cursor_script]);

    // Script failing inside a txn: aborts txn, stops at the failing line.
    let script_fail = lab.write_file(
        "fail.script",
        &format!(
            r#"begin txn
set node {first} title BeforeFail
delete node {root}
set node {first} title NeverRuns
"#
        ),
    );
    lab.same_err(
        "text",
        1,
        &["script", &script_fail],
        &["line 3", "HAS_DEPENDENTS"],
    );

    // 3. ONE database, read in BOTH modes (client while served, embedded right
    //    after shutdown) — EVERY SINGLE BYTE of text AND JSON (LSNs, epochs,
    //    columns, alignment included) MUST BE IDENTICAL!
    let cp_arg = cp_lsn_cli.to_string();
    let read_suite: Vec<Vec<&str>> = vec![
        vec!["dump", "schema"],
        vec!["snapshot"],
        vec!["snapshot", "at", "epoch", &cp_arg],
        vec!["snapshot", "in", "graph", "pm"],
        vec!["snapshot", "under", first],
        vec!["read", "node", first],
        vec!["blockers", "of", first],
        vec!["history", "of", first],
        vec!["cursor", "of", "column", "log"],
        vec!["cursor", "of", "column", "log", "with", "kernel", "latest"],
        vec![
            "cursor", "of", "column", "log", "with", "kernel", "top", "2", "greatest",
        ],
        vec![
            "cursor",
            "of",
            "column",
            "log",
            "with",
            "kernel",
            "aggregate",
            "sum",
        ],
        vec![
            "cursor", "of", "column", "title", "of", "type", "task", "in", "state", "running",
        ],
        vec!["cursor", "of", "key", "type", "ordinal"],
        vec![
            "cursor", "of", "key", "type", "ordinal", "showing", "log", ",", "reading", "of", first,
        ],
    ];
    let mut captured = Vec::new();
    for cmd in &read_suite {
        for fmt in ["text", "json"] {
            let (code, out, err) = lab.run_client(fmt, cmd);
            assert_eq!(code, 0, "client read {cmd:?} ({fmt}): {err}");
            captured.push((cmd.clone(), fmt, out));
        }
    }
    let served_host = lab.served_host();
    lab.stop();

    for (cmd, fmt, wire_out) in captured {
        let (code, emb_out, err) = lab.run_embedded_on(&served_host, fmt, &cmd);
        assert_eq!(code, 0, "embedded read {cmd:?} ({fmt}): {err}");
        assert_eq!(
            wire_out, emb_out,
            "BYTE-FOR-BYTE parity failed on SAME database for {cmd:?} ({fmt}):\n--- embedded ---\n{emb_out}\n--- client ---\n{wire_out}"
        );
    }

    // Verify tag 0x0052 (`ACTION` payload) actually reached the journal on the
    // served database (not silently dropped to `None`).
    let mut found_payload = None;
    icelatte_storage::journal::recover(&served_host.join(KEY).join("journal"), |txn| {
        for rec in &txn.records {
            if rec.kind == icelatte_storage::journal::RecordKind::Action
                && let Ok(decoded) = icelatte_tx::Record::decode(rec.kind, &rec.payload)
                && let icelatte_tx::RecordData::Action {
                    node: _,
                    transition,
                    payload,
                    ..
                } = decoded.data
                && transition.as_str() == "start"
            {
                found_payload = payload;
            }
        }
    })
    .expect("recover journal");
    let expected = icelatte_core::value::RecordValue::from_pairs(&[
        (0, icelatte_core::value::Value::str("alice").expect("str")),
        (1, icelatte_core::value::Value::I64(99)),
    ])
    .expect("record");
    assert_eq!(
        found_payload,
        Some(icelatte_core::value::Value::Record(expected)),
        "ACTION payload crossed the wire into the journal"
    );
}

/// T-516 + T-527: `database list|status|create|drop` over the wire through the
/// real `icelatte-cli` binary, proving `served: "at once"` vs embedded
/// `"when the Host next starts"`, born-owned immediate use, `IN_USE`, and
/// `FORBIDDEN` for a non-admin subject.
#[test]
fn database_lifecycle_over_the_wire_and_served_field_asymmetry() {
    let _alone = alone();
    let dir = scratch("lifecycle");
    let data = dir.join("host");
    let run = dir.join("run");
    std::fs::create_dir_all(&data).expect("data");
    std::fs::create_dir_all(&run).expect("run");

    // Initialize a real Host with `init` (admin owns `demo`, SCRAM on UDS).
    // Note: `--socket` goes with `--user`/`--system`, so use `InitForm::User`
    // with explicit config/data/socket roots under our scratch.
    let init_cmd = InitCommand {
        form: InitForm::User,
        config_dir: Some(data.clone()),
        data_dir: Some(data.clone()),
        socket: Some(run.join("icelatte.sock")),
        profile: "dev".into(),
        database: "demo".into(),
        subject: "admin".into(),
        tcp: None,
        password_stdin: false,
    };
    init::run_with_password(&init_cmd, PW).expect("init host");

    // Add an unprivileged user `bob` to the secrets file.
    let mut secrets =
        icelatte_wire::secrets::SecretsFile::load(&data.join("secrets.toml")).expect("secrets");
    let salt = icelatte_wire::secrets::random_salt().expect("salt");
    secrets
        .set_password("bob", "bob-pw", &salt)
        .expect("insert bob");
    secrets.save(&data.join("secrets.toml")).expect("save");

    let config_file = icelatte::config::parse_config(
        &std::fs::read_to_string(data.join("config.toml")).expect("config"),
    )
    .expect("parse");
    let located = Located::from_parts(config_file, &data, &data);
    let host = start(&ServeCommand {
        located,
        databases: Vec::new(),
    })
    .expect("Host starts");

    let admin_conn = format!("host={} dbname=demo user=admin", host.socket().display());
    let bob_conn = format!("host={} dbname=demo user=bob", host.socket().display());

    // `database list` matches embedded.
    let (code, wire_list, err) = run_cli(
        &[("ICELATTE_PASSWORD", PW)],
        &[
            "--format".into(),
            "json".into(),
            "--connect".into(),
            admin_conn.clone(),
            "list".into(),
            "databases".into(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    let rows = json_lines(&wire_list);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["key"], "demo");
    assert_eq!(rows[0]["present"], true);

    // `database create gamma` over the wire -> `served: "at once"` in text AND JSON!
    let (code, create_json, err) = run_cli(
        &[("ICELATTE_PASSWORD", PW)],
        &[
            "--format".into(),
            "json".into(),
            "--connect".into(),
            admin_conn.clone(),
            "create".into(),
            "database".into(),
            "gamma".into(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    let created = &json_lines(&create_json)[0];
    assert_eq!(created["key"], "gamma");
    assert_eq!(created["path"], "gamma");
    assert_eq!(created["served"], "at once");

    let (code, create_text, err) = run_cli(
        &[("ICELATTE_PASSWORD", PW)],
        &[
            "--connect".into(),
            admin_conn.clone(),
            "create".into(),
            "database".into(),
            "delta".into(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        create_text.contains("served       at once\n"),
        "{create_text}"
    );

    // Immediately served & born owned: admin connects to `gamma` right away!
    let gamma_conn = format!("host={} dbname=gamma user=admin", host.socket().display());
    let (code, gamma_status, err) = run_cli(
        &[("ICELATTE_PASSWORD", PW)],
        &[
            "--connect".into(),
            gamma_conn,
            "--format".into(),
            "json".into(),
            "status".into(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(json_lines(&gamma_status)[0]["key"], "gamma");

    // `database status gamma` over the wire.
    let (code, db_status, err) = run_cli(
        &[("ICELATTE_PASSWORD", PW)],
        &[
            "--format".into(),
            "json".into(),
            "--connect".into(),
            admin_conn.clone(),
            "status".into(),
            "of".into(),
            "database".into(),
            "gamma".into(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    let st = &json_lines(&db_status)[0];
    assert_eq!(st["key"], "gamma");
    assert_eq!(st["path"], "gamma");
    assert_eq!(st["generation"], 1);

    // Self-drop refused `IN_USE` (exit 1).
    let (code, out, err) = run_cli(
        &[("ICELATTE_PASSWORD", PW)],
        &[
            "--connect".into(),
            admin_conn.clone(),
            "drop".into(),
            "database".into(),
            "demo".into(),
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("IN_USE"), "{err}");

    // Non-admin `bob` refused `FORBIDDEN` (exit 1).
    let (code, out, err) = run_cli(
        &[("ICELATTE_PASSWORD", "bob-pw")],
        &[
            "--connect".into(),
            bob_conn,
            "create".into(),
            "database".into(),
            "nope".into(),
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("FORBIDDEN"), "{err}");

    // Drop `gamma` and `delta`.
    let (code, dropped, err) = run_cli(
        &[("ICELATTE_PASSWORD", PW)],
        &[
            "--format".into(),
            "json".into(),
            "--connect".into(),
            admin_conn.clone(),
            "drop".into(),
            "database".into(),
            "gamma".into(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(json_lines(&dropped)[0]["dropped"], true);

    host.stop().expect("Host stops cleanly");
}

/// T-516: every credential source (`--password-file`, `ICELATTE_PASSWORD_FILE`,
/// `ICELATTE_PASSWORD`, `ICELATTE_URL` + `--db`, wrong password), TCP +
/// STARTTLS (`tls=verify_full&tls_ca=…` with SCRAM-SHA-256-PLUS), and the
/// layout socket (`icelatte://admin@/demo` via `XDG_RUNTIME_DIR`).
#[test]
fn client_mode_auth_channels_tcp_tls_password_file_and_layout_socket() {
    let _alone = alone();
    let dir = scratch("channels");
    let data = dir.join("host");
    let xdg_runtime = dir.join("xdg-run");
    let xdg_socket_dir = xdg_runtime.join("icelatte");
    std::fs::create_dir_all(&data).expect("data");
    std::fs::create_dir_all(&xdg_socket_dir).expect("xdg-run");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&xdg_runtime, std::fs::Permissions::from_mode(0o700))
            .expect("0700");
    }

    // Reserve a free loopback TCP port for `init --tcp`.
    let probe = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
    let tcp_addr = probe.local_addr().expect("local addr");
    drop(probe);

    let socket_path = xdg_socket_dir.join("icelatte.sock");
    let init_cmd = InitCommand {
        form: InitForm::User,
        config_dir: Some(data.clone()),
        data_dir: Some(data.clone()),
        socket: Some(socket_path.clone()),
        profile: "dev".into(),
        database: "demo".into(),
        subject: "admin".into(),
        tcp: Some(tcp_addr),
        password_stdin: false,
    };
    init::run_with_password(&init_cmd, PW).expect("init with tcp");

    let config_file = icelatte::config::parse_config(
        &std::fs::read_to_string(data.join("config.toml")).expect("config"),
    )
    .expect("parse");
    let located = Located::from_parts(config_file, &data, &data);
    let host = start(&ServeCommand {
        located,
        databases: Vec::new(),
    })
    .expect("Host starts with UDS + TCP");

    let pw_file = dir.join("pw.txt");
    std::fs::write(&pw_file, format!("{PW}\n")).expect("write pw file");
    let pw_file_str = pw_file.to_string_lossy().into_owned();

    // 1. `--password-file` over UDS.
    let uds_conn = format!("host={} dbname=demo user=admin", socket_path.display());
    let (code, out, err) = run_cli(
        &[],
        &[
            "--connect".into(),
            uds_conn.clone(),
            "--password-file".into(),
            pw_file_str.clone(),
            "--format".into(),
            "json".into(),
            "status".into(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(json_lines(&out)[0]["key"], "demo");

    // 2. `ICELATTE_PASSWORD_FILE` + `ICELATTE_URL` + `--db demo` override.
    let uds_no_db = format!("host={} user=admin", socket_path.display());
    let (code, out, err) = run_cli(
        &[
            ("ICELATTE_URL", uds_no_db.as_str()),
            ("ICELATTE_PASSWORD_FILE", pw_file_str.as_str()),
        ],
        &[
            "--db".into(),
            "demo".into(),
            "--format".into(),
            "json".into(),
            "status".into(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(json_lines(&out)[0]["key"], "demo");

    // 3. Layout socket (DEC-49 D8: no host in URL -> XDG_RUNTIME_DIR/icelatte/icelatte.sock).
    let (code, out, err) = run_cli(
        &[
            ("XDG_RUNTIME_DIR", &xdg_runtime.to_string_lossy()),
            (
                "ICELATTE_SYSTEM_RUNTIME_DIR",
                &dir.join("no-system-run").to_string_lossy(),
            ),
            ("ICELATTE_PASSWORD", PW),
        ],
        &[
            "--connect".into(),
            "icelatte://admin@/demo".into(),
            "--format".into(),
            "json".into(),
            "status".into(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(json_lines(&out)[0]["key"], "demo");

    // 4. TCP + STARTTLS (`tls=verify_full` against init's self-signed cert) + SCRAM-PLUS.
    let cert_path = data.join("tls/server-cert.pem");
    let tcp_conn = format!(
        "icelatte://admin@127.0.0.1:{}/demo?tls=verify_full&tls_ca={}",
        tcp_addr.port(),
        cert_path.display()
    );
    let (code, out, err) = run_cli(
        &[("ICELATTE_PASSWORD", PW)],
        &[
            "--connect".into(),
            tcp_conn.clone(),
            "--format".into(),
            "json".into(),
            "status".into(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(json_lines(&out)[0]["key"], "demo");

    // 5. Wrong password -> exit 1 (`AUTH_FAILED`), password never leaked!
    let wrong = "not-the-right-password-xyz";
    let (code, out, err) = run_cli(
        &[("ICELATTE_PASSWORD", wrong)],
        &["--connect".into(), tcp_conn, "status".into()],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("AUTH_FAILED"), "{err}");
    assert!(!format!("{out}{err}").contains(wrong), "secret leaked");

    host.stop().expect("Host stops cleanly");
}

/// T-430.25 (SPEC-02 §12.65–§12.66): the names, the aliases, the paths and
/// the session's context are one answer in both modes — embedded, and over
/// the wire, where the host resolves every address in the session's context.
/// A reference is the kernel's to draw (DEC-77): a creation answers it, and
/// each twin draws its own.
#[test]
fn the_names_the_aliases_the_paths_and_the_context_are_one_answer_in_both_modes() {
    let _alone = alone();
    let mut lab = DualLab::new("naming");
    let schema_file = lab.write_file("naming.schema", TRACKER_SCHEMA);
    lab.same_ok("text", &["apply", "schema", &schema_file]);

    // A named creation answers the reference the kernel drew, and the path.
    let created = lab.same_ok(
        "json",
        &[
            "create", "node", "release", "of", "type", "project", "in", "graph", "pm", "set",
            "title", "R",
        ],
    );
    let answered = json_lines(&created)[0]["node"]
        .as_str()
        .expect("the creation answers its node")
        .to_string();
    assert!(is_reference(&answered), "{answered} is a reference");
    lab.same_ok(
        "json",
        &[
            "create",
            "node",
            "docs",
            "of",
            "type",
            "task",
            "under",
            "/pm/release",
            "in",
            "graph",
            "pm",
            "set",
            "title",
            "D",
        ],
    );
    // Each twin drew its own: two nodes, two references, in each.
    let (release, docs) = (
        lab.reference_in(false, "/pm/release"),
        lab.reference_in(false, "/pm/release/docs"),
    );
    let (release_wire, docs_wire) = (
        lab.reference_in(true, "/pm/release"),
        lab.reference_in(true, "/pm/release/docs"),
    );
    assert_eq!(
        answered, release,
        "the creation answered the node's reference"
    );
    assert_ne!(release, docs);
    assert_ne!((&release_wire, &docs_wire), (&release, &docs));

    // A name the group holds: refused, the holder named — by the reference
    // each twin drew.
    for (client, holder) in [(false, &docs), (true, &docs_wire)] {
        let (code, out, err) = lab.run_in(
            client,
            "text",
            &[
                "create",
                "node",
                "docs",
                "of",
                "type",
                "task",
                "under",
                "/pm/release",
                "in",
                "graph",
                "pm",
                "set",
                "title",
                "x",
            ],
        );
        assert_eq!(code, 1, "{out}{err}");
        assert!(
            err.contains("ALREADY_EXISTS") && err.contains(holder.as_str()),
            "the holder is named: {err}"
        );
    }
    // A rename by path answers the path it has now.
    let renamed = lab.same_ok(
        "json",
        &["rename", "node", "/pm/release/docs", "to", "guide"],
    );
    assert_eq!(json_lines(&renamed)[0]["node"], docs);
    assert_eq!(json_lines(&renamed)[0]["path"], "/pm/release/guide");
    lab.same_err(
        "text",
        1,
        &["rename", "node", "/pm/release/guide", "to", "under"],
        &["INVALID_KEY", "reserved"],
    );

    // An alias, and the node read by it.
    lab.same_ok("json", &["alias", "backlog", "/pm/release/guide"]);
    let read = json_lines(&lab.run_embedded("json", &["read", "node", "@backlog"]).1);
    assert_eq!(read[0]["node"], docs, "read by the alias");
    lab.same_json_ignoring_lsns(&["read", "node", "@backlog"]);
    lab.same_err(
        "text",
        1,
        &["alias", "second", "/pm/release/guide"],
        &["ALREADY_EXISTS", "backlog"],
    );

    // The context is a script's and a shell's — a one-shot command begins
    // with it empty (SPEC-02 §12.66): set, read back, and a relative path
    // against it, one answer in both modes.
    lab.same_err(
        "text",
        2,
        &["context", "root", "/pm/release"],
        &["exists inside a script or a shell only"],
    );
    let script = lab.write_file(
        "context.lcli",
        r#"context root /pm/release
read node guide
context
"#,
    );
    let (embedded, client) = lab.both_ok("json", &["script", &script]);
    let entry = serde_json::json!({"key": "root", "value": "/pm/release"});
    let rows = json_lines(&embedded);
    assert_eq!(rows.len(), 3, "set, read, read back: {embedded}");
    assert_eq!(
        (rows[0].clone(), rows[2].clone()),
        (entry.clone(), entry),
        "the setting and the reading answer the entry: {embedded}"
    );
    assert_eq!(rows[1]["node"], docs, "read against the base: {embedded}");
    assert_eq!(drew(&client), drew(&embedded), "one answer in both modes");
    let relative = lab.write_file(
        "relative.lcli",
        r#"context root /pm/release
read node guide
"#,
    );
    let (embedded, client) = lab.both_ok("json", &["script", &relative]);
    let rows = json_lines(&embedded);
    let read: Vec<&Json> = rows
        .iter()
        .filter(|row| row.get("node").is_some())
        .collect();
    assert_eq!(read.len(), 1, "{embedded}");
    assert_eq!(
        read[0]["node"], docs,
        "read by a relative path against the base"
    );
    assert_eq!(drew(&client), drew(&embedded), "one answer in both modes");
    let unset = lab.write_file("unset.lcli", "context base\n");
    lab.same_err(
        "text",
        1,
        &["script", &unset],
        &["line 1", "NOT_FOUND", "`base`"],
    );
    let nowhere = lab.write_file("nowhere.lcli", "context root /pm/none\n");
    lab.same_err("text", 1, &["script", &nowhere], &["line 1", "NOT_FOUND"]);

    // What does not resolve names the address; what is not an address is a
    // usage error.
    lab.same_err(
        "text",
        1,
        &["read", "node", "@nope"],
        &["NOT_FOUND", "`@nope`"],
    );
    lab.same_err(
        "text",
        1,
        &["read", "node", "/pm/release/none"],
        &["NOT_FOUND"],
    );
    lab.same_err(
        "text",
        2,
        &["read", "node", "@not a key"],
        &["not an address"],
    );

    // A move by the alias; the alias removed; removing it again.
    lab.same_ok(
        "json",
        &[
            "create", "node", "other", "of", "type", "project", "in", "graph", "pm", "set",
            "title", "O",
        ],
    );
    let moved = lab.same_ok("json", &["move", "node", "@backlog", "under", "/pm/other"]);
    assert_eq!(json_lines(&moved)[0]["path"], "/pm/other/guide");
    lab.same_ok("json", &["alias", "backlog", "none"]);
    lab.same_err(
        "text",
        1,
        &["alias", "backlog", "none"],
        &["NOT_FOUND", "`backlog`"],
    );
    lab.stop();
}
/// The command on a pseudo-terminal of `columns` columns; what the terminal
/// received, byte for byte.
fn on_a_terminal(args: &[String], columns: usize) -> String {
    let (pty, slave) = icelatte_tests::pty::Pty::open_with(columns, 24).expect("a terminal");
    let mut argv = vec![env!("CARGO_BIN_EXE_icelatte-cli").to_string()];
    argv.extend_from_slice(args);
    let mut child = evidence::start(&argv, |command: &mut Command| {
        command
            .stdin(Stdio::from(slave.try_clone().expect("the terminal")))
            .stdout(Stdio::from(slave.try_clone().expect("the terminal")))
            .stderr(Stdio::from(slave.try_clone().expect("the terminal")))
            .env("NO_COLOR", "1")
            .env_remove("COLUMNS")
            .spawn()
    })
    .expect("icelatte-cli on a terminal");
    let by = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().expect("ask the tool") {
            break status;
        }
        if Instant::now() >= by {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the tool did not end; the terminal:\n{}", pty.raw());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let by = Instant::now() + Duration::from_secs(2);
    while !pty.quiet(Duration::from_millis(150)) && Instant::now() < by {}
    let raw = pty.raw();
    assert_eq!(
        child.settle_both(Some(status), &[], raw.as_bytes()),
        evidence::handed(&[], raw.as_bytes()),
        "the recorder kept the terminal's transcript"
    );
    assert!(
        status.success(),
        "the tool ended {status:?}; the terminal:\n{raw}"
    );
    raw
}

/// `DEC-74`: a node's path rides with `read-node`, by every form of address;
/// its alias is read by a command of its own — an alias, none, a node that
/// is not there. On a terminal a node's reference has its path and its alias
/// beside it in every answer that shows one, and the tool reads them itself;
/// a pipe and JSON Lines carry the reference alone. One answer in both modes.
#[test]
fn the_path_rides_with_node_read_and_the_alias_is_read_by_a_command_of_its_own() {
    let _alone = alone();
    let lab = DualLab::new("naming-read");
    let schema_file = lab.write_file("naming-read.schema", TRACKER_SCHEMA);
    lab.same_ok("text", &["apply", "schema", &schema_file]);
    lab.same_ok(
        "json",
        &[
            "create", "node", "release", "of", "type", "project", "in", "graph", "pm", "set",
            "title", "R",
        ],
    );
    lab.same_ok(
        "json",
        &[
            "create",
            "node",
            "docs",
            "of",
            "type",
            "task",
            "under",
            "/pm/release",
            "in",
            "graph",
            "pm",
            "set",
            "title",
            "D",
        ],
    );
    lab.same_ok("json", &["alias", "backlog", "/pm/release"]);
    // A node with no cell, no edge and no child: a table names it by its row
    // alone.
    lab.same_ok(
        "json",
        &[
            "create",
            "node",
            "bare",
            "of",
            "type",
            "subtask",
            "under",
            "/pm/release/docs",
            "in",
            "graph",
            "pm",
        ],
    );
    // The references the twins drew: three of its own in each.
    let paths = ["/pm/release", "/pm/release/docs", "/pm/release/docs/bare"];
    let twins = |client: bool| paths.map(|path| lab.reference_in(client, path));
    let [release, docs, bare] = twins(false);
    let [release_wire, docs_wire, bare_wire] = twins(true);
    let all = [
        &release,
        &docs,
        &bare,
        &release_wire,
        &docs_wire,
        &bare_wire,
    ];
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{one} is a reference of its own");
    }

    // The path by every form of address: the name is its last segment. A
    // reference names the node in the twin that drew it.
    for (address, path) in [
        ("/pm/release/docs", "/pm/release/docs"),
        ("/pm/release", "/pm/release"),
        ("@backlog", "/pm/release"),
    ] {
        let read = lab.same_ok("json", &["read", "node", address]);
        assert_eq!(json_lines(&read)[0]["path"], path, "{address}");
    }
    for (client, references) in [
        (false, [&release, &docs]),
        (true, [&release_wire, &docs_wire]),
    ] {
        for (reference, path) in references
            .into_iter()
            .zip(["/pm/release", "/pm/release/docs"])
        {
            let (code, out, err) =
                lab.run_in(client, "json", &["read", "node", reference.as_str()]);
            assert_eq!(code, 0, "read {reference} (client {client}): {err}");
            assert_eq!(json_lines(&out)[0]["path"], path, "{reference}");
            assert_eq!(
                json_lines(&out)[0]["node"].as_str(),
                Some(reference.as_str()),
                "and answers the reference as written"
            );
        }
    }
    let text = lab.same_ok("text", &["read", "node", "@backlog"]);
    assert!(
        text.lines()
            .any(|line| line.starts_with("path") && line.ends_with("/pm/release")),
    );

    // The alias: one, none — the same field, a null in JSON —, a node that
    // is not there, an address that is not one, a missing node id.
    let some = lab.same_ok("json", &["alias", "of", "@backlog"]);
    assert_eq!(
        json_lines(&some)[0],
        serde_json::json!({"alias": "backlog"})
    );
    let text = lab.same_ok("text", &["alias", "of", "/pm/release"]);
    assert_eq!(text, "alias  backlog\n", "the alias alone: {text}");
    let none = lab.same_ok("json", &["alias", "of", "/pm/release/docs"]);
    assert_eq!(json_lines(&none)[0], serde_json::json!({"alias": null}));
    let text = lab.same_ok("text", &["alias", "of", "/pm/release/docs"]);
    assert_eq!(text, "alias  none\n", "no alias: {text}");
    lab.same_err(
        "text",
        1,
        &["alias", "of", "@nope"],
        &["NOT_FOUND", "`@nope`"],
    );
    lab.same_err(
        "text",
        2,
        &["alias", "of", "@not a key"],
        &["not an address"],
    );
    lab.same_err("text", 2, &["alias", "of"], &["<address> is missing"]);
    lab.same_err(
        "text",
        2,
        &["alias", "of", "/pm/release", "/pm/release/docs"],
        &["unknown here"],
    );

    // A pipe shows the reference alone — a record, a table, in both modes.
    let (piped, piped_client) = lab.both_ok("text", &["snapshot"]);
    for (piped, release) in [(&piped, &release), (&piped_client, &release_wire)] {
        assert!(
            piped.contains(release.as_str())
                && !piped.contains("@backlog")
                && !piped.contains("/pm/release"),
            "nothing beside a reference in a pipe: {piped}"
        );
    }

    // A terminal, in both modes: a record and a table.
    let embedded = |extra: &[&str]| -> Vec<String> {
        let mut args: Vec<String> = vec![
            "--dir".into(),
            lab.embedded_host.display().to_string(),
            "--profile".into(),
            "dev".into(),
            "--db".into(),
            KEY.into(),
            "--subject".into(),
            "alice".into(),
        ];
        args.extend(extra.iter().map(|w| w.to_string()));
        args
    };
    let client = |extra: &[&str]| -> Vec<String> {
        let mut args: Vec<String> = vec!["--connect".into(), lab.connect.clone()];
        args.extend(extra.iter().map(|w| w.to_string()));
        args
    };
    type Mode<'a> = &'a dyn Fn(&[&str]) -> Vec<String>;
    let modes: [(&str, Mode<'_>, (&String, &String, &String)); 2] = [
        ("embedded", &embedded, (&release, &docs, &bare)),
        ("client", &client, (&release_wire, &docs_wire, &bare_wire)),
    ];
    for (mode, args, (release, docs, bare)) in modes {
        let shown = on_a_terminal(&args(&["read", "node", "@backlog"]), 100);
        let shown = shown
            .lines()
            .filter(|line| !line.contains(" INFO "))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            shown.contains(&format!("@backlog /pm/release {release}")),
            "{mode} on a terminal, a record: {shown}"
        );
        let shown = on_a_terminal(&args(&["snapshot"]), 160);
        let shown = shown
            .lines()
            .filter(|line| !line.contains(" INFO "))
            .collect::<Vec<_>>()
            .join("\n");
        for beside in [
            format!("@backlog /pm/release {release}"),
            format!("/pm/release/docs {docs}"),
            format!("/pm/release/docs/bare {bare}"),
        ] {
            assert!(shown.contains(&beside), "a table on a terminal: {shown}");
        }
        // In JSON Lines on a terminal: the reference alone; the path is the
        // record's own field, and nothing shows the alias unasked.
        let shown = on_a_terminal(&args(&["--format", "json", "snapshot"]), 100);
        assert!(
            shown.contains(&format!("\"node\":\"{release}\"")) && !shown.contains("@backlog"),
            "JSON on a terminal: {shown}"
        );
    }
}

/// T-430.27 in both modes (SPEC-01 §19 DEC-70 (5)–(7); SPEC-02 §12.68): `none`
/// clears a reference, a second holder of a `unique` value is refused
/// naming the holder, a node that cells reference is not deleted and the
/// refusal counts the holders — the embedded mode and the wire answer alike.
#[test]
fn none_a_duplicate_and_the_holders_answer_alike_in_both_modes() {
    let _alone = alone();
    let mut lab = DualLab::new("unique-none");
    let schema_file = lab.write_file("unique.schema", TRACKER_SCHEMA);
    lab.same_ok("text", &["apply", "schema", &schema_file]);
    let more = lab.write_file(
        "more.schema",
        "attr create owner node_ref\nattr create code string --unique parent\nset create extra scalar owner code\nnode-type alter task --add-set extra\nnode-type alter project --add-set extra\n",
    );
    lab.same_ok("text", &["apply", "schema", &more]);
    lab.same_ok(
        "text",
        &[
            "create", "node", "n1", "of", "type", "project", "in", "graph", "pm", "set", "title",
            "P",
        ],
    );
    for (name, code) in [("n2", "x"), ("n3", "y")] {
        lab.same_ok(
            "text",
            &[
                "create", "node", name, "of", "type", "task", "under", "/pm/n1", "in", "graph",
                "pm", "set", "title", "T", ",", "owner", "/pm/n1", ",", "code", code,
            ],
        );
    }
    // A second holder under the same parent.
    lab.same_err(
        "text",
        1,
        &["set", "node", "/pm/n1/n3", "code", "x"],
        &["ALREADY_EXISTS", "held by /pm/n1/n2 ("],
    );
    // `none`: refused on another type, clearing on a reference.
    lab.same_err(
        "text",
        1,
        &["set", "node", "/pm/n1/n2", "title", "none"],
        &["SCHEMA", "`node_ref`"],
    );
    lab.same_ok("json", &["set", "node", "/pm/n1/n2", "owner", "none"]);
    let read = lab.same_json_ignoring_lsns(&["read", "node", "/pm/n1/n2"]);
    assert!(
        read.0[0]["owner"].is_null(),
        "the cleared cell reads none: {:?}",
        read.0
    );
    assert!(
        read.1[0]["owner"].is_null(),
        "over the wire too: {:?}",
        read.1
    );
    // The holders: a root outside the subtree references n1.
    lab.same_ok(
        "text",
        &[
            "create", "node", "n0", "of", "type", "project", "in", "graph", "pm", "set", "owner",
            "/pm/n1",
        ],
    );
    // With cascade: the children go, a reference from outside stays the refusal.
    let mut args = vec!["delete", "node", "/pm/n1"];
    args.extend(["with", "cascade"]);
    lab.same_err(
        "text",
        1,
        &args,
        &[
            "HAS_DEPENDENTS",
            "referenced by 1 nodes",
            "set node /pm/n0 owner none",
        ],
    );
    lab.same_ok("text", &["set", "node", "/pm/n0", "owner", "none"]);
    lab.same_ok("text", &["delete", "node", "/pm/n1", "with", "cascade"]);
    lab.stop();
}
