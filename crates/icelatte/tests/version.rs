//! T-430.17 (the third audit's F2): `--version` of every binary is one line —
//! the name and the number — and exits 0, in one form across the three; the
//! Host binary with no arguments or with `--help` prints its usage, as
//! before.

use icelatte_tests::launch::sibling_binary;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(binary: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(binary)
        .args(args)
        .output()
        .expect("the binary runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn every_binary_answers_its_version_in_one_line() {
    let version = env!("CARGO_PKG_VERSION");
    let host = PathBuf::from(env!("CARGO_BIN_EXE_icelatte"));
    let tool = sibling_binary("icelatte-cli");
    // `sibling_binary` answers once for a process: the pooler stands beside
    // the tool, built with the workspace.
    let pooler = tool
        .parent()
        .expect("the tool's directory")
        .join("icelatte-pooler");
    assert!(
        pooler.is_file(),
        "the pooler is built with the workspace: {}",
        pooler.display()
    );
    for (name, binary) in [
        ("icelatte", &host),
        ("icelatte-cli", &tool),
        ("icelatte-pooler", &pooler),
    ] {
        let (code, out, err) = run(binary, &["--version"]);
        let wanted = format!("{name} {version}\n");
        assert_eq!(
            (code, out.as_str()),
            (0, wanted.as_str()),
            "{name} --version: one line, the name and the number ({err})"
        );
        assert_eq!(out.lines().count(), 1, "{name}: no usage beside it");
    }
    // The server and the pooler take the short form too.
    for (name, binary) in [("icelatte", &host), ("icelatte-pooler", &pooler)] {
        let (code, out, err) = run(binary, &["-V"]);
        let wanted = format!("{name} {version}\n");
        assert_eq!(
            (code, out.as_str()),
            (0, wanted.as_str()),
            "{name} -V ({err})"
        );
    }
}

#[test]
fn the_host_binary_prints_its_usage_when_asked_or_given_nothing() {
    let host = PathBuf::from(env!("CARGO_BIN_EXE_icelatte"));
    for args in [&[][..], &["--help"][..]] {
        let (code, out, err) = run(&host, args);
        assert_eq!(code, 0, "{args:?}: {err}");
        assert!(
            out.starts_with(&format!(
                "icelatte {} — usage:\n",
                env!("CARGO_PKG_VERSION")
            )),
            "{args:?}: {out}"
        );
        assert!(
            out.contains("icelatte config validate <path.toml>"),
            "{args:?}: the usage names the server's commands"
        );
    }
}
