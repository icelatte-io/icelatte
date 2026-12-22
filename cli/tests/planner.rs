//! T-428 (SPEC-01 §16): `schema plan` worded — each op with what it uses,
//! the way out of every refusal, the net effect and the advisor's
//! advisories — `--explain` from the same narrations, `--format compact`
//! for scripts, and `schema advise` over the live catalog. A plan's verdicts
//! gate as they always did; an advisory never blocks an `apply`.

use icelatte_tests::alone::alone;
use icelatte_tests::evidence;
use icelatte_tests::pty::Pty;
use serde_json::Value as Json;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static HOSTS: AtomicU64 = AtomicU64::new(0);

const IDS: [&str; 7] = [
    "ADV-ATTR-ORPHAN",
    "ADV-ENUM-UNUSED",
    "ADV-SET-UNBOUND",
    "ADV-RULE-DEAD",
    "ADV-PATH-DUPLICATE",
    "ADV-STATE-DEADEND",
    "ADV-GUARD-NOT-ARMED",
];

fn scratch(label: &str) -> icelatte_tests::scratch::Scratch {
    icelatte_tests::scratch::Scratch::made(&format!("t428-{label}"))
}

fn cli_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_icelatte-cli"))
}

fn run(host: &Path, args: &[&str]) -> (i32, String, String) {
    let mut argv = vec![cli_bin().display().to_string()];
    argv.extend([
        "--dir".to_string(),
        host.display().to_string(),
        "--profile".to_string(),
        "dev".to_string(),
        "--db".to_string(),
        "pm".to_string(),
    ]);
    argv.extend(args.iter().map(|a| (*a).to_string()));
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

/// A fresh Host with the empty database `pm`.
fn fresh_host(label: &str) -> icelatte_tests::scratch::Scratch {
    let host = scratch(&format!(
        "{label}-{}",
        HOSTS.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(host.path()).expect("mkdir");
    let (code, _, err) = run(host.path(), &["database", "create", "pm"]);
    assert_eq!(code, 0, "create db: {err}");
    host
}

/// A schema the catalog takes whole, with one advisory of every kind.
const LINTED: &str = "\
graph create pm \"Project management\"
key-type create ordinal dense ordinal
enum create prio low high
attr create title string
attr create amount i64
attr create notes string
set create meta scalar title amount
set create loose scalar amount
model create flow finalizing --initial open open running done@success failed@failure cancelled
transition add start --model flow --from open --to running --actor human
transition add complete --model flow --from running --to done --actor human
transition add fail --model flow --from running --to failed --actor human
transition add cancel --model flow --from open --to cancelled --actor human
transition add nudge --model flow --from open --to running --lag 1000
node-type create project \"Project\" --model flow --key-type ordinal --set meta
rule create has_amount attr_present(amount)
";

const CLEAN: &str = "\
graph create pm \"Project management\"
key-type create ordinal dense ordinal
attr create title string
set create meta scalar title
model create flow endless --initial open open running
transition add start --model flow --from open --to running --actor human
transition add finish --model flow --from running --to open --actor human
node-type create project \"Project\" --model flow --key-type ordinal --set meta
";

fn write(base: &Path, name: &str, text: &str) -> String {
    let file = base.join(name);
    std::fs::write(&file, text).expect("write the schema");
    file.display().to_string()
}

fn json_lines(text: &str) -> Vec<Json> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("a JSON line"))
        .collect()
}

const NET: &str = "+1 graph, +1 key type, +1 enum, +3 attributes, +2 attribute sets, +1 state model, +5 states, +5 transitions, +1 node type, +1 rule";

#[test]
fn through_a_pipe_a_plan_is_the_compact_table_it_was() {
    let _g = alone();
    let host = fresh_host("compact");
    let file = write(host.path(), "clean.lschema", CLEAN);
    // The table a script reads: ops from 0, padded columns, nothing else.
    let table = format!(
        "op  accepted  error  r13\n{}",
        (0..8)
            .map(|at| format!("{at}   true             \n"))
            .collect::<String>()
    );
    for extra in [&[] as &[&str], &["--format", "compact"]] {
        let mut args = vec!["schema", "plan", file.as_str()];
        args.extend(extra.iter().copied());
        let (code, out, err) = run(host.path(), &args);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, table, "compact, with nothing else");
    }
    // JSON through a pipe is the table's records, as before.
    let (code, out, err) = run(host.path(), &["--format", "json", "schema", "plan", &file]);
    assert_eq!(code, 0, "{err}");
    let rows = json_lines(&out);
    assert_eq!(rows.len(), 8, "{out}");
    assert_eq!(
        rows[0],
        serde_json::json!({"accepted": true, "error": null, "op": 0, "r13": null})
    );
    assert!(
        rows.iter().all(|row| row.get("kind").is_none()),
        "no narration, no advisory: {out}"
    );
    // The worded plan is one flag away, in JSON as in text.
    let (code, out, err) = run(
        host.path(),
        &[
            "--format", "json", "schema", "plan", &file, "--format", "verbose",
        ],
    );
    assert_eq!(code, 0, "{err}");
    let rows = json_lines(&out);
    assert_eq!(rows.len(), 9, "{out}");
    assert_eq!(rows[2]["kind"], "op", "{out}");
    assert_eq!(rows[2]["op"], 3, "worded records count ops from one");
    assert_eq!(rows[2]["uses"], serde_json::json!([]));
    assert_eq!(rows[7]["act"], "create");
    assert_eq!(rows[8]["kind"], "net_effect");
}

#[test]
fn a_verbose_plan_words_each_op_its_uses_the_net_effect_and_the_advisories() {
    let _g = alone();
    let host = fresh_host("verbose");
    let file = write(host.path(), "linted.lschema", LINTED);
    let (code, out, err) = run(
        host.path(),
        &["schema", "plan", &file, "--format", "verbose"],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.starts_with("op  what") && out.contains("verdict"),
        "{out}"
    );
    assert!(
        out.contains("create the graph `pm` — \"Project management\""),
        "{out}"
    );
    assert!(
        out.contains("key type `ordinal` (op 2)")
            && out.contains("attribute `title` (op 4)")
            && out.contains("attribute set `meta` (op 7)"),
        "a cross-reference into the plan: {out}"
    );
    assert!(
        out.contains("state `open` (op 9)"),
        "a state is declared by its model's line: {out}"
    );
    assert!(out.contains(&format!("net effect: {NET}")), "{out}");
    assert!(out.contains("— 16 of 16 op(s) accepted"), "{out}");
    assert!(out.contains("advisories — they never block:"), "{out}");
    for id in IDS {
        assert!(out.contains(&format!("{id}  ")), "{id}: {out}");
    }
    assert!(
        out.contains("the fix: link a guard edge that names it"),
        "{out}"
    );
    assert!(
        out.contains("info  `nudge`") && out.contains("warn  `cancelled`"),
        "severity and subject: {out}"
    );
    assert!(
        !out.contains('\x1b') && !out.contains('─'),
        "plain through a pipe: {out}"
    );
}

#[test]
fn the_explanation_is_worded_from_the_verdicts() {
    let _g = alone();
    let host = fresh_host("explain");
    let file = write(host.path(), "linted.lschema", LINTED);
    let (code, prose, err) = run(host.path(), &["schema", "plan", &file, "--explain"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        prose.starts_with(
            "Op 1 creates the graph `pm` — \"Project management\". Accepted.\nOp 2 creates the key type `ordinal` (dense ordinal). Accepted.\n"
        ),
        "{prose}"
    );
    assert!(
        prose.contains("Op 3 creates the enum `prio` of `low`, `high`. Accepted.\n"),
        "{prose}"
    );
    assert!(
        prose.contains("Op 7 creates the scalar set `meta` of `title`, `amount`. Accepted. It uses attribute `title` (op 4), attribute `amount` (op 5)."),
        "what an op uses, and where that is: {prose}"
    );
    assert!(
        prose.contains(&format!(
            "In all, 16 of 16 op(s) accepted; the plan would change: {NET}.\n"
        )),
        "{prose}"
    );
    assert!(
        prose.contains("Advisories — they never block:\nADV-ATTR-ORPHAN (warn) on `notes`: the attribute `notes` is declared and no attribute set holds it"),
        "{prose}"
    );
    assert!(!prose.contains("op  what"), "prose, not a table: {prose}");

    // The same narrations in JSON: an agent reads what a person reads.
    let (code, out, err) = run(
        host.path(),
        &["--format", "json", "schema", "plan", &file, "--explain"],
    );
    assert_eq!(code, 0, "{err}");
    let rows = json_lines(&out);
    let ops: Vec<&Json> = rows.iter().filter(|row| row["kind"] == "op").collect();
    assert_eq!(ops.len(), 16, "{out}");
    assert!(ops.iter().all(|row| row["accepted"] == true), "{out}");
    assert!(ops.iter().all(|row| row["fix"].is_null()), "{out}");
    assert_eq!(ops[2]["uses"], serde_json::json!([]));
    assert_eq!(ops[3]["uses"], serde_json::json!([]));
    assert_eq!(
        rows[16],
        serde_json::json!({"accepted": 16, "changes": {"attribute": 3, "attribute set": 2, "enum": 1, "graph": 1, "key type": 1, "node type": 1, "rule": 1, "state": 5, "state model": 1, "transition": 5}, "kind": "net_effect", "refused": 0})
    );
    let advisories: Vec<&Json> = rows
        .iter()
        .filter(|row| row["kind"] == "advisory")
        .collect();
    assert_eq!(advisories.len(), 7, "{out}");
    assert_eq!(
        advisories
            .iter()
            .map(|row| row["id"].as_str().expect("id"))
            .collect::<Vec<_>>(),
        IDS
    );
    assert_eq!(
        advisories[0],
        &serde_json::json!({
            "fix": "add it to a set — `set create <set> scalar <attr> … notes` — or remove the declaration",
            "id": "ADV-ATTR-ORPHAN",
            "key": "notes",
            "kind": "advisory",
            "reason": "the attribute `notes` is declared and no attribute set holds it: no node type shows it, and no write reaches it",
            "severity": "warn",
        })
    );
    assert_eq!(advisories[4]["key"], "nudge", "{out}");
    assert_eq!(advisories[4]["severity"], "info", "{out}");
    assert_eq!(
        advisories[4]["reason"],
        "`nudge` and `start` both go `open` → `running` in model `flow`"
    );
    assert_eq!(advisories[5]["key"], "cancelled", "{out}");
    assert!(
        advisories[6]["fix"]
            .as_str()
            .expect("fix")
            .contains("--guard <sigma>,nudge,predicate=<rule>"),
        "{out}"
    );
    for row in &advisories {
        for field in ["id", "severity", "key", "reason", "fix", "kind"] {
            assert!(row[field].is_string(), "{field} in {row}");
        }
    }
}

#[test]
fn a_refusal_names_what_is_missing_and_the_line_that_declares_it() {
    let _g = alone();
    let host = fresh_host("refused");
    let file = write(
        host.path(),
        "refused.lschema",
        "\
graph create pm \"Project management\"
attr create title string
set create meta scalar title prio
graph create pm \"Once more\"
",
    );
    let (code, out, err) = run(
        host.path(),
        &["schema", "plan", &file, "--format", "verbose"],
    );
    assert_eq!(code, 1, "a refused plan exits 1: {err}");
    assert!(
        err.contains("2 of 5 op(s) would be rejected; nothing was committed"),
        "{err}"
    );
    assert!(
        out.contains("attribute `prio` (declared by no line above)"),
        "the plan itself says what no line declares: {out}"
    );
    assert!(
        out.contains("the graph `pm` is already there: graph `pm` exists in the live catalog"),
        "{out}"
    );
    assert!(
        out.contains("nothing is applied twice: drop the line"),
        "{out}"
    );
    assert!(
        out.contains("the set `meta` names the attribute `prio`, which is not declared"),
        "{out}"
    );
    assert!(
        out.contains("declare it on a line above — `attr create prio <type>` — or fix the name"),
        "{out}"
    );
    assert!(out.contains("3 of 5 op(s) accepted"), "{out}");
    // The compact table of the same plan is as it was: the text of each
    // refusal, nothing worded.
    let (code, out, err) = run(host.path(), &["schema", "plan", &file]);
    assert_eq!(code, 1, "{err}");
    assert!(out.starts_with("op  accepted  error"), "{out}");
    assert!(
        out.contains("3   false     graph key `pm` already exists"),
        "{out}"
    );
    assert!(
        out.contains("4   false     attribute set `meta` references unknown attribute `prio`"),
        "{out}"
    );
    assert!(!out.contains("the way out"), "{out}");
    // `--explain` says of each op what the verdict is.
    let (code, prose, _) = run(host.path(), &["schema", "plan", &file, "--explain"]);
    assert_eq!(code, 1);
    assert!(
        prose.contains(
            "Op 4 creates the graph `pm` — \"Once more\". Refused: the graph `pm` is already there"
        ),
        "{prose}"
    );
    assert!(
        prose.contains("Op 5 compiles the catalog as the plan would leave it. Refused: the catalog as a whole would not compile — the set `meta` names the attribute `prio`"),
        "{prose}"
    );
    assert!(prose.contains("In all, 3 of 5 op(s) accepted"), "{prose}");
    assert_eq!(
        prose
            .lines()
            .filter(|line| line.contains(". Accepted."))
            .count(),
        3,
        "{prose}"
    );
    assert_eq!(prose.matches(". Refused: ").count(), 2, "{prose}");
}

#[test]
fn a_rule_over_an_attribute_without_monotonicity_is_named_with_its_fix() {
    let _g = alone();
    let host = fresh_host("monotonicity");
    let file = write(
        host.path(),
        "ordered.schema",
        "\
graph create pm \"Project management\"
attr create amount i64
rule create by_amount attr_cmp(amount,gte,10)
",
    );
    let (code, out, err) = run(host.path(), &["schema", "plan", &file, "--explain"]);
    assert_eq!(code, 1, "{err}");
    assert!(
        out.contains(
            "Op 4 compiles the catalog as the plan would leave it. Refused: the catalog as a whole would not compile — the rule `by_amount` orders the attribute `amount`, which declares no monotonicity."
        ),
        "the auditor's case: {out}"
    );
    assert!(
        out.contains("The way out: declare the attribute with one — `attr create amount <type> --monotonicity increasing`, or `decreasing` — on the line that creates it"),
        "{out}"
    );
    // With the monotonicity declared, the same rule is taken.
    let file = write(
        host.path(),
        "ordered-ok.schema",
        "\
graph create pm \"Project management\"
attr create amount i64 --monotonicity increasing
rule create by_amount attr_cmp(amount,gte,10)
",
    );
    let (code, out, err) = run(host.path(), &["schema", "plan", &file, "--explain"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains(
            "Op 2 creates the attribute `amount` (i64), monotonicity increasing. Accepted."
        ),
        "{out}"
    );
    assert!(
        out.contains(
            "Op 3 creates the rule `by_amount`. Accepted. It uses attribute `amount` (op 2)."
        ),
        "{out}"
    );
    assert!(
        out.contains("ADV-RULE-DEAD (info) on `by_amount`"),
        "no transition requires it yet: {out}"
    );
}

#[test]
fn a_plan_read_on_a_terminal_is_verbose_unless_a_script_says_otherwise() {
    let _g = alone();
    let host = fresh_host("terminal");
    let file = write(host.path(), "clean.lschema", CLEAN);
    let mut argv = vec![cli_bin().display().to_string()];
    argv.extend(
        [
            "--dir",
            &host.path().display().to_string(),
            "--profile",
            "dev",
            "--db",
            "pm",
            "schema",
            "plan",
            &file,
        ]
        .iter()
        .map(|s| (*s).to_string()),
    );
    let (pty, slave) = Pty::open().expect("a terminal");
    let child = evidence::start(&argv, |cmd: &mut Command| {
        let opened = slave.try_clone().expect("the terminal again");
        cmd.stdin(Stdio::null())
            .stdout(Stdio::from(opened))
            .stderr(Stdio::from(slave))
            .spawn()
    })
    .expect("the plan on a terminal");
    let status = child.wait().expect("the plan ends");
    pty.settle();
    let screen = pty.screen();
    assert!(status.success());
    assert!(
        screen.contains("net effect: +1 graph"),
        "verbose for a person: {screen}"
    );
    // T-430.14: on the test's terminal of 80 columns the plan is one card per
    // op — no header; an op says what it uses.
    assert!(
        !screen.contains("op  what") && screen.contains("uses: attribute `title`"),
        "verbose for a person, a card per op: {screen}"
    );

    argv.extend(["--format".to_string(), "compact".to_string()]);
    let (pty, slave) = Pty::open().expect("a terminal");
    let child = evidence::start(&argv, |cmd: &mut Command| {
        let opened = slave.try_clone().expect("the terminal again");
        cmd.stdin(Stdio::null())
            .stdout(Stdio::from(opened))
            .stderr(Stdio::from(slave))
            .env("NO_COLOR", "1")
            .spawn()
    })
    .expect("the compact plan on a terminal");
    let status = child.wait().expect("the plan ends");
    pty.settle();
    let screen = pty.screen();
    assert!(status.success());
    assert!(screen.contains("op  accepted  error"), "{screen}");
    assert!(
        !screen.contains("net effect"),
        "compact for a script, on a terminal too: {screen}"
    );
}

#[test]
fn the_adviser_lints_the_live_catalog_and_never_blocks_an_apply() {
    let _g = alone();
    let host = fresh_host("advise");
    // Nothing to say of an empty catalog.
    let (code, out, err) = run(host.path(), &["schema", "advise"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("no advisories"), "{out}");

    let file = write(host.path(), "linted.lschema", LINTED);
    let (code, out, err) = run(host.path(), &["schema", "apply", &file]);
    assert_eq!(code, 0, "advisories never block an apply: {err}");
    assert!(out.contains("schema_epoch  1"), "{out}");

    let (code, out, err) = run(host.path(), &["schema", "advise"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.starts_with("advisory") && out.contains("severity"),
        "{out}"
    );
    for id in IDS {
        assert!(out.contains(id), "{id}: {out}");
    }
    assert!(
        out.lines().any(|line| {
            line.starts_with("ADV-ATTR-ORPHAN")
                && line.contains("warn")
                && line.contains("notes")
                && line.contains("is declared and no attribute set holds it")
        }),
        "{out}"
    );
    assert!(
        out.lines()
            .any(|line| line.starts_with("ADV-PATH-DUPLICATE")
                && line.contains("info")
                && line.contains("nudge")),
        "{out}"
    );

    let (code, out, err) = run(host.path(), &["--format", "json", "schema", "advise"]);
    assert_eq!(code, 0, "{err}");
    let rows = json_lines(&out);
    assert_eq!(rows.len(), 7, "{out}");
    assert_eq!(rows[0]["kind"], "advisory");
    assert_eq!(rows[2]["id"], "ADV-SET-UNBOUND");
    assert_eq!(rows[2]["key"], "loose");
    assert_eq!(rows[2]["severity"], "warn");
    assert!(
        rows[2]["fix"]
            .as_str()
            .expect("fix")
            .contains("--set loose"),
        "{out}"
    );

    // What a plan says before the apply is what the adviser says after it.
    let host = fresh_host("advise-before");
    let (code, out, err) = run(
        host.path(),
        &[
            "--format", "json", "schema", "plan", &file, "--format", "verbose",
        ],
    );
    assert_eq!(code, 0, "{err}");
    let before: Vec<Json> = json_lines(&out)
        .into_iter()
        .filter(|row| row["kind"] == "advisory")
        .collect();
    assert_eq!(before.len(), 7, "{out}");
    let (code, _, err) = run(host.path(), &["schema", "apply", &file]);
    assert_eq!(code, 0, "{err}");
    let (code, out, err) = run(host.path(), &["--format", "json", "schema", "advise"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        before,
        json_lines(&out),
        "the same seven, either side of the apply"
    );

    // A plan with a refused op words the catalog its accepted ops would
    // leave — and the catalog stays as it was.
    let host = fresh_host("advise-refused");
    let refused = write(
        host.path(),
        "refused.lschema",
        "graph create pm \"Project management\"\ngraph create pm \"Twice\"\nattr create notes string\n",
    );
    let (code, out, err) = run(
        host.path(),
        &["schema", "plan", &refused, "--format", "verbose"],
    );
    assert_eq!(code, 1, "{err}");
    assert!(out.contains("2 of 3 op(s) accepted"), "{out}");
    assert!(out.contains("ADV-ATTR-ORPHAN"), "{out}");
    let (code, out, err) = run(host.path(), &["schema", "advise"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("no advisories"), "nothing was applied: {out}");
}

#[test]
fn two_outputs_are_refused_by_name() {
    let _g = alone();
    let host = fresh_host("usage");
    let file = write(host.path(), "clean.lschema", CLEAN);
    let (code, _, err) = run(host.path(), &["schema", "plan", &file, "--format", "terse"]);
    assert_eq!(code, 2, "{err}");
    assert!(
        err.contains("`--format terse` is not a shape of a plan; it takes compact or verbose"),
        "{err}"
    );
    let (code, _, err) = run(
        host.path(),
        &["schema", "plan", &file, "--format", "compact", "--explain"],
    );
    assert_eq!(code, 2, "{err}");
    assert!(
        err.contains("`--explain` and `--format compact` ask for two outputs: one of them"),
        "{err}"
    );
    let (code, _, err) = run(host.path(), &["schema", "advise", "now"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("unexpected argument `now`"), "{err}");
}
