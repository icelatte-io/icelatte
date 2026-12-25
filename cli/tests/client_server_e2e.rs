//! T-522 / ED-80 / T-512 acceptance — the REAL `icelatte` server binary and
//! the REAL `icelatte-cli` client binary working together end-to-end:
//!
//! 1. All four shipped profiles (`dev`, `laptop`, `server`, `analytics`):
//!    `icelatte config show <p>` → `config validate` → `icelatte-cli --config`,
//!    plus `icelatte init --profile <p>` → `icelatte serve` → `icelatte-cli --connect`
//!    over UDS SCRAM for every profile.
//! 2. Zero-hand-written-files client/server acceptance (T-512): `icelatte init --dir
//!    --tcp` → `icelatte serve` with JSON file logging → `icelatte-cli --connect`
//!    over UDS (`SCRAM-SHA-256`) and TCP + STARTTLS (`tls=verify_full`,
//!    `SCRAM-SHA-256-PLUS`) running schema, writes, reads, cursors, streaming
//!    `script -`, interactive `shell` (with live server-pushed watch events from
//!    a second CLI process), wire `database create` (`served: "at once"`), and a
//!    real `AUTH_FAILED` refusal → `SIGTERM` clean shutdown → `audit export` +
//!    `audit verify` on the server's OWN flushed JSON log file!
//! 3. `create user`, `set password for user`, `list users`, `drop user` and `export|import database`, `verify` under
//!    `--config`.
//! 4. Two databases taking two writers at once over one running `icelatte
//!    serve` (T-426): isolation of node ids, journals, state and watches
//!    between the two, and the same answers after a stop and a restart.

use icelatte_tests::alone::alone;
use icelatte_tests::evidence;
use icelatte_tests::piped;
use serde_json::Value as Json;
#[path = "support/references.rs"]
mod references;
use references::is_reference;

use std::collections::BTreeMap;
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

const PW: &str = "release-e2e-s3cret";
const STEP_TIMEOUT: Duration = Duration::from_secs(10);

const SCHEMA: &str = "\
graph create pm \"Project management\"
key-type create ordinal dense ordinal
attr create title string
attr create amount i64
attr create log vector<i64>
set create meta scalar title amount
set create task_table table log
model create flow finalizing --initial open open running done@success failed@failure
transition add start --model flow --from open --to running --actor human
transition add complete --model flow --from running --to done --actor human
transition add fail --model flow --from running --to failed --actor human
node-type create project \"Project\" --model flow --key-type ordinal --set meta
node-type create task \"Task\" --model flow --key-type ordinal --parent project --set meta --set task_table
";

fn scratch(label: &str) -> icelatte_tests::scratch::Scratch {
    icelatte_tests::scratch::Scratch::made(&format!("t522-{label}"))
}

fn cli_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_icelatte-cli"))
}

/// Locate the `icelatte` server binary built under the same profile as
/// `icelatte-cli` (`target/debug/icelatte` or `target/release/icelatte`).
/// Under `cargo test --workspace` and `run.py`, Cargo builds both binaries
/// before any test runs; if someone runs this test binary alone on a cold
/// target dir, build `icelatte` once in the matching profile.
fn server_bin() -> &'static Path {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        let cli = cli_bin();
        let bin_dir = cli.parent().expect("cli binary parent");
        let server = bin_dir.join("icelatte");
        if server.exists() {
            return server;
        }
        let is_release = bin_dir.file_name().is_some_and(|n| n == "release");
        let mut cmd = Command::new("cargo");
        cmd.arg("build").arg("-p").arg("icelatte");
        if is_release {
            cmd.arg("--release");
        }
        let status = cmd
            .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
            .status()
            .expect("build icelatte binary");
        assert!(status.success(), "cargo build -p icelatte failed");
        assert!(server.exists(), "expected server at {}", server.display());
        server
    })
}

fn free_loopback_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("bind ephemeral port")
        .local_addr()
        .expect("local_addr")
        .port()
}

fn run_bin(
    bin: &Path,
    env: &[(&str, &str)],
    stdin_bytes: Option<&[u8]>,
    args: &[String],
) -> (i32, String, String) {
    let mut argv = vec![bin.display().to_string()];
    argv.extend_from_slice(args);
    let Output {
        status,
        stdout,
        stderr,
    } = if let Some(input) = stdin_bytes {
        let mut child = evidence::start(&argv, |cmd: &mut Command| {
            cmd.envs(env.iter().map(|(k, v)| (*k, *v)))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
        })
        .expect("spawn binary");
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(input).expect("write stdin");
        }
        child.wait_with_output().expect("wait binary")
    } else {
        evidence::output(&argv, |cmd: &mut Command| {
            cmd.envs(env.iter().map(|(k, v)| (*k, *v)))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
        })
        .expect("run binary")
    };
    (
        status.code().unwrap_or(-1),
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

fn run_cli(env: &[(&str, &str)], args: &[&str]) -> (i32, String, String) {
    let owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    run_bin(&cli_bin(), env, None, &owned)
}

fn run_server(env: &[(&str, &str)], stdin: Option<&[u8]>, args: &[&str]) -> (i32, String, String) {
    let owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    run_bin(server_bin(), env, stdin, &owned)
}

/// The real `icelatte serve`, running. Its stdout — `serving …` and what
/// else it prints — is its transcript; its log is its stderr, completed by
/// what it wrote to its log file, when the test gave it one.
struct RunningServer {
    session: Option<piped::Session>,
}

impl RunningServer {
    fn start(env: &[(&str, &str)], args: &[&str], socket: &Path) -> Self {
        let mut argv = vec![server_bin().display().to_string()];
        argv.extend(args.iter().map(|s| (*s).to_string()));
        let mut session = piped::Session::start(&argv, |cmd: &mut Command| {
            cmd.envs(env.iter().map(|(k, v)| (*k, *v)))
                .stdin(Stdio::null())
                .spawn()
        })
        .expect("spawn icelatte serve");

        let deadline = Instant::now() + STEP_TIMEOUT;
        let mut serving = false;
        let mut ready = false;
        while Instant::now() < deadline {
            // What it printed so far: `serving …` says the listener is up.
            while let Some(line) = session.next_line(Duration::ZERO) {
                if line.contains("serving ") {
                    serving = true;
                }
            }
            if serving && socket.exists() {
                ready = true;
                break;
            }
            if let Some(st) = session.exited().expect("ask the server") {
                let ended = session
                    .finish(false, STEP_TIMEOUT)
                    .unwrap_or_else(|e| panic!("icelatte serve: {e}"));
                panic!(
                    "icelatte serve exited early ({st}): stdout={} stderr={}",
                    String::from_utf8_lossy(&ended.transcript),
                    String::from_utf8_lossy(&ended.log)
                );
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert!(ready, "icelatte serve did not bind {}", socket.display());
        Self {
            session: Some(session),
        }
    }

    /// `SIGTERM`, then the clean stop: the exit code and the whole log — the
    /// server's own, and what it wrote to the files of `extra_log`.
    fn stop_sigterm_with_log(self, extra_log: Option<&Path>) -> (i32, String) {
        let session = self.session.expect("the server");
        let pid = session.id() as libc::pid_t;
        // SAFETY: sending SIGTERM to our own spawned child process.
        unsafe {
            libc::kill(pid, libc::SIGTERM);
        }
        let ended = session
            .finish_with(false, STEP_TIMEOUT, || {
                extra_log.map_or_else(Vec::new, |dir| {
                    let entries = std::fs::read_dir(dir).expect("read log_dir");
                    let mut files: Vec<PathBuf> =
                        entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
                    files.sort();
                    let mut logged = Vec::new();
                    for path in files {
                        logged.extend_from_slice(&std::fs::read(path).expect("a log file"));
                    }
                    logged
                })
            })
            .unwrap_or_else(|e| panic!("icelatte serve did not exit after SIGTERM: {e}"));
        (
            ended.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&ended.log).into_owned(),
        )
    }

    fn stop_sigterm(self) -> (i32, String) {
        self.stop_sigterm_with_log(None)
    }
}

fn parse_socket_from_init(stdout: &str) -> PathBuf {
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("socket") {
            return PathBuf::from(rest.trim());
        }
    }
    panic!("no `socket` line in init output:\n{stdout}");
}

fn make_private_dir(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path).expect("mkdir private");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).expect("chmod 0700");
}

/// T-522 / ED-80: all four shipped profiles (`dev`, `laptop`, `server`,
/// `analytics`) work with `config show`, `config validate`, `--config`,
/// `init`, `serve`, and `icelatte-cli --connect`.
#[test]
fn all_four_profiles_and_config_file_end_to_end() {
    let _g = alone();
    let base = scratch("profiles");
    let run_dir = base.path().join("run");
    make_private_dir(&run_dir);
    let run_s = run_dir.display().to_string();

    for profile in ["dev", "laptop", "server", "analytics"] {
        // 1. Materialize profile as a standalone `--config` file, validate it,
        //    and drive the embedded tool through `--config`.
        let (code, toml, err) = run_server(&[], None, &["config", "show", profile]);
        assert_eq!(code, 0, "config show {profile}: {err}");

        let cfg_dir = base.path().join(format!("cfg-{profile}"));
        let data_dir = base.path().join(format!("data-{profile}"));
        let sock_path = run_dir.join(format!("{profile}-cfg.sock"));
        std::fs::create_dir_all(&cfg_dir).expect("mkdir cfg");
        std::fs::create_dir_all(&data_dir).expect("mkdir data");
        let cfg_file = cfg_dir.join("host.toml");
        let patched = toml
            .replace(
                "data_dir = \"/var/lib/icelatte\"",
                &format!("data_dir = \"{}\"", data_dir.display()),
            )
            .replace(
                "listen_uds = \"/run/icelatte/icelatte.sock\"",
                &format!("listen_uds = \"{}\"", sock_path.display()),
            );
        std::fs::write(&cfg_file, patched).expect("write config");
        let cfg_s = cfg_file.display().to_string();

        let (code, _, err) = run_server(&[], None, &["config", "validate", &cfg_s]);
        assert_eq!(code, 0, "config validate {profile}: {err}");

        let (code, out, err) = run_cli(
            &[],
            &[
                "--format", "json", "--config", &cfg_s, "create", "database", "demo",
            ],
        );
        assert_eq!(code, 0, "create under --config {profile}: {err}");
        let rec: Json = serde_json::from_str(out.trim()).expect("json");
        assert_eq!(rec["key"], "demo");
        assert_eq!(rec["database_id"], 1);

        let (code, out, err) = run_cli(
            &[],
            &[
                "--config", &cfg_s, "--db", "demo", "--format", "json", "status",
            ],
        );
        assert_eq!(code, 0, "status under --config {profile}: {err}");
        let st: Json = serde_json::from_str(out.trim()).expect("json");
        assert_eq!(st["key"], "demo");

        // 2. Full `icelatte init --profile <p>` → `icelatte serve` →
        //    `icelatte-cli --connect` over UDS SCRAM for every profile.
        let host_dir = base.path().join(format!("serve-{profile}"));
        let host_s = host_dir.display().to_string();
        let env = [("XDG_RUNTIME_DIR", run_s.as_str())];
        let (code, init_out, err) = run_server(
            &env,
            Some(format!("{PW}\n").as_bytes()),
            &[
                "init",
                "--dir",
                &host_s,
                "--profile",
                profile,
                "--password-stdin",
            ],
        );
        assert_eq!(code, 0, "init {profile}: {err}");
        let sock = parse_socket_from_init(&init_out);

        let srv = RunningServer::start(&env, &["serve", "--dir", &host_s], &sock);
        let connect = format!("icelatte://admin@/demo?host={}", sock.display());
        let (code, out, err) = run_cli(
            &[("ICELATTE_PASSWORD", PW)],
            &["--connect", &connect, "--format", "json", "status"],
        );
        assert_eq!(code, 0, "client connect under {profile}: {err}");
        let st: Json = serde_json::from_str(out.trim()).expect("json");
        assert_eq!(st["key"], "demo");
        assert_eq!(st["database_id"], 1);

        let (exit, _) = srv.stop_sigterm();
        assert_eq!(exit, 0, "clean SIGTERM under {profile}");
        assert!(!sock.exists(), "socket removed on SIGTERM under {profile}");
    }
}

/// T-522 / T-512: zero hand-written files — `icelatte init --dir --tcp` →
/// `icelatte serve` (logging JSON to a file) → `icelatte-cli --connect` over
/// UDS and TCP + STARTTLS (`verify_full`), including streaming `script -`,
/// interactive `shell` live pushed watch across two CLI processes, wire
/// `database create`, `AUTH_FAILED`, `SIGTERM`, and `audit export` + `audit
/// verify` on the server's OWN log file.
#[test]
fn server_binary_and_cli_client_end_to_end_with_tls_shell_and_audit_export() {
    let _g = alone();
    let base = scratch("client-server");
    let host_dir = base.path().join("host");
    let run_dir = base.path().join("run");
    let log_dir = base.path().join("logs");
    make_private_dir(&run_dir);
    std::fs::create_dir_all(&log_dir).expect("mkdir logs");
    let host_s = host_dir.display().to_string();
    let run_s = run_dir.display().to_string();
    let port = free_loopback_port();
    let tcp_arg = format!("127.0.0.1:{port}");

    let init_env = [("XDG_RUNTIME_DIR", run_s.as_str())];
    let (code, init_out, err) = run_server(
        &init_env,
        Some(format!("{PW}\n").as_bytes()),
        &[
            "init",
            "--dir",
            &host_s,
            "--profile",
            "dev",
            "--tcp",
            &tcp_arg,
            "--password-stdin",
        ],
    );
    assert_eq!(code, 0, "init --tcp: {err}");
    let sock = parse_socket_from_init(&init_out);
    let cert_path = host_dir.join("tls/server-cert.pem");
    assert!(cert_path.exists(), "dev cert written");

    // Point the server's log to a JSON file so we also prove the real `serve`
    // binary flushes its own security audit events on SIGTERM for `audit export`.
    let log_dest = log_dir.join("server.log");
    let cfg_path = host_dir.join("config.toml");
    let cfg = std::fs::read_to_string(&cfg_path).expect("read config");
    let cfg = cfg
        .replace(
            "log_dest = \"stderr\"",
            &format!("log_dest = \"{}\"", log_dest.display()),
        )
        .replace("log_format = \"text\"", "log_format = \"json\"");
    std::fs::write(&cfg_path, cfg).expect("update config for json file log");

    let srv = RunningServer::start(&init_env, &["serve", "--dir", &host_s], &sock);

    let uds_url = format!("icelatte://admin@/demo?host={}", sock.display());
    let tcp_url = format!(
        "icelatte://admin@127.0.0.1:{port}/demo?tls=verify_full&tls_ca={}",
        cert_path.display()
    );
    let pw_env = [("ICELATTE_PASSWORD", PW)];

    // 1. Schema + writes over TCP + STARTTLS (`verify_full`, SCRAM-SHA-256-PLUS).
    let schema_file = base.path().join("schema.lschema");
    std::fs::write(&schema_file, SCHEMA).expect("write schema");
    let schema_s = schema_file.display().to_string();

    let (code, _, err) = run_cli(
        &pw_env,
        &["--connect", &tcp_url, "apply", "schema", &schema_s],
    );
    assert_eq!(code, 0, "apply schema over TCP+TLS: {err}");

    let (code, out, err) = run_cli(
        &pw_env,
        &[
            "--format",
            "json",
            "--connect",
            &tcp_url,
            "create",
            "node",
            "n1",
            "of",
            "type",
            "project",
            "in",
            "graph",
            "pm",
            "set",
            "title",
            "ReleaseE2E",
        ],
    );
    assert_eq!(code, 0, "create-node over TCP+TLS: {err}");
    let created: Json = serde_json::from_str(out.trim()).expect("json");
    assert!(
        is_reference(
            created["node"]
                .as_str()
                .expect("the creation names its node")
        ),
        "the creation answers the reference the kernel drew: {created}"
    );

    // 2. Streaming `script -` over UDS SCRAM with multi-line txn.
    let script_in = r#"begin txn
create node n2 of type task under /pm/n1 in graph pm set title StreamTask
set node /pm/n1/n2 amount 99
commit txn
"#;
    let (code, out, err) = run_bin(
        &cli_bin(),
        &pw_env,
        Some(script_in.as_bytes()),
        &[
            "--connect".into(),
            uds_url.clone(),
            "--format".into(),
            "json".into(),
            "script".into(),
            "-".into(),
        ],
    );
    assert_eq!(code, 0, "script - over UDS: {err}");
    assert!(out.contains("\"txn\":\"committed\""), "{out}");

    // 3. Interactive `shell` over TCP + STARTTLS receiving a live pushed event
    //    triggered by a SECOND `icelatte-cli` client over UDS!
    let shell_argv = vec![
        cli_bin().display().to_string(),
        "--connect".into(),
        tcp_url.clone(),
        "--format".into(),
        "json".into(),
        "shell".into(),
    ];
    let mut shell = piped::Session::start(&shell_argv, |cmd: &mut Command| {
        cmd.env("ICELATTE_PASSWORD", PW).spawn()
    })
    .expect("spawn shell");

    shell
        .send(
            r#"watch kinds action , state
"#,
        )
        .expect("watch");
    let sub_line = shell.next_line(STEP_TIMEOUT).expect("watch");
    let sub_json: Json = serde_json::from_str(&sub_line).expect("sub json");
    assert_eq!(sub_json["subscribed"], true, "{sub_json}");

    // The task's reference — the kernel's to draw (DEC-77) — read from the
    // database; the event names the node by it.
    let (code, out, err) = run_cli(
        &pw_env,
        &[
            "--format",
            "json",
            "--connect",
            &uds_url,
            "read",
            "node",
            "/pm/n1/n2",
        ],
    );
    assert_eq!(code, 0, "read the task over UDS: {err}");
    let task = serde_json::from_str::<Json>(out.trim()).expect("json")["node"]
        .as_str()
        .expect("the read names its node")
        .to_string();
    assert!(is_reference(&task), "{task} is a reference");
    // Second client process fires action over UDS; shell over TCP+TLS sees it LIVE!
    let (code, _, err) = run_cli(
        &pw_env,
        &["--connect", &uds_url, "fire", "start", "on", "/pm/n1/n2"],
    );
    assert_eq!(code, 0, "action over UDS: {err}");

    let deadline = Instant::now() + STEP_TIMEOUT;
    let mut saw_live_action = String::new();
    while saw_live_action.is_empty() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        if let Some(line) = shell.next_line(left) {
            let Ok(v) = serde_json::from_str::<Json>(&line) else {
                continue;
            };
            if v["event"] == "watch"
                && v["kind"] == "action"
                && v["node"] == task
                && v["transition"] == "start"
            {
                saw_live_action = line;
            }
        } else if shell.exited().expect("ask the shell").is_some() {
            break;
        }
    }
    assert!(
        !saw_live_action.is_empty(),
        "shell over TCP+TLS received live action push"
    );
    shell.send(".quit\n").expect("quit");
    let ended = shell.finish(true, STEP_TIMEOUT).expect("the shell ends");
    assert!(
        ended.status.success(),
        "shell exit: {}",
        String::from_utf8_lossy(&ended.log)
    );
    assert!(
        evidence::transcript_lines(&ended.transcript).contains(&saw_live_action),
        "the transcript holds the pushed event the test read"
    );

    // 4. Wire `database create second` (`served: "at once"`) + wrong password refusal.
    let (code, out, err) = run_cli(
        &pw_env,
        &[
            "--format",
            "json",
            "--connect",
            &tcp_url,
            "create",
            "database",
            "second",
        ],
    );
    assert_eq!(code, 0, "wire database create: {err}");
    let created_db: Json = serde_json::from_str(out.trim()).expect("json");
    assert_eq!(created_db["served"], "at once");

    let (code, _, err) = run_cli(
        &[("ICELATTE_PASSWORD", "wrong-password")],
        &["--connect", &tcp_url, "status"],
    );
    assert_eq!(code, 1, "wrong password refused: {err}");
    assert!(
        err.contains("AUTH_FAILED: authentication failed"),
        "uniform non-empty hint on AUTH_FAILED: {err}"
    );

    // 5. Stop the server cleanly via SIGTERM; verify its flushed JSON log file
    //    exports and verifies via `audit export` + `audit verify`.
    let (exit, _) = srv.stop_sigterm_with_log(Some(&log_dir));
    assert_eq!(exit, 0, "clean SIGTERM");

    let log_files: Vec<PathBuf> = std::fs::read_dir(&log_dir)
        .expect("read log_dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    assert!(
        !log_files.is_empty(),
        "server wrote rotated log file in {}",
        log_dir.display()
    );
    let log_file_s = log_files[0].display().to_string();
    let export_file = base.path().join("server-audit.jsonl");
    let export_s = export_file.display().to_string();

    let (code, out, err) = run_cli(
        &[],
        &[
            "--format",
            "json",
            "export",
            "audit",
            "from",
            &log_file_s,
            "to",
            &export_s,
        ],
    );
    assert_eq!(code, 0, "audit export on server log: {err}");
    let exp: Json = serde_json::from_str(out.trim()).expect("json");
    assert!(
        exp["records"].as_u64().unwrap_or(0) >= 2,
        "at least auth_succeeded + auth_failed in server audit export: {exp}"
    );

    let (code, out, err) = run_cli(&[], &["--format", "json", "verify", "audit", &export_s]);
    assert_eq!(code, 0, "audit verify: {err}");
    let ver: Json = serde_json::from_str(out.trim()).expect("json");
    assert_eq!(ver["verified"], true, "{ver}");

    let exported_text = std::fs::read_to_string(&export_file).expect("read export");
    assert!(
        exported_text.contains("security.auth_succeeded"),
        "{exported_text}"
    );
    assert!(
        exported_text.contains("security.auth_failed"),
        "{exported_text}"
    );
}

/// T-522 / ED-80: the subjects' sentences and `export database` / `import database` +
/// `verify` under `--config`.
#[test]
fn user_and_backup_workflows_under_config_file() {
    let _g = alone();
    let base = scratch("user-backup");
    let data_dir = base.path().join("data");
    let cfg_dir = base.path().join("cfg");
    let run_dir = base.path().join("run");
    std::fs::create_dir_all(&data_dir).expect("mkdir data");
    std::fs::create_dir_all(&cfg_dir).expect("mkdir cfg");
    std::fs::create_dir_all(&run_dir).expect("mkdir run");

    let (code, toml, err) = run_server(&[], None, &["config", "show", "laptop"]);
    assert_eq!(code, 0, "{err}");
    let cfg_file = cfg_dir.join("laptop.toml");
    let patched = toml
        .replace(
            "data_dir = \"/var/lib/icelatte\"",
            &format!("data_dir = \"{}\"", data_dir.display()),
        )
        .replace(
            "listen_uds = \"/run/icelatte/icelatte.sock\"",
            &format!("listen_uds = \"{}\"", run_dir.join("l.sock").display()),
        )
        .replace(
            "verifier_path = \"/var/lib/icelatte/secrets.toml\"",
            &format!(
                "verifier_path = \"{}\"",
                data_dir.join("secrets.toml").display()
            ),
        );
    std::fs::write(&cfg_file, patched).expect("write laptop.toml");
    let cfg_s = cfg_file.display().to_string();

    let (code, _, err) = run_cli(&[], &["--config", &cfg_s, "create", "database", "ops"]);
    assert_eq!(code, 0, "{err}");

    // `create user` under `--config` refuses while `secrets.toml` is absent
    // (T-422 / DEC-61: never silently create a split-brain secrets file); an
    // explicit `--secrets` path initializes it, after which `--config` manages
    // it cleanly.
    let secrets_s = data_dir.join("secrets.toml").display().to_string();
    let (code, _, err) = run_bin(
        &cli_bin(),
        &[],
        Some(b"user-pass-1\n"),
        &[
            "--config".into(),
            cfg_s.clone(),
            "--password-stdin".into(),
            "create".into(),
            "user".into(),
            "operator".into(),
        ],
    );
    assert_eq!(
        code, 1,
        "missing secrets.toml refused under --config: {err}"
    );
    assert!(
        err.contains("does not exist") && err.contains("auth.verifier_path"),
        "{err}"
    );
    assert!(!data_dir.join("secrets.toml").exists());

    let (code, _, err) = run_bin(
        &cli_bin(),
        &[],
        Some(b"user-pass-1\n"),
        &[
            "--config".into(),
            cfg_s.clone(),
            "--secrets".into(),
            secrets_s,
            "--password-stdin".into(),
            "create".into(),
            "user".into(),
            "operator".into(),
        ],
    );
    assert_eq!(code, 0, "create user with explicit --secrets: {err}");

    let (code, _, err) = run_bin(
        &cli_bin(),
        &[],
        Some(b"user-pass-2\n"),
        &[
            "--config".into(),
            cfg_s.clone(),
            "--password-stdin".into(),
            "set".into(),
            "password".into(),
            "for".into(),
            "user".into(),
            "operator".into(),
        ],
    );
    assert_eq!(code, 0, "set password for user: {err}");

    let (code, out, err) = run_cli(
        &[],
        &["--format", "json", "--config", &cfg_s, "list", "users"],
    );
    assert_eq!(code, 0, "user list: {err}");
    assert!(out.contains("\"operator\""), "{out}");

    let (code, _, err) = run_cli(
        &[],
        &[
            "--config", &cfg_s, "--db", "ops", "drop", "user", "operator",
        ],
    );
    assert_eq!(code, 0, "user drop: {err}");

    // `database export` → `verify` → `database import` into a second Host under `--config`.
    let backup = base.path().join("backup");
    let backup_s = backup.display().to_string();
    let (code, _, err) = run_cli(
        &[],
        &[
            "--config", &cfg_s, "export", "database", "ops", "to", &backup_s,
        ],
    );
    assert_eq!(code, 0, "export: {err}");

    let (code, out, err) = run_cli(
        &[],
        &[
            "--config", &cfg_s, "--db", "ops", "--format", "json", "verify",
        ],
    );
    assert_eq!(code, 0, "verify: {err}");
    let v: Json = serde_json::from_str(out.trim()).expect("json");
    let tag = v["state"].as_str().expect("state tag").to_string();

    let restore_dir = base.path().join("restore");
    std::fs::create_dir_all(&restore_dir).expect("mkdir restore");
    let restore_s = restore_dir.display().to_string();
    let (code, out, err) = run_cli(
        &[],
        &[
            "--format",
            "json",
            "--dir",
            &restore_s,
            "--profile",
            "laptop",
            "import",
            "database",
            "ops",
            "from",
            &backup_s,
        ],
    );
    assert_eq!(code, 0, "import: {err}");
    let imp: Json = serde_json::from_str(out.trim()).expect("json");
    assert_eq!(imp["verified"], true);
    assert_eq!(imp["state"], tag);
}

#[test]
fn t421_live_server_hot_reloads_user_create_passwd_and_keeps_verifiers_on_malformed() {
    let _g = alone();
    let base = scratch("t421-live-reload");
    let host_dir = base.path().join("host");
    let run_dir = base.path().join("run");
    let log_dir = base.path().join("logs");
    make_private_dir(&run_dir);
    std::fs::create_dir_all(&log_dir).expect("mkdir logs");
    let host_s = host_dir.display().to_string();
    let run_s = run_dir.display().to_string();

    let init_env = [("XDG_RUNTIME_DIR", run_s.as_str())];
    let (code, init_out, err) = run_server(
        &init_env,
        Some(format!("{PW}\n").as_bytes()),
        &[
            "init",
            "--dir",
            &host_s,
            "--profile",
            "dev",
            "--password-stdin",
        ],
    );
    assert_eq!(code, 0, "init: {err}");
    let sock = parse_socket_from_init(&init_out);

    let log_dest = log_dir.join("server.log");
    let cfg_path = host_dir.join("config.toml");
    let cfg = std::fs::read_to_string(&cfg_path).expect("read config");
    let cfg = cfg
        .replace(
            "log_dest = \"stderr\"",
            &format!("log_dest = \"{}\"", log_dest.display()),
        )
        .replace("log_format = \"text\"", "log_format = \"json\"");
    std::fs::write(&cfg_path, cfg).expect("configure json file log");

    let srv = RunningServer::start(&init_env, &["serve", "--dir", &host_s], &sock);

    let admin_url = format!("icelatte://admin@/demo?host={}", sock.display());
    let alice_url = format!("icelatte://alice@/demo?host={}", sock.display());

    // Before `create user alice`, alice is refused AUTH_FAILED.
    let (code, _, err) = run_cli(
        &[("ICELATTE_PASSWORD", "alice-pw-1")],
        &["--connect", &alice_url, "status"],
    );
    assert_eq!(code, 1, "alice refused before creation: {err}");
    assert!(err.contains("AUTH_FAILED"), "{err}");

    // Create alice while `icelatte serve` stays running (zero restart). The
    // tool logs to the Host's log file; what it logged there is its launch's.
    let (code, _, logged) = user_verb(
        &host_s,
        &log_dir,
        "alice-pw-1",
        &["--password-stdin", "create", "user", "alice"],
    );
    assert_eq!(code, 0, "create user alice while serving: {logged}");
    assert!(
        logged.contains("security.subject_created"),
        "the launch's own log names what it did: {logged}"
    );

    // Grant owner to alice over the wire as admin so alice can call `status`.
    let (code, _, err) = run_cli(
        &[("ICELATTE_PASSWORD", PW)],
        &[
            "--connect",
            &admin_url,
            "grant",
            "owner",
            "to",
            "alice",
            "on",
            "database",
        ],
    );
    assert_eq!(code, 0, "grant owner to alice: {err}");

    let (code, out, err) = run_cli(
        &[("ICELATTE_PASSWORD", "alice-pw-1")],
        &["--connect", &alice_url, "--format", "json", "status"],
    );
    assert_eq!(
        code, 0,
        "alice authenticates immediately without restart: {err}"
    );
    let st: Json = serde_json::from_str(out.trim()).expect("status json");
    assert_eq!(st["key"], "demo");

    // Change alice's password while `icelatte serve` stays running.
    let (code, _, logged) = user_verb(
        &host_s,
        &log_dir,
        "alice-pw-2",
        &[
            "--password-stdin",
            "set",
            "password",
            "for",
            "user",
            "alice",
        ],
    );
    assert_eq!(
        code, 0,
        "set password for user alice while serving: {logged}"
    );
    assert!(
        logged.contains("security.subject_password_changed"),
        "the launch's own log names what it did: {logged}"
    );

    let (code, _, err) = run_cli(
        &[("ICELATTE_PASSWORD", "alice-pw-1")],
        &["--connect", &alice_url, "status"],
    );
    assert_eq!(code, 1, "old password refused immediately: {err}");
    assert!(err.contains("AUTH_FAILED"), "{err}");

    let (code, _, err) = run_cli(
        &[("ICELATTE_PASSWORD", "alice-pw-2")],
        &["--connect", &alice_url, "status"],
    );
    assert_eq!(
        code, 0,
        "new password authenticates immediately without restart: {err}"
    );

    // Corrupt secrets.toml with malformed TOML (mode 0600); running server must
    // keep the previous verifiers intact for both admin and alice.
    let secrets_path = host_dir.join("secrets.toml");
    let bad_tmp = host_dir.join("secrets.malformed.tmp");
    std::fs::write(&bad_tmp, "[subjects.corrupt\nscram_sha_256 = \"broken\"\n")
        .expect("write malformed secrets");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bad_tmp, std::fs::Permissions::from_mode(0o600)).expect("0600");
    }
    std::fs::rename(&bad_tmp, &secrets_path).expect("swap malformed secrets");

    let (code, _, err) = run_cli(
        &[("ICELATTE_PASSWORD", "alice-pw-2")],
        &["--connect", &alice_url, "status"],
    );
    assert_eq!(
        code, 0,
        "alice still authenticates after malformed replacement: {err}"
    );
    let (code, _, err) = run_cli(
        &[("ICELATTE_PASSWORD", PW)],
        &["--connect", &admin_url, "status"],
    );
    assert_eq!(
        code, 0,
        "admin still authenticates after malformed replacement: {err}"
    );

    let (exit, _) = srv.stop_sigterm_with_log(Some(&log_dir));
    assert_eq!(exit, 0, "clean SIGTERM");

    let log_files: Vec<PathBuf> = std::fs::read_dir(&log_dir)
        .expect("read log_dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    assert!(!log_files.is_empty(), "server wrote JSON log");
    let log_file_s = log_files[0].display().to_string();
    let export_file = base.path().join("t421-audit.jsonl");
    let export_s = export_file.display().to_string();

    let (code, _, err) = run_cli(
        &[],
        &[
            "--format",
            "json",
            "export",
            "audit",
            "from",
            &log_file_s,
            "to",
            &export_s,
        ],
    );
    assert_eq!(code, 0, "audit export: {err}");

    let (code, out, err) = run_cli(&[], &["--format", "json", "verify", "audit", &export_s]);
    assert_eq!(code, 0, "audit verify: {err}");
    let ver: Json = serde_json::from_str(out.trim()).expect("verify json");
    assert_eq!(ver["verified"], true, "{ver}");

    let exported = std::fs::read_to_string(&export_file).expect("read export");
    assert!(exported.contains("security.secrets_reloaded"), "{exported}");
    assert_eq!(
        exported.matches("security.secrets_reload_failed").count(),
        1,
        "broken secrets file warns once per file change, not once per connection: {exported}"
    );
    assert!(
        !exported.contains("SCRAM-SHA-256$4096"),
        "no verifier leak: {exported}"
    );
}

/// A `icelatte-cli` session over the wire, in JSON: `tail` names how it is
/// opened (`script -`, `shell`). Its whole stdout is kept as its transcript.
fn session_on(url: &str, tail: &[&str]) -> piped::Session {
    let mut argv = vec![
        cli_bin().display().to_string(),
        "--connect".to_string(),
        url.to_string(),
        "--format".to_string(),
        "json".to_string(),
    ];
    argv.extend(tail.iter().map(|word| (*word).to_string()));
    piped::Session::start(&argv, |cmd: &mut Command| {
        cmd.env("ICELATTE_PASSWORD", PW).spawn()
    })
    .unwrap_or_else(|e| panic!("spawn icelatte-cli {tail:?}: {e}"))
}

/// The session's next answer, as JSON.
fn answered(session: &piped::Session, what: &str) -> Json {
    let line = session
        .next_line(STEP_TIMEOUT)
        .unwrap_or_else(|| panic!("no answer to `{what}` within {STEP_TIMEOUT:?}"));
    serde_json::from_str(&line)
        .unwrap_or_else(|e| panic!("`{what}` did not answer JSON ({line:?}): {e}"))
}

/// One command through a session: sent, then answered.
fn command(session: &mut piped::Session, line: &str) -> Json {
    session
        .send(&format!("{line}\n"))
        .unwrap_or_else(|e| panic!("write `{line}`: {e}"));
    answered(session, line)
}

/// Every file under `dir`, by name, with its length.
fn log_sizes(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut sizes: Vec<(PathBuf, u64)> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .map(|entry| {
                    let length = entry.metadata().map_or(0, |meta| meta.len());
                    (entry.path(), length)
                })
                .collect()
        })
        .unwrap_or_default();
    sizes.sort();
    sizes
}

/// What the files under `dir` gained since `before` named their lengths: each
/// file's new bytes, by name.
fn log_gain(dir: &Path, before: &[(PathBuf, u64)]) -> Vec<u8> {
    let mut gained = Vec::new();
    for (path, _) in log_sizes(dir) {
        let was = before
            .iter()
            .find(|(seen, _)| seen == &path)
            .map_or(0, |(_, length)| *length);
        if let Ok(bytes) = std::fs::read(&path)
            && let Some(new) = bytes.get(was as usize..)
        {
            gained.extend_from_slice(new);
        }
    }
    gained
}

/// `icelatte-cli --dir <host> <args>` with a password on stdin. The Host's
/// configuration, beside the data, sends the tool's log to the files under
/// `logged` (JSON): the launch's log is what they gained while it ran — kept
/// with the launch.
fn user_verb(host: &str, logged: &Path, password: &str, args: &[&str]) -> (i32, String, String) {
    let mut argv = vec![
        cli_bin().display().to_string(),
        "--dir".to_string(),
        host.to_string(),
    ];
    argv.extend(args.iter().map(|arg| (*arg).to_string()));
    let before = log_sizes(logged);
    let mut session = piped::Session::start(&argv, |cmd| cmd.spawn())
        .unwrap_or_else(|e| panic!("spawn icelatte-cli {args:?}: {e}"));
    session
        .send(&format!("{password}\n"))
        .expect("the password on stdin");
    let ended = session
        .finish_with(true, STEP_TIMEOUT, || log_gain(logged, &before))
        .expect("it ends");
    (
        ended.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&ended.transcript).into_owned(),
        String::from_utf8_lossy(&ended.log).into_owned(),
    )
}

/// A one-shot `icelatte-cli --connect` run: the exit code, stdout, stderr.
fn once(url: &str, args: &[&str]) -> (i32, String, String) {
    let mut all = vec!["--connect", url, "--format", "json"];
    all.extend_from_slice(args);
    run_cli(&[("ICELATTE_PASSWORD", PW)], &all)
}

/// The rows of a `snapshot`'s output, without its header — what a stop and
/// a restart must answer again, line for line.
fn snapshot_rows(out: &str) -> Vec<&str> {
    out.lines()
        .filter(|line| !line.contains("\"kind\":\"snapshot\""))
        .collect()
}

/// What a creation answered: a reference the kernel drew (DEC-77), of its
/// own in the database.
fn drawn(made: &Json) -> String {
    let node = made["node"]
        .as_str()
        .expect("the creation names its node")
        .to_string();
    assert!(is_reference(&node), "{node} is a reference");
    node
}

/// The titles a snapshot holds, by the reference of the node holding them.
fn titles(rows: &[Json]) -> BTreeMap<String, String> {
    rows.iter()
        .filter(|row| row["kind"] == "scalar" && row["attr"] == "title")
        .map(|row| {
            (
                row["node"].as_str().expect("a node").to_string(),
                row["value"].as_str().expect("a title").to_string(),
            )
        })
        .collect()
}

/// Two databases take two writers at once over one running `icelatte serve`
/// (TASKS.md T-426). A database is an isolated storage domain — its own
/// catalog, journal and reference space (MODEL §1, SPEC-03 §1) — and a session
/// is bound to the database its HELLO named (SPEC-02 §3, §12.54). `alpha`
/// and `beta` are created over the wire on one Host (§12.56: born owned,
/// served at once), and then:
///
/// 1. a writer on each opens a transaction — both open at once — and each
///    database's first node draws a reference of its own: a reference is
///    the kernel's to draw, unique in one database, and two databases are
///    two spaces (SPEC-01 §19 DEC-70 (1), DEC-77);
/// 2. while alpha's transaction stays open, beta commits and reads its own
///    write back: an open transaction in one database holds the other
///    neither up nor back. A reader of alpha sees nothing yet: alpha's write
///    is not committed;
/// 3. alpha commits — its transaction was open all along — and its node is
///    `Alpha0` through alpha, as beta's is `Beta0` through beta;
/// 4. the two writers write at the same time, each on its own thread: every
///    answer names the node its own database made, and no reference is
///    drawn in both databases;
/// 5. an action on alpha moves alpha's node and leaves beta's node where it
///    was;
/// 6. alpha's writes do not move beta's journal: beta's `last_lsn` is the
///    same before and after;
/// 7. a watch on alpha hears nothing of beta's writes and exactly one event
///    of alpha's;
/// 8. after a stop and a restart each database answers the same snapshot.
#[test]
fn two_databases_take_concurrent_writers_over_one_running_server() {
    const ROUNDS: u64 = 40;
    let _g = alone();
    let base = scratch("two-databases");
    let host_dir = base.path().join("host");
    let run_dir = base.path().join("run");
    make_private_dir(&run_dir);
    let host_s = host_dir.display().to_string();
    let run_s = run_dir.display().to_string();

    let init_env = [("XDG_RUNTIME_DIR", run_s.as_str())];
    let (code, init_out, err) = run_server(
        &init_env,
        Some(format!("{PW}\n").as_bytes()),
        &[
            "init",
            "--dir",
            &host_s,
            "--profile",
            "dev",
            "--password-stdin",
        ],
    );
    assert_eq!(code, 0, "init: {err}");
    let sock = parse_socket_from_init(&init_out);
    let url = |db: &str| format!("icelatte://admin@/{db}?host={}", sock.display());
    let schema_file = base.path().join("schema.lschema");
    std::fs::write(&schema_file, SCHEMA).expect("write schema");
    let schema_s = schema_file.display().to_string();

    let srv = RunningServer::start(&init_env, &["serve", "--dir", &host_s], &sock);

    // Two databases over the wire, on the one Host: born owned, served at
    // once, each with the schema of its own catalog.
    let (mut expected_alpha, mut expected_beta): (
        BTreeMap<String, String>,
        BTreeMap<String, String>,
    ) = (BTreeMap::new(), BTreeMap::new());
    for (key, id) in [("alpha", 2), ("beta", 3)] {
        let (code, out, err) = once(&url("demo"), &["create", "database", key]);
        assert_eq!(code, 0, "database create {key}: {err}");
        let created: Json = serde_json::from_str(out.trim()).expect("json");
        assert_eq!(created["served"], "at once", "{created}");
        assert_eq!(created["database_id"], id, "{created}");
        let (code, _, err) = once(&url(key), &["apply", "schema", &schema_s]);
        assert_eq!(code, 0, "apply schema on {key}: {err}");
        let (code, out, err) = once(&url(key), &["status"]);
        assert_eq!(code, 0, "status on {key}: {err}");
        let status: Json = serde_json::from_str(out.trim()).expect("json");
        assert_eq!(
            (status["key"].as_str(), status["database_id"].as_u64()),
            (Some(key), Some(id)),
            "a session's status is its own database's: {status}"
        );
    }

    let mut alpha = session_on(&url("alpha"), &["script", "-"]);
    let mut beta = session_on(&url("beta"), &["script", "-"]);

    // 1. Two transactions open at once, on two databases.
    for (name, writer) in [("alpha", &mut alpha), ("beta", &mut beta)] {
        assert_eq!(
            command(writer, "begin txn")["txn"],
            "open",
            "{name}: both transactions are open at once"
        );
    }
    // Each database draws its first node's reference — of its own (DEC-77):
    // two spaces, two references.
    let alpha_root = drawn(&command(
        &mut alpha,
        "create node n3 of type project in graph pm set title Alpha0",
    ));
    let beta_root = drawn(&command(
        &mut beta,
        "create node n4 of type project in graph pm set title Beta0",
    ));
    assert_ne!(
        alpha_root, beta_root,
        "each database's first node is its own"
    );

    // 2. Beta commits and goes on writing while alpha's transaction stays open.
    assert_eq!(
        command(&mut beta, "commit txn")["txn"],
        "committed",
        "beta commits while alpha's transaction is open"
    );
    let beta_task = drawn(&command(
        &mut beta,
        "create node n5 of type task under /pm/n4 in graph pm set title Beta1",
    ));
    assert_ne!(beta_task, beta_root);
    assert_eq!(
        command(&mut beta, "set node /pm/n4/n5 amount 11")["set"],
        true
    );
    let read = command(&mut beta, "read node /pm/n4/n5");
    assert_eq!(
        (
            read["scalars"]["title"].as_str(),
            read["scalars"]["amount"].as_i64()
        ),
        (Some("Beta1"), Some(11)),
        "beta reads its own committed write: {read}"
    );
    // A reader of alpha sees none of it: alpha's node is not committed.
    let (code, out, err) = once(&url("alpha"), &["read", "node", "/pm/n3"]);
    assert_eq!(code, 1, "alpha's node is not committed yet: {out}");
    assert!(err.contains("NOT_FOUND"), "{err}");
    let (code, out, err) = once(&url("beta"), &["read", "node", "/pm/n4"]);
    assert_eq!(code, 0, "beta's node through beta: {err}");
    let node: Json = serde_json::from_str(out.trim()).expect("json");
    assert_eq!(node["scalars"]["title"], "Beta0", "{node}");

    // 3. Alpha commits: its transaction was open all along.
    assert_eq!(
        command(&mut alpha, "commit txn")["txn"],
        "committed",
        "alpha's transaction stayed open through beta's commit"
    );
    assert_eq!(
        command(&mut alpha, "read node /pm/n3")["scalars"]["title"],
        "Alpha0"
    );
    assert_eq!(
        command(&mut beta, "read node /pm/n4")["scalars"]["title"],
        "Beta0"
    );
    let alpha_task = drawn(&command(
        &mut alpha,
        "create node n6 of type task under /pm/n3 in graph pm set title Alpha1",
    ));
    assert_ne!(alpha_task, alpha_root);

    // 4. Two writers at the same time, each on a thread of its own.
    let last = ROUNDS + 1;
    let beta_writer = thread::spawn(move || {
        let mut beta = beta;
        let mut nodes = Vec::new();
        for i in 2..=last {
            let line = format!(
                "create node beta{i} of type task under /pm/n4 in graph pm set title 'Beta{i}'"
            );
            nodes.push(drawn(&command(&mut beta, &line)));
        }
        (beta, nodes)
    });
    let mut alpha_nodes = Vec::new();
    for i in 2..=last {
        let line = format!(
            "create node alpha{i} of type task under /pm/n3 in graph pm set title 'Alpha{i}'"
        );
        alpha_nodes.push(drawn(&command(&mut alpha, &line)));
    }
    let (mut beta, beta_nodes) = match beta_writer.join() {
        Ok(written) => written,
        Err(panic) => std::panic::resume_unwind(panic),
    };
    assert_eq!(alpha_nodes.len(), ROUNDS as usize);
    // Every reference is of its own in its database, and none was drawn in
    // both: two spaces.
    let mut alpha_all = [
        vec![alpha_root.clone(), alpha_task.clone()],
        alpha_nodes.clone(),
    ]
    .concat();
    alpha_all.sort();
    let mut beta_all = [
        vec![beta_root.clone(), beta_task.clone()],
        beta_nodes.clone(),
    ]
    .concat();
    beta_all.sort();
    assert_eq!(
        alpha_all
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        alpha_all.len(),
        "alpha drew a reference of its own for every node"
    );
    assert_eq!(
        beta_all
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        beta_all.len(),
        "beta drew a reference of its own for every node"
    );
    assert!(
        alpha_all.iter().all(|a| !beta_all.contains(a)),
        "no reference was drawn in both databases"
    );
    assert_eq!(
        command(&mut alpha, "read node /pm/n3/alpha3")["scalars"]["title"],
        "Alpha3"
    );
    assert_eq!(
        command(&mut beta, "read node /pm/n4/beta3")["scalars"]["title"],
        "Beta3"
    );

    // 5. An action on alpha moves alpha's node and leaves beta's where it was.
    let moved = command(&mut alpha, "fire start on /pm/n3/n6");
    assert_eq!(
        (moved["node"].as_str(), moved["to"].as_str()),
        (Some(alpha_task.as_str()), Some("running")),
        "{moved}"
    );
    assert_eq!(
        command(&mut alpha, "read node /pm/n3/n6")["state"],
        "running"
    );
    let untouched = command(&mut beta, "read node /pm/n4/n5");
    assert_eq!(
        (
            untouched["state"].as_str(),
            untouched["scalars"]["amount"].as_i64()
        ),
        (Some("open"), Some(11)),
        "beta's node is where it was: {untouched}"
    );

    // 6. Alpha's writes do not move beta's journal.
    let lsn = |db: &str| {
        let (code, out, err) = once(&url(db), &["status"]);
        assert_eq!(code, 0, "status on {db}: {err}");
        serde_json::from_str::<Json>(out.trim()).expect("json")["last_lsn"]
            .as_u64()
            .expect("last_lsn")
    };
    let (alpha_before, beta_before) = (lsn("alpha"), lsn("beta"));
    // Alpha's tail: three roots whose references the kernel draws.
    let mut alpha_tail = Vec::new();
    for i in 0..3 {
        let line = format!(
            "create node alphatail{i} of type project in graph pm set title 'AlphaTail{i}'"
        );
        alpha_tail.push(
            command(&mut alpha, &line)["node"]
                .as_str()
                .expect("a node")
                .to_string(),
        );
    }
    assert_eq!(
        lsn("beta"),
        beta_before,
        "three writes on alpha moved nothing of beta's journal"
    );
    assert!(
        lsn("alpha") >= alpha_before + 3,
        "and alpha's own journal moved by at least its three writes"
    );

    // 7. A watch on alpha hears nothing of beta's writes, and one event of alpha's.
    let mut watch = session_on(&url("alpha"), &["shell"]);
    let subscribed = command(&mut watch, "watch kinds struct");
    assert_eq!(subscribed["subscribed"], true, "{subscribed}");
    let watch_id = subscribed["watch_id"].as_u64().expect("a watch id");
    let mut beta_unseen = Vec::new();
    for i in 0..3 {
        let line = format!(
            "create node betaunseen{i} of type project in graph pm set title 'BetaUnseen{i}'"
        );
        beta_unseen.push(
            command(&mut beta, &line)["node"]
                .as_str()
                .expect("a node")
                .to_string(),
        );
    }
    if let Some(line) = watch.next_line(Duration::from_millis(400)) {
        panic!("a watch on alpha heard a write on beta: {line}");
    }
    let seen = command(
        &mut alpha,
        "create node n11 of type project in graph pm set title AlphaSeen",
    )["node"]
        .as_str()
        .expect("a node")
        .to_string();
    let event = answered(&watch, "alpha's own write reaches its watch");
    assert_eq!(
        (
            event["event"].as_str(),
            event["kind"].as_str(),
            event["node"].as_str(),
            event["watch_id"].as_u64()
        ),
        (
            Some("watch"),
            Some("struct"),
            Some(seen.as_str()),
            Some(watch_id)
        ),
        "{event}"
    );
    if let Some(line) = watch.next_line(Duration::from_millis(400)) {
        panic!("one write, one event: {line}");
    }
    // `.quit` is answered by the end, not by a line.
    watch.send(".quit\n").expect("write .quit");
    let ended = watch.finish(true, STEP_TIMEOUT).expect("the shell ends");
    assert!(
        ended.status.success(),
        "{}",
        String::from_utf8_lossy(&ended.log)
    );

    // Both writers end cleanly: `script -` stops at the first refusal, and
    // neither met one. Each transcript holds its own database's answers.
    let mut transcripts = Vec::new();
    for (name, writer) in [("alpha", alpha), ("beta", beta)] {
        let ended = writer
            .finish(true, STEP_TIMEOUT)
            .unwrap_or_else(|e| panic!("{name}'s writer did not end: {e}"));
        assert_eq!(
            ended.status.code(),
            Some(0),
            "{name}'s writer was refused: {}",
            String::from_utf8_lossy(&ended.log)
        );
        transcripts.push(ended.transcript);
    }
    let text = |at: usize| String::from_utf8_lossy(&transcripts[at]).into_owned();
    assert!(
        text(0).contains("Alpha1") && !text(0).contains("Beta1"),
        "alpha's transcript holds alpha's answers: {}",
        text(0)
    );
    assert!(
        text(1).contains("Beta1") && !text(1).contains("Alpha1"),
        "beta's transcript holds beta's answers: {}",
        text(1)
    );

    // What each database holds, read through fresh sessions.
    expected_alpha.insert(alpha_root, "Alpha0".to_string());
    expected_alpha.insert(alpha_task.clone(), "Alpha1".to_string());
    expected_beta.insert(beta_root, "Beta0".to_string());
    expected_beta.insert(beta_task.clone(), "Beta1".to_string());
    for (i, node) in (2..=last).zip(alpha_nodes) {
        expected_alpha.insert(node, format!("Alpha{i}"));
    }
    for (i, node) in (2..=last).zip(beta_nodes) {
        expected_beta.insert(node, format!("Beta{i}"));
    }
    for (i, tail) in alpha_tail.iter().enumerate() {
        expected_alpha.insert(tail.clone(), format!("AlphaTail{i}"));
    }
    for (i, unseen) in beta_unseen.iter().enumerate() {
        expected_beta.insert(unseen.clone(), format!("BetaUnseen{i}"));
    }
    expected_alpha.insert(seen, "AlphaSeen".to_string());
    let (code, out, err) = once(&url("alpha"), &["snapshot"]);
    assert_eq!(code, 0, "snapshot on alpha: {err}");
    let alpha_before_stop = snapshot_rows(&out);
    let (code, out, err) = once(&url("beta"), &["snapshot"]);
    assert_eq!(code, 0, "snapshot on beta: {err}");
    let beta_before_stop = snapshot_rows(&out);
    for (name, rows, expected, running, task) in [
        (
            "alpha",
            &alpha_before_stop,
            &expected_alpha,
            true,
            alpha_task.as_str(),
        ),
        (
            "beta",
            &beta_before_stop,
            &expected_beta,
            false,
            beta_task.as_str(),
        ),
    ] {
        let rows: Vec<Json> = rows
            .iter()
            .map(|line| serde_json::from_str(line).expect("json"))
            .collect();
        assert_eq!(
            titles(&rows),
            *expected,
            "{name} holds its own nodes and no other's"
        );
        let nodes: Vec<&str> = rows
            .iter()
            .filter(|row| row["kind"] == "node")
            .map(|row| row["node"].as_str().expect("a node"))
            .collect();
        // The rows come in the nodes' order of the database — the slots'
        // —, so the two are compared as sets.
        let mut held: Vec<&str> = expected.keys().map(String::as_str).collect();
        let mut listed = nodes.clone();
        listed.sort();
        held.sort();
        assert_eq!(listed, held, "{name}: one node row per node");
        let one = rows
            .iter()
            .find(|row| row["kind"] == "node" && row["node"] == task)
            .expect("the task");
        assert_eq!(
            one["state"],
            if running { "running" } else { "open" },
            "{name}'s task: {one}"
        );
    }

    // 8. A stop and a restart: each database answers the same, line for line.
    let (exit, _) = srv.stop_sigterm();
    assert_eq!(exit, 0, "clean SIGTERM with two databases served");
    let srv = RunningServer::start(&init_env, &["serve", "--dir", &host_s], &sock);
    for (name, before) in [("alpha", &alpha_before_stop), ("beta", &beta_before_stop)] {
        let (code, out, err) = once(&url(name), &["snapshot"]);
        assert_eq!(code, 0, "snapshot on {name} after the restart: {err}");
        assert_eq!(
            snapshot_rows(&out),
            *before,
            "{name} answers after the restart what it answered before the stop"
        );
    }
    let (exit, _) = srv.stop_sigterm();
    assert_eq!(exit, 0, "clean SIGTERM after the restart");
}
