//! How a test launches what must not reach the developer's own machine the
//! way a command would (TASKS.md T-430).

use std::path::{Path, PathBuf};
use std::process::Command;

/// A command in a session of its own — no controlling terminal. A cleared
/// environment keeps the terminal of whoever runs the tests all the same:
/// a product that asks for a password on the terminal would otherwise wait
/// there, at the developer's keyboard, for an answer no test gives.
pub fn detached(command: &mut Command) -> &mut Command {
    use std::os::unix::process::CommandExt;
    // SAFETY: `setsid` is async-signal-safe, and is all the child runs
    // between the fork and the exec.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        })
    }
}

/// The binary of another package: cargo says where it is. The package is
/// built — nothing to do when a workspace run built it already — and the
/// artifact that is the executable is read off cargo's own message. It is
/// not guessed from this test's own path: a test executable is not always
/// where the binaries are (on a hosted runner's `target/` it was not).
pub fn sibling_binary(package: &str) -> PathBuf {
    static FOUND: std::sync::OnceLock<Result<PathBuf, String>> = std::sync::OnceLock::new();
    FOUND
        .get_or_init(|| {
            let root = std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
                .map_err(|e| format!("the workspace root: {e}"))?;
            // This test's own profile is the package's: `--release` under
            // `target/release/`.
            let release = std::env::current_exe()
                .is_ok_and(|exe| exe.components().any(|part| part.as_os_str() == "release"));
            let mut cargo = Command::new("cargo");
            cargo.args(["build", "-p", package, "--message-format=json"]);
            if release {
                cargo.arg("--release");
            }
            let out = cargo
                .current_dir(&root)
                .env("CARGO_TERM_COLOR", "never")
                .output()
                .map_err(|e| format!("cargo build -p {package}: {e}"))?;
            if !out.status.success() {
                return Err(format!(
                    "cargo build -p {package}: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let Ok(record) = serde_json::from_str::<serde_json::Value>(line) else {
                    continue;
                };
                if record["reason"] != "compiler-artifact" || record["target"]["name"] != package {
                    continue;
                }
                if let Some(executable) = record["executable"].as_str() {
                    return Ok(PathBuf::from(executable));
                }
            }
            Err(format!("cargo built {package} and named no executable"))
        })
        .clone()
        .unwrap_or_else(|said| panic!("{said}"))
}
