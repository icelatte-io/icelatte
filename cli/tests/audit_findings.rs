//! T-521 — the first external audit's defects (BACKLOG ED-73…ED-79), each a
//! test that failed before its fix, on the REAL binary:
//!
//! - F1  a text `snapshot` says how many cells a vector attribute holds;
//! - F2  the shipped example configuration loads through `--config`, and the
//!   audit channel is reached with it — the log as JSON in a file, exported;
//! - F3  a guard's predicate is a rule's key: `--help` says so, and a
//!   predicate call is refused with the way out (`rule create`);
//! - F4  the embedded mode's trust, said plainly — and true;
//! - F6  time travel reaches back to the last checkpoint only, as documented;
//! - F7  a refusal names its code once.

use icelatte_tests::evidence;
use serde_json::Value as Json;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

/// A scratch directory (TASKS.md T-525): never a name that exists,
/// removed when the test that owns it passes, kept when it fails.
fn scratch(name: &str) -> icelatte_tests::scratch::Scratch {
    icelatte_tests::scratch::Scratch::made(&format!("audit-{name}"))
}

/// The reference of the node a test calls `k`: a UUID in version 4's layout
/// whose random bits are `k` (SPEC-01 §19 DEC-70 (1)).
fn reference(k: u64) -> String {
    icelatte_core::ids::NodeRef::from_random_bits(u128::from(k)).text()
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .expect("repo root")
}

/// A fresh Host directory, and a work directory beside it.
struct Lab {
    /// The tree the lab lives in: the scratch that removes it when the test
    /// passes. Read by nothing — held, for its drop.
    _base: icelatte_tests::scratch::Scratch,
    host: PathBuf,
    work: PathBuf,
    key: &'static str,
}

impl Lab {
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

    /// A fresh database with the schema below.
    fn tracker(name: &str, key: &'static str) -> Self {
        let lab = Self::new(name, key);
        let (code, _, stderr) = lab.cli(&["create", "database", key]);
        assert_eq!(code, 0, "database create: {stderr}");
        let file = lab.write("schema.txt", SCHEMA);
        assert_eq!(lab.db(&["apply", "schema", &file]).0, 0);
        lab
    }

    fn h(&self) -> &str {
        self.host.to_str().expect("utf8")
    }

    fn w(&self) -> &str {
        self.work.to_str().expect("utf8")
    }

    /// The leading global flags, then `args`.
    fn argv(&self, args: &[&str]) -> Vec<String> {
        self.argv_of(args.iter().map(|s| (*s).to_string()).collect())
    }

    fn argv_of(&self, args: Vec<String>) -> Vec<String> {
        let mut all: Vec<String> = vec![
            "--host".into(),
            self.h().into(),
            "--profile".into(),
            "dev".into(),
        ];
        all.extend(args);
        all
    }

    /// `icelatte-cli --host … --profile dev …`, run in the work directory.
    fn cli(&self, args: &[&str]) -> (i32, String, String) {
        run_in(self.w(), &self.argv(args), "")
    }

    /// A database command.
    fn db(&self, args: &[&str]) -> (i32, String, String) {
        let mut all: Vec<String> = vec!["--db".into(), self.key.to_string()];
        all.extend(args.iter().map(|s| (*s).to_string()));
        run_in(self.w(), &self.argv_of(all), "")
    }

    fn ok(&self, args: &[&str]) -> String {
        let (code, stdout, stderr) = self.db(args);
        assert_eq!(code, 0, "{args:?} must succeed; stderr: {stderr}");
        stdout
    }

    fn json(&self, args: &[&str]) -> Vec<Json> {
        let mut all: Vec<&str> = vec!["--format", "json"];
        all.extend_from_slice(args);
        json_lines(&self.ok(&all))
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

    fn write(&self, name: &str, text: &str) -> String {
        let path = self.work.join(name);
        std::fs::write(&path, text).expect("write file");
        path.to_str().expect("utf8").to_string()
    }

    /// A project — the node `0` — and a task under it, the node `1`: named
    /// by the references the tests give them.
    fn pair(&self) {
        self.ok(&[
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
            &reference(0),
            "set",
            "title",
            "P",
        ]);
        self.ok(&[
            "create",
            "node",
            "n2",
            "of",
            "type",
            "task",
            "under",
            &reference(0),
            "in",
            "graph",
            "pm",
            "with",
            "reference",
            &reference(1),
            "set",
            "title",
            "T",
        ]);
    }

    fn last_lsn(&self) -> u64 {
        self.json(&["status"])[0]["last_lsn"]
            .as_u64()
            .expect("last_lsn")
    }

    /// The snapshot's rows of one attribute, as JSON.
    fn rows_of(&self, attr: &str, extra: &[&str]) -> Vec<Json> {
        let mut args: Vec<&str> = vec!["snapshot"];
        args.extend_from_slice(extra);
        self.json(&args)
            .into_iter()
            .filter(|row| row["attr"] == attr)
            .collect()
    }
}

/// The binary, run in `dir` — the directory a relative path of a config
/// file resolves against — through the evidence recorder (TASKS.md T-509).
/// stderr comes back as the tool's own diagnostics: the kernel's log lines
/// it carries beside them (ARCHITECTURE §12.1) are not what is asserted.
fn run_in(dir: &str, args: &[String], stdin: &str) -> (i32, String, String) {
    let mut argv = vec![env!("CARGO_BIN_EXE_icelatte-cli").to_string()];
    argv.extend_from_slice(args);
    let Output {
        status,
        stdout,
        stderr,
    } = evidence::output(&argv, |command| {
        command
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                child
                    .stdin
                    .take()
                    .unwrap_or_else(|| panic!("stdin pipe"))
                    .write_all(stdin.as_bytes())
                    .or_else(|e| {
                        // A refusal may end the child before it reads: what it said
                        // is the answer, not the broken pipe.
                        if e.kind() == std::io::ErrorKind::BrokenPipe {
                            Ok(())
                        } else {
                            Err(e)
                        }
                    })?;
                child.wait_with_output()
            })
    })
    .expect("the binary spawns");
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

/// One table row with its runs of blanks collapsed: `kind node attr k lsn …`.
fn fields(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The table row of the node `k`'s entry under `attr`.
fn row_of<'a>(text: &'a str, k: u64, attr: &str) -> &'a str {
    text.lines()
        .find(|line| line.contains(&reference(k)) && line.split_whitespace().any(|w| w == attr))
        .unwrap_or_else(|| panic!("the node {k}'s row of `{attr}` is in no line of:\n{text}"))
}

const SCHEMA: &str = "graph create pm \"Project management\"
key-type create ordinal dense ordinal
attr create title string
attr create amount i64 --monotonicity increasing
attr create log vector<i64>
attr create note vector<string>
set create task_meta scalar title amount
set create task_table table log note
model create task_flow finalizing --initial open open running done@success failed@failure
transition add start --model task_flow --from open --to running --actor human
transition add complete --model task_flow --from running --to done --actor human
transition add fail --model task_flow --from running --to failed --actor human
transition add auto_settle --model task_flow --from running --to done
node-type create project \"Project\" --model task_flow --key-type ordinal --set task_meta --set task_table
node-type create task \"Task\" --model task_flow --key-type ordinal --parent project --set task_meta --set task_table
rule create amount_gte_5 attr_cmp(amount,gte,5)
";

// -- F1: a snapshot says how many cells a vector holds --------------------------

/// F1 (ED-73): the text row of a vector's first cell says it is the first of
/// how many; in JSON the row is a `vector` with its `count`; a scalar's row
/// is unchanged. The count is the one `read-node` and a cursor give.
#[test]
fn f1_a_text_snapshot_says_how_many_cells_a_vector_holds() {
    let lab = Lab::tracker("f1-count", "pm");
    lab.pair();
    lab.ok(&[
        "append",
        "cells",
        "to",
        "00000000-0000-4000-8000-000000000001",
        "log",
        "values",
        "(",
        "10",
        ",",
        "20",
        ",",
        "30",
        ",",
        "40",
        ")",
    ]);
    lab.ok(&[
        "append",
        "cells",
        "to",
        "00000000-0000-4000-8000-000000000001",
        "note",
        "values",
        "(",
        "only",
        ")",
    ]);

    let text = lab.ok(&["snapshot"]);
    assert_eq!(
        fields(row_of(&text, 1, "log")),
        format!(
            "vector {} log 0 13 10 (the first cell of a vector of 4, k 0…3)",
            reference(1)
        ),
        "{text}"
    );
    assert_eq!(
        fields(row_of(&text, 1, "note")),
        format!(
            "vector {} note 0 16 \"only\" (the first cell of a vector of 1, k 0…0)",
            reference(1)
        ),
        "{text}"
    );
    let title = fields(row_of(&text, 1, "title"));
    assert_eq!(
        title,
        format!("scalar {} title 0 10 \"T\"", reference(1)),
        "{text}"
    );

    // The row's LSN is the cell's own — the cursor's row for k = 0.
    let cursor = lab.json(&["cursor", "of", "column", "log"]);
    assert_eq!(cursor.len(), 4, "four cells: {cursor:?}");
    assert_eq!(cursor[0]["node"], reference(1));
    assert_eq!(cursor[0]["k"], 0);
    assert_eq!(cursor[0]["lsn"], 13);
    let rows = lab.rows_of("log", &[]);
    assert_eq!(rows.len(), 1, "one row per (node, attribute): {rows:?}");
    assert_eq!(
        rows[0],
        serde_json::json!({
            "kind": "vector", "node": reference(1), "attr": "log", "k": 0, "lsn": cursor[0]["lsn"],
            "value": 10, "count": 4, "first_k": 0, "last_k": 3
        })
    );
    let rows = lab.rows_of("title", &[]);
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(row["kind"], "scalar", "{row}");
        assert!(row.get("count").is_none(), "a scalar counts nothing: {row}");
    }

    // The proof the audit used: the node's own preview says the same.
    let node = &lab.json(&["read", "node", "00000000-0000-4000-8000-000000000001"])[0];
    let log = node["vectors"]
        .as_array()
        .expect("vectors")
        .iter()
        .find(|v| v["attr"] == "log")
        .expect("log");
    assert_eq!(log["count"], 4);
}

/// F1, the case behind the case: a vector whose first cell is not at `k = 0`
/// had no row at all. It is listed, with its count and its keys — the row
/// has no cell to show, and says so.
#[test]
fn f1_b_a_vector_with_no_cell_at_k_zero_is_listed_with_its_cells() {
    let lab = Lab::tracker("f1-hole", "pm");
    lab.pair();
    lab.ok(&[
        "create",
        "node",
        "n3",
        "of",
        "type",
        "task",
        "under",
        &reference(0),
        "in",
        "graph",
        "pm",
        "with",
        "reference",
        &reference(2),
        "set",
        "title",
        "U",
    ]);
    lab.ok(&[
        "append",
        "cells",
        "to",
        "00000000-0000-4000-8000-000000000001",
        "log",
        "for",
        "keys",
        "(",
        "5",
        ",",
        "9",
        ")",
        "values",
        "(",
        "1",
        ",",
        "2",
        ")",
    ]);
    // The documented way to leave a hole: a row append that opens with a skip.
    lab.ok(&[
        "append",
        "rows",
        "to",
        "00000000-0000-4000-8000-000000000002",
        "in",
        "task_table",
        "rows",
        "(",
        "(",
        "2",
        ",",
        "log",
        "7",
        ")",
        ")",
    ]);

    let text = lab.ok(&["snapshot"]);
    assert_eq!(
        fields(row_of(&text, 1, "log")),
        format!(
            "vector {} log (a vector of 2 cells, k 5…9 — none at k = 0)",
            reference(1)
        ),
        "{text}"
    );
    assert_eq!(
        fields(row_of(&text, 2, "log")),
        format!(
            "vector {} log (a vector of 1 cell, k 2…2 — none at k = 0)",
            reference(2)
        ),
        "{text}"
    );
    let rows = lab.rows_of("log", &[]);
    assert_eq!(
        rows,
        vec![
            serde_json::json!({
                "kind": "vector", "node": reference(1), "attr": "log", "k": null, "lsn": null,
                "value": null, "count": 2, "first_k": 5, "last_k": 9
            }),
            serde_json::json!({
                "kind": "vector", "node": reference(2), "attr": "log", "k": null, "lsn": null,
                "value": null, "count": 1, "first_k": 2, "last_k": 2
            }),
        ]
    );
    // The cursor is the whole of it: three cells, none at k = 0.
    let cursor = lab.json(&["cursor", "of", "column", "log"]);
    let keys: Vec<&Json> = cursor.iter().map(|row| &row["k"]).collect();
    assert_eq!(keys, vec![&Json::from(5), &Json::from(9), &Json::from(2)]);
}

/// F1: the count is as of the epoch read and inside the scope asked.
#[test]
fn f1_c_the_count_is_as_of_the_epoch_read_and_inside_the_scope_asked() {
    let lab = Lab::tracker("f1-epoch", "pm");
    lab.pair();
    lab.ok(&[
        "create",
        "node",
        "n4",
        "of",
        "type",
        "task",
        "under",
        &reference(0),
        "in",
        "graph",
        "pm",
        "with",
        "reference",
        &reference(2),
        "set",
        "title",
        "U",
    ]);
    lab.ok(&[
        "append",
        "cells",
        "to",
        "00000000-0000-4000-8000-000000000001",
        "log",
        "values",
        "(",
        "1",
        ",",
        "2",
        ")",
    ]);
    let two_cells = lab.last_lsn();
    lab.ok(&[
        "append",
        "cells",
        "to",
        "00000000-0000-4000-8000-000000000001",
        "log",
        "values",
        "(",
        "3",
        ",",
        "4",
        ")",
    ]);
    lab.ok(&[
        "append",
        "cells",
        "to",
        "00000000-0000-4000-8000-000000000002",
        "log",
        "values",
        "(",
        "9",
        ")",
    ]);

    let now = lab.rows_of("log", &[]);
    assert_eq!(now.len(), 2);
    assert_eq!(now[0]["count"], 4);
    assert_eq!(
        (
            now[0]["count"].as_u64(),
            now[0]["last_k"].as_u64(),
            now[1]["count"].as_u64()
        ),
        (Some(4), Some(3), Some(1))
    );
    let at = lab.rows_of("log", &["at", "epoch", &two_cells.to_string()]);
    assert_eq!(at.len(), 1, "as of that epoch: node 1 alone: {at:?}");
    assert_eq!(
        (
            at[0]["node"].as_str(),
            at[0]["value"].as_u64(),
            at[0]["count"].as_u64(),
            at[0]["last_k"].as_u64(),
        ),
        (Some(reference(1).as_str()), Some(1), Some(2), Some(1))
    );
    assert_eq!(at[0]["lsn"], now[0]["lsn"], "the same cell, the same LSN");
    let scope = lab.rows_of("log", &["under", "00000000-0000-4000-8000-000000000002"]);
    assert_eq!(scope.len(), 1, "node 2 alone: {scope:?}");
    assert_eq!(
        (scope[0]["node"].as_str(), scope[0]["count"].as_u64()),
        (Some(reference(2).as_str()), Some(1))
    );
}

// -- F2: the example configuration ---------------------------------------------

/// F2 (ED-74): the example that ships loads through `--config`, and with it
/// the audit channel a client could not reach — the log as JSON in a file is
/// what `audit export` reads. Relative paths resolve against the working
/// directory, as the example's comment says. Each command is its own short
/// process: the file holds every event after it ended (the file writer is
/// non-blocking; without the flush before exit, most of these logs came out
/// empty).
#[test]
fn f2_the_shipped_example_configuration_loads_and_reaches_the_audit_channel() {
    let example = repo_root().join("examples").join("audit-log.toml");
    let text = std::fs::read_to_string(&example).expect("examples/audit-log.toml ships");
    let line = text
        .lines()
        .find(|line| line.starts_with("log_dest = "))
        .expect("the example names its log file");
    let lab = Lab::new("f2-example", "pm");
    assert_eq!(lab.cli(&["create", "database", "pm"]).0, 0);
    let log = lab.work.join("icelatte.log");
    let config = lab.write(
        "audit-log.toml",
        &text.replace(line, &format!("log_dest = \"{}\"", log.display())),
    );
    // The example is the SYSTEM layout's configuration (DEC-49): its
    // `auth.verifier_path` names /var/lib/icelatte, which this user cannot
    // write — so the secrets file is named here, as a user of the example
    // would name it on a machine that is not the server's.
    let secrets = lab.work.join("secrets.toml");
    // `args[0]` is the configuration; the rest is the command line, the
    // global flags first.
    let own = |args: Vec<String>| -> Vec<String> {
        let mut all: Vec<String> = vec![
            "--host".into(),
            lab.h().into(),
            "--config".into(),
            args[0].clone(),
            "--secrets".into(),
            secrets.display().to_string(),
        ];
        all.extend_from_slice(&args[1..]);
        all
    };
    // `log_rotation = "daily"`: the file of the day is `<log_dest>.<date>`.
    let rotated = || -> PathBuf {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&lab.work)
            .expect("the log's directory")
            .map(|entry| entry.expect("entry").path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("icelatte.log."))
            })
            .collect();
        assert_eq!(files.len(), 1, "one file of the day: {files:?}");
        files.remove(0)
    };
    let events = |path: &Path| -> Vec<Json> {
        json_lines(&std::fs::read_to_string(path).expect("the log file"))
    };

    // Eight short processes against one log file: each whole on disk.
    for i in 0..8 {
        let (code, _, stderr) = run_in(
            lab.w(),
            &own(vec![
                config.clone(),
                "--password-stdin".into(),
                "create".into(),
                "user".into(),
                format!("subject{i}"),
            ]),
            "s3cret pw\n",
        );
        assert_eq!(code, 0, "{stderr}");
        let path = rotated();
        let written = events(&path);
        assert_eq!(
            written
                .iter()
                .filter(|e| e["event"] == "security.subject_created")
                .count(),
            i + 1,
            "after process {i}: the log on disk is whole: {written:?}"
        );
    }
    assert!(
        secrets.is_file(),
        "the secrets file is where --secrets names it"
    );
    let lines = std::fs::read_to_string(rotated()).expect("the log file");
    assert!(!lines.contains("s3cret"), "the no-secrets law: {lines}");

    let export = lab.work.join("audit.jsonl");
    let (code, stdout, stderr) = run_in(
        lab.w(),
        &[
            "--format".to_string(),
            "json".to_string(),
            "export".to_string(),
            "audit".to_string(),
            "from".to_string(),
            rotated().to_str().expect("utf8").to_string(),
            "to".to_string(),
            export.to_str().expect("utf8").to_string(),
        ],
        "",
    );
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stderr, "", "an export needs no config: {stderr}");
    let exported: Json = serde_json::from_str(stdout.trim()).expect("one record");
    assert_eq!(exported["records"], 8, "{exported}");

    let (code, stdout, stderr) = run_in(
        lab.w(),
        &own(vec![
            config.clone(),
            "--db".into(),
            "pm".into(),
            "status".to_string(),
        ]),
        "",
    );
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("last_lsn"), "{stdout}");
    assert!(
        events(&rotated())
            .iter()
            .any(|e| e["event"] == "kernel.opened"),
        "a data command logs to the same file"
    );
}

/// F2: the text `icelatte config show` prints — the same function — is the
/// file the tool takes.
#[test]
fn f2_the_tool_takes_the_file_config_show_prints() {
    let lab = Lab::new("f2-show", "pm");
    assert_eq!(lab.cli(&["create", "database", "pm"]).0, 0);
    for profile in ["dev", "server"] {
        let shown = icelatte::config::profiles::show_profile(profile).expect("the profile");
        let config = lab.write(&format!("{profile}.toml"), &shown);
        let (code, stdout, stderr) = run_in(
            lab.w(),
            &[
                "--host".into(),
                lab.h().into(),
                "--config".into(),
                config,
                "--db".into(),
                "pm".into(),
                "status".to_string(),
            ],
            "",
        );
        assert_eq!(code, 0, "{profile}: {stderr}");
        let last_lsn = stdout
            .lines()
            .find(|line| line.starts_with("last_lsn"))
            .unwrap_or_else(|| panic!("{profile}: {stdout}"));
        assert_eq!(last_lsn.split_whitespace().last(), Some("0"), "{stdout}");
    }
}

/// F2: `--help` names the way to a file of one's own.
#[test]
fn f2_the_help_names_the_way_to_a_config_file() {
    let lab = Lab::new("f2-help", "pm");
    let (code, help, _) = lab.cli(&["--help"]);
    assert_eq!(code, 0);
    assert!(
        help.contains("icelatte config show <profile>") && help.contains("examples/audit-log.toml"),
        "{help}"
    );
    // Without a config the refusal names the way to one.
    let (code, stdout, stderr) = run_in(
        lab.w(),
        &[
            "--host".into(),
            lab.h().to_string(),
            "--db".into(),
            "pm".into(),
            "status".to_string(),
        ],
        "",
    );
    assert_eq!(code, 2, "{stderr}");
    assert!(stdout.is_empty());
    assert!(
        stderr.contains("no configuration found") && stderr.contains("icelatte init"),
        "every place tried, and the way out: {stderr}"
    );
}

// -- F3: a guard's predicate is a rule's key -----------------------------------

/// F3 (ED-75, R4): a predicate call where a rule's key goes is refused as
/// usage, and the refusal names the way out: declare the rule once in a
/// schema file with `rule create`, then name its key. Nothing is linked.
#[test]
fn f3_a_predicate_call_on_the_guard_flag_is_refused_with_the_way_out() {
    let lab = Lab::tracker("f3-call", "pm");
    lab.pair();
    for call in ["attr_cmp(amount,gte,5)", "cell_count_gte(log,3)"] {
        for tail in [
            vec!["with", "predicate"],
            vec!["with", "lag", "5000", "with", "predicate"],
        ] {
            // A value is one token: the call is written as a string.
            let mut args: Vec<String> = [
                "link",
                "00000000-0000-4000-8000-000000000000",
                "to",
                "00000000-0000-4000-8000-000000000001",
                "as",
                "guard",
                "with",
                "guard",
                "failed",
                ",",
                "auto_settle",
            ]
            .iter()
            .map(|word| word.to_string())
            .collect();
            args.extend(tail.iter().map(|word| word.to_string()));
            args.push(format!("'{call}'"));
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let stderr = lab.fails(2, &args);
            assert!(
                stderr.contains(&format!("a rule's key, not a predicate call: `{call}`."))
                    && stderr.contains(&format!("`rule create <key> {call}` — applied")),
                "{tail:?} {call}: {stderr}"
            );
        }
    }
    let edges = lab
        .json(&["snapshot"])
        .iter()
        .filter(|row| row["kind"] == "edge")
        .count();
    assert_eq!(edges, 0, "nothing was linked");
}

/// F3: `help link` calls the predicate a rule's key.
#[test]
fn f3_b_the_help_calls_the_predicate_a_rule_key() {
    let lab = Lab::new("f3-help", "pm");
    let (_, help, _) = lab.cli(&["help", "link"]);
    assert!(
        help.contains("with predicate <key>")
            && help.contains("the key of a rule the guard waits on")
            && !help.contains("--guard"),
        "{help}"
    );
    assert!(
        !help.contains("predicate=r]") && !help.contains("predicate=<rule>]"),
        "the old spelling is gone: {help}"
    );
}

/// F3: the documented way — a rule declared in the schema file, its key on
/// the flag.
#[test]
fn f3_c_a_rule_declared_in_the_schema_file_links_by_key() {
    let lab = Lab::tracker("f3-key", "pm");
    lab.pair();
    lab.ok(&[
        "create",
        "node",
        "n5",
        "of",
        "type",
        "task",
        "under",
        &reference(0),
        "in",
        "graph",
        "pm",
        "with",
        "reference",
        &reference(2),
        "set",
        "title",
        "U",
    ]);
    let linked = &lab.json(&[
        "link",
        "00000000-0000-4000-8000-000000000001",
        "to",
        "00000000-0000-4000-8000-000000000002",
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
        "amount_gte_5",
    ])[0];
    assert_eq!(linked["edge"], 0, "{linked}");
    let file = lab.write("more.txt", "rule create has_log cell_count_gte(log,1)\n");
    assert_eq!(lab.db(&["apply", "schema", &file]).0, 0);
    lab.ok(&[
        "append",
        "cells",
        "to",
        "00000000-0000-4000-8000-000000000001",
        "log",
        "values",
        "(",
        "7",
        ")",
    ]);
    let linked = &lab.json(&[
        "link",
        "00000000-0000-4000-8000-000000000000",
        "to",
        "00000000-0000-4000-8000-000000000002",
        "as",
        "guard",
        "with",
        "guard",
        "open",
        ",",
        "auto_settle",
        "with",
        "predicate",
        "has_log",
    ])[0];
    assert_eq!(linked["edge"], 1, "{linked}");
    assert_eq!(
        lab.json(&["snapshot"])
            .iter()
            .filter(|row| row["kind"] == "edge")
            .count(),
        2
    );
}

// -- F4: the embedded mode's trust ---------------------------------------------

/// F4 (ED-76): `--help` says plainly that the embedded mode trusts the
/// operating-system user — and it is true: a subject created with a password
/// is never asked for it, and a write `--subject bob` needs no credentials.
#[test]
fn f4_the_help_says_the_embedded_mode_trusts_the_operating_system_user() {
    let lab = Lab::new("f4-help", "pm");
    let (code, help, _) = lab.cli(&["--help"]);
    assert_eq!(code, 0);
    for phrase in [
        "trusts the operating-system user",
        "asks for no password",
        "checks no grant",
        "network sessions",
        "a label, not a login",
    ] {
        assert!(
            help.contains(phrase),
            "`{phrase}` is not in --help:\n{help}"
        );
    }

    let lab = Lab::tracker("f4-trust", "pm");
    lab.pair();
    let secrets = lab.work.join("secrets.toml");
    let (code, _, stderr) = run_in(
        lab.w(),
        &lab.argv(&[
            "--secrets",
            secrets.to_str().expect("utf8"),
            "--password-stdin",
            "create",
            "user",
            "bob",
        ]),
        "bobs password\n",
    );
    assert_eq!(code, 0, "{stderr}");
    // No password is offered; no grant was ever asked for: the action lands
    // and is attributed to `bob` — a label on the record.
    lab.ok(&[
        "--subject",
        "bob",
        "fire",
        "start",
        "on",
        "00000000-0000-4000-8000-000000000000",
    ]);
    lab.ok(&["fire", "fail", "on", "00000000-0000-4000-8000-000000000000"]);
    let history = lab.json(&["history", "of", "00000000-0000-4000-8000-000000000000"]);
    let by_bob: Vec<&Json> = history.iter().filter(|e| e["author"] == "bob").collect();
    assert_eq!(by_bob.len(), 1, "{history:?}");
    assert_eq!(by_bob[0]["kind"], "action");
    assert!(
        by_bob[0]["detail"]
            .as_str()
            .expect("detail")
            .contains("`start`")
    );
    let host = history
        .iter()
        .find(|e| e["kind"] == "action" && e["author"] != "bob");
    assert_eq!(host.expect("the default author")["author"], "host");
}

/// F4: the two guides a client reads say it too.
#[test]
fn f4_the_reference_and_the_guide_state_the_trust() {
    let reference =
        std::fs::read_to_string(repo_root().join("docs").join("reference").join("cli.md"))
            .expect("docs");
    assert!(
        reference.contains("trusts the operating-system user"),
        "docs/reference/cli.md"
    );
    let page = std::fs::read_to_string(
        repo_root()
            .join("docs")
            .join("concepts")
            .join("security-and-grants.md"),
    )
    .expect("the page of the embedded mode");
    assert!(
        page.contains("there is no authentication and no grant check")
            && page.contains("the operating-system user that runs it may do")
            && page.contains("--subject"),
        "docs/concepts/security-and-grants.md, the embedded mode"
    );
}

// -- F6: time travel's bound ---------------------------------------------------

/// F6 (ED-78): the oldest readable epoch is the retained snapshot's — a
/// checkpoint moves the bound to its own LSN, and an older epoch is refused
/// `NOT_FOUND` naming the oldest one that can be read.
#[test]
fn f6_time_travel_reaches_back_to_the_last_checkpoint_only() {
    let lab = Lab::tracker("f6-bound", "pm");
    lab.ok(&[
        "create",
        "node",
        "n6",
        "of",
        "type",
        "project",
        "in",
        "graph",
        "pm",
        "with",
        "reference",
        "00000000-0000-4000-8000-000000000000",
        "set",
        "title",
        "P",
    ]);
    let first = lab.last_lsn();
    lab.ok(&[
        "set",
        "node",
        "00000000-0000-4000-8000-000000000000",
        "amount",
        "5",
    ]);
    let second = lab.last_lsn();
    assert!(second > first);

    let at = |epoch: u64| -> Result<Json, String> {
        let (code, stdout, stderr) = lab.db(&[
            "--format",
            "json",
            "snapshot",
            "at",
            "epoch",
            &epoch.to_string(),
        ]);
        if code == 0 {
            Ok(json_lines(&stdout)[0].clone())
        } else {
            assert!(stdout.is_empty());
            Err(stderr)
        }
    };
    assert_eq!(at(first).expect("before any checkpoint")["epoch"], first);

    let checkpoint = &lab.json(&["checkpoint"])[0];
    let retained = checkpoint["created_lsn"].as_u64().expect("created_lsn");
    assert_eq!(
        retained, second,
        "a checkpoint folds in everything committed"
    );
    assert_eq!(
        at(retained).expect("the checkpoint's own epoch")["epoch"],
        retained
    );
    for epoch in [0, first, retained - 1] {
        let stderr = at(epoch).expect_err("predates the retained snapshot");
        assert!(
            stderr.starts_with(&format!(
                "icelatte-cli: NOT_FOUND: oldest readable epoch is {retained} (the retained snapshot)"
            )),
            "{epoch}: {stderr}"
        );
    }
    // Later writes do not move the bound: the checkpoint's epoch still reads.
    lab.ok(&[
        "set",
        "node",
        "00000000-0000-4000-8000-000000000000",
        "amount",
        "6",
    ]);
    assert!(lab.last_lsn() > retained);
    assert_eq!(at(retained).expect("still readable")["epoch"], retained);
}

/// F6: the bound is where a client reads.
#[test]
fn f6_the_reference_and_the_guide_state_the_bound() {
    let reference =
        std::fs::read_to_string(repo_root().join("docs").join("reference").join("cli.md"))
            .expect("docs");
    assert!(
        reference.contains("oldest readable epoch") && reference.contains("last checkpoint"),
        "docs/reference/cli.md"
    );
    let page = std::fs::read_to_string(
        repo_root()
            .join("docs")
            .join("getting-started")
            .join("first-database.md"),
    )
    .expect("the page that teaches time travel");
    assert!(
        page.contains("oldest readable epoch is the last checkpoint")
            && page.contains("an epoch before it is refused"),
        "docs/getting-started/first-database.md, the bound of time travel"
    );
}

// -- F7: a code printed once ---------------------------------------------------

/// F7 (ED-79): `NOT_MONOTONE: NOT_MONOTONE: …` — the reason carried the code
/// the tool prints in front of it. A refusal names its code once, whichever
/// layer found the reason.
#[test]
fn f7_a_refusal_names_its_code_once() {
    let lab = Lab::tracker("f7-once", "pm");
    lab.pair();
    lab.ok(&[
        "set",
        "node",
        "00000000-0000-4000-8000-000000000000",
        "amount",
        "50",
    ]);
    lab.ok(&[
        "link",
        "00000000-0000-4000-8000-000000000000",
        "to",
        "00000000-0000-4000-8000-000000000001",
        "as",
        "and",
    ]);
    lab.ok(&["checkpoint"]);
    let cases: [(&str, &[&str], String); 9] = [
        (
            "NOT_MONOTONE",
            &[
                "set",
                "node",
                "00000000-0000-4000-8000-000000000000",
                "amount",
                "5",
            ],
            "attribute declares increasing".to_string(),
        ),
        (
            "CONTAINMENT",
            &[
                "create",
                "node",
                "n7",
                "of",
                "type",
                "task",
                "under",
                "00000000-0000-4000-8000-000000000001",
                "in",
                "graph",
                "pm",
                "with",
                "reference",
                &reference(9),
                "set",
                "title",
                "X",
            ],
            "requires parent type `project`".to_string(),
        ),
        (
            "SCHEMA",
            &[
                "link",
                "00000000-0000-4000-8000-000000000000",
                "to",
                "00000000-0000-4000-8000-000000000001",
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
            "GUARD reference `predicate=nope` unresolved".to_string(),
        ),
        (
            "ORDER_CONFLICT",
            &[
                "fire",
                "complete",
                "on",
                "00000000-0000-4000-8000-000000000000",
            ],
            "node is in `open`".to_string(),
        ),
        (
            "NOT_FOUND",
            &["read", "node", &reference(63)],
            format!("no node has the reference {}", reference(63)),
        ),
        (
            "CYCLE",
            &[
                "link",
                "00000000-0000-4000-8000-000000000001",
                "to",
                "00000000-0000-4000-8000-000000000000",
                "as",
                "mirror",
            ],
            "closes a dependency cycle".to_string(),
        ),
        (
            "NOT_APPENDABLE",
            &[
                "set",
                "node",
                "00000000-0000-4000-8000-000000000001",
                "log",
                "5",
            ],
            "`log` is a vector attribute".to_string(),
        ),
        (
            "INVALID_KEY",
            &["snapshot", "at", "epoch", "999"],
            "beyond the current epoch".to_string(),
        ),
        (
            "NOT_FOUND",
            &["snapshot", "at", "epoch", "1"],
            "predates the retained snapshot".to_string(),
        ),
    ];
    for (code, args, needle) in cases {
        let stderr = lab.fails(1, args);
        assert!(
            stderr.starts_with(&format!("icelatte-cli: {code}: ")),
            "{args:?}: {stderr}"
        );
        assert_eq!(
            stderr.matches(code).count(),
            1,
            "{args:?}: `{code}` is named once: {stderr}"
        );
        assert!(stderr.contains(needle.as_str()), "{args:?}: {stderr}");
    }
}

/// T-423 (audit S3; ED-101; SPEC-01 §9 SGT-9.3, SGT-9.4):
/// - `--deadline <ms> --on-deadline <t>` auto-fires via `advance-time`;
/// - `--lag <ms>` is a cooling-off gate that blocks early firing until elapsed
///   and never auto-fires by itself;
/// - invoking an engine-only transition or an actor-mismatched transition
///   produces an actionable hint naming engine/guard/timer triggers or allowed actors.
#[test]
fn t423_timer_deadline_lag_and_engine_only_hint_e2e() {
    const TIMER_SCHEMA: &str = "\
graph create pm \"Project management\"
key-type create ordinal dense ordinal
attr create title string
set create meta scalar title
model create flow finalizing --initial open open running done@success failed@failure
transition add start --model flow --from open --to running --actor human
transition add cool_finish --model flow --from running --to done --actor human --lag 500
transition add agent_finish --model flow --from running --to done --actor agent
transition add kickoff --model flow --from open --to running --deadline 1000 --on-deadline overdue
transition add overdue --model flow --from open --to failed
node-type create task \"Task\" --model flow --key-type ordinal --set meta
";

    let lab = Lab::new("t423-timers", "pm");
    let (code, _, stderr) = lab.cli(&["create", "database", "pm"]);
    assert_eq!(code, 0, "database create: {stderr}");
    let schema = lab.write("timer-schema.txt", TIMER_SCHEMA);
    lab.ok(&["apply", "schema", &schema]);

    // Node 0 stays in `open` so `kickoff`'s 1000 ms deadline will fire `overdue`.
    lab.ok(&[
        "create",
        "node",
        "n8",
        "of",
        "type",
        "task",
        "in",
        "graph",
        "pm",
        "with",
        "reference",
        "00000000-0000-4000-8000-000000000000",
        "set",
        "title",
        "DeadlineTask",
    ]);

    // 1. Engine-only transition invoked by human names guard/timer triggers.
    let err = lab.fails(
        1,
        &[
            "fire",
            "overdue",
            "on",
            "00000000-0000-4000-8000-000000000000",
        ],
    );
    assert!(
        err.contains("FORBIDDEN")
            && err.contains("engine-only transition")
            && err.contains("guard edge")
            && err.contains("deadline timer"),
        "engine-only refusal must explain guard/timer triggers: {err}"
    );

    // 2. Deadline does not fire early (500 ms < 1000 ms), then auto-fires at 1500 ms.
    let early = lab.json(&["advance", "time", "to", "500000"]);
    assert_eq!(early[0]["fired"], 0, "{early:?}");
    let n0 = lab.json(&["read", "node", "00000000-0000-4000-8000-000000000000"]);
    assert_eq!(n0[0]["state"], "open", "{n0:?}");

    let expired = lab.json(&["advance", "time", "to", "1500000"]);
    assert_eq!(expired[0]["fired"], 1, "{expired:?}");
    let n0 = lab.json(&["read", "node", "00000000-0000-4000-8000-000000000000"]);
    assert_eq!(n0[0]["state"], "failed", "deadline fired overdue: {n0:?}");
    let hist0 = lab.json(&["history", "of", "00000000-0000-4000-8000-000000000000"]);
    assert!(
        hist0.iter().any(|row| row["author"] == "timer"),
        "timer authored the deadline firing in history: {hist0:?}"
    );

    // 3. Create node 1 at t = 1500 ms and move it into `running` immediately
    //    (cancelling its `kickoff` deadline) to exercise `--lag 500` and actor hints.
    lab.ok(&[
        "create",
        "node",
        "n9",
        "of",
        "type",
        "task",
        "in",
        "graph",
        "pm",
        "with",
        "reference",
        "00000000-0000-4000-8000-000000000001",
        "set",
        "title",
        "LagTask",
    ]);
    lab.ok(&[
        "fire",
        "start",
        "on",
        "00000000-0000-4000-8000-000000000001",
    ]);

    // Actor mismatch on non-empty actor transition names allowed actors.
    let err = lab.fails(
        1,
        &[
            "fire",
            "agent_finish",
            "on",
            "00000000-0000-4000-8000-000000000001",
        ],
    );
    assert!(
        err.contains("FORBIDDEN") && err.contains("allowed actors: agent"),
        "actor mismatch must list allowed actors: {err}"
    );

    // 4. `--lag 500` blocks early firing (0 ms and 200 ms elapsed) and shows
    //    `lag_pending` in `blockers`.
    let err = lab.fails(
        1,
        &[
            "fire",
            "cool_finish",
            "on",
            "00000000-0000-4000-8000-000000000001",
        ],
    );
    assert!(err.contains("lag 500 ms not elapsed"), "{err}");

    let blockers = lab.json(&["blockers", "of", "00000000-0000-4000-8000-000000000001"]);
    assert!(
        blockers
            .iter()
            .any(|b| b["kind"] == "lag_pending" && b["transition"] == "cool_finish"),
        "blockers reports lag_pending: {blockers:?}"
    );

    lab.ok(&["advance", "time", "to", "1700000"]);
    let err = lab.fails(
        1,
        &[
            "fire",
            "cool_finish",
            "on",
            "00000000-0000-4000-8000-000000000001",
        ],
    );
    assert!(err.contains("lag 500 ms not elapsed"), "{err}");

    // Advancing past the 500 ms lag (t = 2100 ms) does NOT auto-fire `--lag`:
    // node 1 stays in `running` until explicitly invoked, then succeeds.
    let past_lag = lab.json(&["advance", "time", "to", "2100000"]);
    assert_eq!(
        past_lag[0]["fired"], 0,
        "bare lag never auto-fires: {past_lag:?}"
    );
    let n1 = lab.json(&["read", "node", "00000000-0000-4000-8000-000000000001"]);
    assert_eq!(
        n1[0]["state"], "running",
        "still running until invoked: {n1:?}"
    );

    lab.ok(&[
        "fire",
        "cool_finish",
        "on",
        "00000000-0000-4000-8000-000000000001",
    ]);
    let n1 = lab.json(&["read", "node", "00000000-0000-4000-8000-000000000001"]);
    assert_eq!(n1[0]["state"], "done", "invokable once lag elapsed: {n1:?}");
}
