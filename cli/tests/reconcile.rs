//! T-429 (SPEC-01 §16, DEC-62): `schema reconcile` — a spec read as desired
//! state. Absent is created, different is altered where an op alters it, an
//! edit no op makes refuses the whole spec and names the way out, and what
//! the catalog holds beyond the spec is kept. A converged spec is in sync:
//! zero ops, the epoch as it was.

use icelatte_tests::alone::alone;
use icelatte_tests::evidence;
use serde_json::Value as Json;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static HOSTS: AtomicU64 = AtomicU64::new(0);

const SPEC: &str = "\
graph create pm \"Project management\"
key-type create ordinal dense ordinal
enum create prio low high
attr create title string
attr create amount i64
set create meta scalar title amount
model create flow endless --initial open open running
transition add start --model flow --from open --to running --actor human --lag 500
node-type create project \"Project\" --model flow --key-type ordinal --set meta
rule create has_title attr_present(title)
";

/// The same spec, grown: a value, a codec, an attribute and its set, the
/// set on the type, a longer lag.
const GROWN: &str = "\
graph create pm \"Project management\"
key-type create ordinal dense ordinal
enum create prio low high urgent
attr create title string --codec zstd
attr create amount i64
attr create notes string
set create extra scalar notes
set create meta scalar title amount
model create flow endless --initial open open running
transition add start --model flow --from open --to running --actor human --lag 900
node-type create project \"Project\" --model flow --key-type ordinal --set meta --set extra
rule create has_title attr_present(title)
";

fn scratch(label: &str) -> icelatte_tests::scratch::Scratch {
    icelatte_tests::scratch::Scratch::made(&format!("t429-{label}"))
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

/// A fresh Host with the database `pm`, and a file per spec.
fn fresh(label: &str) -> icelatte_tests::scratch::Scratch {
    let host = scratch(&format!(
        "{label}-{}",
        HOSTS.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(host.path()).expect("mkdir");
    let (code, _, err) = run(host.path(), &["create", "database", "pm"]);
    assert_eq!(code, 0, "create db: {err}");
    std::fs::write(host.path().join("spec.lschema"), SPEC).expect("the spec");
    std::fs::write(host.path().join("grown.lschema"), GROWN).expect("the grown spec");
    host
}

fn file(host: &Path, name: &str, text: &str) -> String {
    std::fs::write(host.join(name), text).expect("write the spec");
    host.join(name).display().to_string()
}

fn json_lines(text: &str) -> Vec<Json> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("a JSON line"))
        .collect()
}

fn epoch(host: &Path) -> u64 {
    let (code, out, err) = run(host, &["--format", "json", "status"]);
    assert_eq!(code, 0, "{err}");
    serde_json::from_str::<Json>(out.trim()).expect("json")["schema_epoch"]
        .as_u64()
        .expect("the epoch")
}

const DRAIN: &str = "deprecate it, drain what uses it, then remove it";

#[test]
fn an_empty_database_takes_the_whole_spec_and_a_converged_spec_is_in_sync() {
    let _g = alone();
    let host = fresh("converged");
    let spec = host.path().join("spec.lschema");
    let spec = spec.display().to_string();

    // The plan: ten ops, all the catalog's to take, worded as a plan is.
    let (code, out, err) = run(
        host.path(),
        &["reconcile", "schema", &spec, "in", "verbose"],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.starts_with("reconcile: 10 op(s) to commit — 10 added (graph `pm`, key type `ordinal`, enum `prio`, attribute `title`, "),
        "{out}"
    );
    assert!(
        out.contains("op  what")
            && out.contains("net effect: +1 graph, +1 key type, +1 enum, +2 attributes"),
        "{out}"
    );
    assert!(
        out.contains("advisories — they never block:"),
        "the advisor reads what the ops would leave: {out}"
    );
    assert_eq!(epoch(host.path()), 0, "a plan commits nothing");

    // Applied once: one txn, one epoch.
    let (code, out, err) = run(
        host.path(),
        &[
            "--format",
            "json",
            "reconcile",
            "schema",
            &spec,
            "with",
            "apply",
        ],
    );
    assert_eq!(code, 0, "{err}");
    let rows = json_lines(&out);
    assert_eq!(rows[0]["kind"], "reconcile", "{out}");
    assert_eq!(
        (rows[0]["in_sync"].as_bool(), rows[0]["ops"].as_u64()),
        (Some(false), Some(10)),
        "{out}"
    );
    assert_eq!(
        rows.last().expect("the applied record"),
        &serde_json::json!({"in_sync": false, "ops": 10, "schema_epoch": 1})
    );
    assert_eq!(epoch(host.path()), 1);

    // Applied again: in sync — zero ops, the epoch as it was.
    for _ in 0..2 {
        let (code, out, err) = run(
            host.path(),
            &[
                "--format",
                "json",
                "reconcile",
                "schema",
                &spec,
                "with",
                "apply",
            ],
        );
        assert_eq!(code, 0, "{err}");
        let rows = json_lines(&out);
        assert_eq!(rows.len(), 2, "the head, and the applied record: {out}");
        assert_eq!(
            rows[0],
            serde_json::json!({"added": [], "altered": [], "in_sync": true, "kept": [], "kind": "reconcile", "ops": 0, "unspecified": []})
        );
        assert_eq!(
            rows[1],
            serde_json::json!({"in_sync": true, "ops": 0, "schema_epoch": 1}),
            "zero ops, the epoch unchanged"
        );
        assert_eq!(epoch(host.path()), 1);
    }
    let (code, out, err) = run(host.path(), &["reconcile", "schema", &spec]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out, "in sync: the catalog holds everything the spec declares\n\n",
        "nothing else to say, and no table"
    );
    // Through a pipe the plan is the compact table it is for `schema plan`.
    let host = fresh("compact");
    let spec = host.path().join("spec.lschema");
    let spec = spec.display().to_string();
    let (code, out, err) = run(host.path(), &["reconcile", "schema", &spec]);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("reconcile: 10 op(s) to commit"), "{out}");
    assert!(
        out.contains("op  accepted  error  r13\n0   true"),
        "the compact table, nothing worded: {out}"
    );
    assert!(
        !out.contains("net effect") && !out.contains("ADV-"),
        "{out}"
    );
}

#[test]
fn an_incremental_spec_compiles_the_least_ops_and_converges_in_one_apply() {
    let _g = alone();
    let host = fresh("incremental");
    let spec = host.path().join("spec.lschema");
    let grown = host.path().join("grown.lschema");
    let (code, _, err) = run(
        host.path(),
        &[
            "reconcile",
            "schema",
            &spec.display().to_string(),
            "with",
            "apply",
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(epoch(host.path()), 1);

    let (code, out, err) = run(
        host.path(),
        &[
            "reconcile",
            "schema",
            &grown.display().to_string(),
            "in",
            "verbose",
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.starts_with(
            "reconcile: 6 op(s) to commit — 2 added (attribute `notes`, attribute set `extra`), 4 altered (enum `prio`, attribute `title`, transition `start`, node type `project`)"
        ),
        "{out}"
    );
    for line in [
        "add the value `urgent` to the enum `prio`",
        "set the codec of the attribute `title` to `zstd`",
        "create the attribute `notes` (string)",
        "create the scalar set `extra` of `notes`",
        "retime the transition `start` (lag 900 ms)",
        "alter the node type `project`: the sets `extra` attached",
    ] {
        assert!(out.contains(line), "{line}: {out}");
    }
    assert!(
        out.contains(
            "net effect: +1 enum value, +1 attribute, +1 attribute set — 6 of 6 op(s) accepted"
        ),
        "{out}"
    );

    let (code, out, err) = run(
        host.path(),
        &[
            "--format",
            "json",
            "reconcile",
            "schema",
            &grown.display().to_string(),
            "with",
            "apply",
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        json_lines(&out).last().expect("applied"),
        &serde_json::json!({"in_sync": false, "ops": 6, "schema_epoch": 2})
    );
    assert_eq!(epoch(host.path()), 2);
    // Converged: the grown spec now compiles nothing.
    let (code, out, err) = run(
        host.path(),
        &[
            "reconcile",
            "schema",
            &grown.display().to_string(),
            "with",
            "apply",
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("in sync"), "{out}");
    assert_eq!(epoch(host.path()), 2);
    // The first spec is an older state now: it would take the lag back
    // (500 ms), and it says what the catalog holds beyond it.
    let (code, out, err) = run(
        host.path(),
        &["reconcile", "schema", &spec.display().to_string()],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.starts_with("reconcile: 1 op(s) to commit — 0 added, 1 altered (transition `start`)"),
        "{out}"
    );
    assert!(
        out.contains(
            "kept beyond the spec, as it is:\n  enum `prio` keeps the value `urgent`\n  node type `project` keeps the set `extra`\n"
        ),
        "{out}"
    );
    assert!(
        out.contains(
            "in the catalog, not in the spec (left as it is):\n  attribute `notes`\n  attribute set `extra`\n"
        ),
        "{out}"
    );
}

#[test]
fn an_incompatible_edit_refuses_the_whole_spec_and_nothing_is_committed() {
    let _g = alone();
    let host = fresh("incompatible");
    let spec = host.path().join("spec.lschema");
    let (code, _, err) = run(
        host.path(),
        &[
            "reconcile",
            "schema",
            &spec.display().to_string(),
            "with",
            "apply",
        ],
    );
    assert_eq!(code, 0, "{err}");
    let before = epoch(host.path());

    // An attribute's type, a display name, a set's kind, a rule a
    // transition requires: four ways no op makes.
    let edited = SPEC
        .replace("attr create title string", "attr create title i64")
        .replace(
            "graph create pm \"Project management\"",
            "graph create pm \"Renamed\"",
        )
        .replace(
            "set create meta scalar title amount",
            "set create meta table title amount",
        )
        .replace(
            "rule create has_title attr_present(title)",
            "rule create has_title attr_present(amount)",
        );
    let edited = file(
        host.path(),
        "edited.lschema",
        &format!(
            "{edited}transition add go --model flow --from open --to running --actor human --require has_title\n"
        ),
    );
    let (code, out, err) = run(
        host.path(),
        &[
            "reconcile",
            "schema",
            &edited,
            "with",
            "apply",
            "in",
            "verbose",
        ],
    );
    assert_eq!(code, 1, "{err}");
    assert!(
        err.contains("4 incompatible edit(s); nothing was compiled, nothing was committed"),
        "{err}"
    );
    assert!(
        out.starts_with("incompatible with the catalog — the spec is refused as a whole:"),
        "{out}"
    );
    assert!(
        out.contains(&format!("attribute `title`: its type differs: `string` in the catalog, `i64` in the spec — the way out: an attribute's type is never altered in place: {DRAIN}")),
        "{out}"
    );
    assert!(out.contains("graph `pm`: the display name differs: `Project management` in the catalog, `Renamed` in the spec"), "{out}");
    assert!(
        out.contains(
            "attribute set `meta`: it is declared a table set, and the catalog holds a scalar set"
        ),
        "{out}"
    );
    assert!(
        out.contains(
            "rule `has_title`: its predicate differs, and the transition `go` requires it"
        ),
        "{out}"
    );
    assert!(
        !out.contains("op  what"),
        "no plan: nothing was compiled: {out}"
    );
    assert_eq!(epoch(host.path()), before, "nothing was committed");

    // The same in JSON: a record per edit.
    let (code, out, err) = run(
        host.path(),
        &["--format", "json", "reconcile", "schema", &edited],
    );
    assert_eq!(code, 1, "{err}");
    let rows = json_lines(&out);
    assert_eq!(rows.len(), 4, "{out}");
    assert!(rows.iter().all(|row| row["kind"] == "incompatible"));
    let attribute = rows
        .iter()
        .find(|row| row["what"] == "attribute `title`")
        .expect("the attribute's record");
    assert!(
        attribute["way_out"]
            .as_str()
            .expect("way out")
            .contains(DRAIN)
    );
    assert!(rows.iter().all(|row| row["why"].is_string()));
}

#[test]
fn an_operation_in_a_spec_is_refused_at_its_line() {
    let _g = alone();
    let host = fresh("operation");
    let spec = file(
        host.path(),
        "spec.lschema",
        "graph create pm \"Project management\"\nattr remove title\n",
    );
    let (code, out, err) = run(
        host.path(),
        &["reconcile", "schema", &spec, "with", "apply"],
    );
    assert_eq!(code, 2, "{err}");
    assert!(
        err.contains("line 2: `attr remove` is an operation, not a declaration: a spec says what the catalog should hold — operations belong to `schema apply`"),
        "{err}"
    );
    assert!(out.is_empty(), "{out}");
    assert_eq!(epoch(host.path()), 0);
}

#[test]
fn what_the_spec_does_not_name_is_left_as_it_is_and_said() {
    let _g = alone();
    let host = fresh("unspecified");
    let spec = host.path().join("spec.lschema");
    let (code, _, err) = run(
        host.path(),
        &[
            "reconcile",
            "schema",
            &spec.display().to_string(),
            "with",
            "apply",
        ],
    );
    assert_eq!(code, 0, "{err}");

    // A spec that names the graph alone: in sync, and nine objects said.
    let small = file(
        host.path(),
        "small.lschema",
        "graph create pm \"Project management\"\n",
    );
    let (code, out, err) = run(
        host.path(),
        &[
            "--format",
            "json",
            "reconcile",
            "schema",
            &small,
            "with",
            "apply",
        ],
    );
    assert_eq!(code, 0, "{err}");
    let rows = json_lines(&out);
    assert_eq!(rows[0]["in_sync"], true);
    assert_eq!(rows[0]["ops"], 0);
    assert_eq!(
        rows[0]["unspecified"],
        serde_json::json!([
            "key type `ordinal`",
            "enum `prio`",
            "attribute `amount`",
            "attribute `title`",
            "attribute set `meta`",
            "state model `flow`",
            "transition `start`",
            "node type `project`",
            "rule `has_title`",
        ]),
        "every object the spec does not name, by kind in registry order"
    );
    assert_eq!(
        rows[1],
        serde_json::json!({"in_sync": true, "ops": 0, "schema_epoch": 1}),
        "omission removes nothing and commits nothing"
    );
    assert_eq!(epoch(host.path()), 1);
    // The catalog still holds all of it.
    let (code, out, err) = run(host.path(), &["dump", "schema"]);
    assert_eq!(code, 0, "{err}");
    for key in ["prio", "has_title", "project"] {
        assert!(out.contains(key), "{key}: {out}");
    }
    let (code, out, _) = run(
        host.path(),
        &["reconcile", "schema", &small, "with", "explain"],
    );
    assert!(
        code == 0 && out.contains("in sync: the catalog holds everything the spec declares"),
        "{out}"
    );
    assert!(
        out.contains("in the catalog, not in the spec (left as it is):"),
        "{out}"
    );
}

#[test]
fn a_field_the_spec_does_not_name_keeps_the_catalog_s_value() {
    let _g = alone();
    let host = fresh("unnamed");
    let spec = host.path().join("spec.lschema");
    let (code, _, err) = run(
        host.path(),
        &[
            "reconcile",
            "schema",
            &spec.display().to_string(),
            "with",
            "apply",
        ],
    );
    assert_eq!(code, 0, "{err}");
    // The same spec without the transition's `--lag`: the lag is not named,
    // so the catalog's 500 ms stands.
    let quiet = file(
        host.path(),
        "quiet.lschema",
        &SPEC.replace(" --lag 500", ""),
    );
    let (code, out, err) = run(
        host.path(),
        &[
            "--format",
            "json",
            "reconcile",
            "schema",
            &quiet,
            "with",
            "apply",
        ],
    );
    assert_eq!(code, 0, "{err}");
    let rows = json_lines(&out);
    assert_eq!(rows[0]["in_sync"], true, "{out}");
    assert_eq!(rows[1]["ops"], 0);
    // Named, differently: one op, the rest of the timing kept.
    let longer = file(
        host.path(),
        "longer.lschema",
        &SPEC.replace(" --lag 500", " --lag 900 --deadline 5000"),
    );
    let (code, out, err) = run(
        host.path(),
        &["reconcile", "schema", &longer, "in", "verbose"],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.starts_with("reconcile: 1 op(s) to commit — 0 added, 1 altered (transition `start`)"),
        "{out}"
    );
    assert!(
        out.contains("retime the transition `start` (lag 900 ms, deadline 5000 ms)"),
        "{out}"
    );
    // An attribute declared without `--required` says nothing of required.
    let required = file(
        host.path(),
        "required.lschema",
        &SPEC.replace(
            "attr create title string",
            "attr create title string --required",
        ),
    );
    let (code, out, err) = run(host.path(), &["reconcile", "schema", &required]);
    assert_eq!(code, 1, "{err}");
    assert!(
        out.contains(
            "attribute `title`: it is declared required, and the catalog holds it optional"
        ),
        "{out}"
    );
}

#[test]
fn two_outputs_are_refused_by_name() {
    let _g = alone();
    let host = fresh("usage");
    let spec = host.path().join("spec.lschema");
    let spec = spec.display().to_string();
    let (code, _, err) = run(host.path(), &["reconcile", "schema", &spec, "in", "terse"]);
    assert_eq!(code, 2, "{err}");
    assert!(
        err.contains("`in compact | verbose`: `terse` is not one of: compact | verbose"),
        "{err}"
    );
    // A plan is explained or shaped, never asked for two ways at once: the
    // sentence has no second way to write, and a shape nobody knows is refused.
    let (code, _, err) = run(
        host.path(),
        &[
            "reconcile",
            "schema",
            &spec,
            "with",
            "explain",
            "in",
            "terse",
        ],
    );
    assert_eq!(code, 2, "{err}");
}

/// T-430.27 (SPEC-01 §19 DEC-70 (5); SPEC-02 §12.68; DEC-62): a spec that
/// names another `unique` scope than the catalog compiles `alter-unique`,
/// the one op, and converges in one apply; a converged spec is in sync.
#[test]
fn a_unique_scope_the_spec_names_another_way_is_altered() {
    let _g = alone();
    let host = fresh("unique");
    let spec = file(host.path(), "spec.lschema", SPEC);
    let (code, out, err) = run(
        host.path(),
        &[
            "--format",
            "json",
            "reconcile",
            "schema",
            &spec,
            "with",
            "apply",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(epoch(host.path()), 1);

    // The same spec, the title unique among the children of one parent.
    let grown = file(
        host.path(),
        "grown.lschema",
        &SPEC.replace(
            "attr create title string",
            "attr create title string --unique parent",
        ),
    );
    let (code, out, err) = run(host.path(), &["reconcile", "schema", &grown]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("1 op(s) to commit") && out.contains("1 altered (attribute `title`)"),
        "the scope alone is altered: {out}"
    );
    let (code, out, err) = run(
        host.path(),
        &[
            "--format",
            "json",
            "reconcile",
            "schema",
            &grown,
            "with",
            "apply",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let rows = json_lines(&out);
    assert_eq!(
        (rows[0]["in_sync"].as_bool(), rows[0]["ops"].as_u64()),
        (Some(false), Some(1)),
        "{out}"
    );
    assert_eq!(epoch(host.path()), 2);
    let (code, out, err) = run(
        host.path(),
        &["--format", "json", "reconcile", "schema", &grown],
    );
    assert_eq!(code, 0, "{out}{err}");
    let rows = json_lines(&out);
    assert_eq!(
        (rows[0]["in_sync"].as_bool(), rows[0]["ops"].as_u64()),
        (Some(true), Some(0)),
        "converged: {out}"
    );
}
