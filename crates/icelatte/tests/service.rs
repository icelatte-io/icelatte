//! T-430 — `icelatte service`: the Host as a systemd service (TASKS.md
//! T-430; DEC-49 D7, `engineering/INSTALLATION.md` §5.4; SPEC-02 §12.60 —
//! DEC-59).
//!
//! Nothing here touches a developer's own layout: every layout is a scratch
//! tree of XDG bases, and no manager is reached unless a test says so.
//!
//! - **Refused before anything is written** — no verb, no mode, both modes,
//!   a flag where it does not belong, `--system` without root, an uninstall
//!   with nothing installed, a `--user` service with no manager to run it.
//! - **The dry run of both modes** — every step, what it would print, the
//!   unit — and nothing written.
//! - **The units pass the installed systemd** (`systemd-analyze verify`),
//!   which refuses a unit it should refuse.
//! - **Over a manager that is not one** — a `systemctl` that answers
//!   `show-environment` and writes down everything else: no password, an
//!   empty password, a Host answering on the socket, an installed unit;
//!   `status`, `print-connection`, `uninstall`; what the manager was asked.
//! - **The real thing**, against the invoking user's own systemd user
//!   manager when one answers and holds no `icelatte.service`: installed
//!   (the Host made, the unit enabled and started, the listener answering),
//!   the tool served over its socket and over TCP, refused over an installed
//!   service and over a running Host, uninstalled with the Host kept — and
//!   served by hand from what stays.

use icelatte_tests::alone::alone;
use icelatte_tests::evidence::{self, Spawned};
use icelatte_tests::launch::{detached, sibling_binary};
use icelatte_tests::scratch::Scratch;
use std::fs;
use std::net::TcpListener;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const PASSWORD: &str = "the first subject's password";
const SERVICE: &str = "icelatte.service";

fn server() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_icelatte"))
}

/// `icelatte-cli`: another package's binary, beside the one under test.
fn cli() -> PathBuf {
    sibling_binary("icelatte-cli")
}

/// A scratch tree with the XDG bases of a user's layout: a developer's own
/// `~/.config/icelatte` and `icelatte.service` are never what a test
/// finds.
struct Bases {
    root: PathBuf,
    scratch: Option<Scratch>,
    home: PathBuf,
    config: PathBuf,
    data: PathBuf,
    runtime: PathBuf,
}

impl Bases {
    /// Under the temp directory — for what never runs under a service.
    fn new(label: &str) -> Self {
        let scratch = Scratch::new(&format!("t430-{label}"));
        let root = scratch.path().to_path_buf();
        let mut bases = Self::in_dir(&root);
        bases.scratch = Some(scratch);
        bases
    }

    fn in_dir(root: &Path) -> Self {
        let make = |name: &str| {
            let dir = root.join(name);
            fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
            dir
        };
        let runtime = make("run");
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))
            .expect("a runtime directory is the user's alone");
        Self {
            root: root.to_path_buf(),
            scratch: None,
            home: make("home"),
            config: make("xdg-config"),
            data: make("xdg-data"),
            runtime,
        }
    }

    /// The environment of every binary a test launches: the bases isolated,
    /// nothing of the developer's own inherited but the `PATH`.
    fn env(&self) -> Vec<(String, String)> {
        let mut env: Vec<(String, String)> = [
            ("HOME", &self.home),
            ("XDG_CONFIG_HOME", &self.config),
            ("XDG_DATA_HOME", &self.data),
            ("XDG_RUNTIME_DIR", &self.runtime),
        ]
        .into_iter()
        .map(|(name, path)| (name.to_string(), path.display().to_string()))
        .collect();
        env.push(("NO_COLOR".into(), "1".into()));
        if let Some(path) = std::env::var_os("PATH") {
            env.push(("PATH".into(), path.to_string_lossy().into_owned()));
        }
        env
    }

    fn config_file(&self) -> PathBuf {
        self.config.join("icelatte/config.toml")
    }

    fn data_dir(&self) -> PathBuf {
        self.data.join("icelatte")
    }

    fn socket(&self) -> PathBuf {
        self.runtime.join("icelatte/icelatte.sock")
    }

    fn unit(&self) -> PathBuf {
        self.config.join("systemd/user").join(SERVICE)
    }

    /// The environment with a systemd manager that is not one, alone on the
    /// `PATH`: `systemctl --user show-environment` answers; `is-enabled`
    /// and `is-active` say `enabled` and `active`; every call is written to
    /// the log, one line each, and accepted.
    fn env_with_a_manager_that_is_not_one(&self) -> (Vec<(String, String)>, PathBuf) {
        let dir = self.root.join("not-a-manager");
        fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        let log = dir.join("asked.log");
        let script = dir.join("systemctl");
        fs::write(
            &script,
            format!(
                "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$*\" in\n  \"--user show-environment\") exit 0 ;;\n  \"--user is-enabled icelatte.service\") echo enabled ;;\n  \"--user is-active icelatte.service\") echo active ;;\nesac\nexit 0\n",
                log.display()
            ),
        )
        .expect("the script");
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("it runs");
        let mut env = self.env();
        env.retain(|(name, _)| name != "PATH");
        env.push(("PATH".into(), dir.display().to_string()));
        (env, log)
    }
}

/// A product binary run to the end — `argv[0]` the program — with `stdin`,
/// in `env`, through the evidence recorder. A cleared environment keeps a
/// controlling terminal all the same: detached from it, a launch can never
/// wait on a prompt at the developer's own terminal.
fn run(env: &[(String, String)], argv: &[&str], stdin: &str) -> (i32, String, String) {
    let out: Output = evidence::output(argv, |command| {
        detached(command)
            .env_clear()
            .envs(env.iter().cloned())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                let _ = child
                    .stdin
                    .take()
                    .unwrap_or_else(|| panic!("stdin pipe"))
                    .write_all(stdin.as_bytes());
                child.wait_with_output()
            })
    })
    .unwrap_or_else(|e| panic!("{}: {e}", argv.join(" ")));
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// `icelatte service <args>`.
fn service(env: &[(String, String)], args: &[&str], stdin: &str) -> (i32, String, String) {
    let server = server().display().to_string();
    let mut argv: Vec<&str> = vec![&server, "service"];
    argv.extend_from_slice(args);
    run(env, &argv, stdin)
}

/// `icelatte init <args> --password-stdin`, the password on stdin.
fn init(env: &[(String, String)], args: &[&str]) -> (i32, String, String) {
    let server = server().display().to_string();
    let mut argv: Vec<&str> = vec![&server, "init"];
    argv.extend_from_slice(args);
    argv.push("--password-stdin");
    run(env, &argv, PASSWORD)
}

/// Whether a `status` of the tool names this build's version.
fn said_version(out: &str) -> bool {
    out.lines().any(|line| {
        line.starts_with("version") && line.trim_end().ends_with(env!("CARGO_PKG_VERSION"))
    })
}

/// The value of a record line (`<label>   <value>`).
fn field<'a>(out: &'a str, label: &str) -> &'a str {
    let line = out
        .lines()
        .find(|line| line.starts_with(label) && line[label.len()..].starts_with(' '))
        .unwrap_or_else(|| panic!("`{label}` is in no line of:\n{out}"));
    line[label.len()..].trim()
}

/// The unit of a dry run: what follows its last line, `the unit:`.
fn the_unit(dry_run: &str) -> &str {
    dry_run
        .rsplit_once("\nthe unit:\n")
        .map_or_else(|| panic!("no unit in:\n{dry_run}"), |(_, unit)| unit)
}

/// The steps of a dry run: its indented lines, in their order.
fn the_steps(dry_run: &str) -> Vec<String> {
    dry_run
        .lines()
        .skip_while(|line| *line != "dry run — nothing is written:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .map(|line| line[2..].to_string())
        .collect()
}

/// A Host served by hand for a test — stopped when the test ends, however
/// it ends: a failure between the start and the stop must not leave a Host
/// running on the developer's machine.
struct Served(Option<Spawned>);

impl Drop for Served {
    fn drop(&mut self) {
        let Some(spawned) = self.0.as_mut() else {
            return;
        };
        if spawned.try_wait().ok().flatten().is_some() {
            return;
        }
        let pid = i32::try_from(spawned.id()).expect("a pid");
        // SAFETY: the pid is the child this test started and still owns.
        unsafe { libc::kill(pid, libc::SIGTERM) };
        let _ = std::ops::DerefMut::deref_mut(spawned).wait();
    }
}

/// `icelatte serve`, left running until `socket` answers.
fn serve(env: &[(String, String)], socket: &Path) -> Served {
    let argv = [server().display().to_string(), "serve".to_string()];
    let child = evidence::start(&argv, |command| {
        detached(command)
            .env_clear()
            .envs(env.iter().cloned())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    })
    .expect("the binary");
    let by = Instant::now() + Duration::from_secs(30);
    loop {
        if UnixStream::connect(socket).is_ok() {
            return Served(Some(child));
        }
        assert!(Instant::now() < by, "{} never answered", socket.display());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// SIGTERM: a clean stop; what the binary said.
fn stop(mut served: Served) -> Output {
    // Taken out: the stop is this function's, and the guard's is not run.
    let spawned = served
        .0
        .take()
        .unwrap_or_else(|| unreachable!("a Host is served once"));
    let pid = i32::try_from(spawned.id()).expect("a pid");
    // SAFETY: the pid is the child this test started and still owns.
    assert_eq!(unsafe { libc::kill(pid, libc::SIGTERM) }, 0);
    let out = spawned.wait_with_output().expect("the binary ends");
    assert!(
        out.status.success(),
        "status {:?}\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

fn root() -> bool {
    // SAFETY: `geteuid` has no preconditions.
    (unsafe { libc::geteuid() }) == 0
}

fn free_loopback_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port to bind");
    listener.local_addr().expect("the address").port()
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn a_command_is_refused_before_anything_is_written() {
    let _alone = alone();
    let bases = Bases::new("refused");
    let env = bases.env();
    for (args, said) in [
        (vec![], "service takes a verb"),
        (vec!["install"], "say which service"),
        (vec!["status"], "say which service"),
        (
            vec!["install", "--user", "--system"],
            "--user and --system are alternatives",
        ),
        (
            vec!["--user", "status", "--tcp", "127.0.0.1:7432"],
            "`status` takes the mode alone",
        ),
        (vec!["--user", "uninstall"], "no service is installed here"),
        (
            vec!["--user", "print-connection"],
            "the layout holds no Host",
        ),
        (
            vec!["--user", "install", "--tcp", "not-an-address"],
            "`not-an-address` is not an address",
        ),
        (
            vec!["--user", "reinstall"],
            "unexpected argument `reinstall`",
        ),
    ] {
        let (code, out, err) = service(&env, &args, "");
        assert_eq!((code, out.as_str()), (1, ""), "{args:?}");
        assert!(err.contains(said), "{args:?}: {err}");
    }
    // The usage — asked for, or after a refusal — names every verb and mode.
    let (code, out, err) = service(&env, &["--help"], "");
    assert_eq!(code, 0, "{err}");
    for word in [
        "icelatte service install (--user | --system)",
        "icelatte service status (--user | --system)",
        "icelatte service print-connection (--user | --system)",
        "icelatte service uninstall (--user | --system)",
        "--password-stdin",
        "--dry-run",
    ] {
        assert!(out.contains(word), "{word}:\n{out}");
    }
    assert!(
        service(&env, &[], "").2.ends_with(&out),
        "a refusal ends with the usage"
    );

    // `--system` is root's: refused by anyone else, before a password is
    // asked for.
    let system_unit = Path::new("/etc/systemd/system").join(SERVICE);
    let theirs = fs::symlink_metadata(&system_unit).is_ok();
    if !root() {
        let (code, out, err) =
            service(&env, &["install", "--system", "--password-stdin"], PASSWORD);
        assert_eq!((code, out.as_str()), (1, ""));
        assert!(
            err.contains("root's to install or to take back")
                && err.contains("make a service of your own with `--user`"),
            "{err}"
        );
        // And to take back.
        let (code, out, err) = service(&env, &["uninstall", "--system"], "");
        assert_eq!((code, out.as_str()), (1, ""));
        assert!(err.contains("root's to install or to take back"), "{err}");
    } else {
        eprintln!("NOTE: run as root — the refusal of `--system` is not this run's to see");
    }
    assert_eq!(fs::symlink_metadata(&system_unit).is_ok(), theirs);

    // A `--user` service needs a manager: without one it is said, and the
    // password is not read.
    let (code, out, err) = service(&env, &["install", "--user", "--password-stdin"], PASSWORD);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(
        err.contains("no systemd user manager answers here")
            && err.contains("`icelatte serve` — the developer's mode"),
        "{err}"
    );

    // `status` is an answer, not a refusal: what is not there is said.
    let (code, out, err) = service(&env, &["status", "--user"], "");
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        format!(
            "service        {SERVICE} — a service of this user (`systemctl --user`)\nunit           not installed — `icelatte service install --user` makes one\nhost           no Host in the layout — `icelatte service install --user` makes one\n"
        )
    );

    // Nothing was written anywhere.
    assert!(
        !bases.config_file().exists()
            && !bases.unit().exists()
            && !bases.data_dir().exists()
            && !bases.socket().exists()
    );
}

#[test]
fn the_dry_run_says_every_step_and_writes_nothing() {
    let _alone = alone();
    let bases = Bases::new("dry-run");
    let env = bases.env();
    let server = canonical(&server()).display().to_string();

    // A user's service over a layout with no Host.
    let (code, out, err) = service(
        &env,
        &[
            "install",
            "--user",
            "--dry-run",
            "--tcp",
            "127.0.0.1:7432",
            "--database",
            "ops",
            "--subject",
            "operator",
        ],
        "",
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("dry run — nothing is written:\n"), "{out}");
    assert_eq!(
        the_steps(&out),
        [
            format!(
                "{server} init --user --tcp 127.0.0.1:7432 --database ops --subject operator --password-stdin"
            ),
            format!(
                "the socket directory {} — made when absent (0700)",
                bases.runtime.join("icelatte").display()
            ),
            format!(
                "write {} (a service of this user (`systemctl --user`))",
                bases.unit().display()
            ),
            "systemctl --user daemon-reload".to_string(),
            "systemctl --user enable --now icelatte.service".to_string(),
            format!(
                "wait for the listener: socket {}, tcp 127.0.0.1:7432",
                bases.socket().display()
            ),
        ]
    );
    let then = out
        .split("\nthen it would print:\n")
        .nth(1)
        .unwrap_or_else(|| panic!("{out}"));
    for line in [
        format!("service        {SERVICE} — a service of this user (`systemctl --user`)"),
        format!("host           {}", bases.data_dir().display()),
        format!("config         {}", bases.config_file().display()),
        format!("socket         {}", bases.socket().display()),
        "tcp            127.0.0.1:7432   STARTTLS at origin".to_string(),
        "connect        icelatte://operator@127.0.0.1:7432/ops?tls=require".to_string(),
        "export ICELATTE_URL=icelatte://operator@127.0.0.1:7432/ops?tls=require".to_string(),
        "the password   the one given to the install — `icelatte-cli set password for user operator` changes it"
            .to_string(),
        "logs           journalctl --user -u icelatte.service -f".to_string(),
        "at every boot  `loginctl enable-linger` — a user's service runs once it lingers"
            .to_string(),
    ] {
        assert!(then.contains(&format!("{line}\n")), "{line}\n{out}");
    }
    let user = the_unit(&out);
    assert_eq!(
        user,
        format!(
            "[Unit]
Description=IcelatteDB — the Host that serves every registered database

[Service]
Type=simple
ExecStart={server} serve
Environment=ICELATTE_CONFIG={}
ReadWritePaths={} {}
Restart=on-failure
RestartSec=2s
TimeoutStopSec=30s
KillSignal=SIGTERM
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=read-only
PrivateTmp=yes
ProtectKernelTunables=yes
ProtectControlGroups=yes
ProtectProc=invisible
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6
RestrictNamespaces=yes
RestrictRealtime=yes
RestrictSUIDSGID=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes
SystemCallArchitectures=native
UMask=0077
StandardOutput=journal
StandardError=journal
SyslogIdentifier=icelatte

[Install]
WantedBy=default.target
",
            bases.config_file().display(),
            bases.data_dir().display(),
            bases.runtime.join("icelatte").display()
        )
    );

    // The system's service: the service user, the roots, `init` as that
    // user, the unit in `/etc`, the system's manager.
    let (code, out, err) = service(
        &env,
        &[
            "install",
            "--system",
            "--dry-run",
            "--tcp",
            "127.0.0.1:7432",
        ],
        "",
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        the_steps(&out),
        [
            "the service user `icelatte` — created when the system lacks it: useradd --system --home-dir /var/lib/icelatte --shell /usr/sbin/nologin icelatte".to_string(),
            "the roots — `icelatte`'s, 0700 for the data: mkdir -p /etc/icelatte /var/lib/icelatte /run/icelatte; chown icelatte:icelatte /etc/icelatte /var/lib/icelatte /run/icelatte; chmod 0755 /etc/icelatte /run/icelatte; chmod 0700 /var/lib/icelatte".to_string(),
            format!("runuser -u icelatte -- {server} init --system --tcp 127.0.0.1:7432 --password-stdin"),
            "write /etc/systemd/system/icelatte.service (the system's service (the user `icelatte`))".to_string(),
            "systemctl daemon-reload".to_string(),
            "systemctl enable --now icelatte.service".to_string(),
            "wait for the listener: socket /run/icelatte/icelatte.sock, tcp 127.0.0.1:7432".to_string(),
        ]
    );
    assert!(
        out.contains("host           /var/lib/icelatte\n")
            && out.contains("config         /etc/icelatte/config.toml\n")
            && out.contains("socket         /run/icelatte/icelatte.sock\n")
            && out.contains("connect        icelatte://admin@127.0.0.1:7432/demo?tls=require\n")
            && out.contains("logs           journalctl -u icelatte.service -f\n")
            && !out.contains("at every boot"),
        "{out}"
    );
    let system = the_unit(&out);
    assert!(
        system.starts_with(&format!(
            "[Unit]
Description=IcelatteDB — the Host that serves every registered database
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=icelatte
Group=icelatte
ExecStart={server} serve
Environment=ICELATTE_CONFIG=/etc/icelatte/config.toml
StateDirectory=icelatte
RuntimeDirectory=icelatte
Restart=on-failure
"
        )),
        "{system}"
    );
    for line in [
        "ProtectHome=yes",
        "PrivateDevices=yes",
        "ProtectKernelModules=yes",
        "ProtectKernelLogs=yes",
        "ProtectClock=yes",
        "CapabilityBoundingSet=",
        "AmbientCapabilities=",
        "NoNewPrivileges=true",
        "ProtectSystem=strict",
        "StandardOutput=journal",
        "StandardError=journal",
        "UMask=0077",
        "WantedBy=multi-user.target",
    ] {
        assert!(system.lines().any(|l| l == line), "{line}: {system}");
    }
    assert!(!system.contains("ReadWritePaths="), "{system}");

    // Nothing was written: neither layout holds a file.
    assert!(!bases.config_file().exists() && !bases.unit().exists() && !bases.data_dir().exists());
}

/// `systemd-analyze verify` of the two units a dry run writes — when the
/// installed systemd has it. The oracle is asked to refuse first: a unit
/// whose `ExecStart` is not there must not pass.
#[test]
fn the_units_pass_the_installed_systemd() {
    let _alone = alone();
    let bases = Bases::new("verify");
    let env = bases.env();
    // What the installed systemd says of a unit in a scope: `None` when
    // there is no `systemd-analyze` to ask.
    let analyze = |scope: &[&str], unit: &Path| -> Option<(bool, String)> {
        let mut argv: Vec<String> = vec!["systemd-analyze".to_string()];
        argv.extend(scope.iter().map(|s| (*s).to_string()));
        argv.extend(["verify".to_string(), unit.display().to_string()]);
        let out = Command::new(&argv[0])
            .args(&argv[1..])
            .env_clear()
            .envs(env.iter().cloned())
            .output();
        match out {
            Ok(out) => Some((
                out.status.success(),
                format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                ),
            )),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => panic!("systemd-analyze: {e}"),
        }
    };
    let broken = bases.root.join("broken.service");
    fs::write(
        &broken,
        "[Service]\nType=simple\nExecStart=/nowhere/at/all serve\n",
    )
    .expect("a unit");
    let Some((ok, said)) = analyze(&["--user"], &broken) else {
        eprintln!("SKIP: the_units_pass_the_installed_systemd: no systemd-analyze here");
        return;
    };
    assert!(!ok, "a unit whose ExecStart is not there passed:\n{said}");

    let (code, out, err) = service(&env, &["install", "--user", "--dry-run"], "");
    assert_eq!(code, 0, "{err}");
    let user = bases.root.join("the-user-unit.service");
    fs::write(&user, the_unit(&out)).expect("the unit");
    let (ok, said) = analyze(&["--user"], &user).unwrap_or_else(|| unreachable!("asked before"));
    let about_ours = said
        .lines()
        .filter(|line| line.contains(&user.display().to_string()))
        .collect::<Vec<_>>();
    assert!(ok && about_ours.is_empty(), "{said}");

    let (code, out, err) = service(&env, &["install", "--system", "--dry-run"], "");
    assert_eq!(code, 0, "{err}");
    let system = bases.root.join("the-system-unit.service");
    fs::write(&system, the_unit(&out)).expect("the unit");
    let (ok, said) = analyze(&[], &system).unwrap_or_else(|| unreachable!("asked before"));
    let about_ours = said
        .lines()
        .filter(|line| line.contains(&system.display().to_string()))
        .collect::<Vec<_>>();
    assert!(ok && about_ours.is_empty(), "{said}");
}

#[test]
fn nothing_is_installed_without_a_password_or_over_a_running_host() {
    let _alone = alone();
    let bases = Bases::new("not-one");
    let (env, log) = bases.env_with_a_manager_that_is_not_one();
    let asked = || fs::read_to_string(&log).unwrap_or_default();

    // A layout with no Host: its first subject's password is typed twice on
    // a terminal or read from stdin with `--password-stdin` — and none is
    // generated for a launch that has neither.
    let (code, out, err) = service(&env, &["install", "--user"], "");
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(
        err.contains("the layout holds no Host yet, and its first subject needs a password")
            && err.contains("no tty for a password prompt")
            && err.contains("use --password-stdin")
            && err.contains("none is generated and none is printed"),
        "{err}"
    );
    // Asked for after the manager answered, and before anything of the
    // Host's is made.
    assert_eq!(asked(), "--user show-environment\n");
    // An empty one is `init`'s refusal, in `init`'s words.
    let (code, out, err) = service(&env, &["install", "--user", "--password-stdin"], "\n");
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.contains("password") && err.contains("init"), "{err}");
    assert!(!bases.config_file().exists() && !bases.unit().exists() && !bases.data_dir().exists());
    assert_eq!(
        asked(),
        "--user show-environment\n--user show-environment\n",
        "nothing else was asked of the manager"
    );

    // A Host made by hand and served by hand: its service is not installed
    // over it.
    let (code, _, err) = init(&bases.env(), &["--user"]);
    assert_eq!(code, 0, "{err}");
    let child = serve(&bases.env(), &bases.socket());
    let (code, out, err) = service(&env, &["install", "--user", "--password-stdin"], PASSWORD);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(
        err.contains(&format!(
            "a Host answers at {} already — one Host per layout",
            bases.socket().display()
        )),
        "{err}"
    );
    assert!(!bases.unit().exists());
    assert_eq!(
        asked(),
        "--user show-environment\n--user show-environment\n--user show-environment\n"
    );
    stop(child);
}

#[test]
fn an_installed_unit_is_answered_uninstalled_and_the_host_stays() {
    let _alone = alone();
    let bases = Bases::new("kept");
    let (env, log) = bases.env_with_a_manager_that_is_not_one();
    let asked = || fs::read_to_string(&log).unwrap_or_default();

    // A Host made by hand, with a second database of its own: installed as
    // it is — no init, its own configuration in the unit — and reached
    // through its first database.
    let (code, _, err) = init(&bases.env(), &["--user"]);
    assert_eq!(code, 0, "{err}");
    let create = [
        cli().display().to_string(),
        "--dir".to_string(),
        bases.data_dir().display().to_string(),
        "--profile".to_string(),
        "dev".to_string(),
        "create".to_string(),
        "database".to_string(),
        "ops".to_string(),
    ];
    let (code, _, err) = run(
        &bases.env(),
        &create.iter().map(String::as_str).collect::<Vec<_>>(),
        "",
    );
    assert_eq!(code, 0, "{err}");
    let (code, out, err) = service(&env, &["install", "--user", "--dry-run"], "");
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains(&format!(
            "  the Host at {} — used as it is\n",
            bases.data_dir().display()
        )) && !out.contains(" init "),
        "{out}"
    );
    let unit = the_unit(&out).to_string();
    assert!(
        unit.contains(&format!(
            "Environment=ICELATTE_CONFIG={}\n",
            bases.config_file().display()
        )),
        "{unit}"
    );
    fs::create_dir_all(
        bases
            .unit()
            .parent()
            .unwrap_or_else(|| unreachable!("a parent")),
    )
    .expect("the units directory");
    fs::write(bases.unit(), &unit).expect("the unit, as an install writes it");
    let url = format!("icelatte://admin@/demo?host={}", bases.socket().display());

    // One service per layout: not over an installed unit.
    let (code, out, err) = service(&env, &["install", "--user", "--password-stdin"], PASSWORD);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(
        err.contains("a service is installed here already")
            && err.contains(&format!("({})", bases.unit().display()))
            && err.contains("`icelatte service uninstall` takes it first"),
        "{err}"
    );
    // Refused before the manager is asked anything.
    assert_eq!(asked(), "");

    // `status`: the unit, what the manager says of it, the Host, the
    // listener — silent, nothing serves.
    let (code, out, err) = service(&env, &["status", "--user"], "");
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        format!(
            "service        {SERVICE} — a service of this user (`systemctl --user`)\nunit           installed: {}\nenabled        enabled\nactive         active\nlogs           journalctl --user -u icelatte.service -f\nhost           {}\ndatabases      demo, ops\nlistener       socket silent\nconnect        {url}\n",
            bases.unit().display(),
            bases.data_dir().display()
        )
    );
    // `print-connection`: the string and how the service is kept.
    let (code, out, err) = service(&env, &["print-connection", "--user"], "");
    assert_eq!(code, 0, "{err}");
    for line in [
        format!("service        {SERVICE} — a service of this user (`systemctl --user`)"),
        format!("host           {}", bases.data_dir().display()),
        format!("config         {}", bases.config_file().display()),
        format!("socket         {}", bases.socket().display()),
        format!("connect        {url}"),
        "the password   the one given to the install — `icelatte-cli set password for user admin` changes it"
            .to_string(),
        "uninstall      icelatte service uninstall --user — the configuration and the data stay"
            .to_string(),
    ] {
        assert!(out.contains(&format!("{line}\n")), "{line}\n{out}");
    }
    assert!(
        !out.contains("password=") && !out.contains(PASSWORD),
        "{out}"
    );

    // `uninstall`: the manager's stop and disable, the unit gone, the
    // manager told again.
    let (code, out, err) = service(&env, &["uninstall", "--user"], "");
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        format!(
            "uninstalled: {SERVICE} — the unit {} is gone\nthe Host stays: config {}, data {} — remove them by hand when nothing else uses them\n",
            bases.unit().display(),
            bases.config_file().display(),
            bases.data_dir().display()
        )
    );
    assert!(!fs::symlink_metadata(bases.unit()).is_ok());
    assert_eq!(
        asked(),
        "--user is-enabled icelatte.service\n--user is-active icelatte.service\n--user disable --now icelatte.service\n--user daemon-reload\n"
    );

    // The Host stays, whole: what `init` wrote is served by hand as before.
    assert!(
        bases.config_file().exists()
            && bases.data_dir().join("databases.toml").exists()
            && bases.data_dir().join("secrets.toml").exists()
    );
    let child = serve(&bases.env(), &bases.socket());
    let argv = [
        cli().display().to_string(),
        "--connect".to_string(),
        url.clone(),
        "status".to_string(),
    ];
    let mut with = bases.env();
    with.push(("ICELATTE_PASSWORD".into(), PASSWORD.to_string()));
    let (code, out, err) = run(
        &with,
        &argv.iter().map(String::as_str).collect::<Vec<_>>(),
        "",
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("demo") && said_version(&out), "{out}");
    stop(child);
    // Nothing to uninstall now.
    let (code, out, err) = service(&env, &["uninstall", "--user"], "");
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.contains("no service is installed here"), "{err}");
}

/// A directory under the target directory's `tmp`, for a layout a service
/// must see: removed when the test passes, kept when it fails.
struct Tree(PathBuf);

impl Tree {
    /// The name is short: the layout's socket lives under it, and a Unix
    /// socket's path is at most 107 bytes — a hosted runner's checkout
    /// (`/home/runner/work/<name>/<name>/`) leaves no room to spare.
    fn under(base: &Path) -> Self {
        let pid = std::process::id();
        for seq in 0..10_000 {
            let dir = base.join(format!("icelatte-t430-{pid}{seq}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{}: {e}", dir.display()),
            }
        }
        panic!("no free name under {}", base.display());
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// Why a service of this user's manager is not answering: the manager's own
/// account, then its status with the journal's last lines — on the first
/// line a summary that fits a CI annotation, the whole text after it.
fn the_manager_said() -> String {
    let run = |argv: &[&str]| {
        Command::new(argv[0])
            .args(&argv[1..])
            .output()
            .map(|out| {
                format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                )
            })
            .unwrap_or_default()
    };
    let shown = run(&[
        "systemctl",
        "--user",
        "show",
        SERVICE,
        "--property=ActiveState,SubState,Result,ExecMainStatus,NRestarts,StatusText",
    ]);
    let status = run(&[
        "systemctl",
        "--user",
        "status",
        SERVICE,
        "--no-pager",
        "--lines=25",
    ]);
    let last = status
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string();
    format!(
        "the manager: {} | its status, last line: {}\n{}",
        shown.lines().map(str::trim).collect::<Vec<_>>().join(", "),
        last,
        status
    )
}

/// What `systemctl --user` answers this process — which sits in the user's
/// own session, unlike the product launched in a scratch environment.
fn asked(args: &[&str]) -> (bool, String) {
    let mut argv: Vec<String> = vec!["systemctl".to_string(), "--user".to_string()];
    argv.extend(args.iter().map(|s| (*s).to_string()));
    match Command::new(&argv[0]).args(&argv[1..]).output() {
        Ok(out) => (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).trim().to_string(),
        ),
        Err(e) => (false, e.to_string()),
    }
}

/// The invoking user's systemd user manager, lent to one test: taken only
/// when it holds no `icelatte.service`, and given back as it was found,
/// however the test ended.
struct Lent {
    home: PathBuf,
    /// The unit, linked where the manager searches — for this test only.
    link: PathBuf,
    /// The test's tree: what points into it is the test's to remove.
    tree: PathBuf,
    unit: PathBuf,
    env: Vec<(String, String)>,
    /// Dropped last of all, when the manager has been given back: the lock
    /// file goes with it (T-430.21 — it used to stay in the runtime directory).
    _guard: Guard,
}

/// The guard's lock, held with its file: one test at a time over one manager,
/// across every run of this binary — the service has one name. The file goes
/// with the guard, however the test ended.
struct Guard {
    lock_path: PathBuf,
    _lock: fs::File,
}

impl Guard {
    /// `Err` names the file another run holds; nothing is touched.
    fn take(runtime: &Path) -> Result<Self, String> {
        let lock_path = runtime.join("icelatte-service-test.lock");
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .map_err(|e| format!("{}: {e}", lock_path.display()))?;
        // SAFETY: `flock` takes the open descriptor of `lock` and nothing else.
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(format!(
                "another run holds this user's service ({})",
                lock_path.display()
            ));
        }
        Ok(Self {
            lock_path,
            _lock: lock,
        })
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        // The lock is still held — `_lock` is closed after this — and the file
        // goes: a run that opened it before is refused by the lock; one that
        // opens it after locks a file of its own.
        let _ = fs::remove_file(&self.lock_path);
    }
}

impl Lent {
    /// `Err` says why no service can be installed here; nothing is touched.
    fn take(tree: &Path, unit: &Path, env: Vec<(String, String)>) -> Result<Self, String> {
        let (ok, said) = asked(&["show-environment"]);
        if !ok {
            return Err(format!("no systemd user manager answers here ({said})"));
        }
        let (ok, load) = asked(&["show", "--property=LoadState", "--value", SERVICE]);
        if !ok || load != "not-found" {
            return Err(format!(
                "this user's manager already holds {SERVICE} (LoadState `{load}`): never a test's to touch"
            ));
        }
        let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
        else {
            return Err("XDG_RUNTIME_DIR names no runtime directory: no user session".to_string());
        };
        if !runtime.join("systemd/private").exists() {
            return Err(
                "the user manager's private socket is not where systemd keeps it".to_string(),
            );
        }
        let searched = runtime.join("systemd/user");
        let (ok, paths) = asked(&["show", "--property=UnitPath", "--value"]);
        if !ok
            || !paths
                .split_whitespace()
                .any(|path| Path::new(path) == searched)
        {
            return Err(format!(
                "the manager does not search {}: a unit written under a scratch layout would be invisible to it",
                searched.display()
            ));
        }
        if let Err(e) = fs::create_dir_all(&searched) {
            return Err(format!("{}: {e}", searched.display()));
        }
        let Some(home) = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
        else {
            return Err("HOME names no home directory".to_string());
        };
        let theirs = home.join(".config/systemd/user").join(SERVICE);
        if fs::symlink_metadata(&theirs).is_ok() {
            return Err(format!(
                "a unit file is at {} already: never a test's to touch",
                theirs.display()
            ));
        }
        let link = searched.join(SERVICE);
        if fs::symlink_metadata(&link).is_ok() {
            return Err(format!(
                "{} is there already: never a test's to touch",
                link.display()
            ));
        }
        // One test at a time over one manager, across every run of this
        // binary: the service has one name.
        let guard = Guard::take(&runtime)?;
        symlink(unit, &link).map_err(|e| format!("{}: {e}", link.display()))?;
        Ok(Self {
            home,
            link,
            tree: tree.to_path_buf(),
            unit: unit.to_path_buf(),
            env,
            _guard: guard,
        })
    }

    /// The two links `enable` makes in the user's own units directory while
    /// the service is enabled.
    fn theirs(&self) -> [PathBuf; 2] {
        [
            self.home.join(".config/systemd/user").join(SERVICE),
            self.home
                .join(".config/systemd/user/default.target.wants")
                .join(SERVICE),
        ]
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        // By the product's own hand first, then regardless of what the test
        // came to: stopped, unlinked, told again.
        let _ = service(&self.env, &["uninstall", "--user"], "");
        let _ = Command::new("systemctl")
            .args(["--user", "stop", SERVICE])
            .output();
        if fs::read_link(&self.link).is_ok_and(|target| target == self.unit) {
            let _ = fs::remove_file(&self.link);
        }
        for theirs in self.theirs() {
            if fs::read_link(&theirs).is_ok_and(|target| target.starts_with(&self.tree)) {
                let _ = fs::remove_file(&theirs);
            }
        }
        let _ = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .output();
        // The guard is dropped after this, and takes its file.
    }
}

/// T-430.21 (the third audit's F6): the guard's lock file goes with the guard.
/// One run at a time — a second open of the file is refused by name while the
/// first holds it; the file is gone after the guard is dropped, whether the
/// test ended well or failed in between, and a later run takes it anew.
#[test]
fn the_guards_lock_is_one_run_at_a_time_and_takes_its_file_with_it() {
    let scratch = Scratch::made("t43021-guard-lock");
    let runtime = scratch.path().join("run");
    fs::create_dir_all(&runtime).expect("a runtime directory");

    let held = Guard::take(&runtime).expect("the first run takes it");
    let path = held.lock_path.clone();
    assert!(
        path.is_file(),
        "the lock file is there while the run holds it"
    );
    let refused = match Guard::take(&runtime) {
        Ok(second) => panic!(
            "a second run took it while the first holds {}",
            second.lock_path.display()
        ),
        Err(said) => said,
    };
    assert!(
        refused.contains("another run holds this user's service")
            && refused.contains(&path.display().to_string()),
        "{refused}"
    );
    assert!(path.is_file(), "a refused run leaves the holder's file");
    drop(held);
    assert!(!path.exists(), "the file goes with the guard");

    // A run that fails between the lock and the drop leaves nothing either.
    let failed = std::panic::catch_unwind(|| {
        let _held = Guard::take(&runtime).expect("a run takes it anew");
        panic!("the test failed in between");
    });
    assert!(failed.is_err(), "the run failed, as it was made to");
    assert!(
        !path.exists(),
        "a run that fails in between takes its file with it"
    );

    let again = Guard::take(&runtime).expect("a later run takes it anew");
    assert_eq!(again.lock_path, path);
}

#[test]
fn a_users_service_runs_under_the_users_own_manager() {
    let _alone = alone();
    // A service has a `/tmp` of its own (PrivateTmp=yes): its layout lives
    // under the target directory, and the target directory is not `/tmp`.
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let Ok(base) = fs::canonicalize(&base) else {
        eprintln!(
            "SKIP: a_users_service_runs_under_the_users_own_manager: {} is not there",
            base.display()
        );
        return;
    };
    for tmp in ["/tmp", "/var/tmp"] {
        if base.starts_with(tmp) {
            eprintln!(
                "SKIP: a_users_service_runs_under_the_users_own_manager: the target directory is under {tmp}, private to a service"
            );
            return;
        }
    }
    let tree = Tree::under(&base);
    let bases = Bases::in_dir(tree.path());
    // The socket's path must fit what a Unix socket names.
    let socket_bytes = bases.socket().display().to_string().len();
    if socket_bytes > 100 {
        eprintln!(
            "SKIP: a_users_service_runs_under_the_users_own_manager: the socket's path would be {socket_bytes} bytes under {} — a Unix socket's is at most 107",
            tree.path().display()
        );
        return;
    }
    let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    else {
        eprintln!(
            "SKIP: a_users_service_runs_under_the_users_own_manager: XDG_RUNTIME_DIR names no runtime directory"
        );
        return;
    };
    // The product runs in the scratch environment; its `systemctl --user`
    // must still reach the real manager: by the manager's private socket,
    // where this systemd looks for it, and by the session bus.
    let private = bases.runtime.join("systemd/private");
    fs::create_dir_all(private.parent().unwrap_or_else(|| unreachable!("a parent")))
        .expect("the directory");
    let _ = fs::remove_file(&private);
    if symlink(runtime.join("systemd/private"), &private).is_err() {
        eprintln!(
            "SKIP: a_users_service_runs_under_the_users_own_manager: the manager's private socket is not there"
        );
        return;
    }
    let mut env = bases.env();
    if runtime.join("bus").exists() {
        env.push((
            "DBUS_SESSION_BUS_ADDRESS".to_string(),
            format!("unix:path={}", runtime.join("bus").display()),
        ));
    }
    let lent = match Lent::take(tree.path(), &bases.unit(), env) {
        Ok(lent) => lent,
        Err(why) => {
            eprintln!("SKIP: a_users_service_runs_under_the_users_own_manager: {why}");
            return;
        }
    };
    let server = canonical(&server()).display().to_string();
    let url = format!(
        "icelatte://admin@127.0.0.1:{port}/demo?tls=verify_full&tls_ca={cert}",
        port = free_loopback_port(),
        cert = bases.data_dir().join("tls/server-cert.pem").display()
    );
    let tcp = url
        .split('@')
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or_else(|| panic!("{url}"))
        .to_string();

    // 1. Installed: the Host made, the unit written, enabled and started,
    //    the listener answering — and the connection string printed. When it
    //    is not, the manager's own words say why.
    let (code, out, err) = service(
        &lent.env,
        &["install", "--user", "--tcp", &tcp, "--password-stdin"],
        PASSWORD,
    );
    assert_eq!(
        code,
        0,
        "install ended with {code}: {}\n{out}{}\n{}",
        err.lines().next().unwrap_or("").trim(),
        err,
        the_manager_said()
    );
    assert!(
        out.starts_with(&format!(
            "installed: {SERVICE} — a service of this user (`systemctl --user`)\n"
        )),
        "{out}"
    );
    for line in [
        format!("host           {}", bases.data_dir().display()),
        format!("config         {}", bases.config_file().display()),
        format!("socket         {}", bases.socket().display()),
        format!("tcp            {tcp}   STARTTLS at origin"),
        format!("connect        {url}"),
        format!("export ICELATTE_URL={url}"),
    ] {
        assert!(out.contains(&format!("{line}\n")), "{line}\n{out}");
    }
    assert!(
        !out.contains(PASSWORD) && !err.contains(PASSWORD),
        "{out}{err}"
    );
    let unit = fs::read_to_string(bases.unit())
        .unwrap_or_else(|e| panic!("{}: {e}", bases.unit().display()));
    for line in [
        format!("ExecStart={server} serve"),
        format!(
            "Environment=ICELATTE_CONFIG={}",
            bases.config_file().display()
        ),
        format!(
            "ReadWritePaths={} {}",
            bases.data_dir().display(),
            bases.runtime.join("icelatte").display()
        ),
        "Restart=on-failure".to_string(),
        "ProtectSystem=strict".to_string(),
    ] {
        assert!(unit.contains(&format!("{line}\n")), "{line}:\n{unit}");
    }
    // What `init` made: the configuration, the registry, the first
    // subject's verifier — 0600 — and the certificate of the TCP listener.
    let secrets = bases.data_dir().join("secrets.toml");
    assert!(
        bases.config_file().exists()
            && bases.data_dir().join("databases.toml").exists()
            && bases.data_dir().join("tls/server-cert.pem").exists()
    );
    assert_eq!(
        fs::metadata(&secrets)
            .expect("the secrets file")
            .permissions()
            .mode()
            & 0o777,
        0o600
    );

    // 2. The manager's own word, and the manager's own process: the unit's
    //    `ExecStart` and environment, nothing inferred.
    assert_eq!(asked(&["is-enabled", SERVICE]).1, "enabled");
    assert_eq!(asked(&["is-active", SERVICE]).1, "active");
    let pid: u32 = asked(&["show", "--property=MainPID", "--value", SERVICE])
        .1
        .parse()
        .unwrap_or_else(|e| panic!("a pid: {e}"));
    assert!(pid > 0, "the service has a process");
    assert_eq!(
        fs::read_link(format!("/proc/{pid}/exe")).expect("the program of the service"),
        server
    );
    let cmdline = fs::read_to_string(format!("/proc/{pid}/cmdline")).expect("the command line");
    assert_eq!(
        cmdline
            .split('\0')
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>(),
        [server, "serve".to_string()]
    );
    let environ = fs::read(format!("/proc/{pid}/environ")).expect("the environment");
    assert!(
        environ
            .split(|byte| *byte == 0)
            .any(|word| word
                == format!("ICELATTE_CONFIG={}", bases.config_file().display()).as_bytes()),
        "the unit's environment is the service's"
    );

    // 3. Answered as installed: `status`, `print-connection`.
    let (code, out, err) = service(&lent.env, &["status", "--user"], "");
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        format!(
            "service        {SERVICE} — a service of this user (`systemctl --user`)\nunit           installed: {}\nenabled        enabled\nactive         active\nlogs           journalctl --user -u icelatte.service -f\nhost           {}\ndatabases      demo\nlistener       socket answering, tcp {tcp} answering\nconnect        {url}\n",
            bases.unit().display(),
            bases.data_dir().display()
        )
    );
    let (code, out, err) = service(&lent.env, &["print-connection", "--user"], "");
    assert_eq!(code, 0, "{err}");
    assert_eq!(field(&out, "connect"), url);
    assert!(!out.contains("installed:"), "{out}");

    // 4. The tool, over the socket and over TCP: the service's own Host,
    //    with the string the service printed and the password given on
    //    stdin.
    let mut with_password = lent.env.clone();
    with_password.push(("ICELATTE_PASSWORD".into(), PASSWORD.to_string()));
    for connect in [
        format!("icelatte://admin@/demo?host={}", bases.socket().display()),
        url.clone(),
    ] {
        let argv = [
            cli().display().to_string(),
            "--connect".to_string(),
            connect,
            "status".to_string(),
        ];
        let (code, out, err) = run(
            &with_password,
            &argv.iter().map(String::as_str).collect::<Vec<_>>(),
            "",
        );
        assert_eq!(code, 0, "{err}");
        assert!(out.contains("demo") && said_version(&out), "{out}");
    }

    // 5. Refused over it — and the refusal touched nothing.
    let (code, out, err) = service(
        &lent.env,
        &["install", "--user", "--password-stdin"],
        PASSWORD,
    );
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.contains("a service is installed here already"), "{err}");
    assert_eq!(asked(&["is-active", SERVICE]).1, "active");

    // 6. Uninstalled: stopped, the unit gone, the manager's record of it
    //    gone, the user's own units directory as it was — and the Host
    //    kept, whole.
    let (code, out, err) = service(&lent.env, &["uninstall", "--user"], "");
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains(&format!(
            "the Host stays: config {}, data {}",
            bases.config_file().display(),
            bases.data_dir().display()
        )),
        "{out}"
    );
    assert!(fs::symlink_metadata(bases.unit()).is_err());
    assert_eq!(
        asked(&["show", "--property=LoadState", "--value", SERVICE]).1,
        "not-found"
    );
    for theirs in lent.theirs() {
        assert!(
            fs::symlink_metadata(&theirs).is_err(),
            "{} stayed behind",
            theirs.display()
        );
    }
    assert!(
        bases.config_file().exists() && secrets.exists() && bases.data_dir().join("demo").is_dir()
    );
    assert!(UnixStream::connect(bases.socket()).is_err());

    // 7. And by hand, from what stays: exactly what the unit ran.
    let mut by_hand = lent.env.clone();
    by_hand.push((
        "ICELATTE_CONFIG".to_string(),
        bases.config_file().display().to_string(),
    ));
    let child = serve(&by_hand, &bases.socket());
    let argv = [
        cli().display().to_string(),
        "--connect".to_string(),
        format!("icelatte://admin@/demo?host={}", bases.socket().display()),
        "status".to_string(),
    ];
    let mut with_password = by_hand.clone();
    with_password.push(("ICELATTE_PASSWORD".into(), PASSWORD.to_string()));
    let (code, out, err) = run(
        &with_password,
        &argv.iter().map(String::as_str).collect::<Vec<_>>(),
        "",
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("demo"), "{out}");
    // Its service is not installed over a running Host.
    let (code, out, err) = service(
        &lent.env,
        &["install", "--user", "--password-stdin"],
        PASSWORD,
    );
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(
        err.contains(&format!(
            "a Host answers at {} already",
            bases.socket().display()
        )),
        "{err}"
    );
    assert!(fs::symlink_metadata(bases.unit()).is_err());
    stop(child);
}
