//! T-430 — `install.sh`: IcelatteDB onto the `PATH` from a release archive,
//! checked against the checksum beside it, and — when asked — as a service
//! (TASKS.md T-430).
//!
//! An archive is made here the way a release is packaged: one directory
//! holding the two binaries beside `docker/` and `examples/`, and its
//! checksum beside it. What installs it is the script under `sh`, as
//! `curl … | sh` runs it.

use icelatte_tests::alone::alone;
use icelatte_tests::evidence;
use icelatte_tests::launch::detached;
use icelatte_tests::scratch::Scratch;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const NAME: &str = "icelatte";

/// The workspace root, as a path without `..` in it: what the script says
/// of itself is compared to it.
fn root() -> PathBuf {
    fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .unwrap_or_else(|e| panic!("the workspace root: {e}"))
}

fn script() -> PathBuf {
    root().join("install.sh")
}

/// `sh <script> <args>` in `env`, in `dir`, with nothing on its stdin —
/// detached from any terminal, through the evidence recorder.
fn sh(env: &[(String, String)], dir: &Path, args: &[&str]) -> (i32, String, String) {
    let mut argv: Vec<String> = vec!["sh".to_string(), script().display().to_string()];
    argv.extend(args.iter().map(|s| (*s).to_string()));
    said(evidence::output(&argv, |command| {
        detached(command)
            .env_clear()
            .envs(env.iter().cloned())
            .current_dir(dir)
            .stdin(Stdio::null())
            .output()
    }))
}

fn said(out: std::io::Result<Output>) -> (i32, String, String) {
    let out = out.unwrap_or_else(|e| panic!("the script runs: {e}"));
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The environment of a script run: a `PATH` of the caller's choice, a home
/// of the test's own, nothing else.
fn with_path(path: &str) -> Vec<(String, String)> {
    let mut env = vec![("PATH".to_string(), path.to_string())];
    if let Some(home) = std::env::var_os("HOME") {
        env.push(("HOME".to_string(), home.to_string_lossy().into_owned()));
    }
    env
}

const USR_BIN: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

/// A release archive in `dir`: `icelatte-<tag>-<target triple>.tar.gz`,
/// holding one directory with the three binaries beside `docker/` and
/// `examples/`; `checksum` says whether its `.sha256` is written beside it.
/// The binaries are stand-ins — scripts that name the build's version to
/// `--version`, as the real ones do — unless `real` asks for the server
/// under test (hundreds of MB as built here: compressed at the fast level,
/// for the one test that runs it).
fn release(dir: &Path, platform: &str, checksum: bool, real: bool) -> PathBuf {
    let name = format!("{NAME}-v{VERSION}-{platform}");
    let top = dir.join(&name);
    for sub in ["bin", "docker", "examples"] {
        fs::create_dir_all(top.join(sub)).unwrap_or_else(|e| panic!("{}: {e}", top.display()));
    }
    if real {
        fs::copy(env!("CARGO_BIN_EXE_icelatte"), top.join("bin/icelatte")).expect("the server");
    } else {
        stand_in(&top.join("bin/icelatte"), "icelatte");
    }
    stand_in(&top.join("bin/icelatte-cli"), "icelatte-cli");
    stand_in(&top.join("bin/icelatte-pooler"), "icelatte-pooler");
    let archive = dir.join(format!("{name}.tar.gz"));
    // Not `tar -czf`: its compression of a debug binary is the slowest, and
    // the script reads any gzip.
    let status = Command::new("sh")
        .args([
            "-c",
            "tar -cf - -C \"$1\" \"$2\" | gzip -1 > \"$3\"",
            "sh",
            &dir.display().to_string(),
            &name,
            &archive.display().to_string(),
        ])
        .status()
        .expect("sh");
    assert!(status.success(), "the archive {}", archive.display());
    if checksum {
        write_checksum(&archive);
    }
    archive
}

/// A binary's stand-in: executable, and naming the build's version to
/// `--version`, as the real binary does.
fn stand_in(path: &Path, name: &str) {
    fs::write(path, format!("#!/bin/sh\necho \"{name} {VERSION}\"\n")).expect("a stand-in");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("it runs");
}

fn tar(dir: &Path, args: &[&str]) {
    let status = Command::new("tar")
        .args(args.iter())
        .current_dir(dir)
        .status()
        .expect("tar is here");
    assert!(status.success(), "tar {}", args.join(" "));
}

/// `<archive>.sha256`: the line `sha256sum` writes.
fn write_checksum(archive: &Path) {
    let sum = Command::new("sha256sum")
        .arg(archive)
        .output()
        .expect("sha256sum is here");
    assert!(sum.status.success());
    let beside = archive.with_file_name(format!(
        "{}.sha256",
        archive
            .file_name()
            .unwrap_or_else(|| panic!("{}", archive.display()))
            .to_string_lossy()
    ));
    fs::write(beside, sum.stdout).expect("the checksum");
}

fn sha256_of(path: &Path) -> String {
    let sum = Command::new("sha256sum")
        .arg(path)
        .output()
        .unwrap_or_else(|e| panic!("sha256sum {}: {e}", path.display()));
    assert!(sum.status.success());
    String::from_utf8_lossy(&sum.stdout)
        .split_whitespace()
        .next()
        .unwrap_or_else(|| panic!("a digest for {}", path.display()))
        .to_string()
}

#[test]
fn the_dry_run_says_what_would_be_done_and_refuses_what_it_cannot_do() {
    let _alone = alone();
    let scratch = Scratch::made("t430-install-dry");
    let prefix = scratch.path().join("prefix");
    let shown = prefix.display().to_string();
    let root = root();
    let env = with_path(USR_BIN);

    // From a checkout: what would be built, where it would go, whether that
    // is on the `PATH`, and no service unless asked.
    let (code, out, err) = sh(
        &env,
        &root,
        &["--dry-run", "--prefix", &prefix.display().to_string()],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        format!(
            "dry run — nothing is done:\n  source      the checkout {}: cargo build --release -p icelatte -p icelatte-cli\n  install     {shown}/bin/icelatte, {shown}/bin/icelatte-cli, {shown}/bin/icelatte-pooler\n  PATH        {shown}/bin is not on the PATH — add it: export PATH=\"{shown}/bin:$PATH\"\n  service     none asked for (--service --user | --system)\n",
            root.canonicalize().expect("the checkout").display(),
        )
    );
    let (code, out, err) = sh(
        &env,
        &root,
        &[
            "--dry-run",
            "--prefix",
            &prefix.display().to_string(),
            "--service",
            "--user",
            "--tcp",
            "127.0.0.1:7432",
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.ends_with(&format!(
            "  service     {shown}/bin/icelatte service install --user --tcp 127.0.0.1:7432\n"
        )),
        "{out}"
    );
    // The prefix on the `PATH` is said to be.
    let on = with_path(&format!("{shown}/bin:{USR_BIN}"));
    let (code, out, err) = sh(
        &on,
        &root,
        &["--dry-run", "--prefix", &prefix.display().to_string()],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains(&format!("  PATH        {shown}/bin is on the PATH\n")),
        "{out}"
    );
    // An archive — a file, or the URL `--version` composes for this
    // platform — is the source when one is named.
    let (code, out, err) = sh(
        &env,
        &root,
        &[
            "--dry-run",
            "--archive",
            "https://example.invalid/rel.tar.gz",
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains(
            "  source      the archive https://example.invalid/rel.tar.gz — its checksum beside it, checked first\n"
        ),
        "{out}"
    );
    let (code, out, err) = sh(
        &env,
        &root,
        &[
            "--dry-run",
            "--version",
            VERSION,
            "--prefix",
            &prefix.display().to_string(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    let url = format!(
        "https://github.com/icelatte-io/icelatte/releases/download/v{VERSION}/{NAME}-v{VERSION}-"
    );
    assert!(
        out.contains(&format!("  source      the archive {url}")),
        "{out}"
    );
    assert!(
        out.contains(&format!("/{NAME}-v{VERSION}-{}.tar.gz", platform())),
        "{out}"
    );
    // Nothing was done: no prefix, no build.
    assert!(!prefix.exists());

    // What it cannot do is refused before anything runs — exit 2, said.
    for (args, said) in [
        (vec!["--service"], "--service needs --user or --system"),
        (
            vec!["--tcp", "127.0.0.1:7432"],
            "--tcp is the service's: it needs --service",
        ),
        (
            vec!["--user"],
            "--user says which service: it needs --service",
        ),
        (
            vec!["--archive", "a", "--version", "b"],
            "--archive and --version name one source: one of them",
        ),
        (
            vec!["--prefix", "relative"],
            "--prefix is absolute: 'relative' is not",
        ),
        (vec!["--prefix"], "--prefix needs a directory"),
        (
            vec!["--nonsense"],
            "unexpected argument '--nonsense' (--help lists every one)",
        ),
    ] {
        let (code, out, err) = sh(&env, &root, &args);
        assert_eq!((code, out.as_str()), (2, ""), "{args:?}");
        assert!(
            err.contains(&format!("install.sh: {said}")),
            "{args:?}: {err}"
        );
    }
    let (code, out, err) = sh(&env, &root, &["--help"]);
    assert_eq!(code, 0, "{err}");
    for word in [
        "--prefix",
        "--archive",
        "--version",
        "--service",
        "--user",
        "--system",
        "--tcp",
        "--dry-run",
    ] {
        assert!(out.contains(word), "{word}:\n{out}");
    }
    assert!(
        out.starts_with(
            "IcelatteDB onto the PATH — from a checkout, or from a release archive — and,\nwhen asked, as a service.\n"
        ),
        "{out}"
    );
    assert!(!prefix.exists());
}

/// `x86_64-unknown-linux-musl` here, as `uname` says it: Linux is built static.
fn platform() -> String {
    let machine = Command::new("uname").arg("-m").output().expect("uname");
    let system = Command::new("uname").arg("-s").output().expect("uname");
    assert!(machine.status.success() && system.status.success());
    let machine = String::from_utf8_lossy(&machine.stdout).trim().to_string();
    let system = String::from_utf8_lossy(&system.stdout).trim().to_string();
    format!(
        "{}-{}",
        match machine.as_str() {
            "amd64" => "x86_64".to_string(),
            "arm64" => "aarch64".to_string(),
            _ => machine,
        },
        if system == "Darwin" {
            "apple-darwin"
        } else {
            "unknown-linux-musl"
        }
    )
}

#[test]
fn an_archive_is_checked_then_installed_onto_the_path() {
    let _alone = alone();
    let scratch = Scratch::made("t430-install");
    let archive = release(scratch.path(), "any-platform", true, false);
    let prefix = scratch.path().join("prefix");
    let shown = prefix.display().to_string();

    // A file, its checksum beside it.
    let (code, out, err) = sh(
        &with_path(USR_BIN),
        &root(),
        &[
            "--archive",
            &archive.display().to_string(),
            "--prefix",
            &shown,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        out,
        format!(
            "install.sh: the archive's checksum matches\ninstall.sh: installed: {shown}/bin/icelatte, {shown}/bin/icelatte-cli, {shown}/bin/icelatte-pooler (icelatte-cli {VERSION})\ninstall.sh: {shown}/bin is not on the PATH — add it: export PATH=\"{shown}/bin:$PATH\"\n",
        )
    );
    // Installed as they are: executable, and what they were in the archive.
    for name in ["icelatte", "icelatte-cli"] {
        let installed = prefix.join("bin").join(name);
        assert_eq!(
            fs::metadata(&installed)
                .expect("installed")
                .permissions()
                .mode()
                & 0o777,
            0o755,
            "{}",
            installed.display()
        );
        assert_eq!(
            fs::read_to_string(&installed).expect("a stand-in"),
            format!("#!/bin/sh\necho \"{name} {VERSION}\"\n")
        );
    }
    // Only the two: nothing else of the archive is installed.
    let mut installed: Vec<String> = fs::read_dir(prefix.join("bin"))
        .expect("the bin directory")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    installed.sort();
    assert_eq!(
        installed,
        ["icelatte-pooler", "icelatte", "icelatte-cli"],
        "the pooler travels when the release has it"
    );

    // With the prefix on the `PATH`, the two are what the shell finds.
    let on = with_path(&format!("{shown}/bin:{USR_BIN}"));
    let (code, out, err) = sh(
        &on,
        &root(),
        &[
            "--archive",
            &archive.display().to_string(),
            "--prefix",
            &shown,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(!out.contains("not on the PATH"), "{out}");
    let found = Command::new("sh")
        .args([
            "-c",
            "command -v icelatte && command -v icelatte-cli && icelatte-cli --version",
        ])
        .env_clear()
        .envs(on.iter().cloned())
        .output()
        .expect("sh");
    assert!(
        found.status.success()
            && String::from_utf8_lossy(&found.stdout)
                == format!(
                    "{shown}/bin/icelatte\n{shown}/bin/icelatte-cli\nicelatte-cli {VERSION}\n"
                ),
        "{}{}",
        String::from_utf8_lossy(&found.stdout),
        String::from_utf8_lossy(&found.stderr)
    );

    // A URL: the archive and its checksum fetched, the same checks.
    if which("curl").is_some() || which("wget").is_some() {
        let url = format!("file://{}", archive.display());
        let (code, out, err) = sh(
            &with_path(USR_BIN),
            &root(),
            &["--archive", &url, "--prefix", &shown],
        );
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.contains("the archive's checksum matches"), "{out}");
        // `--version`: the release's own name, under `ICELATTE_RELEASES`.
        let by_name = release(
            &scratch.path().join(format!("releases/v{VERSION}")),
            &platform(),
            true,
            false,
        );
        let with = [
            ("PATH".to_string(), USR_BIN.to_string()),
            (
                "ICELATTE_RELEASES".to_string(),
                format!("file://{}", scratch.path().join("releases").display()),
            ),
        ];
        let (code, out, err) = sh(&with, &root(), &["--version", VERSION, "--prefix", &shown]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(
            by_name.is_file() && out.contains("the archive's checksum matches"),
            "{out}"
        );
    } else {
        eprintln!("NOTE: neither curl nor wget here — the URL form is not this run's to see");
    }
}

/// Installed is what runs: a binary that fails its `--version` fails the
/// install, said.
#[test]
fn a_binary_that_does_not_run_is_not_an_install() {
    let _alone = alone();
    let scratch = Scratch::made("t430-install-broken");
    let top = scratch.path().join("rel");
    fs::create_dir_all(top.join("bin")).expect("a directory");
    fs::write(
        top.join("bin/icelatte"),
        "#!/bin/sh\necho nothing >&2\nexit 7\n",
    )
    .expect("a binary");
    stand_in(&top.join("bin/icelatte-cli"), "icelatte-cli");
    fs::set_permissions(top.join("bin/icelatte"), fs::Permissions::from_mode(0o755))
        .expect("it runs");
    tar(scratch.path(), &["-czf", "rel.tar.gz", "rel"]);
    let archive = scratch.path().join("rel.tar.gz");
    write_checksum(&archive);
    let prefix = scratch.path().join("prefix");
    let (code, out, err) = sh(
        &with_path(USR_BIN),
        &root(),
        &[
            "--archive",
            &archive.display().to_string(),
            "--prefix",
            &prefix.display().to_string(),
        ],
    );
    assert_eq!(code, 2, "{out}{err}");
    assert!(
        out.contains("the archive's checksum matches")
            && !out.contains("installed:")
            && err.contains(&format!(
                "install.sh: {}/bin/icelatte does not run here",
                prefix.display()
            )),
        "{out}{err}"
    );
}

fn which(program: &str) -> Option<PathBuf> {
    let found = Command::new("sh")
        .args(["-c", &format!("command -v {program}")])
        .env_clear()
        .env("PATH", USR_BIN)
        .output()
        .ok()?;
    found
        .status
        .success()
        .then(|| PathBuf::from(String::from_utf8_lossy(&found.stdout).trim().to_string()))
}

#[test]
fn an_archive_is_refused_that_is_not_what_its_checksum_names() {
    let _alone = alone();
    let scratch = Scratch::made("t430-install-refused");
    let prefix = scratch.path().join("prefix");
    let shown = prefix.display().to_string();
    let refuse = |archive: &Path, said: &str| {
        let (code, out, err) = sh(
            &with_path(USR_BIN),
            &root(),
            &[
                "--archive",
                &archive.display().to_string(),
                "--prefix",
                &shown,
            ],
        );
        // The checksum's word may be said before the content's refusal;
        // nothing else is.
        assert_eq!(code, 2, "{out}{err}");
        assert!(
            out.is_empty() || out == "install.sh: the archive's checksum matches\n",
            "{out}{err}"
        );
        assert!(err.contains(&format!("install.sh: {said}")), "{err}");
        assert!(
            !prefix.exists(),
            "nothing is installed of a refused archive"
        );
    };

    // Tampered with: the checksum does not name it.
    let honest = release(&scratch.path().join("honest"), "p", true, false);
    fs::create_dir_all(scratch.path().join("tampered")).expect("a directory");
    let tampered = scratch.path().join("tampered/rel.tar.gz");
    fs::copy(&honest, &tampered).expect("a copy");
    fs::write(
        scratch.path().join("tampered/rel.tar.gz.sha256"),
        format!("{}  rel.tar.gz\n", "0".repeat(64)),
    )
    .expect("a checksum of another file");
    refuse(
        &tampered,
        &format!(
            "{} is not what its checksum names (expected {}, found {}",
            tampered.display(),
            "0".repeat(64),
            sha256_of(&tampered)
        ),
    );

    // No checksum beside it.
    let bare = release(&scratch.path().join("bare"), "p", false, false);
    refuse(
        &bare,
        &format!(
            "no checksum beside {} ({}.sha256)",
            bare.display(),
            bare.display()
        ),
    );

    // An entry outside its tree.
    let evil = scratch.path().join("evil");
    fs::create_dir_all(evil.join("outside")).expect("a directory");
    fs::write(evil.join("outside/evil.txt"), "outside").expect("a file");
    release(&evil, "p", false, false);
    fs::rename(
        evil.join(format!("{NAME}-v{VERSION}-p.tar.gz")),
        evil.join("inside.tar.gz"),
    )
    .expect("moved");
    tar(
        &evil,
        &[
            "-cPzf",
            "escape.tar.gz",
            "outside/../outside/evil.txt",
            "inside.tar.gz",
        ],
    );
    let escape = evil.join("escape.tar.gz");
    write_checksum(&escape);
    refuse(
        &escape,
        "the archive has an entry outside its tree: outside/../outside/evil.txt",
    );

    // One binary alone.
    let one = scratch.path().join("one");
    fs::create_dir_all(one.join("icelatte-one/bin")).expect("a directory");
    stand_in(&one.join("icelatte-one/bin/icelatte"), "icelatte");
    tar(&one, &["-czf", "one.tar.gz", "icelatte-one"]);
    let one_archive = one.join("one.tar.gz");
    write_checksum(&one_archive);
    refuse(&one_archive, "no icelatte-cli in the archive");

    // Two of one name: which would run is not the installer's to guess.
    let twice = scratch.path().join("twice");
    for sub in ["a", "b"] {
        fs::create_dir_all(twice.join(format!("twice/{sub}"))).expect("a directory");
        stand_in(&twice.join(format!("twice/{sub}/icelatte")), "icelatte");
    }
    stand_in(&twice.join("twice/a/icelatte-cli"), "icelatte-cli");
    tar(&twice, &["-czf", "twice.tar.gz", "twice"]);
    let twice_archive = twice.join("twice.tar.gz");
    write_checksum(&twice_archive);
    refuse(&twice_archive, "more than one icelatte in the archive");

    // A file that is not there.
    refuse(
        &scratch.path().join("nowhere.tar.gz"),
        &format!(
            "no archive at {}",
            scratch.path().join("nowhere.tar.gz").display()
        ),
    );
}

#[test]
fn the_service_step_is_the_product_s() {
    let _alone = alone();
    let scratch = Scratch::made("t430-install-service");
    let archive = release(scratch.path(), "p", true, true);
    let prefix = scratch.path().join("prefix");
    // A manager that is not one, in front of the `PATH`: it writes down
    // what asked it.
    let log = scratch.path().join("asked.log");
    let stub = scratch.path().join("not-a-manager");
    fs::create_dir_all(&stub).expect("a directory");
    fs::write(
        stub.join("systemctl"),
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\necho \"asked by: $(ps -o args= -p $PPID)\" >> '{}'\ncase \"$*\" in\n  \"--user show-environment\") exit 0 ;;\nesac\nexit 0\n",
            log.display(),
            log.display()
        ),
    )
    .expect("the script");
    fs::set_permissions(stub.join("systemctl"), fs::Permissions::from_mode(0o755))
        .expect("it runs");
    let bases = Scratch::made("t430-install-layout");
    let runtime = bases.path().join("run");
    fs::create_dir_all(&runtime).expect("a directory");
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).expect("private");
    let env = vec![
        (
            "PATH".to_string(),
            format!("{}/bin:{}:{USR_BIN}", prefix.display(), stub.display()),
        ),
        (
            "HOME".to_string(),
            bases.path().join("home").display().to_string(),
        ),
        (
            "XDG_CONFIG_HOME".to_string(),
            bases.path().join("config").display().to_string(),
        ),
        (
            "XDG_DATA_HOME".to_string(),
            bases.path().join("data").display().to_string(),
        ),
        ("XDG_RUNTIME_DIR".to_string(), runtime.display().to_string()),
        ("NO_COLOR".to_string(), "1".to_string()),
    ];

    // The binaries installed, then the installed server asked for the
    // service with exactly the arguments given — which asks the manager,
    // then the terminal for a password: none is reached here, and the
    // product says so, in its own words.
    let (code, out, err) = sh(
        &env,
        &root(),
        &[
            "--archive",
            &archive.display().to_string(),
            "--prefix",
            &prefix.display().to_string(),
            "--service",
            "--user",
            "--tcp",
            "127.0.0.1:7444",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains(&format!(
            "installed: {}/bin/icelatte, {}/bin/icelatte-cli",
            prefix.display(),
            prefix.display()
        )),
        "{out}"
    );
    assert!(
        err.contains("the layout holds no Host yet, and its first subject needs a password")
            && err.contains("no tty for a password prompt")
            && err.contains("use --password-stdin"),
        "{err}"
    );
    assert_eq!(
        fs::read_to_string(&log).unwrap_or_default(),
        format!(
            "--user show-environment\nasked by: {}/bin/icelatte service install --user --tcp 127.0.0.1:7444\n",
            prefix.display()
        )
    );
    // Nothing of a service was written: the refusal came first.
    assert!(
        !bases
            .path()
            .join("config/systemd/user/icelatte.service")
            .exists()
    );
    assert!(!bases.path().join("data/icelatte").exists());
    fs::write(&log, "").expect("the log again");

    // `--system` hands over with its own mode — and the product's word is
    // root's, for whoever is not root.
    let (code, out, err) = sh(
        &env,
        &root(),
        &[
            "--archive",
            &archive.display().to_string(),
            "--prefix",
            &prefix.display().to_string(),
            "--service",
            "--system",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    // SAFETY: `geteuid` has no preconditions.
    if (unsafe { libc::geteuid() }) == 0 {
        eprintln!("NOTE: run as root — the root refusal of `--system` is not this run's to see");
    } else {
        assert!(
            err.contains(
                "`--system` is the system's service, and root's to install or to take back"
            ),
            "{err}"
        );
    }
    assert_eq!(
        fs::read_to_string(&log).unwrap_or_default(),
        "",
        "no manager is asked of the system's service before root"
    );
}

#[test]
fn piped_into_sh_it_needs_no_script_file() {
    let _alone = alone();
    // `curl … | sh`: no script path, no checkout around, and no home to
    // default a prefix to — one is named.
    let elsewhere = Scratch::made("t430-install-piped");
    let run = |args: &[&str]| -> (i32, String, String) {
        let mut argv: Vec<String> = vec!["sh".to_string(), "-s".to_string(), "--".to_string()];
        argv.extend(args.iter().map(|s| (*s).to_string()));
        let script = fs::File::open(script()).expect("the script");
        said(evidence::output(&argv, |command| {
            detached(command)
                .env_clear()
                .env("PATH", USR_BIN)
                .current_dir(elsewhere.path())
                .stdin(script)
                .output()
        }))
    };
    let (code, out, err) = run(&["--help"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("[--prefix <dir>] [--archive <file | URL> | --version <version>]"),
        "{out}"
    );
    assert!(
        out.contains("[--service (--user | --system) [--tcp <addr>]] [--dry-run]"),
        "{out}"
    );
    let (code, out, err) = run(&["--dry-run", "--prefix", "/nonexistent/icelatte"]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(
        err.contains("no archive and no checkout here: name one with --archive <file | URL>, or run this script from a checkout"),
        "{err}"
    );
    let (code, out, err) = run(&["--prefix", "relative"]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.contains("--prefix is absolute"), "{err}");
    // A `Cargo.toml` of some other project is not this checkout.
    fs::write(
        elsewhere.path().join("Cargo.toml"),
        "[package]\nname = \"other\"\n",
    )
    .expect("another project's manifest");
    let (code, out, err) = run(&["--dry-run", "--prefix", "/nonexistent/icelatte"]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(
        err.contains("no archive and no checkout here: name one with --archive <file | URL>, or run this script from a checkout"),
        "{err}"
    );
}
