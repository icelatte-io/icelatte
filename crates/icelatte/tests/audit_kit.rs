//! T-430.20 (the third audit's F1): the kit's counts are read from the process
//! records by one written rule, and the summary says the rule beside the
//! numbers. The kit of 2026-12-19 claimed 55 `shell` or `script -` sessions;
//! the auditor counted 34 — both right, by two rules nobody had written down.
//! The builder now counts every launch whose command line names `shell` or
//! `script` a session, and among them the typed ones — ending with `shell` or
//! with `script -` — and says so.

use icelatte_tests::scratch::Scratch;
use std::fs;
use std::process::Command;

#[test]
fn the_kit_counts_its_sessions_from_the_records_by_one_written_rule() {
    let scratch = Scratch::made("t43020-kit-counts");
    let set = scratch.path().join("report-set-client");
    let evidence = set.join("evidence/t1");
    fs::create_dir_all(&evidence).expect("an evidence directory");
    let records = [
        r#"{"argv": ["icelatte-cli", "--db", "pm", "shell"], "exit": 0}"#,
        r#"{"argv": ["icelatte-cli", "--db", "pm", "script", "-"], "exit": 0}"#,
        r#"{"argv": ["icelatte-cli", "--db", "pm", "script", "tour.txt"], "exit": 0}"#,
        r#"{"argv": ["icelatte-cli", "--db", "pm", "status"], "exit": 0}"#,
        r#"{"argv": ["icelatte-cli", "--db", "pm", "shell"], "exit": 0}"#,
        r#"{"argv": ["icelatte-cli", "--version"], "exit": 0}"#,
        "not a record",
    ];
    fs::write(evidence.join("test.jsonl"), records.join("\n") + "\n").expect("the records");

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let script = format!(
        r#"
import importlib.util, json, pathlib, sys
spec = importlib.util.spec_from_file_location("audit_kit", {module:?})
kit = importlib.util.module_from_spec(spec); spec.loader.exec_module(kit)
counts = kit.session_counts([pathlib.Path({set:?})])
print(json.dumps({{"counts": counts, "sentence": kit.sessions_sentence(*counts)}}))
"#,
        module = root
            .join("tools/test-evidence/audit-kit.py")
            .display()
            .to_string(),
        set = set.display().to_string(),
    );
    let out = Command::new("python3")
        .args(["-c", &script])
        .output()
        .expect("python3 runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let answer: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("the builder's answer is JSON");
    assert_eq!(
        answer["counts"],
        serde_json::json!([6, 4, 3]),
        "six launches read (the line that is no record is passed over); four sessions — `shell` twice, `script -`, `script tour.txt`; three typed"
    );
    let sentence = answer["sentence"].as_str().expect("the sentence");
    for said in [
        "6 processes of the release binaries were started",
        "4 of them were sessions — a launch whose command line names `shell` or `script`",
        "3 of those were typed sessions, ending with `shell` or with `script -`",
        "the rest read a script from a file",
    ] {
        assert!(sentence.contains(said), "{said:?} is said: {sentence}");
    }
}
