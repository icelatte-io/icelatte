//! T-430 — `install.sh`: IcelatteDB onto the `PATH` from a release archive,
//! checked against the checksum beside it, and — when asked — as a service
//! (TASKS.md T-430). T-430.5 — the copy a release carries installs that
//! release with nothing named, names the platforms of the release when a
//! platform has no archive, and refuses an address that names nothing
//! (`DEC-65`).
//!
//! An archive is made here the way a release is packaged: one directory
//! holding the two binaries beside `docker/` and `examples/`, and its
//! checksum beside it. What installs it is the script under `sh`, as
//! `curl … | sh` runs it; what writes a release's copy is
//! `tools/release/assets.sh finish`, run here over a directory made as the
//! legs of the workflow leave one.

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
            "IcelatteDB onto the PATH — from a release, from a checkout, or from a\nrelease archive — and, when asked, as a service.\n"
        ),
        "{out}"
    );
    assert!(
        out.contains("# a release's own copy: that release"),
        "{out}"
    );
    assert!(
        out.contains("# a checkout's copy, in that checkout: built here"),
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
        ["icelatte", "icelatte-cli", "icelatte-pooler"],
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

/// T-430.18 (the third audit's F3): removing the binaries is documented as
/// removing the three files. The command of the Installation page, read off
/// the page itself, run after an install into a scratch prefix: no binary is
/// left on the `PATH`, and a data directory beside it is whole.
#[test]
fn the_documented_removal_takes_the_binaries_and_nothing_else() {
    let _alone = alone();
    let scratch = Scratch::made("t43018-removal");
    let archive = release(scratch.path(), "x86_64-unknown-linux-musl", true, false);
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
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("installed:"), "{out}");
    let bin = prefix.join("bin");
    for name in ["icelatte", "icelatte-cli", "icelatte-pooler"] {
        assert!(bin.join(name).is_file(), "{name} is installed");
    }

    // A Host's files beside the binaries: untouched by the removal.
    let data = scratch.path().join("host");
    fs::create_dir_all(&data).expect("a data directory");
    fs::write(data.join("config.toml"), "# a Host's configuration\n").expect("a file");

    // The page's own command, with this prefix in place of `~/.local/bin`.
    let page = fs::read_to_string(root().join("docs/getting-started/installation.md"))
        .expect("the Installation page");
    let command = page
        .lines()
        .find(|line| line.starts_with("rm -f "))
        .expect("the page gives the command")
        .replace("$HOME/.local/bin", &bin.display().to_string());
    let removed = Command::new("sh")
        .args(["-c", &command])
        .env_clear()
        .env("PATH", USR_BIN)
        .current_dir(scratch.path())
        .output()
        .expect("the removal runs");
    assert!(
        removed.status.success(),
        "{}",
        String::from_utf8_lossy(&removed.stderr)
    );
    for name in ["icelatte", "icelatte-cli", "icelatte-pooler"] {
        assert!(!bin.join(name).exists(), "{name} is gone");
    }
    assert_eq!(
        fs::read_to_string(data.join("config.toml")).expect("the file"),
        "# a Host's configuration\n",
        "the data is whole"
    );

    // Nothing of the product is on the `PATH` any more.
    let found = Command::new("sh")
        .args([
            "-c",
            "command -v icelatte || command -v icelatte-cli || command -v icelatte-pooler",
        ])
        .env_clear()
        .env("PATH", format!("{}:{USR_BIN}", bin.display()))
        .output()
        .expect("the lookup runs");
    let code = found.status.code().unwrap_or(-1);
    assert!(
        code != 0 && found.stdout.is_empty(),
        "no binary answers its name (exit {code}, stdout {:?})",
        String::from_utf8_lossy(&found.stdout)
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
        err.contains("no archive and no checkout here: name one with --archive <file | URL> or --version <version>, pipe the copy a release carries"),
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
        err.contains("no archive and no checkout here: name one with --archive <file | URL> or --version <version>, pipe the copy a release carries"),
        "{err}"
    );
}

/// The way of a refusal that leaves nothing behind, in the words of the
/// script: exit 2, nothing on the standard output.
fn refused(code: i32, out: &str) -> bool {
    code == 2 && out.is_empty()
}

/// `bash tools/release/assets.sh <args>` at the workspace root: the joining
/// of what the legs built, run as the workflow runs it.
fn assets(args: &[&str]) -> Output {
    let mut argv: Vec<String> = vec!["bash".to_string()];
    argv.push(root().join("tools/release/assets.sh").display().to_string());
    argv.extend(args.iter().map(|s| (*s).to_string()));
    evidence::output(&argv, |command| {
        detached(command)
            .env_clear()
            .env("PATH", USR_BIN)
            .current_dir(root())
            .stdin(Stdio::null())
            .output()
    })
    .unwrap_or_else(|e| panic!("assets.sh runs: {e}"))
}

/// A directory as the legs of the workflow leave it: the documentation
/// bundle, an archive for each of `platforms`, and a checksum beside each.
fn release_dir(dir: &Path, platforms: &[&str]) -> PathBuf {
    fs::create_dir_all(dir).expect("the directory of a release");
    let docs = dir.join(format!("icelatte-docs-v{VERSION}.tar.gz"));
    fs::write(&docs, "a documentation bundle's stand-in").expect("the bundle");
    write_checksum(&docs);
    for platform in platforms {
        release(dir, platform, true, false);
        // Only files travel from a leg, as from a workflow's artifact.
        fs::remove_dir_all(dir.join(format!("{NAME}-v{VERSION}-{platform}")))
            .expect("the tree the archive was made of");
    }
    dir.to_path_buf()
}

#[test]
fn a_release_s_copy_installs_its_release_with_nothing_named() {
    let _alone = alone();
    if which("curl").is_none() && which("wget").is_none() {
        eprintln!("NOTE: neither curl nor wget here — a release's copy is not this run's to see");
        return;
    }
    let scratch = Scratch::made("t4305-install-release");
    let dist = release_dir(
        &scratch.path().join("dist"),
        &["aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"],
    );
    let out = assets(&[
        "finish",
        &dist.display().to_string(),
        &format!("v{VERSION}"),
    ]);
    let report = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "finish: {report}");

    // The bootstrap a release carries is this tree's, with two lines written
    // in: the release's version as the one installed when none is named, and
    // the release's platforms, x86-64 first.
    let tree = fs::read_to_string(script()).expect("install.sh");
    let rendered = fs::read_to_string(dist.join("install.sh")).expect("the release's copy");
    assert_eq!(
        rendered,
        tree.replace(
            "VERSION=\"${ICELATTE_VERSION:-}\"",
            &format!("VERSION=\"${{ICELATTE_VERSION:-{VERSION}}}\"")
        ),
        "the platforms line reads as it did: the release has both"
    );
    assert_ne!(rendered, tree, "a release's copy is not the tree's");
    // One list of everything the release carries, and nothing else.
    let list = fs::read_to_string(dist.join("SHA256SUMS")).expect("SHA256SUMS");
    let mut listed: Vec<&str> = list
        .lines()
        .filter_map(|l| l.rsplit_once("  ").map(|(_, f)| f))
        .collect();
    listed.sort();
    let mut carried: Vec<String> = fs::read_dir(&dist)
        .expect("the release")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    carried.sort();
    let mut every = carried.clone();
    every.retain(|f| f != "SHA256SUMS");
    assert_eq!(listed, every.as_slice(), "{list}");
    let check = Command::new("sha256sum")
        .args(["-c", "--quiet", "SHA256SUMS"])
        .current_dir(&dist)
        .output()
        .expect("sha256sum");
    assert!(check.status.success(), "SHA256SUMS names what it says");
    assert_eq!(carried.len(), 8, "{carried:?}");

    // Nothing named: the release's own version, from the release's address.
    let releases = scratch.path().join("releases");
    release_dir(&releases.join(format!("v{VERSION}")), &[&platform()]);
    let env = [
        ("PATH".to_string(), USR_BIN.to_string()),
        (
            "ICELATTE_RELEASES".to_string(),
            format!("file://{}", releases.display()),
        ),
    ];
    let copy = dist.join("install.sh");
    let run = |env: &[(String, String)], args: &[&str]| -> (i32, String, String) {
        let mut argv: Vec<String> = vec!["sh".to_string(), copy.display().to_string()];
        argv.extend(args.iter().map(|s| (*s).to_string()));
        said(evidence::output(&argv, |command| {
            detached(command)
                .env_clear()
                .envs(env.iter().cloned())
                .current_dir(scratch.path())
                .stdin(Stdio::null())
                .output()
        }))
    };
    let prefix = scratch.path().join("prefix");
    let shown = prefix.display().to_string();
    let (code, out, err) = run(&env, &["--dry-run", "--prefix", &shown]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains(&format!(
            "  source      the archive file://{releases}/v{VERSION}/{NAME}-v{VERSION}-{platform}.tar.gz — its checksum beside it, checked first\n",
            releases = releases.display(),
            platform = platform()
        )),
        "{out}"
    );
    assert!(!prefix.exists(), "a dry run installs nothing");
    let (code, out, err) = run(&env, &["--prefix", &shown]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains(&format!(
            "install.sh: installed: {shown}/bin/icelatte, {shown}/bin/icelatte-cli, {shown}/bin/icelatte-pooler (icelatte-cli {VERSION})\n"
        )),
        "{out}"
    );
    assert_eq!(
        fs::read_to_string(prefix.join("bin/icelatte-cli")).expect("installed"),
        format!("#!/bin/sh\necho \"icelatte-cli {VERSION}\"\n")
    );

    // An archive named on a release's copy is the source — the copy's version
    // is a default, not a second source; `--version` beside `--archive` still
    // names two.
    // Told apart by its content: the stand-ins of this archive say so.
    let hand = scratch.path().join("by-hand");
    fs::create_dir_all(hand.join("icelatte-by-hand/bin")).expect("a directory");
    for binary in ["icelatte", "icelatte-cli"] {
        fs::write(
            hand.join(format!("icelatte-by-hand/bin/{binary}")),
            format!("#!/bin/sh\necho \"{binary} by-hand\"\n"),
        )
        .expect("a stand-in");
        fs::set_permissions(
            hand.join(format!("icelatte-by-hand/bin/{binary}")),
            fs::Permissions::from_mode(0o755),
        )
        .expect("it runs");
    }
    tar(&hand, &["-czf", "by-hand.tar.gz", "icelatte-by-hand"]);
    let by_hand = hand.join("by-hand.tar.gz");
    write_checksum(&by_hand);
    fs::remove_dir_all(&prefix).expect("uninstalled by hand");
    let (code, out, err) = run(
        &env,
        &[
            "--archive",
            &by_hand.display().to_string(),
            "--prefix",
            &shown,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    // What was installed is what the named archive holds — not the copy's
    // own release, which is at hand here too.
    assert_eq!(
        fs::read_to_string(prefix.join("bin/icelatte-cli")).expect("installed"),
        "#!/bin/sh\necho \"icelatte-cli by-hand\"\n",
        "{out}"
    );
    let (code, out, err) = run(
        &env,
        &[
            "--archive",
            &by_hand.display().to_string(),
            "--version",
            VERSION,
            "--prefix",
            &shown,
        ],
    );
    assert!(refused(code, &out), "{code} {out}");
    assert!(
        err.contains("install.sh: --archive and --version name one source: one of them"),
        "{err}"
    );

    // `ICELATTE_VERSION` names another release: an address that names
    // nothing is refused in so many words, with the platforms of the release
    // the copy came from.
    let (code, out, err) = run(
        &[
            ("PATH".to_string(), USR_BIN.to_string()),
            (
                "ICELATTE_RELEASES".to_string(),
                format!("file://{}", releases.display()),
            ),
            ("ICELATTE_VERSION".to_string(), "9.9.9".to_string()),
        ],
        &["--prefix", &shown],
    );
    assert!(refused(code, &out), "{code} {out}{err}");
    assert!(
        err.contains(&format!(
            "install.sh: cannot fetch file://{releases}/v9.9.9/{NAME}-v9.9.9-{platform}.tar.gz.sha256 — nothing is at that address, or the network does not reach it — this release has: Linux on x86-64, Linux on ARM64",
            releases = releases.display(),
            platform = platform()
        )),
        "{err}"
    );

    // A version named with its `v` is the same release.
    fs::remove_dir_all(&prefix).expect("uninstalled by hand");
    let (code, out, err) = run(
        &env,
        &["--version", &format!("v{VERSION}"), "--prefix", &shown],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(prefix.join("bin/icelatte-cli").is_file(), "{out}");
}

#[test]
fn a_platform_without_an_archive_is_refused_naming_the_release_s() {
    let _alone = alone();
    let scratch = Scratch::made("t4305-install-platform");
    // A `uname` of another machine, in front of the `PATH`: the script asks
    // it, as it asks the one of a user's machine.
    let fake = scratch.path().join("bin");
    fs::create_dir_all(&fake).expect("a directory");
    let say = |machine: &str, system: &str| {
        fs::write(
            fake.join("uname"),
            format!("#!/bin/sh\n[ \"$1\" = -m ] && echo {machine} || echo {system}\n"),
        )
        .expect("a uname");
        fs::set_permissions(fake.join("uname"), fs::Permissions::from_mode(0o755))
            .expect("it runs");
    };
    let prefix = scratch.path().join("prefix");
    let refused_saying = |script: &Path, machine: &str, system: &str, expected: &str| {
        say(machine, system);
        let mut argv: Vec<String> = vec!["sh".to_string(), script.display().to_string()];
        argv.extend(
            [
                "--dry-run",
                "--version",
                VERSION,
                "--prefix",
                &prefix.display().to_string(),
            ]
            .iter()
            .map(|s| (*s).to_string()),
        );
        let (code, out, err) = said(evidence::output(&argv, |command| {
            detached(command)
                .env_clear()
                .env("PATH", format!("{}:{USR_BIN}", fake.display()))
                .current_dir(scratch.path())
                .stdin(Stdio::null())
                .output()
        }));
        assert!(refused(code, &out), "{machine} {system}: {code} {out}");
        assert!(
            err.contains(&format!("install.sh: {expected}")),
            "{machine} {system}: {err}"
        );
    };
    // This tree's copy: every platform a release is built for.
    refused_saying(
        &script(),
        "sparc64",
        "Linux",
        "no release archive is named for Linux on sparc64 — this release has: Linux on x86-64, Linux on ARM64",
    );
    refused_saying(
        &script(),
        "x86_64",
        "SunOS",
        "no release archive is named for SunOS on x86_64 — this release has: Linux on x86-64, Linux on ARM64",
    );
    // A release's copy: the platforms that release has — here one.
    let dist = release_dir(&scratch.path().join("dist"), &["x86_64-unknown-linux-musl"]);
    let out = assets(&[
        "finish",
        &dist.display().to_string(),
        &format!("v{VERSION}"),
    ]);
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // A release's copy: the platforms that release has — here one. A platform
    // the script knows and this release has no archive for is refused before
    // anything is fetched, in the words of the platform.
    refused_saying(
        &dist.join("install.sh"),
        "aarch64",
        "Linux",
        "this release has no archive for Linux on ARM64 — it has: Linux on x86-64",
    );
    refused_saying(
        &dist.join("install.sh"),
        "aarch64",
        "Darwin",
        "this release has no archive for macOS on Apple silicon — it has: Linux on x86-64",
    );
    assert!(!prefix.exists(), "nothing is installed of a refusal");
}

#[test]
fn a_release_is_joined_only_when_every_file_is_what_its_digest_names() {
    let _alone = alone();
    let scratch = Scratch::made("t4305-install-joined");
    let said = |out: &Output| {
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };

    // Nothing before its time: the bundle, then the archives.
    let empty = scratch.path().join("empty");
    fs::create_dir_all(&empty).expect("a directory");
    let out = assets(&[
        "finish",
        &empty.display().to_string(),
        &format!("v{VERSION}"),
    ]);
    assert!(
        !out.status.success() && said(&out).contains("docs runs first"),
        "{}",
        said(&out)
    );
    let docs_only = scratch.path().join("docs-only");
    fs::create_dir_all(&docs_only).expect("a directory");
    let docs = docs_only.join(format!("icelatte-docs-v{VERSION}.tar.gz"));
    fs::write(&docs, "a bundle").expect("the bundle");
    write_checksum(&docs);
    let out = assets(&[
        "finish",
        &docs_only.display().to_string(),
        &format!("v{VERSION}"),
    ]);
    assert!(
        !out.status.success() && said(&out).contains("binaries runs once per platform first"),
        "{}",
        said(&out)
    );
    assert!(
        !docs_only.join("install.sh").exists(),
        "nothing is written of a refusal"
    );

    // An archive altered after its digest was written: refused, and no list
    // and no bootstrap are written over it.
    let dist = release_dir(&scratch.path().join("dist"), &["x86_64-unknown-linux-musl"]);
    let archive = dist.join(format!(
        "{NAME}-v{VERSION}-x86_64-unknown-linux-musl.tar.gz"
    ));
    let mut bytes = fs::read(&archive).expect("the archive");
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    fs::write(&archive, bytes).expect("altered");
    let out = assets(&[
        "finish",
        &dist.display().to_string(),
        &format!("v{VERSION}"),
    ]);
    assert!(
        !out.status.success(),
        "an altered archive is refused: {}",
        said(&out)
    );
    assert!(
        !dist.join("install.sh").exists() && !dist.join("SHA256SUMS").exists(),
        "{}",
        said(&out)
    );
    // An archive without its checksum: refused.
    fs::remove_file(archive.with_file_name(format!(
        "{}.sha256",
        archive.file_name().unwrap().to_string_lossy()
    )))
    .expect("the checksum away");
    let out = assets(&[
        "finish",
        &dist.display().to_string(),
        &format!("v{VERSION}"),
    ]);
    assert!(
        !out.status.success() && said(&out).contains("no checksum beside"),
        "{}",
        said(&out)
    );
    // A leg with no target triple to build for: refused before anything is
    // fetched or built.
    let out = assets(&[
        "binaries",
        &scratch.path().join("nowhere").display().to_string(),
        "main",
        "deadbeef",
        "arm64",
    ]);
    assert!(
        !out.status.success() && said(&out).contains("not a target triple: arm64"),
        "{}",
        said(&out)
    );
    // An unknown command.
    let out = assets(&["nonsense"]);
    assert!(
        !out.status.success() && said(&out).contains("docs, binaries or finish"),
        "{}",
        said(&out)
    );
}

/// A line of the bootstrap renamed by a change to the tree: caught where the
/// copy is made, never at a user's terminal — and nothing half-made is left.
#[test]
fn a_renamed_line_of_the_bootstrap_is_caught_before_a_release() {
    let _alone = alone();
    let scratch = Scratch::made("t4305-install-renamed");
    let tree = fs::read_to_string(script()).expect("install.sh");
    let assets = root().join("tools/release/assets.sh");
    for (index, (renamed, said)) in [
        (
            tree.replacen(
                "\nVERSION=\"${ICELATTE_VERSION:-}\"",
                "\nRELEASE=\"${ICELATTE_VERSION:-}\"",
                1,
            ),
            "no longer carries the line a release's version is written into",
        ),
        (
            tree.replacen("\nPLATFORMS=\"", "\nTARGETS=\"", 1),
            "no longer carries the line a release's platforms are written into",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        assert_ne!(renamed, tree, "the line was renamed");
        let root = scratch.path().join(format!("tree-{index}"));
        fs::create_dir_all(root.join("tools/release")).expect("a tree");
        fs::copy(&assets, root.join("tools/release/assets.sh")).expect("assets.sh");
        let dist = release_dir(&root.join("dist"), &["x86_64-unknown-linux-musl"]);
        let run = |script: &str| -> Output {
            let mut argv: Vec<String> = Vec::new();
            argv.push("bash".to_string());
            argv.push(root.join(script).display().to_string());
            argv.extend(
                [
                    "finish",
                    &dist.display().to_string(),
                    &format!("v{VERSION}"),
                ]
                .iter()
                .map(|s| (*s).to_string()),
            );
            evidence::output(&argv, |command| {
                detached(command)
                    .env_clear()
                    .env("PATH", USR_BIN)
                    .current_dir(&root)
                    .stdin(Stdio::null())
                    .output()
            })
            .unwrap_or_else(|e| panic!("assets.sh runs: {e}"))
        };
        // The tree with its line renamed: refused, and no copy left behind.
        fs::write(root.join("install.sh"), &renamed).expect("the renamed tree's script");
        let out = run("tools/release/assets.sh");
        let report = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!out.status.success() && report.contains(said), "{report}");
        assert!(
            !dist.join("install.sh").exists() && !dist.join("SHA256SUMS").exists(),
            "{report}"
        );
        // The line back in its place: the same tree passes.
        fs::write(root.join("install.sh"), &tree).expect("the tree's script");
        let out = run("tools/release/assets.sh");
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// A rehearsal names a branch, not a tag: the assets take the workspace's
/// version, and the bootstrap a release would carry names it.
#[test]
fn a_rehearsal_s_ref_names_the_workspace_s_version() {
    let _alone = alone();
    let scratch = Scratch::made("t4305-install-rehearsal");
    let dist = release_dir(&scratch.path().join("dist"), &["x86_64-unknown-linux-musl"]);
    let out = assets(&["finish", &dist.display().to_string(), "main"]);
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let rendered = fs::read_to_string(dist.join("install.sh")).expect("the copy");
    assert!(
        rendered.contains(&format!("VERSION=\"${{ICELATTE_VERSION:-{VERSION}}}\"")),
        "{rendered}"
    );
    // The tree's own line is untouched by all of this.
    assert!(
        fs::read_to_string(script())
            .expect("install.sh")
            .contains("VERSION=\"${ICELATTE_VERSION:-}\"")
    );
}
