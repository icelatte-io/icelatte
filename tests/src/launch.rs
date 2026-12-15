//! How a test launches what must not reach the developer's own machine the
//! way a command would (TASKS.md T-430).

use std::path::PathBuf;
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

/// The binary of another package, beside the one under test: Cargo builds
/// `CARGO_BIN_EXE_…` for the package of the test only. Built once when a
/// run left it out — a workspace run has it already.
pub fn sibling_binary(package: &str) -> PathBuf {
    static BUILT: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    let exe = std::env::current_exe().unwrap_or_else(|e| panic!("this test's own path: {e}"));
    // Under `target/<profile>/deps/` a test's own executable sits; the
    // binaries are one directory above.
    let dir = exe.parent().unwrap_or_else(|| panic!("{}", exe.display()));
    let dir = match (dir.file_name(), dir.parent()) {
        (Some(name), Some(above)) if name == "deps" => above,
        _ => dir,
    };
    let binary = dir.join(package);
    if !binary.exists() {
        let mut built = BUILT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !built.contains(&binary) {
            let status = Command::new("cargo")
                .args(["build", "-p", package])
                .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
                .status()
                .unwrap_or_else(|e| panic!("cargo build -p {package}: {e}"));
            assert!(status.success(), "cargo build -p {package}");
            assert!(binary.exists(), "{} is not there", binary.display());
            built.push(binary.clone());
        }
    }
    binary
}
