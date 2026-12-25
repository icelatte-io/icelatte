//! T-430.14 — the terminal presentation (`engineering/TERMINAL-PRESENTATION.md`,
//! §10): the same plan read on pseudo-terminals of three widths — 160, 100 and
//! 60 — with a refusal and the way out among the cards; `COLUMNS` winning over
//! the terminal's size (W1); and the piped answer unchanged, laid out as ever
//! (W2, the machine twin). Each transcript is kept with the test's evidence.

#[path = "support/references.rs"]
mod references;
use references::is_reference;

use icelatte_tests::evidence;
use icelatte_tests::pty::Pty;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const KEY: &str = "pm";

fn scratch(label: &str) -> icelatte_tests::scratch::Scratch {
    icelatte_tests::scratch::Scratch::made(&format!("t430-14-{label}"))
}

fn run_piped(args: &[String]) -> (i32, String, String) {
    let mut argv = vec![env!("CARGO_BIN_EXE_icelatte-cli").to_string()];
    argv.extend_from_slice(args);
    let out = std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(std::process::Stdio::null())
        .output()
        .expect("icelatte-cli on a pipe");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// A database under a scratch layout, with the quickstart's schema applied to
/// a second database so that a plan of the same file is refused throughout.
fn host(label: &str) -> (icelatte_tests::scratch::Scratch, PathBuf) {
    let base = scratch(label);
    let host_dir = base.path().join("host");
    std::fs::create_dir_all(&host_dir).expect("mkdir");
    let dir = host_dir.display().to_string();
    let (code, _, err) = run_piped(&[
        "--dir".into(),
        dir.clone(),
        "--profile".into(),
        "dev".into(),
        "create".into(),
        "database".into(),
        KEY.into(),
    ]);
    assert_eq!(code, 0, "create db: {err}");
    (base, host_dir)
}

/// A plan of the quickstart's first two operations: short enough to fit a
/// wide terminal as rows, too wide for a narrow one (its widest row is 65
/// columns).
fn short_schema(host_dir: &Path, quickstart: &Path) -> PathBuf {
    let short = host_dir.parent().expect("parent").join("short.lschema");
    let text = std::fs::read_to_string(quickstart).expect("the quickstart's schema");
    let two: Vec<&str> = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .take(2)
        .collect();
    std::fs::write(&short, two.join("\n") + "\n").expect("a short schema");
    short
}

/// A reference no node was ever given.
const R_MISSING: &str = "ffffffff-ffff-4fff-8fff-ffffffffffff";

fn plan_args(host_dir: &Path, schema: &Path, extra: &[&str]) -> Vec<String> {
    let mut args: Vec<String> = extra.iter().map(|w| (*w).to_string()).collect();
    args.extend([
        "--format".to_string(),
        "text".to_string(),
        "--dir".to_string(),
        host_dir.display().to_string(),
        "--profile".to_string(),
        "dev".to_string(),
        "--db".to_string(),
        KEY.to_string(),
        "plan".to_string(),
        "schema".to_string(),
        schema.display().to_string(),
    ]);
    args
}

/// The command on a terminal of `columns`, with the given environment added;
/// what the terminal received, byte for byte.
fn on_terminal(args: &[String], columns: usize, env: &[(&str, &str)]) -> String {
    let (pty, slave) = Pty::open_with(columns, 24).expect("a terminal");
    let mut argv = vec![env!("CARGO_BIN_EXE_icelatte-cli").to_string()];
    argv.extend_from_slice(args);
    let mut child = evidence::start(&argv, |command: &mut Command| {
        command
            .stdin(Stdio::from(slave.try_clone().expect("the terminal")))
            .stdout(Stdio::from(slave.try_clone().expect("the terminal")))
            .stderr(Stdio::from(slave.try_clone().expect("the terminal")))
            .env("NO_COLOR", "1")
            .env_remove("COLUMNS")
            .envs(env.iter().map(|(key, value)| (*key, *value)))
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
    raw
}

/// The lines the tool wrote for the person, the Host's log lines aside.
fn lines(raw: &str) -> Vec<String> {
    raw.lines()
        .map(|line| line.trim_end_matches('\r').trim_end().to_string())
        .filter(|line| !line.is_empty() && !(line.starts_with("20") && line.contains(" INFO ")))
        .collect()
}

fn width(line: &str) -> usize {
    icelatte_cli::present::columns(line)
}

/// A line of a row or of a card's first line: an ordinal, two spaces, text.
fn starts_an_op(line: &str) -> bool {
    let trimmed = line.trim_start_matches(' ');
    let digits: String = trimmed.chars().take_while(char::is_ascii_digit).collect();
    !digits.is_empty() && trimmed[digits.len()..].starts_with("  ")
}
#[test]
fn the_same_plan_is_read_at_three_widths_and_the_pipe_is_unchanged() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the workspace")
        .to_path_buf();
    let schema = root.join("examples/quickstart/schema.txt");
    let (_base, host_dir) = host("widths");
    let short = short_schema(&host_dir, &schema);

    // The piped answer: the compact table as ever — one line per op, never
    // wrapped, never a card (W2: the machine twin does not move).
    let (code, piped, err) = run_piped(&plan_args(&host_dir, &schema, &[]));
    assert_eq!(code, 0, "{err}");
    let rows = lines(&piped);
    let compact = rows
        .iter()
        .filter(|line| {
            let digits: String = line.chars().take_while(char::is_ascii_digit).collect();
            !digits.is_empty() && line[digits.len()..].trim_start().starts_with("true")
        })
        .count();
    assert_eq!(compact, 10, "ten compact rows on a pipe: {piped}");
    assert!(rows.iter().any(|line| line.starts_with("op ")), "{piped}");

    for columns in [160usize, 100] {
        let raw = on_terminal(&plan_args(&host_dir, &short, &[]), columns, &[]);
        let shown = lines(&raw);
        assert!(!shown.is_empty(), "nothing came up at {columns}: {raw}");
        for line in &shown {
            assert!(
                width(line) <= columns,
                "at {columns} a line is {} columns: {line:?}\n{raw}",
                width(line)
            );
        }
        assert!(
            shown.iter().any(|line| line.starts_with("op  what")),
            "a short plan fits {columns} and is read as the table:\n{raw}"
        );
        let ops: Vec<&String> = shown.iter().filter(|line| starts_an_op(line)).collect();
        assert_eq!(ops.len(), 2, "two ops begin a line at {columns}:\n{raw}");
        assert!(
            ops.iter().all(|line| line.ends_with("accepted")),
            "a row is one line at {columns}:\n{raw}"
        );
    }
    // The same short plan at 60: its widest row is 65 columns, so it is cards
    // — and a card that fits is a row.
    let raw = on_terminal(&plan_args(&host_dir, &short, &[]), 60, &[]);
    let shown = lines(&raw);
    assert!(
        !shown.iter().any(|line| line.starts_with("op  what")),
        "no header at 60:\n{raw}"
    );
    assert!(
        shown
            .iter()
            .any(|line| line == "1  create the graph `pm` — \"Project management\"  accepted"),
        "a card that fits on one line is a row:\n{raw}"
    );

    for columns in [160usize, 100, 60] {
        let raw = on_terminal(&plan_args(&host_dir, &schema, &[]), columns, &[]);
        let shown = lines(&raw);
        assert!(!shown.is_empty(), "nothing came up at {columns}: {raw}");
        for line in &shown {
            assert!(
                width(line) <= columns,
                "at {columns} a line is {} columns: {line:?}\n{raw}",
                width(line)
            );
        }
        let ops: Vec<&String> = shown.iter().filter(|line| starts_an_op(line)).collect();
        assert_eq!(ops.len(), 10, "ten ops begin a line at {columns}:\n{raw}");
        let accepted: usize = shown
            .iter()
            .map(|line| line.matches("accepted").count())
            .sum();
        assert!(
            accepted >= 10,
            "every op says accepted at {columns}:\n{raw}"
        );
        assert!(
            !shown.iter().any(|line| line.starts_with("op  what")),
            "a plan wider than {columns} is read as cards, no header:\n{raw}"
        );
        let net = shown
            .iter()
            .position(|line| line.trim_start_matches(' ').starts_with("net effect:"))
            .expect("the net effect");
        if columns == 60 {
            assert!(
                net + 1 < shown.len(),
                "at 60 the net effect is more than one line:\n{raw}"
            );
            // `net effect: +1 graph, …`: the continuation begins under the
            // second word — after the first — with the first line's text.
            let after = shown[net + 1].trim_end();
            assert!(
                after.starts_with("               ") && !after.starts_with("                "),
                "the net effect hangs after its first word:\n{raw}"
            );
            let first = shown[net].trim_end();
            assert!(
                first.starts_with("net effect: +1 graph,") && width(first) <= 60,
                "and its first line is the label and what fits:\n{raw}"
            );
        }
    }
}

/// T-430.16 (DEC-69; the presentation design, §3): `history` of a node that
/// is not there is refused by name in the shell, one-shot; a node that is
/// there with no row in the range is an empty list — on a terminal its
/// columns and `no rows`, on a pipe nothing.
#[test]
fn an_empty_history_names_its_columns_on_a_terminal_and_is_nothing_on_a_pipe() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the workspace")
        .to_path_buf();
    let schema = root.join("examples/quickstart/schema.txt");
    let (_base, host_dir) = host("empty-history");
    let mut apply = plan_args(&host_dir, &schema, &[]);
    let last = apply.len() - 3;
    apply[last] = "apply".into();
    let (code, _, err) = run_piped(&apply);
    assert_eq!(code, 0, "the schema: {err}");
    let base = plan_args(&host_dir, &schema, &[]);
    let mut create: Vec<String> = base[..base.len() - 3].to_vec();
    create.extend([
        "create".to_string(),
        "node".to_string(),
        "n1".to_string(),
        "of".to_string(),
        "type".to_string(),
        "project".to_string(),
        "in".to_string(),
        "graph".to_string(),
        "pm".to_string(),
        "set".to_string(),
        "title".to_string(),
        "P".to_string(),
    ]);
    let (code, out, err) = run_piped(&create);
    assert_eq!(code, 0, "a node to have a history: {err}");
    // The creation answers the reference the kernel drew (DEC-77).
    let node = out
        .strip_prefix("node")
        .map(str::trim)
        .filter(|text| is_reference(text))
        .unwrap_or_else(|| panic!("answered by its reference: {out:?}"))
        .to_string();
    assert_eq!(out, format!("node  {node}\n"));
    let history = |args: &[&str]| -> Vec<String> {
        let mut argv: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
        argv.extend([
            "--format".to_string(),
            "text".to_string(),
            "--dir".to_string(),
            host_dir.display().to_string(),
            "--profile".to_string(),
            "dev".to_string(),
            "--db".to_string(),
            KEY.to_string(),
            "history".to_string(),
            "of".to_string(),
            "/pm/n1".to_string(),
            "from".to_string(),
            "1000000".to_string(),
        ]);
        argv
    };
    let (code, out, err) = run_piped(&history(&[]));
    assert_eq!(
        (code, out.as_str()),
        (0, ""),
        "an empty history on a pipe: {err}"
    );
    let raw = on_terminal(&history(&[]), 60, &[]);
    let shown = lines(&raw);
    assert!(
        shown.iter().any(|line| line.starts_with("lsn  kind"))
            && shown.iter().any(|line| line == "no rows"),
        "an empty history on a terminal names its columns and says `no rows`:\n{raw}"
    );
    let (code, out, err) = run_piped(&history(&[])); // the node is there
    assert_eq!(code, 0, "{err}");
    assert!(out.is_empty());
    // A node that is not there: refused by name, on a pipe and on a terminal.
    let mut missing = history(&[]);
    let at = missing.len() - 3;
    missing[at] = R_MISSING.to_string();
    let (code, out, err) = run_piped(&missing);
    assert_eq!((code, out.as_str()), (1, ""), "{err}");
    let said = format!("no node has the reference {R_MISSING}");
    assert!(err.contains("NOT_FOUND") && err.contains(&said), "{err}");
    let raw = on_terminal(&missing, 60, &[]);
    assert!(raw.contains(&said) && raw.contains("NOT_FOUND"), "{raw}");
}

/// A terminal that reports no width — zero columns — is never wrapped: the
/// width is none, and the answer is laid out as a pipe's (W2).
#[test]
fn a_terminal_that_says_no_width_is_never_wrapped() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the workspace")
        .to_path_buf();
    let schema = root.join("examples/quickstart/schema.txt");
    let (_base, host_dir) = host("no-width");
    let raw = on_terminal(&plan_args(&host_dir, &schema, &[]), 0, &[]);
    assert!(
        lines(&raw).iter().any(|line| line.starts_with("op  what")),
        "no width: the table as a pipe reads it, never cards:\n{raw}"
    );
}

/// W1: `COLUMNS`, when it names a positive whole number, is the width — the
/// terminal's own size stands behind it.
#[test]
fn columns_in_the_environment_is_the_width() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the workspace")
        .to_path_buf();
    let (_base, host_dir) = host("columns");
    let short = short_schema(&host_dir, &root.join("examples/quickstart/schema.txt"));
    // A terminal 160 wide that says it is 60: laid out for 60 — the short
    // plan, which fits 160, no longer fits, and is cards.
    let raw = on_terminal(
        &plan_args(&host_dir, &short, &[]),
        160,
        &[("COLUMNS", "60")],
    );
    let shown = lines(&raw);
    assert!(
        !shown.iter().any(|line| line.starts_with("op  what")),
        "COLUMNS=60 lays a wide terminal out as a narrow one:\n{raw}"
    );
    assert!(
        shown.iter().all(|line| width(line) <= 60),
        "and no line is wider:\n{raw}"
    );
    // A terminal 60 wide that says it is 160: laid out for 160 — the table,
    // wider than the terminal says it is.
    let raw = on_terminal(
        &plan_args(&host_dir, &short, &[]),
        60,
        &[("COLUMNS", "160")],
    );
    let wide = lines(&raw);
    assert!(
        wide.iter().any(|line| line.starts_with("op  what")),
        "COLUMNS=160 lays a narrow terminal out as a wide one:\n{raw}"
    );
    assert!(
        wide.iter()
            .any(|line| starts_an_op(line) && width(line) > 60),
        "and a row may be longer than the terminal's own 60:\n{raw}"
    );
    // A word that is not a whole positive number is not a width: the
    // terminal's own 60 stands, and the short plan is cards.
    let raw = on_terminal(
        &plan_args(&host_dir, &short, &[]),
        60,
        &[("COLUMNS", "wide")],
    );
    assert!(
        !lines(&raw).iter().any(|line| line.starts_with("op  what")),
        "a COLUMNS that is no number is not read:\n{raw}"
    );
    assert!(
        lines(&raw).iter().all(|line| width(line) <= 60),
        "the terminal's own width stands:\n{raw}"
    );
}

/// A refused operation and the way out are parts of its card; and a table
/// wider than the terminal but with fitting headers is wrapped, its headers
/// never broken (L2).
#[test]
fn a_refusal_and_the_way_out_are_parts_of_the_card() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the workspace")
        .to_path_buf();
    let schema = root.join("examples/quickstart/schema.txt");
    let (_base, host_dir) = host("refused");
    let (code, _, err) = run_piped(&{
        let mut apply = plan_args(&host_dir, &schema, &[]);
        // `plan schema <file>` → `apply schema <file>`: the verb's first word.
        let last = apply.len() - 3;
        apply[last] = "apply".into();
        apply
    });
    assert_eq!(code, 0, "the first apply: {err}");
    // The same file again: every op refused — on a narrow terminal, in cards.
    let raw = on_terminal(&plan_args(&host_dir, &schema, &[]), 60, &[]);
    let shown = lines(&raw);
    let refused: Vec<&String> = shown
        .iter()
        .filter(|line| line.contains("refused"))
        .collect();
    assert!(!refused.is_empty(), "a refused op says so:\n{raw}");
    assert!(
        shown
            .iter()
            .any(|line| line.trim_start_matches(' ').starts_with("→ ")),
        "and the way out begins with the arrow:\n{raw}"
    );
    for line in &shown {
        assert!(width(line) <= 60, "{line:?}");
    }
}

#[test]
fn a_record_list_is_wrapped_when_its_headers_fit_and_cards_otherwise() {
    // Through the stream itself: the layouts by fit, without a process.
    let mut out = icelatte_cli::output::Out::new(icelatte_cli::output::Format::Text);
    out.set_width(Some(40));
    let row = |a: &str, b: &str, c: &str| {
        vec![
            a.to_string().into(),
            b.to_string().into(),
            c.to_string().into(),
        ]
    };
    let rows = vec![
        row("1", "a description longer than the column", "accepted"),
        row("2", "short", "refused"),
    ];
    out.table(&["op", "what", "verdict"], &rows);
    let text = out.finish();
    let wrapped: Vec<&str> = text.lines().collect();
    assert!(
        wrapped[0].starts_with("op  what"),
        "the header is one line, never broken"
    );
    assert!(wrapped.iter().all(|line| width(line) <= 40), "{wrapped:?}");
    assert_eq!(
        wrapped[2].trim_end(),
        "      the column",
        "a continuation is indented two columns inside its cell, under the cell's text"
    );
    // The headers alone do not fit: one block per record.
    let mut out = icelatte_cli::output::Out::new(icelatte_cli::output::Format::Text);
    out.set_width(Some(14));
    out.table(&["operation", "description", "verdict"], &rows);
    let cards = out.finish();
    assert!(
        cards.starts_with("1\n"),
        "the first column names the record:\n{cards}"
    );
    assert!(
        cards.contains("\ndescription\n  a"),
        "a name that leaves no room beside it stands on a line of its own:\n{cards}"
    );
    assert!(
        cards.contains("\n\n2\n"),
        "a blank line between records:\n{cards}"
    );
    // Without a width nothing is wrapped — the pipe's bytes.
    let mut out = icelatte_cli::output::Out::new(icelatte_cli::output::Format::Text);
    out.table(&["op", "what", "verdict"], &rows);
    assert!(
        out.finish().lines().any(|line| width(line) > 40),
        "no width: never wrapped"
    );
}

/// T-430.25 (TERMINAL-PRESENTATION §9): on a terminal a node's reference
/// has its path and its alias beside it — `@backlog /pm/release/manual
/// 06c9…` —; in a pipe and in JSON Lines the reference is alone. The same
/// at three widths.
#[test]
fn on_a_terminal_a_node_has_its_path_and_its_alias_beside_its_reference() {
    let (_base, host_dir) = host("naming");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the workspace")
        .to_path_buf();
    let schema = root.join("examples/quickstart/schema.txt");
    let with = |extra: &[&str]| -> Vec<String> {
        let mut args: Vec<String> = vec![
            "--dir".into(),
            host_dir.display().to_string(),
            "--profile".into(),
            "dev".into(),
            "--db".into(),
            KEY.into(),
        ];
        args.extend(extra.iter().map(|w| w.to_string()));
        args
    };
    let (code, _, err) = run_piped(&with(&["apply", "schema", schema.to_str().expect("utf8")]));
    assert_eq!(code, 0, "the schema: {err}");
    let (code, out, err) = run_piped(&with(&[
        "create", "node", "release", "of", "type", "project", "in", "graph", "pm", "set", "title",
        "R",
    ]));
    assert_eq!(code, 0, "{err}");
    // In a pipe the reference is alone.
    let reference = out
        .lines()
        .find_map(|line| line.strip_prefix("node  "))
        .expect("the node's line")
        .to_string();
    assert!(
        icelatte_core::ids::NodeRef::parse_text(&reference).is_some(),
        "the reference alone: {out}"
    );
    let (code, out, err) = run_piped(&with(&["rename", "node", "/pm/release", "to", "manual"]));
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        format!("node  {reference}\npath  /pm/manual\n"),
        "a pipe names the node by its reference alone"
    );
    let (code, _, err) = run_piped(&with(&["alias", "backlog", "/pm/manual"]));
    assert_eq!(code, 0, "{err}");

    for columns in [60, 100, 160] {
        // A write answered on a terminal: the alias and the path beside the
        // reference, whatever the width.
        let raw = on_terminal(
            &with(&["set", "node", &reference, "amount", "7"]),
            columns,
            &[],
        );
        let shown = lines(&raw).join("\n");
        assert!(
            shown.contains("@backlog")
                && shown.contains("/pm/manual")
                && shown.contains(&reference),
            "{columns} columns: {shown}"
        );
        if columns >= 100 {
            assert!(
                shown.contains(&format!("@backlog /pm/manual {reference}")),
                "{columns} columns, on one line: {shown}"
            );
        }
        // JSON Lines carry the reference alone, on a terminal too.
        let raw = on_terminal(
            &with(&["--format", "json", "set", "node", &reference, "amount", "7"]),
            columns,
            &[],
        );
        let shown = lines(&raw).join("\n");
        assert!(
            shown.contains(&format!("\"node\":\"{reference}\"")) && !shown.contains("/pm/manual"),
            "{columns} columns, JSON: {shown}"
        );
        // A read answered on a terminal (`DEC-74`): a record and a table
        // carry the same beside the reference; the tool reads the path and
        // the alias itself — the command asked for nothing of them.
        let raw = on_terminal(&with(&["read", "node", &reference]), columns, &[]);
        let shown = lines(&raw).join("\n");
        assert!(
            shown.contains("@backlog")
                && shown.contains(&format!("@backlog /pm/manual {reference}")),
            "{columns} columns, a read on a terminal: {shown}"
        );
        let raw = on_terminal(&with(&["snapshot"]), columns, &[]);
        let shown = lines(&raw).join("\n");
        assert!(
            shown.contains("@backlog"),
            "{columns} columns, a table: {shown}"
        );
        if columns >= 100 {
            assert!(
                shown.contains(&format!("@backlog /pm/manual {reference}")),
                "{columns} columns, a table on one line: {shown}"
            );
        }
        let raw = on_terminal(
            &with(&["--format", "json", "read", "node", &reference]),
            columns,
            &[],
        );
        let shown = lines(&raw).join("\n");
        assert!(
            shown.contains(&format!("\"node\":\"{reference}\"")) && !shown.contains("@backlog"),
            "{columns} columns, a read in JSON on a terminal: {shown}"
        );
        let raw = on_terminal(&with(&["--format", "json", "snapshot"]), columns, &[]);
        let shown = lines(&raw).join("\n");
        assert!(
            !shown.contains("@backlog"),
            "{columns} columns, JSON: {shown}"
        );
    }
}
