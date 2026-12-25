//! T-316 acceptance — the REAL binary drives every command class on a real
//! database (ARCHITECTURE §13 M3; TASKS.md T-316), one process per command
//! unless a script says otherwise:
//!
//! - SGT-17.1 fresh DB shape · SGT-17.2 bundle idempotence · SGT-17.3 bundle
//!   install correctness (SPEC-01 §17);
//! - SGT-16.3 dry-run fidelity: plan's accept/reject set = commit's (§16);
//! - WPT-7.1 row append batch (one journal record by LSN delta) · WPT-7.3
//!   cascade guard (ordered DelVertex records) · WPT-7.4 action error shape
//!   (SPEC-02 §7);
//! - WPT-8.2 time travel (SPEC-02 §8);
//! - restart / replay identity: the same script on two fresh databases gives
//!   the same state, and a reopen changes nothing.

use icelatte_schema::txn::SchemaOp as Op;
use icelatte_storage::journal::{RecordKind, recover};
use icelatte_tests::evidence;
use icelatte_tx::{Record, RecordData};
use serde_json::Value as Json;
#[path = "support/references.rs"]
mod references;
use references::{drew, is_reference, references};

use std::path::PathBuf;
use std::process::{Output, Stdio};

/// A scratch directory (TASKS.md T-525): never a name that exists,
/// removed when the test that owns it passes, kept when it fails.
fn scratch(name: &str) -> icelatte_tests::scratch::Scratch {
    icelatte_tests::scratch::Scratch::made(&format!("accept-{name}"))
}

/// A fresh Host directory, and a work directory beside it (never inside: a
/// Host with foreign content is refused).
struct Lab {
    /// The tree the lab lives in: the scratch that removes it when the test
    /// passes. Read by nothing — held, for its drop.
    _base: icelatte_tests::scratch::Scratch,
    host: PathBuf,
    work: PathBuf,
    key: &'static str,
}

impl Lab {
    /// The tracker schema (below) applied, on a fresh database.
    fn tracker(name: &str, key: &'static str) -> Self {
        let lab = Self::new(name, key);
        lab.create();
        let file = lab.write("schema.txt", TRACKER);
        let (code, _, stderr) = lab.db(&["apply", "schema", &file]);
        assert_eq!(code, 0, "schema apply: {stderr}");
        lab
    }

    fn new(name: &str, key: &'static str) -> Self {
        let base = scratch(name);
        let lab = Self {
            host: base.join("host"),
            work: base.join("work"),
            key,
            _base: base,
        };
        std::fs::create_dir_all(&lab.host).expect("host dir");
        std::fs::create_dir_all(&lab.work).expect("work dir");
        lab
    }

    fn h(&self) -> &str {
        self.host.to_str().expect("utf8")
    }

    /// `icelatte-cli --host … --db … --profile dev …`, stderr without log lines.
    fn cli<A: AsRef<str>>(&self, args: &[A]) -> (i32, String, String) {
        let mut all: Vec<String> = vec![
            "--host".into(),
            self.h().into(),
            "--profile".into(),
            "dev".into(),
        ];
        all.extend(args.iter().map(|s| s.as_ref().to_string()));
        run(&all)
    }

    /// A database command. `--format <f>` may appear anywhere in `args`;
    /// it is a global flag and goes before the command.
    fn db(&self, args: &[&str]) -> (i32, String, String) {
        let mut all: Vec<String> = vec!["--db".into(), self.key.into()];
        let mut rest: Vec<&str> = Vec::new();
        let mut index = 0;
        while let Some(arg) = args.get(index) {
            if *arg == "--format" {
                all.push("--format".into());
                all.push(args[index + 1].into());
                index += 2;
            } else {
                rest.push(arg);
                index += 1;
            }
        }
        all.extend(rest.iter().map(|s| s.to_string()));
        self.cli(&all)
    }

    fn ok(&self, args: &[&str]) -> String {
        let (code, stdout, stderr) = self.db(args);
        assert_eq!(code, 0, "{args:?} must succeed; stderr: {stderr}");
        stdout
    }

    /// Run, insisting on an exit status; both streams.
    fn runs(&self, code: u8, args: &[&str]) -> (String, String) {
        let (got, stdout, stderr) = self.db(args);
        assert_eq!(got, i32::from(code), "{args:?}: stderr: {stderr}");
        (stdout, stderr)
    }

    fn fails(&self, code: u8, args: &[&str]) -> String {
        let (got, stdout, stderr) = self.db(args);
        assert_eq!(got, i32::from(code), "{args:?}: stderr: {stderr}");
        assert!(
            stdout.is_empty(),
            "a failure writes nothing to stdout: {stdout}"
        );
        stderr
    }

    fn create(&self) {
        let (code, _, stderr) = self.cli(&["create", "database", self.key]);
        assert_eq!(code, 0, "database create: {stderr}");
    }

    fn write(&self, name: &str, text: &str) -> String {
        let path = self.work.join(name);
        std::fs::write(&path, text).expect("write file");
        path.to_str().expect("utf8").to_string()
    }

    fn last_lsn(&self) -> u64 {
        record(&self.ok(&["status", "--format", "json"]))["last_lsn"]
            .as_u64()
            .expect("last_lsn")
    }

    fn state_tag(&self) -> String {
        record(&self.ok(&["verify", "--format", "json"]))["state"]
            .as_str()
            .expect("state")
            .to_string()
    }

    /// The snapshot's data lines (nodes, edges, scalars) — the header aside.
    fn snapshot(&self, extra: &[&str]) -> (u64, Vec<Json>) {
        let mut args = vec!["--format", "json", "snapshot"];
        args.extend(extra.iter().copied());
        let lines = json_lines(&self.ok(&args));
        let header = lines[0].clone();
        assert_eq!(header["kind"], "snapshot");
        let data: Vec<Json> = lines[1..].to_vec();
        (header["epoch"].as_u64().expect("epoch"), data)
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
    } = evidence::output(&argv, |command| command.stdin(Stdio::null()).output())
        .expect("the binary spawns");
    // stderr carries the kernel's log lines (ARCHITECTURE §12.1); only the
    // CLI's own diagnostics matter here.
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

fn record(text: &str) -> Json {
    let lines = json_lines(text);
    assert_eq!(lines.len(), 1, "one record: {text}");
    lines[0].clone()
}

const TRACKER: &str = "graph create pm \"Project management\"
key-type create ordinal dense ordinal
attr create title string
attr create amount i64 --monotonicity increasing
attr create owner node_ref
attr create log vector<i64>
attr create reading vector<f64>
attr create note vector<string>
set create task_meta scalar title amount owner
set create task_table table log reading note
model create task_flow finalizing --initial open open running done@success failed@failure
transition add start --model task_flow --from open --to running --actor human
transition add complete --model task_flow --from running --to done --require amount_gte_10 --require has_owner --actor human
transition add fail --model task_flow --from running --to failed --actor human
node-type create project \"Project\" --model task_flow --key-type ordinal --set task_meta
node-type create task \"Task\" --model task_flow --key-type ordinal --parent project --set task_meta --set task_table
rule create amount_gte_10 attr_cmp(amount,gte,10)
rule create has_owner attr_present(owner)
";

// -- SPEC-01 §17 ---------------------------------------------------------------

/// SGT-17.1: a fresh database is exactly the built-ins — no graphs, no user
/// entities — at epoch 0.
#[test]
fn sgt_17_1_a_fresh_database_dump_is_empty_at_epoch_zero() {
    let lab = Lab::new("fresh", "fresh");
    lab.create();
    let dump = lab.ok(&["dump", "schema"]);
    assert_eq!(
        dump, "kind          catalog\nschema_epoch  0\n",
        "the catalog and nothing in it"
    );
    let lines = json_lines(&lab.ok(&["--format", "json", "dump", "schema"]));
    assert_eq!(
        lines,
        vec![serde_json::json!({"kind": "catalog", "schema_epoch": 0})]
    );
    let status = record(&lab.ok(&["status", "--format", "json"]));
    assert_eq!(status["schema_epoch"], 0);
    assert_eq!(status["last_lsn"], 0, "an empty journal");
    let (epoch, data) = lab.snapshot(&[]);
    assert_eq!(epoch, 0);
    assert!(data.is_empty(), "zero graphs, zero nodes: {data:?}");
    let bundles = lab.ok(&["list", "bundles"]);
    assert!(
        bundles.contains("process-mgmt")
            && bundles.contains("state-driver")
            && bundles.contains("analytics")
    );
    assert!(bundles.contains("false"), "nothing installed yet");
}

/// SGT-17.2: install twice — the second run is a no-op: nothing applied, the
/// epoch grew only once, the state is byte-for-byte what it was.
#[test]
fn sgt_17_2_a_second_install_is_a_no_op() {
    let lab = Lab::new("idempotent", "pm");
    lab.create();
    let first = record(&lab.ok(&["--format", "json", "install", "bundle", "process-mgmt"]));
    assert_eq!(first["applied"], 10);
    assert_eq!(first["installed"], true);
    assert_eq!(first["schema_epoch"], 1);
    let state = lab.state_tag();
    let lsn = lab.last_lsn();

    let again = record(&lab.ok(&["--format", "json", "install", "bundle", "process-mgmt"]));
    assert_eq!(again["applied"], 0, "everything existed");
    assert_eq!(again["skipped"], 10);
    assert_eq!(again["installed"], false);
    assert_eq!(again["schema_epoch"], 1, "the epoch grew only once");
    assert_eq!(lab.state_tag(), state, "state unchanged");
    assert_eq!(lab.last_lsn(), lsn, "and nothing was journaled");
    let listed = lab.ok(&["--format", "json", "list", "bundles"]);
    let rows: Vec<(String, bool)> = json_lines(&listed)
        .iter()
        .map(|l| {
            (
                l["bundle"].as_str().expect("bundle").to_string(),
                l["installed"].as_bool().expect("installed"),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("process-mgmt".into(), true),
            ("state-driver".into(), false),
            ("analytics".into(), false)
        ],
        "shipped in order; only process-mgmt installed"
    );
}

/// SGT-17.3: after `schema bundle install process-mgmt` every declared
/// entity is in the catalog, and a graph is instantiable per the bundle: its
/// root type takes a node and the bundled transitions move it.
#[test]
fn sgt_17_3_process_mgmt_installs_completely_and_is_instantiable() {
    let lab = Lab::new("bundle", "pm");
    lab.create();
    lab.ok(&["install", "bundle", "process-mgmt"]);
    let dump: Vec<Json> = json_lines(&lab.ok(&["--format", "json", "dump", "schema"]));
    let has = |k: &str, name: &str| {
        dump.iter()
            .any(|line| line["kind"] == k && line["key"] == name)
    };
    for op in icelatte::bundles::process_mgmt().ops {
        let present = match &op {
            Op::CreateKeyType(k) => has("key_type", k.key.as_str()),
            Op::CreateEnum(e) => has("enum", e.key.as_str()),
            Op::CreateAttribute(a) => has("attribute", a.key.as_str()),
            Op::CreateAttributeSet(s) => has("set", s.key.as_str()),
            Op::CreateStateModel(m) => has("state_model", m.key.as_str()),
            Op::AddTransition(t) => has("transition", t.key.as_str()),
            Op::CreateNodeType(n) => has("node_type", n.key.as_str()),
            Op::CreateRule(r) => has("rule", r.key.as_str()),
            other => panic!("the bundle grew an op this test does not read: {other:?}"),
        };
        assert!(present, "the dump carries {op:?}");
    }
    // The bundle ships types, not graphs: the tenant makes the graph.
    let graph = lab.write("graph.txt", "graph create pm \"Project management\"\n");
    lab.ok(&["apply", "schema", &graph]);
    let created = record(&lab.ok(&[
        "--format",
        "json",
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
        "'Ship it'",
        ",",
        "task_status",
        "open",
    ]));
    assert!(
        is_reference(
            created["node"]
                .as_str()
                .expect("the creation names its node")
        ),
        "the first node, by the reference the kernel drew: {created}"
    );
    let moved = record(&lab.ok(&["--format", "json", "fire", "task_start", "on", "/pm/n1"]));
    assert_eq!(moved["from"], "open");
    assert_eq!(moved["to"], "running");
}

// -- SPEC-01 §16 ---------------------------------------------------------------

/// SGT-16.3: `plan` then `commit` — the accept/reject set is the same. A
/// file with one rejected op: the plan says which, the commit refuses the
/// whole txn naming it, nothing changes; the accepted ops alone then commit
/// and match the plan's verdicts.
#[test]
fn sgt_16_3_the_plan_verdicts_are_the_commit_verdicts() {
    let lab = Lab::new("plan", "pm");
    lab.create();
    lab.ok(&["install", "bundle", "process-mgmt"]);
    let before = (lab.state_tag(), lab.last_lsn());

    // `task_title` exists (the bundle): the duplicate is rejected; so is a
    // set naming an attribute that does not exist; a new attribute and a new
    // graph are accepted. (An unknown `--codec` name is NOT a rejection
    // here: it is checked when a part is written — BACKLOG ED-09.)
    let mixed = lab.write(
        "mixed.txt",
        "attr create task_title string\n\
         attr create estimate decimal(10,2)\n\
         set create task_extra scalar nosuch_attr\n\
         graph create extra \"Extra\"\n",
    );
    // A plan with rejections exits 1 — and still prints every verdict. The
    // plan numbers ITS steps (a set is two: the set, then its members), so
    // the test reads the plan's own table rather than counting lines.
    let (plan_out, plan_err) = lab.runs(1, &["--format", "json", "plan", "schema", &mixed]);
    let plan = json_lines(&plan_out);
    let total = plan.len();
    assert!(
        plan_err.contains(&format!("2 of {total} op(s) would be rejected")),
        "{plan_err}"
    );
    let rejected: Vec<&Json> = plan.iter().filter(|p| p["accepted"] == false).collect();
    assert_eq!(rejected.len(), 2, "{plan_out}");
    let error = |p: &Json| p["error"].as_str().unwrap_or("").to_string();
    assert!(
        error(rejected[0]).contains("task_title"),
        "{}",
        error(rejected[0])
    );
    assert!(
        error(rejected[1]).contains("nosuch_attr"),
        "{}",
        error(rejected[1])
    );
    let first_rejected = rejected[0]["op"].as_u64().expect("op index");
    assert_eq!(
        plan.iter()
            .map(|p| p["op"].as_u64().expect("op"))
            .collect::<Vec<u64>>(),
        (0..total as u64).collect::<Vec<u64>>(),
        "one verdict per planned step, in order"
    );

    // The commit refuses the whole txn and names the plan's first rejected step.
    let stderr = lab.fails(1, &["apply", "schema", &mixed]);
    assert!(
        stderr.contains(&format!("op[{first_rejected}]")),
        "the commit names the same first rejected op: {stderr}"
    );
    assert_eq!(
        (lab.state_tag(), lab.last_lsn()),
        before,
        "atomic: nothing applied, nothing journaled"
    );

    let good = lab.write(
        "good.txt",
        "attr create estimate decimal(10,2)\nset create task_extra scalar estimate\ngraph create extra \"Extra\"\n",
    );
    let plan = json_lines(&lab.ok(&["--format", "json", "plan", "schema", &good]));
    assert!(plan.iter().all(|p| p["accepted"] == true));
    let applied = record(&lab.ok(&["--format", "json", "apply", "schema", &good]));
    assert_eq!(applied["ops"], 3);
    assert_eq!(applied["schema_epoch"], 2, "one epoch for the one txn");
    let dump = lab.ok(&["dump", "schema"]);
    assert!(
        dump.contains("estimate") && dump.contains("decimal"),
        "{dump}"
    );
}

// -- SPEC-02 §7 ----------------------------------------------------------------

/// `(k, log, reading, note)` of one expected row — `None` = omitted.
type ExpectedRow = (u64, Option<i64>, Option<f64>, Option<String>);

/// WPT-7.1: one ROW_APPEND of 1000 rows over three columns with gaps — one
/// journal record (LSN delta 3: BEGIN, the record, COMMIT), and the column
/// reads return exactly the written cells, aligned per SPEC-01 §6.
#[test]
fn wpt_7_1_a_row_append_batch_is_one_record_and_reads_back_aligned() {
    let lab = Lab::tracker("rows", "pm");
    lab.ok(&[
        "create", "node", "n2", "of", "type", "project", "in", "graph", "pm", "set", "title", "P",
    ]);
    lab.ok(&[
        "create", "node", "n3", "of", "type", "task", "under", "/pm/n2", "in", "graph", "pm",
        "set", "title", "T",
    ]);

    // Row i sits at k = i + the gaps before it; every 10th row skips one k
    // and leaves `note` out; every 7th leaves `reading` out.
    let mut rows = String::new();
    let mut expected: Vec<ExpectedRow> = Vec::new();
    let mut k = 0u64;
    for i in 0..1000u64 {
        let skip = u32::from(i % 10 == 0 && i > 0);
        k += u64::from(skip);
        // A row as the sentence writes it: `( [<n> {,}] <scalar> <value> {, …} )`.
        let mut cells = Vec::new();
        if skip > 0 {
            cells.push(skip.to_string());
        }
        cells.push(format!("log {}", i * 3));
        if i % 7 != 0 {
            cells.push(format!("reading {}", i as f64 / 4.0));
        }
        if i % 10 != 0 {
            cells.push(format!("note 'row {i}'"));
        }
        if i > 0 {
            rows.push_str(", ");
        }
        rows.push_str(&format!("( {} )", cells.join(", ")));
        expected.push((
            k,
            Some((i * 3) as i64),
            (i % 7 != 0).then_some(i as f64 / 4.0),
            (i % 10 != 0).then_some(format!("row {i}")),
        ));
        k += 1;
    }
    let script = lab.write(
        "rows.lcli",
        &format!(
            r#"append rows to /pm/n2/n3 in task_table rows ( {rows} )
"#
        ),
    );
    let before = lab.last_lsn();
    lab.ok(&["script", &script]);
    assert_eq!(
        lab.last_lsn() - before,
        3,
        "one journal record: BEGIN, ROW_APPEND, COMMIT"
    );

    let lines = json_lines(&lab.ok(&[
        "--format", "json", "cursor", "of", "key", "type", "ordinal", "showing", "log", ",",
        "reading", ",", "note",
    ]));
    assert_eq!(lines.len(), 1000, "one aligned row per appended row");
    // The node by the reference the kernel drew: one for all the rows.
    let node = json_lines(&lab.ok(&["--format", "json", "read", "node", "/pm/n2/n3"]))[0]["node"]
        .as_str()
        .expect("the read names its node")
        .to_string();
    assert!(is_reference(&node), "{node} is a reference");
    for (line, (k, log, reading, note)) in lines.iter().zip(&expected) {
        assert_eq!(line["node"], node, "the node by its reference");
        assert_eq!(line["k"], *k, "k alignment per SPEC-01 §6");
        assert_eq!(line["log"]["value"], log.expect("log always written"));
        match reading {
            Some(value) => assert_eq!(line["reading"]["value"].as_f64(), Some(*value)),
            None => assert_eq!(line["reading"], Json::Null, "an omitted cell is absent"),
        }
        match note {
            Some(text) => assert_eq!(line["note"]["value"], text.as_str()),
            None => assert_eq!(line["note"], Json::Null),
        }
    }
    // The single-attribute cursor is the one-column case: same cells.
    let log = json_lines(&lab.ok(&["--format", "json", "cursor", "of", "column", "log"]));
    assert_eq!(log.len(), 1000);
    for (line, (k, value, _, _)) in log.iter().zip(&expected) {
        assert_eq!(
            (line["k"].as_u64(), line["value"].as_i64()),
            (Some(*k), *value)
        );
    }
}

/// WPT-7.3: DELETE_NODE of a parent with live children and no cascade is
/// `HAS_DEPENDENTS` and deletes nothing; with cascade the subtree goes, and
/// the journal shows the DelVertex records children first.
#[test]
fn wpt_7_3_cascade_guard_through_the_binary() {
    let lab = Lab::tracker("cascade", "pm");
    let script = lab.write(
        "tree.lcli",
        r#"create node n4 of type project in graph pm set title P
create node n5 of type task under /pm/n4 in graph pm set title T1
create node n6 of type task under /pm/n4 in graph pm set title T2
"#,
    );
    lab.ok(&["script", &script]);
    let (before_at, before) = lab.snapshot(&[]);
    assert_eq!(before.iter().filter(|l| l["kind"] == "node").count(), 3);

    let stderr = lab.fails(1, &["delete", "node", "/pm/n4"]);
    assert!(stderr.contains("HAS_DEPENDENTS"), "{stderr}");
    let (_, after) = lab.snapshot(&[]);
    assert_eq!(after, before, "nothing deleted");

    lab.ok(&["delete", "node", "/pm/n4", "with", "cascade"]);
    let (_, after) = lab.snapshot(&[]);
    assert!(after.is_empty(), "the whole subtree is gone: {after:?}");

    // The references of the three, read before the deletion — a reference
    // is the kernel's to draw (DEC-77), and the journal names the nodes by
    // the ones it drew — read as of the epoch before the deletion.
    let (_, before) = lab.snapshot(&["at", "epoch", &before_at.to_string()]);
    let titled = |value: &str| {
        before
            .iter()
            .find(|l| l["kind"] == "scalar" && l["attr"] == "title" && l["value"] == value)
            .map(|l| l["node"].as_str().expect("a reference").to_string())
            .expect("the node titled so")
    };
    let (root, first, second) = (titled("P"), titled("T1"), titled("T2"));

    // The journal: the last txn is DelVertex records, children before parents.
    let mut txns = Vec::new();
    recover(&lab.host.join("pm").join("journal"), |txn| {
        let records: Vec<Record> = txn
            .records
            .iter()
            .filter(|r| r.kind != RecordKind::Commit && r.kind != RecordKind::BeginTxn)
            .map(|r| Record::decode(r.kind, &r.payload).expect("record decodes"))
            .collect();
        txns.push(records);
    })
    .expect("journal recovers");
    let deletes: Vec<icelatte_core::ids::NodeRef> = txns
        .last()
        .expect("the delete txn")
        .iter()
        .map(|r| match &r.data {
            RecordData::DelVertex { node } => *node,
            other => panic!("expected DelVertex, got {other:?}"),
        })
        .collect();
    let deleted: Vec<String> = deletes.iter().map(|n| n.text()).collect();
    assert_eq!(
        deleted,
        [second, first, root],
        "children before parents; siblings by creation descending"
    );
}

/// WPT-7.4: ACTION with two unmet rules is `REQUIREMENTS_UNMET` and names
/// them; once they are met the same command succeeds — no schema change.
#[test]
fn wpt_7_4_an_action_names_its_unmet_rules_then_succeeds() {
    let lab = Lab::tracker("action", "pm");
    let script = lab.write(
        "setup.lcli",
        r#"create node n7 of type project in graph pm set title P
create node n8 of type task under /pm/n7 in graph pm set title T
fire start on /pm/n7/n8
"#,
    );
    lab.ok(&["script", &script]);
    let stderr = lab.fails(1, &["fire", "complete", "on", "/pm/n7/n8"]);
    assert!(stderr.contains("REQUIREMENTS_UNMET"), "{stderr}");
    assert!(
        stderr.contains("amount_gte_10") && stderr.contains("has_owner"),
        "the hint lists the failing rule keys: {stderr}"
    );
    let stderr = lab.fails(1, &["fire", "complete", "on", "/pm/n7/n8"]);
    assert!(
        stderr.contains("REQUIREMENTS_UNMET"),
        "still unmet: {stderr}"
    );
    lab.ok(&["set", "node", "/pm/n7/n8", "amount", "20"]);
    lab.ok(&["set", "node", "/pm/n7/n8", "owner", "node:/pm/n7"]);
    let done = record(&lab.ok(&["--format", "json", "fire", "complete", "on", "/pm/n7/n8"]));
    assert_eq!(done["from"], "running");
    assert_eq!(done["to"], "done");
}

// -- SPEC-02 §8 ----------------------------------------------------------------

/// WPT-8.2: a snapshot at an older epoch is exactly the view at that time;
/// the time-travel read leaves the current state unchanged.
#[test]
fn wpt_8_2_time_travel_reads_an_older_exact_view_and_changes_nothing() {
    let lab = Lab::tracker("travel", "pm");
    lab.ok(&[
        "create", "node", "n9", "of", "type", "project", "in", "graph", "pm", "set", "title", "one",
    ]);
    let (e1, s1) = lab.snapshot(&[]);
    lab.ok(&[
        "create", "node", "n10", "of", "type", "task", "under", "/pm/n9", "in", "graph", "pm",
        "set", "title", "two",
    ]);
    lab.ok(&["set", "node", "/pm/n9", "title", "renamed"]);
    let (e2, s2) = lab.snapshot(&[]);
    assert_ne!(s1, s2);
    assert!(e2 > e1);
    let tag_before = lab.state_tag();

    let (at, older) = lab.snapshot(&["at", "epoch", &e1.to_string()]);
    assert_eq!(at, e1, "the view is as of the requested epoch");
    assert_eq!(older, s1, "the older view is exact");
    assert!(
        older
            .iter()
            .any(|l| l["kind"] == "scalar" && l["value"] == "one"),
        "the title before the rename: {older:?}"
    );
    assert_eq!(older.iter().filter(|l| l["kind"] == "node").count(), 1);

    let (now, current) = lab.snapshot(&[]);
    assert_eq!(
        current, s2,
        "replay of the current state is unchanged after the travel read"
    );
    assert_eq!(now, e2, "and nothing was journaled by it");
    assert_eq!(lab.state_tag(), tag_before);
}

// -- restart / replay identity ---------------------------------------------------

/// The same script on two fresh databases gives the same state — once each
/// reference stands for the other, for each kernel drew its own (DEC-77);
/// every CLI command is a reopen, so reading again after "restarting" is the
/// same read, the references among it.
#[test]
fn the_same_work_gives_the_same_state_on_two_databases_and_survives_restarts() {
    let work = r#"create node n11 of type project in graph pm set title P
create node n12 of type task under /pm/n11 in graph pm set title T , amount 3
append rows to /pm/n11/n12 in task_table rows ( ( log 1 , reading 1.5 , note a ) , ( log 2 , note b ) )
fire start on /pm/n11/n12
link /pm/n11 to /pm/n11/n12 as and
"#;
    let mut states = Vec::new();
    for name in ["db-a", "db-b"] {
        let lab = Lab::tracker(name, "pm");
        let script = lab.write("work.lcli", work);
        lab.ok(&["script", &script]);
        let (tag, read) = (lab.state_tag(), lab.ok(&["--format", "json", "snapshot"]));
        // A checkpoint, then "restart" (every command is a reopen): the same
        // state, the same read.
        lab.ok(&["checkpoint"]);
        assert_eq!(lab.state_tag(), tag, "replay identity across a checkpoint");
        assert_eq!(
            lab.ok(&["--format", "json", "snapshot"]),
            read,
            "the same read after it"
        );
        states.push((tag, read));
    }
    assert_ne!(
        states[0].1, states[1].1,
        "each kernel drew its own references"
    );
    assert_eq!(
        drew(&states[0].1),
        drew(&states[1].1),
        "two fresh databases, one workload: the same read, the references alike"
    );
}

/// Inside a script: a failing command inside an explicit txn aborts it —
/// nothing of the txn is applied (WPT-5.2, CLI form); a failing line stops
/// the script and names its line, what ran before it stands.
#[test]
fn a_failing_command_aborts_the_txn_and_stops_the_script_at_its_line() {
    let lab = Lab::tracker("abort", "pm");
    let script = lab.write(
        "aborted.lcli",
        r#"create node n13 of type project in graph pm set title P
begin txn
create node n14 of type task under /pm/n13 in graph pm set title kept?
fire nosuch_transition on /pm/n13/n14
commit txn
"#,
    );
    let (code, stdout, stderr) = lab.db(&["script", &script]);
    assert_eq!(code, 1);
    assert!(stdout.contains("txn  open"), "the txn opened: {stdout}");
    // The lines before the failure ran: two creations, each answering a
    // reference the kernel drew — two of its own.
    let drawn = references(&stdout);
    assert_eq!(drawn.len(), 2, "{stdout}");
    assert!(
        stdout.contains(&format!("node  {}", drawn[0]))
            && stdout.contains(&format!("node  {}", drawn[1])),
        "the lines before the failure ran: {stdout}"
    );
    assert!(
        !stdout.contains("committed"),
        "and never committed: {stdout}"
    );
    assert!(
        stderr.contains("line 4"),
        "the failing line is named: {stderr}"
    );
    assert!(
        stderr.contains("NOT_FOUND") && stderr.contains("nosuch_transition"),
        "{stderr}"
    );

    let (_, data) = lab.snapshot(&[]);
    assert_eq!(
        data.iter().filter(|l| l["kind"] == "node").count(),
        1,
        "only the project: nothing of the txn"
    );
    let status = record(&lab.ok(&["status", "--format", "json"]));
    assert_eq!(status["in_txn"], false);
}

/// Cursors page inside a script: open, fetch by id, close — every row once,
/// in one `(node_id, k)` sequence, whatever the page size.
#[test]
fn a_script_pages_a_cursor_by_id_without_loss_or_duplication() {
    let lab = Lab::tracker("paging", "pm");
    let rows: String = (0..300u64)
        .map(|i| format!("( log {i}, reading {} )", i as f64))
        .collect::<Vec<_>>()
        .join(", ");
    let script = lab.write(
        "page.lcli",
        &format!(
            r#"create node n15 of type project in graph pm set title P
create node n16 of type task under /pm/n15 in graph pm set title T
append rows to /pm/n15/n16 in task_table rows ( {rows} )
open cursor of column log
fetch cursor 1 rows 7
fetch cursor 1 rows 1000
close cursor 1
"#
        ),
    );
    let out = lab.ok(&["script", &script, "--format", "json"]);
    let lines = json_lines(&out);
    let opened = lines
        .iter()
        .position(|l| l["cursor"] == 1)
        .expect("cursor open printed the id");
    assert!(lines[opened + 1]["k"] == 0, "the first page starts at k 0");
    let rows: Vec<&Json> = lines.iter().filter(|l| l.get("k").is_some()).collect();
    let ks: Vec<u64> = rows.iter().map(|r| r["k"].as_u64().expect("k")).collect();
    assert_eq!(
        ks,
        (0..300).collect::<Vec<u64>>(),
        "every row once, in order"
    );
    assert!(
        lines.iter().any(|l| l["closed"] == true),
        "the cursor is closed: {out}"
    );
}

/// T-317: the schema grammar carries DEC-07 / DEC-08 — `node-type alter`,
/// `attr deprecate`, `attr remove` — and the predicate whitelist is closed
/// at the grammar: an unknown form or an embedded expression is a usage
/// error that names the whitelist (SGT-13.1, the parser's half).
#[test]
fn t_317_the_schema_grammar_carries_the_dec_ops_and_keeps_the_whitelist_closed() {
    let lab = Lab::tracker("dec-ops", "pm");
    let file = lab.write(
        "evolve.txt",
        "attr create estimate decimal(10,2)\n\
         set create task_cost scalar estimate\n\
         node-type alter task --add-set task_cost\n",
    );
    let applied = record(&lab.ok(&["--format", "json", "apply", "schema", &file]));
    assert_eq!(applied["ops"], 3, "three file lines");
    lab.ok(&[
        "create", "node", "n17", "of", "type", "project", "in", "graph", "pm", "set", "title", "P",
    ]);
    lab.ok(&[
        "create", "node", "n18", "of", "type", "task", "under", "/pm/n17", "in", "graph", "pm",
        "set", "title", "T",
    ]);
    lab.ok(&["set", "node", "/pm/n17/n18", "estimate", "12.34"]);

    // The attached attribute is part of the live type: it dumps, it takes writes.
    let dump = lab.ok(&["--format", "json", "dump", "schema"]);
    assert!(
        dump.contains("\"estimate\"") && dump.contains("\"task_cost\""),
        "{dump}"
    );

    let deprecate = lab.write("deprecate.txt", "attr deprecate estimate\n");
    lab.ok(&["apply", "schema", &deprecate]);
    let stderr = lab.fails(1, &["set", "node", "/pm/n17/n18", "estimate", "99.99"]);
    assert!(stderr.contains("is deprecated"), "{stderr}");
    let dump = json_lines(&lab.ok(&["--format", "json", "dump", "schema"]));
    let estimate: Vec<&Json> = dump
        .iter()
        .filter(|line| line["kind"] == "attribute" && line["key"] == "estimate")
        .collect();
    assert_eq!(estimate.len(), 1);
    assert_eq!(estimate[0]["deprecated"], true, "{:?}", estimate[0]);
    let others: Vec<bool> = dump
        .iter()
        .filter(|line| line["kind"] == "attribute" && line["key"] != "estimate")
        .map(|line| line["deprecated"].as_bool().expect("deprecated"))
        .collect();
    assert!(others.iter().all(|d| !d), "only `estimate` is deprecated");
    // Removing the attribute while a cell holds it is the kernel's R13 word.
    let remove = lab.write("remove.txt", "attr remove estimate\n");
    let (_, stderr) = lab.runs(1, &["apply", "schema", &remove]);
    assert!(
        stderr.contains("R13_IN_USE") && stderr.contains("live cell"),
        "{stderr}"
    );

    // The whitelist is closed: no unknown form, no embedded expression.
    let unknown = lab.write("unknown.txt", "rule create r unknown_form(title)\n");
    let (_, stderr) = lab.runs(2, &["plan", "schema", &unknown]);
    assert!(
        stderr.contains("not a whitelisted predicate form") && stderr.contains("attr_present"),
        "{stderr}"
    );
    let expression = lab.write("expression.txt", "rule create r \"title == 'x'\"\n");
    let (_, stderr) = lab.runs(2, &["plan", "schema", &expression]);
    assert!(stderr.contains("not a predicate"), "{stderr}");
    let bad_flag = lab.write("bad.txt", "node-type alter task --add-set nope\n");
    let (_, stderr) = lab.runs(1, &["apply", "schema", &bad_flag]);
    assert!(
        stderr.contains("nope") && stderr.contains("not found"),
        "{stderr}"
    );
}

/// T-317 — journal time through the binary (SPEC-03 §9.12). One process per
/// command, so every command after the first restores the time from the
/// journal: forward only, `NOT_MONOTONE` otherwise and nothing appended; a
/// deadline fires as a timer-authored `ACTION` in the same unit;
/// `status` reports the time.
#[test]
fn t_317_journal_time_moves_forward_only_and_is_restored_by_the_next_process() {
    let lab = Lab::tracker("journal-time", "jtime");
    let file = lab.write(
        "timed.txt",
        "transition add review --model task_flow --from open --to running --actor human \
         --deadline 100 --on-deadline lapse\n\
         transition add lapse --model task_flow --from open --to running\n",
    );
    assert_eq!(lab.db(&["apply", "schema", &file]).0, 0);
    lab.ok(&[
        "create", "node", "n19", "of", "type", "project", "in", "graph", "pm", "set", "title", "P",
    ]);
    let status = record(&lab.ok(&["status", "--format", "json"]));
    assert_eq!(status["logical_us"], 0, "journal time starts at 0");

    let advanced = record(&lab.ok(&["--format", "json", "advance", "time", "to", "50000"]));
    assert_eq!(advanced["to_us"], 50_000);
    assert_eq!(advanced["fired"], 0);
    assert_eq!(advanced["firings"], serde_json::json!([]));

    // In place and backwards are refused; nothing moves, nothing is appended.
    let lsn = lab.last_lsn();
    for to_us in ["50000", "10"] {
        let stderr = lab.fails(1, &["advance", "time", "to", to_us]);
        assert!(
            stderr.contains("NOT_MONOTONE") && stderr.contains("never goes backwards"),
            "{stderr}"
        );
    }
    let stderr = lab.fails(2, &["advance", "time", "to", "soon"]);
    assert!(stderr.contains("journal time in µs"), "{stderr}");
    assert_eq!(lab.last_lsn(), lsn, "a refusal appends no unit");
    let status = record(&lab.ok(&["status", "--format", "json"]));
    assert_eq!(status["logical_us"], 50_000);

    // Past the deadline of `review` the engine fires `lapse` — journaled in
    // the same unit as the time record, authored by the timer. The firing
    // names the node by the reference the kernel drew for it (DEC-77).
    let node = record(&lab.ok(&["--format", "json", "read", "node", "/pm/n19"]));
    let n19 = node["node"].as_str().expect("the read names its node");
    assert!(is_reference(n19), "{n19} is a reference");
    let advanced = record(&lab.ok(&["--format", "json", "advance", "time", "to", "200000"]));
    assert_eq!(advanced["to_us"], 200_000);
    assert_eq!(advanced["fired"], 1);
    assert_eq!(
        advanced["firings"],
        serde_json::json!([format!("{n19}:lapse")])
    );
    let node = record(&lab.ok(&["--format", "json", "read", "node", "/pm/n19"]));
    assert_eq!(node["state"], "running", "{node}");
    let mut units = Vec::new();
    recover(&lab.host.join("jtime").join("journal"), |txn| {
        units.push(
            txn.records
                .iter()
                .filter(|r| r.kind != RecordKind::Commit && r.kind != RecordKind::BeginTxn)
                .map(|r| Record::decode(r.kind, &r.payload).expect("record decodes"))
                .collect::<Vec<Record>>(),
        );
    })
    .expect("journal recovers");
    let last = units.pop().expect("the unit");
    assert_eq!(
        last.iter().map(|r| r.kind()).collect::<Vec<RecordKind>>(),
        vec![RecordKind::AdvanceTime, RecordKind::Action],
        "the time record, then the firing"
    );
    assert_eq!(last[0].data, RecordData::AdvanceTime { to_us: 200_000 });
    let RecordData::Action {
        node,
        transition,
        actor,
        subject,
        from,
        to,
        ..
    } = &last[1].data
    else {
        panic!("the firing is an Action record: {:?}", last[1]);
    };
    assert_eq!(
        *node,
        icelatte_core::ids::NodeRef::parse_text(n19).expect("a reference"),
        "the node the kernel drew it for"
    );
    assert_eq!(transition.as_str(), "lapse");
    assert_eq!(*actor, icelatte_schema::entities::ActorClass::Timer);
    assert_eq!(subject, "timer");
    assert_eq!((from.as_str(), to.as_str()), ("open", "running"));
    let status = record(&lab.ok(&["status", "--format", "json"]));
    assert_eq!(status["logical_us"], 200_000);
    lab.runs(0, &["verify", "--format", "json"]);
}

/// T-325 — a GUARD edge's params through the binary (SPEC-01 §19 DEC-13):
/// `--guard <sigma>,<tau>,lag=<ms>,predicate=<rule>`. The two worked examples
/// of BACKLOG SQ-61 in one script: a source whose predicate holds arms the
/// guard and its lag counts from that moment; a source whose predicate does
/// not hold leaves its target waiting, and `blockers` says why.
#[test]
fn t_325_a_guard_takes_a_lag_and_a_predicate_through_the_binary() {
    let lab = Lab::tracker("guard-params", "guards");
    let file = lab.write(
        "guard.txt",
        "rule create amount_small attr_cmp(amount,lte,1000)\n\
         transition add auto_settle --model task_flow --from running --to done\n",
    );
    assert_eq!(lab.db(&["apply", "schema", &file]).0, 0);
    lab.ok(&[
        "create", "node", "n20", "of", "type", "project", "in", "graph", "pm", "set", "title", "P",
    ]);
    let parent = "/pm/n20";
    for (i, amount) in ["500", "5000"].into_iter().enumerate() {
        // `S_i` and `T_i` are the project's children, by their paths.
        let (source, target) = (format!("{parent}/s{i}"), format!("{parent}/t{i}"));
        lab.ok(&[
            "create",
            "node",
            &format!("s{i}"),
            "of",
            "type",
            "task",
            "under",
            parent,
            "in",
            "graph",
            "pm",
            "set",
            "title",
            &format!("S{i}"),
        ]);
        lab.ok(&["fire", "start", "on", &source]);
        lab.ok(&["set", "node", &source, "amount", amount]);
        lab.ok(&[
            "create",
            "node",
            &format!("t{i}"),
            "of",
            "type",
            "task",
            "under",
            parent,
            "in",
            "graph",
            "pm",
            "set",
            "title",
            &format!("T{i}"),
        ]);
        lab.ok(&["fire", "start", "on", &target]);
    }

    // The grammar: σ, τ, then the named params in any order.
    for (source, target) in [("/pm/n20/s0", "/pm/n20/t0"), ("/pm/n20/s1", "/pm/n20/t1")] {
        lab.ok(&[
            "link",
            source,
            "to",
            target,
            "as",
            "guard",
            "with",
            "guard",
            "failed",
            ",",
            "auto_settle",
            "with",
            "lag",
            "5000",
            "with",
            "predicate",
            "amount_small",
        ]);
    }
    // A malformed guard is a usage error that names the slot.
    let stderr = lab.fails(
        2,
        &[
            "link",
            "/pm/n20/s0",
            "to",
            "/pm/n20/t0",
            "as",
            "guard",
            "with",
            "guard",
            "failed",
        ],
    );
    assert!(
        stderr.contains("`,` is expected after `with guard <value>, <value>`"),
        "{stderr}"
    );
    let stderr = lab.fails(
        2,
        &[
            "link",
            "/pm/n20/s0",
            "to",
            "/pm/n20/t0",
            "as",
            "guard",
            "with",
            "guard",
            "failed",
            ",",
            "auto_settle",
            "with",
            "lag",
            "soon",
        ],
    );
    assert!(stderr.contains("is not a lag: `with lag <ms>`"), "{stderr}");
    let stderr = lab.fails(
        2,
        &[
            "link",
            "/pm/n20/s0",
            "to",
            "/pm/n20/t0",
            "as",
            "guard",
            "with",
            "guard",
            "failed",
            ",",
            "auto_settle",
            "with",
            "predicate",
            "'attr_cmp(amount,gte,5)'",
        ],
    );
    assert!(
        stderr.contains("a rule's key, not a predicate call: `attr_cmp(amount,gte,5)`"),
        "{stderr}"
    );
    // An unknown rule is the kernel's word.
    let stderr = lab.fails(
        1,
        &[
            "link",
            "/pm/n20/s0",
            "to",
            "/pm/n20/t0",
            "as",
            "guard",
            "with",
            "guard",
            "failed",
            ",",
            "auto_settle",
            "with",
            "predicate",
            "nope",
        ],
    );
    assert!(
        stderr.contains("SCHEMA") && stderr.contains("predicate=nope"),
        "{stderr}"
    );

    // Both sources reach σ; the small one's predicate holds.
    lab.ok(&["fire", "fail", "on", "/pm/n20/s0"]);
    lab.ok(&["fire", "fail", "on", "/pm/n20/s1"]);
    let waiting = record(&lab.ok(&["--format", "json", "read", "node", "/pm/n20/t1"]));
    assert_eq!(
        waiting["state"], "running",
        "the over-limit source does not arm it"
    );
    let blockers = json_lines(&lab.ok(&["--format", "json", "blockers", "of", "/pm/n20/t1"]));
    let pending: Vec<&Json> = blockers
        .iter()
        .filter(|line| line["kind"] == "pending_guard")
        .collect();
    assert_eq!(pending.len(), 1, "{blockers:?}");
    assert!(
        pending[0]["detail"].as_str().is_some_and(|d| {
            // The source by the reference the kernel drew for it.
            d.contains(&format!(
                "rule `amount_small` does not hold on source {}",
                record(&lab.ok(&["--format", "json", "read", "node", "/pm/n20/s1"]))["node"]
                    .as_str()
                    .expect("the read names its node")
            ))
        }),
        "{blockers:?}"
    );
    // Five seconds of journal time later the small one's target is done.
    lab.ok(&["advance", "time", "to", "4999999"]);
    let early = record(&lab.ok(&["--format", "json", "read", "node", "/pm/n20/t0"]));
    assert_eq!(early["state"], "running", "not before the lag elapsed");
    lab.ok(&["advance", "time", "to", "5000000"]);
    let done = record(&lab.ok(&["--format", "json", "read", "node", "/pm/n20/t0"]));
    assert_eq!(
        done["state"], "done",
        "armed at the `fail`, fired five seconds later"
    );
    // The next process restores the edge from the journal.
    let again = record(&lab.ok(&["--format", "json", "read", "node", "/pm/n20/t0"]));
    assert_eq!(again["state"], "done");
}

/// T-321 — the cursor kernels through the binary (SPEC-02 §12.14): each
/// node's cells folded per node — the last, the last `k`, one value — where
/// the plain cursor lists every cell.
#[test]
fn t_321_the_cursor_kernels_fold_each_node_s_cells() {
    let lab = Lab::tracker("cursor-kernels", "kernels");
    lab.ok(&[
        "create", "node", "n21", "of", "type", "project", "in", "graph", "pm", "set", "title", "P",
    ]);
    let parent = "/pm/n21";
    for (i, amount) in ["10", "40", "70"].into_iter().enumerate() {
        lab.ok(&[
            "create",
            "node",
            &format!("t{i}"),
            "of",
            "type",
            "task",
            "under",
            parent,
            "in",
            "graph",
            "pm",
            "set",
            "title",
            &format!("T{i}"),
            ",",
            "amount",
            amount,
        ]);
    }
    lab.ok(&[
        "append",
        "rows",
        "to",
        "/pm/n21/t0",
        "in",
        "task_table",
        "rows",
        "(",
        "(",
        "log",
        "1",
        ",",
        "reading",
        "0.5",
        ")",
        ",",
        "(",
        "log",
        "2",
        ",",
        "reading",
        "1.5",
        ")",
        ",",
        "(",
        "log",
        "3",
        ",",
        "reading",
        "2.5",
        ")",
        ")",
    ]);
    lab.ok(&[
        "append",
        "rows",
        "to",
        "/pm/n21/t1",
        "in",
        "task_table",
        "rows",
        "(",
        "(",
        "log",
        "10",
        ",",
        "reading",
        "0.25",
        ")",
        ",",
        "(",
        "log",
        "20",
        ",",
        "reading",
        "0.75",
        ")",
        ")",
    ]);

    let latest = json_lines(&lab.ok(&[
        "--format", "json", "cursor", "of", "column", "log", "with", "kernel", "latest",
    ]));
    let latest: Vec<(String, f64)> = latest
        .iter()
        .filter(|l| l.get("k").is_some())
        .map(|l| {
            (
                l["node"].as_str().unwrap_or("").to_string(),
                l["value"].as_f64().unwrap_or(-1.0),
            )
        })
        .collect();
    // Each node by the reference the kernel drew for it (DEC-77), read from
    // the database.
    let drawn = |path: &str| {
        record(&lab.ok(&["--format", "json", "read", "node", path]))["node"]
            .as_str()
            .expect("the read names its node")
            .to_string()
    };
    assert_eq!(
        latest,
        vec![(drawn("/pm/n21/t0"), 3.0), (drawn("/pm/n21/t1"), 20.0)],
        "{latest:?}"
    );

    let top = json_lines(&lab.ok(&[
        "--format", "json", "cursor", "of", "column", "log", "with", "kernel", "top", "2", "least",
    ]));
    let top: Vec<f64> = top
        .iter()
        .filter(|l| l.get("k").is_some())
        .map(|l| l["value"].as_f64().unwrap_or(-1.0))
        .collect();
    assert_eq!(
        top,
        vec![1.0, 2.0, 10.0, 20.0],
        "the first two cells of each node"
    );

    let sum = json_lines(&lab.ok(&[
        "--format",
        "json",
        "cursor",
        "of",
        "column",
        "log",
        "with",
        "kernel",
        "aggregate",
        "sum",
    ]));
    let sum: Vec<f64> = sum
        .iter()
        .filter(|l| l.get("k").is_some())
        .map(|l| l["value"].as_f64().unwrap_or(-1.0))
        .collect();
    assert_eq!(sum, vec![6.0, 30.0], "one value per node");

    let avg = json_lines(&lab.ok(&[
        "--format",
        "json",
        "cursor",
        "of",
        "column",
        "reading",
        "with",
        "kernel",
        "aggregate",
        "avg",
    ]));
    let avg: Vec<f64> = avg
        .iter()
        .filter(|l| l.get("k").is_some())
        .map(|l| l["value"].as_f64().unwrap_or(-1.0))
        .collect();
    assert_eq!(avg, vec![1.5, 0.5], "{avg:?}");

    // The grammar and the kernel's refusals.
    let stderr = lab.fails(
        2,
        &[
            "cursor", "of", "column", "log", "with", "kernel", "top", "x", "greatest",
        ],
    );
    assert!(stderr.contains("`top` takes a count"), "{stderr}");
    let stderr = lab.fails(
        2,
        &[
            "cursor",
            "of",
            "column",
            "log",
            "with",
            "kernel",
            "aggregate",
            "median",
        ],
    );
    assert!(
        stderr.contains(
            "`aggregate`: `median` is not one of: sum | avg | min | max | count | first | latest"
        ),
        "{stderr}"
    );
    let stderr = lab.fails(
        1,
        &[
            "cursor",
            "of",
            "column",
            "title",
            "with",
            "kernel",
            "aggregate",
            "sum",
        ],
    );
    assert!(
        stderr.contains("INVALID_KIND_PARAMS") && stderr.contains("count | first | latest"),
        "{stderr}"
    );
    // A kernel folds a column's cells: a key type's cursor has no such slot.
    let stderr = lab.fails(
        2,
        &[
            "cursor", "of", "key", "type", "ordinal", "with", "kernel", "latest",
        ],
    );
    assert!(stderr.contains("unknown here"), "{stderr}");
}

/// A `node_ref`'s value is a node by its address (SPEC-02 §12.67 (6)): a
/// path, an alias or a reference — bare, as the sentence writes it, or as
/// `node:<address>` — resolved before the frame, which names a node by its
/// reference. An address that names no node is `NOT_FOUND`, naming it, and
/// nothing is written.
#[test]
fn a_node_ref_takes_an_address_and_one_that_names_no_node_is_refused() {
    let lab = Lab::tracker("node-ref", "pm");
    lab.ok(&[
        "create", "node", "n1", "of", "type", "project", "in", "graph", "pm", "set", "title", "P",
    ]);
    lab.ok(&[
        "create", "node", "n2", "of", "type", "task", "under", "/pm/n1", "in", "graph", "pm",
        "set", "title", "T",
    ]);
    lab.ok(&["alias", "root", "/pm/n1"]);
    let read = |path: &str| record(&lab.ok(&["--format", "json", "read", "node", path]));
    let root = read("/pm/n1")["node"]
        .as_str()
        .expect("a reference")
        .to_string();
    assert!(is_reference(&root), "{root} is a reference");
    let owner = || {
        read("/pm/n1/n2")["scalars"]["owner"]
            .as_str()
            .expect("the owner, a node")
            .to_string()
    };
    for (said, address) in [
        ("bare, a path", "/pm/n1"),
        ("as the flags write it, an alias", "node:@root"),
        ("bare, the reference the kernel drew", root.as_str()),
    ] {
        lab.ok(&["set", "node", "/pm/n1/n2", "owner", address]);
        let held = owner();
        assert!(
            held.ends_with(&root),
            "{said}: the owner is the root, by {held}"
        );
    }
    // An address that names no node: refused by name, nothing written.
    let lsn = lab.last_lsn();
    let stderr = lab.fails(1, &["set", "node", "/pm/n1/n2", "owner", "/pm/none"]);
    assert!(
        stderr.contains("NOT_FOUND") && stderr.contains("`/pm/none`"),
        "{stderr}"
    );
    assert_eq!(lab.last_lsn(), lsn, "nothing is written");
    // What is not an address is a usage error.
    let stderr = lab.fails(2, &["set", "node", "/pm/n1/n2", "owner", "@not a key"]);
    assert!(stderr.contains("is not a node_ref"), "{stderr}");
}

/// No surface takes a reference for a new node (DEC-77): a line that carries
/// `with reference` is a usage error naming the slot, and no node is made;
/// the node is made after, named, and answers a reference of its own.
#[test]
fn a_line_that_gives_a_reference_for_a_new_node_is_a_usage_error() {
    let lab = Lab::tracker("no-reference", "pm");
    let lsn = lab.last_lsn();
    let stderr = lab.fails(
        2,
        &[
            "create",
            "node",
            "n1",
            "of",
            "type",
            "project",
            "in",
            "graph",
            "pm",
            "with",
            "reference",
            "06c92459-307a-4a60-92e0-35877d28b227",
            "set",
            "title",
            "X",
        ],
    );
    assert!(
        stderr.contains("`with` begins a slot") && stderr.contains("[with alias <alias>]"),
        "{stderr}"
    );
    assert_eq!(lab.last_lsn(), lsn, "nothing is written");
    let made = record(&lab.ok(&[
        "--format", "json", "create", "node", "n1", "of", "type", "project", "in", "graph", "pm",
        "set", "title", "X",
    ]));
    assert!(
        is_reference(made["node"].as_str().expect("the creation names its node")),
        "a reference of the kernel's own: {made}"
    );
}

/// T-430.27 through the binary (SPEC-01 §19 DEC-70 (5)–(7); SPEC-02 §12.68).
/// `none` clears a reference and a creation leaves the cell out; on another
/// type it is refused naming the rule. A value `unique parent` has one
/// holder among the children of one parent and the second is refused,
/// naming the holder; `attr alter-unique` on a value held twice is refused
/// by the plan and by the commit, naming the count, and lands once drained;
/// `dump schema` carries the scope. A node that two cells reference is not
/// deleted — the refusal counts the holders and says the command — and is,
/// once they are cleared.
#[test]
fn unique_values_none_and_the_holders_through_the_binary() {
    let lab = Lab::tracker("unique-none", "pm");
    let create = |lab: &Lab, name: &str, parent: Option<&str>, rest: &[&str]| {
        let mut args = vec!["create", "node", name, "of", "type", "task"];
        if let Some(parent) = parent {
            args.extend(["under", parent]);
        }
        args.extend(["in", "graph", "pm", "set", "title", name]);
        args.extend_from_slice(rest);
        lab.ok(&args);
    };
    let read = |lab: &Lab, path: &str| record(&lab.ok(&["--format", "json", "read", "node", path]));
    lab.ok(&[
        "create", "node", "root", "of", "type", "project", "in", "graph", "pm", "set", "title", "R",
    ]);
    create(&lab, "t1", Some("/pm/root"), &[",", "owner", "/pm/root"]);
    create(&lab, "t2", Some("/pm/root"), &[]);
    create(&lab, "t3", Some("/pm/root"), &[",", "owner", "none"]);

    // `none`: cleared by a write, left out by a creation, refused on
    // another type.
    assert!(
        read(&lab, "/pm/root/t1")["scalars"]["owner"]
            .as_str()
            .is_some_and(|owner| owner.ends_with("t1") || !owner.is_empty()),
        "the owner reads"
    );
    lab.ok(&["set", "node", "/pm/root/t1", "owner", "none"]);
    assert!(
        read(&lab, "/pm/root/t1")["scalars"]["owner"].is_null(),
        "cleared: the node reads none"
    );
    assert!(
        read(&lab, "/pm/root/t3")["scalars"]["owner"].is_null(),
        "a creation leaves the cell out"
    );
    let stderr = lab.fails(1, &["set", "node", "/pm/root/t1", "title", "none"]);
    assert!(
        stderr.contains("SCHEMA") && stderr.contains("`node_ref`"),
        "{stderr}"
    );

    // `unique parent`.
    let schema = lab.write(
        "unique.schema",
        "attr create code string --unique parent\nset create extra scalar code\nnode-type alter task --add-set extra\n",
    );
    lab.ok(&["apply", "schema", &schema]);
    lab.ok(&["set", "node", "/pm/root/t1", "code", "x"]);
    let stderr = lab.fails(1, &["set", "node", "/pm/root/t2", "code", "x"]);
    assert!(
        stderr.contains("ALREADY_EXISTS") && stderr.contains("held by /pm/root/t1 ("),
        "the holder by its path: {stderr}"
    );
    let dump = lab.ok(&["dump", "schema"]);
    assert!(
        dump.contains("code") && dump.contains("parent"),
        "the dump carries the scope: {dump}"
    );

    // The tightening: refused with the count while a value stands twice.
    lab.ok(&["set", "node", "/pm/root/t1", "title", "same"]);
    lab.ok(&["set", "node", "/pm/root/t2", "title", "same"]);
    let tighten = lab.write("tighten.schema", "attr alter-unique title parent\n");
    let (code, plan, err) = lab.db(&["plan", "schema", &tighten]);
    assert_eq!(code, 1, "a plan that would be rejected: {plan}{err}");
    assert!(
        plan.contains("UNIQUE_DUPLICATES") && plan.contains(r#""duplicates":1"#),
        "the plan names the rule and the count: {plan}"
    );
    let stderr = lab.fails(1, &["apply", "schema", &tighten]);
    assert!(
        stderr.contains("SCHEMA") && stderr.contains(r#""duplicates":1"#),
        "the commit says what the plan said: {stderr}"
    );
    lab.ok(&["set", "node", "/pm/root/t2", "title", "other"]);
    lab.ok(&["apply", "schema", &tighten]);
    let stderr = lab.fails(1, &["set", "node", "/pm/root/t2", "title", "same"]);
    assert!(stderr.contains("ALREADY_EXISTS"), "unique now: {stderr}");

    // The holders.
    lab.ok(&["set", "node", "/pm/root/t1", "owner", "/pm/root/t3"]);
    lab.ok(&["set", "node", "/pm/root/t2", "owner", "/pm/root/t3"]);
    for cascade in [false, true] {
        let mut args = vec!["delete", "node", "/pm/root/t3"];
        if cascade {
            args.extend(["with", "cascade"]);
        }
        let stderr = lab.fails(1, &args);
        assert!(
            stderr.contains("HAS_DEPENDENTS") && stderr.contains("referenced by 2 nodes"),
            "the count: {stderr}"
        );
        assert!(
            stderr.contains("set node /pm/root/t1 owner none"),
            "the command that clears the first: {stderr}"
        );
    }
    assert!(
        read(&lab, "/pm/root/t3")["scalars"]["title"].as_str() == Some("t3"),
        "nothing is deleted"
    );
    lab.ok(&["set", "node", "/pm/root/t1", "owner", "none"]);
    lab.ok(&["set", "node", "/pm/root/t2", "owner", "none"]);
    lab.ok(&["delete", "node", "/pm/root/t3"]);
    lab.fails(1, &["read", "node", "/pm/root/t3"]);
}
