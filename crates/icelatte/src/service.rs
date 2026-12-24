//! `icelatte service` (TASKS.md T-430; DEC-49 D7,
//! `engineering/INSTALLATION.md` §5.4; DEC-59): the Host as a systemd
//! service — a user's own (`systemctl --user`) or the system's (the service
//! user `icelatte`) — installed, asked, connected to and removed by one
//! verb each. One Host per layout: an installed service is not installed
//! over.
//!
//! `install` makes what `init` makes (when the layout holds no Host yet),
//! writes the unit, enables and starts it, waits for the listener, and
//! prints the connection string. `--dry-run` prints every step and writes
//! nothing. The password of the first subject is taken as `init` takes it —
//! typed twice on the terminal, or one line of stdin: never generated,
//! never printed, never on a command line.
//! `uninstall` stops the service and removes the unit — the Host's
//! configuration and data stay, and their paths are said.
//!
//! The server-side default TCP port arrives with the IANA assignment
//! (DEC-59): `--tcp` takes an address, and none is invented before.

use crate::config::{HostConfig, parse_config};
use crate::host::Host;
use crate::init::{self, InitCommand, InitForm};
use crate::layout;
use icelatte_schema::key::Key;
use icelatte_wire::secrets::SecretsFile;
use std::fmt;
use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

/// The unit's name.
pub const SERVICE: &str = "icelatte.service";
/// The system layout's service user.
pub const SERVICE_USER: &str = "icelatte";
/// How long `install` waits for the listener after the start.
pub const READY_WITHIN: Duration = Duration::from_secs(20);

pub const USAGE: &str = "icelatte service — the Host as a systemd service, one per layout

  icelatte service install (--user | --system) [--tcp <addr>] [--database <key>]
                             [--subject <name>] [--profile <name>] [--password-stdin] [--dry-run]
      what a Host needs (when the layout holds none yet), the unit, enabled and started,
      then the connection string. The password of the first subject is typed twice on the
      terminal, or is one line of stdin with --password-stdin (as `icelatte init` takes it).
  icelatte service status (--user | --system)
      the unit, the Host, the listener
  icelatte service print-connection (--user | --system)
      the connection string, as a URL and as an export
  icelatte service uninstall (--user | --system)
      stop and remove the unit; the configuration and the data stay

  --user    a service of this user: systemctl --user, the XDG layout
  --system  the system's: the service user `icelatte`, /etc/icelatte, /var/lib/icelatte,
            /run/icelatte — run as root; init and serve still never run as root
  --tcp     also listen on TCP + STARTTLS at this address (a development certificate is
            generated; bring your own with auth.tls_cert_file). No port is defaulted";

/// Why `service` refused, or could not.
#[derive(Debug)]
pub enum ServiceError {
    Usage(String),
    /// `--system` is root's to install and to take back, and this process
    /// is not root.
    NotRoot {
        euid: u32,
    },
    /// The layout already holds a service.
    AlreadyInstalled {
        unit: PathBuf,
    },
    /// The layout holds no Host, and its first subject's password could not
    /// be taken: the message of the one implementation that reads passwords.
    Password {
        said: String,
    },
    /// A Host answers on the layout's socket already: a service over it
    /// would circle on the data directory's lock.
    HostRunning {
        socket: PathBuf,
    },
    /// No systemd user manager answers: a `--user` service cannot run here.
    NoUserManager {
        detail: String,
    },
    /// A command the installer runs failed.
    Command {
        argv: Vec<String>,
        code: Option<i32>,
        said: String,
    },
    Io(std::io::Error),
    Layout(layout::LayoutError),
    Config(String),
    Host(String),
    Secrets(String),
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => write!(f, "{message}"),
            Self::NotRoot { euid } => write!(
                f,
                "`--system` is the system's service, and root's to install or to take back \
                 (this is uid {euid}): run it with sudo, or make a service of your own with `--user`"
            ),
            Self::AlreadyInstalled { unit } => write!(
                f,
                "a service is installed here already ({}) — one Host per layout: \
                 `icelatte service status` says how it is, or \
                 `icelatte service uninstall` takes it first (the same --user or --system)",
                unit.display()
            ),
            Self::Password { said } => write!(
                f,
                "the layout holds no Host yet, and its first subject needs a password — {said}; \
                 none is generated and none is printed"
            ),
            Self::HostRunning { socket } => write!(
                f,
                "a Host answers at {} already — one Host per layout: stop it before its \
                 service is installed",
                socket.display()
            ),
            Self::NoUserManager { detail } => write!(
                f,
                "no systemd user manager answers here, so a `--user` service cannot be run \
                 ({detail}): start one (`systemctl --user show-environment` must answer), or \
                 serve by hand with `icelatte serve` — the developer's mode"
            ),
            Self::Command { argv, code, said } => write!(
                f,
                "`{}` failed ({}): {}",
                argv.join(" "),
                code.map_or_else(|| "no status".to_string(), |code| format!("exit {code}")),
                said.trim()
            ),
            Self::Io(e) => write!(f, "i/o: {e}"),
            Self::Layout(e) => write!(f, "{e}"),
            Self::Config(message) => write!(f, "{message}"),
            Self::Host(message) => write!(f, "{message}"),
            Self::Secrets(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for ServiceError {}

impl From<std::io::Error> for ServiceError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<layout::LayoutError> for ServiceError {
    fn from(e: layout::LayoutError) -> Self {
        Self::Layout(e)
    }
}

impl From<crate::host::HostError> for ServiceError {
    fn from(e: crate::host::HostError) -> Self {
        Self::Host(e.to_string())
    }
}

impl From<crate::password::PasswordError> for ServiceError {
    fn from(e: crate::password::PasswordError) -> Self {
        Self::Password {
            said: e.to_string(),
        }
    }
}

/// Which service: a user's own, or the system's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    User,
    System,
}

impl Mode {
    fn flag(self) -> &'static str {
        match self {
            Self::User => "--user",
            Self::System => "--system",
        }
    }

    fn said(self) -> &'static str {
        match self {
            Self::User => "a service of this user (`systemctl --user`)",
            Self::System => "the system's service (the user `icelatte`)",
        }
    }

    /// The systemctl command of this service's manager.
    fn systemctl(self) -> Vec<String> {
        match self {
            Self::User => vec!["systemctl".to_string(), "--user".to_string()],
            Self::System => vec!["systemctl".to_string()],
        }
    }

    fn journalctl(self) -> Vec<String> {
        match self {
            Self::User => vec!["journalctl".to_string(), "--user".to_string()],
            Self::System => vec!["journalctl".to_string()],
        }
    }

    /// Where the unit is written: the user's units, or the administrator's.
    pub fn unit_path(self) -> Result<PathBuf, ServiceError> {
        let dir = match self {
            Self::User => layout::config_home()?.join("systemd/user"),
            Self::System => PathBuf::from("/etc/systemd/system"),
        };
        Ok(dir.join(SERVICE))
    }

    /// The layout's configuration file.
    pub fn config_path(self) -> Result<PathBuf, ServiceError> {
        let layout = match self {
            Self::User => layout::Layout::User,
            Self::System => layout::Layout::System,
        };
        Ok(layout.config_dir()?.join(layout::CONFIG_FILE))
    }

    fn status_command(self) -> String {
        format!("{} status {SERVICE}", self.systemctl().join(" "))
    }
}

/// What `service` was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verb {
    Install {
        tcp: Option<SocketAddr>,
        database: String,
        subject: String,
        profile: String,
        password_stdin: bool,
        dry_run: bool,
    },
    Status,
    PrintConnection,
    Uninstall,
}

/// `icelatte service` as parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceCommand {
    pub mode: Mode,
    pub verb: Verb,
}

/// Parse the command line after `service`: one mode, one verb, every name by
/// its grammar, before anything is written.
pub fn parse_args(args: &[String]) -> Result<ServiceCommand, ServiceError> {
    let usage = |message: String| ServiceError::Usage(format!("{message}\n\n{USAGE}"));
    let mut mode: Option<Mode> = None;
    let mut verb: Option<&str> = None;
    let mut tcp: Option<SocketAddr> = None;
    let mut database = init::DEFAULT_DATABASE.to_string();
    let mut subject = init::DEFAULT_SUBJECT.to_string();
    let mut profile = init::DEFAULT_PROFILE.to_string();
    let mut password_stdin = false;
    let mut dry_run = false;
    let mut i = 0;
    while let Some(flag) = args.get(i) {
        match flag.as_str() {
            "--help" | "-h" => return Err(ServiceError::Usage(USAGE.to_string())),
            "--user" | "--system" => {
                let asked = if flag == "--user" {
                    Mode::User
                } else {
                    Mode::System
                };
                if mode.is_some_and(|given| given != asked) {
                    return Err(usage(
                        "--user and --system are alternatives: one service, once".to_string(),
                    ));
                }
                mode = Some(asked);
            }
            "--dry-run" => dry_run = true,
            "--password-stdin" => password_stdin = true,
            "--tcp" | "--database" | "--subject" | "--profile" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| usage(format!("flag `{flag}` needs a value")))?;
                match flag.as_str() {
                    "--tcp" => {
                        tcp = Some(value.parse().map_err(|_| {
                            usage(format!("`{value}` is not an address — as 127.0.0.1:7432"))
                        })?);
                    }
                    "--database" => {
                        Key::parse(value).map_err(|e| usage(format!("the database's key: {e}")))?;
                        database = value.clone();
                    }
                    "--subject" => {
                        Key::parse(value).map_err(|e| usage(format!("the subject's name: {e}")))?;
                        subject = value.clone();
                    }
                    _ => profile = value.clone(),
                }
                i += 1;
            }
            "install" | "status" | "print-connection" | "uninstall" if verb.is_none() => {
                verb = Some(flag);
            }
            other => {
                return Err(usage(format!(
                    "unexpected argument `{other}` — service takes install | status | print-connection | uninstall"
                )));
            }
        }
        i += 1;
    }
    let verb_name = verb.ok_or_else(|| {
        usage("service takes a verb: install | status | print-connection | uninstall".to_string())
    })?;
    let mode = mode.ok_or_else(|| {
        usage(
            "say which service: `--user` (a service of this user) or `--system` (the system's)"
                .to_string(),
        )
    })?;
    if verb_name != "install"
        && (tcp.is_some()
            || password_stdin
            || dry_run
            || database != init::DEFAULT_DATABASE
            || subject != init::DEFAULT_SUBJECT
            || profile != init::DEFAULT_PROFILE)
    {
        return Err(usage(format!(
            "`{verb_name}` takes the mode alone — no `--tcp`, `--database`, `--subject`, \
             `--profile`, `--password-stdin` or `--dry-run`"
        )));
    }
    let verb = match verb_name {
        "install" => Verb::Install {
            tcp,
            database,
            subject,
            profile,
            password_stdin,
            dry_run,
        },
        "status" => Verb::Status,
        "print-connection" => Verb::PrintConnection,
        _ => Verb::Uninstall,
    };
    Ok(ServiceCommand { mode, verb })
}

/// A path as one word of a unit file: as it is, unless whitespace, a quote
/// or a backslash is in it — then quoted, the quote and the backslash
/// written C-style.
pub fn word(path: &Path) -> String {
    let text = path.display().to_string();
    if !text.chars().any(|c| matches!(c, ' ' | '\t' | '"' | '\\')) {
        return text;
    }
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The unit file of a service: hardened, journald, restarted on failure.
/// The layout in it is the one the installer resolved — the configuration,
/// the data directory, the directory of the socket — never one derived from
/// the manager's own view of the home (`%h`), which may be another's.
pub fn unit_text(mode: Mode, exec: &Path, standing: &Standing) -> String {
    let mut text = String::from("[Unit]\n");
    text.push_str("Description=IcelatteDB — the Host that serves every registered database\n");
    if mode == Mode::System {
        text.push_str("After=network-online.target\n");
        text.push_str("Wants=network-online.target\n");
    }
    text.push_str("\n[Service]\n");
    text.push_str("Type=simple\n");
    if mode == Mode::System {
        text.push_str(&format!("User={SERVICE_USER}\n"));
        text.push_str(&format!("Group={SERVICE_USER}\n"));
    }
    text.push_str(&format!("ExecStart={} serve\n", word(exec)));
    text.push_str(&format!(
        "Environment=ICELATTE_CONFIG={}\n",
        word(&standing.config_path)
    ));
    match mode {
        Mode::System => {
            // No `ConfigurationDirectory=`: it would grant the running
            // service write access to `/etc/icelatte`, which nothing the
            // Host does at run time needs — `init` writes the configuration
            // as the service user, before the service starts (DEC-63).
            text.push_str("StateDirectory=icelatte\n");
            text.push_str("RuntimeDirectory=icelatte\n");
        }
        // The two places a user's service writes: its data, and the
        // directory of its socket — the layout's own, made before the
        // start. No `RuntimeDirectory=` here: the manager would remove
        // `<its runtime directory>/icelatte` at every stop, and that is
        // where a Host served by hand keeps its socket.
        Mode::User => {
            let socket_dir = standing.socket.parent().unwrap_or(Path::new("/"));
            text.push_str(&format!(
                "ReadWritePaths={} {}\n",
                word(&standing.data_dir),
                word(socket_dir)
            ));
        }
    }
    for line in [
        "Restart=on-failure",
        "RestartSec=2s",
        "TimeoutStopSec=30s",
        "KillSignal=SIGTERM",
        "NoNewPrivileges=true",
        "ProtectSystem=strict",
    ] {
        text.push_str(line);
        text.push('\n');
    }
    match mode {
        Mode::System => text.push_str("ProtectHome=yes\n"),
        // The data directory is the one place under the home a user's
        // service writes; the rest is read to it.
        Mode::User => text.push_str("ProtectHome=read-only\n"),
    }
    for hardening in [
        "PrivateTmp=yes",
        "ProtectKernelTunables=yes",
        "ProtectControlGroups=yes",
        "ProtectProc=invisible",
        "RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6",
        "RestrictNamespaces=yes",
        "RestrictRealtime=yes",
        "RestrictSUIDSGID=yes",
        "LockPersonality=yes",
        "MemoryDenyWriteExecute=yes",
        "SystemCallArchitectures=native",
        "UMask=0077",
    ] {
        text.push_str(hardening);
        text.push('\n');
    }
    if mode == Mode::System {
        // The options that remove a capability from the bounding set — the
        // capability sets themselves, and what four others imply
        // (`PrivateDevices=`: CAP_MKNOD and CAP_SYS_RAWIO; `ProtectKernelModules=`:
        // CAP_SYS_MODULE; `ProtectKernelLogs=`: CAP_SYSLOG; `ProtectClock=`:
        // CAP_SYS_TIME and CAP_WAKE_ALARM) — are the system's unit's alone.
        // The system's manager is root, and bounds its service to nothing. A
        // user manager is unprivileged: where it cannot set up the user
        // namespace these options rely on, it cannot drop from the set, and
        // systemd refuses the whole start (218/CAPABILITIES on 255). A user's
        // service holds no capability to protect against in the first place.
        text.push_str("PrivateDevices=yes\n");
        text.push_str("ProtectKernelModules=yes\n");
        text.push_str("ProtectKernelLogs=yes\n");
        text.push_str("ProtectClock=yes\n");
        text.push_str("CapabilityBoundingSet=\n");
        text.push_str("AmbientCapabilities=\n");
    }
    text.push_str("StandardOutput=journal\n");
    text.push_str("StandardError=journal\n");
    text.push_str("SyslogIdentifier=icelatte\n");
    text.push_str("\n[Install]\n");
    text.push_str(match mode {
        Mode::System => "WantedBy=multi-user.target\n",
        Mode::User => "WantedBy=default.target\n",
    });
    text
}

/// What the Host of a layout holds, read from its configuration: where the
/// data is, what listens, the databases, the first subject.
#[derive(Debug, Clone)]
pub struct Standing {
    pub config_path: PathBuf,
    pub data_dir: PathBuf,
    pub socket: PathBuf,
    pub tcp: Option<SocketAddr>,
    /// The TLS certificate the Host presents, when the configuration names
    /// one and the file is there.
    pub certificate: Option<PathBuf>,
    pub databases: Vec<String>,
    pub subject: Option<String>,
    /// The data directory is there and not this user's to read: the
    /// databases and the first subject are unknown here, not absent.
    pub unreadable: bool,
}

impl Standing {
    /// Read the layout of `mode` as its configuration says it; `None` when
    /// the layout holds no configuration — no Host yet.
    pub fn read(mode: Mode) -> Result<Option<Self>, ServiceError> {
        Self::read_at(&mode.config_path()?)
    }

    /// [`Self::read`] of one configuration file.
    pub fn read_at(config_path: &Path) -> Result<Option<Self>, ServiceError> {
        let text = match std::fs::read_to_string(config_path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(ServiceError::Io(e)),
        };
        let config: HostConfig = parse_config(&text)
            .map_err(|e| ServiceError::Config(format!("{}: {e}", config_path.display())))?;
        let dir = config_path.parent().unwrap_or(Path::new("."));
        let data_dir = dir.join(&config.host.data_dir);
        let tcp = config.network.listen_tcp.trim();
        let tcp = if tcp.is_empty() {
            None
        } else {
            Some(tcp.parse().map_err(|e| {
                ServiceError::Config(format!(
                    "{}: network.listen_tcp: {e}",
                    config_path.display()
                ))
            })?)
        };
        let certificate = config.auth.tls_cert_file.trim();
        let certificate = if certificate.is_empty() {
            None
        } else {
            Some(dir.join(certificate))
        };
        // A data directory of another user's (the system layout's is the
        // service user's alone) says so; it is not a layout without a Host.
        let unreadable = matches!(
            std::fs::read_dir(&data_dir),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied
        );
        let mut databases = Vec::new();
        if !unreadable && Host::open(&data_dir)?.initialized() {
            databases = Host::open(&data_dir)?
                .list()
                .into_iter()
                .filter(|database| database.present)
                .map(|database| database.key)
                .collect();
        }
        let verifier = config.auth.verifier_path.trim();
        let subject = if unreadable || verifier.is_empty() {
            None
        } else {
            let path = dir.join(verifier);
            match std::fs::metadata(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(ServiceError::Io(e)),
                Ok(_) => SecretsFile::load(&path)
                    .map_err(|e| ServiceError::Secrets(format!("{}: {e}", path.display())))?
                    .names()
                    .first()
                    .map(|name| name.to_string()),
            }
        };
        Ok(Some(Self {
            config_path: config_path.to_path_buf(),
            data_dir,
            socket: PathBuf::from(&config.network.listen_uds),
            tcp,
            certificate,
            databases,
            subject,
            unreadable,
        }))
    }

    /// The connection string of the standing: over TCP + STARTTLS when the
    /// Host listens there, else over its socket.
    pub fn connection(&self) -> String {
        let subject = self
            .subject
            .clone()
            .unwrap_or_else(|| init::DEFAULT_SUBJECT.to_string());
        let database = self
            .databases
            .first()
            .cloned()
            .unwrap_or_else(|| init::DEFAULT_DATABASE.to_string());
        match self.tcp {
            Some(addr) => {
                // The certificate `init` wrote is its own authority: the
                // documented form, `verify_full` against it. One an
                // administrator brought has an authority of its own, which
                // the configuration does not name: `require`, then.
                match &self.certificate {
                    Some(certificate)
                        if certificate.exists()
                            && certificate == &self.data_dir.join(init::TLS_CERT_FILE) =>
                    {
                        format!(
                            "icelatte://{subject}@{addr}/{database}?tls=verify_full&tls_ca={}",
                            encoded(certificate)
                        )
                    }
                    _ => format!("icelatte://{subject}@{addr}/{database}?tls=require"),
                }
            }
            None => format!(
                "icelatte://{subject}@/{database}?host={}",
                encoded(&self.socket)
            ),
        }
    }
}

/// A path as a value of a connection string, percent-encoded as the client
/// decodes it: the characters that split a connection string (`% @ : ? #
/// & = [ ]`), whitespace, and anything outside printable ASCII.
fn encoded(path: &Path) -> String {
    let mut out = String::new();
    for byte in path.display().to_string().bytes() {
        let split = matches!(
            byte,
            b'%' | b'@' | b':' | b'?' | b'#' | b'&' | b'=' | b'[' | b']'
        ) || byte.is_ascii_whitespace();
        if split || !(0x21..=0x7E).contains(&byte) {
            out.push_str(&format!("%{byte:02X}"));
        } else {
            out.push(byte as char);
        }
    }
    out
}

/// Everything `install` would do, decided before anything is written.
#[derive(Debug, Clone)]
pub struct Plan {
    pub mode: Mode,
    pub exec: PathBuf,
    pub unit_path: PathBuf,
    pub unit: String,
    /// The Host is missing from the layout: `init` runs first, with this.
    pub init: Option<InitCommand>,
    /// The steps in their order, each as the line that says it.
    pub steps: Vec<String>,
    /// What the layout holds once the steps have run.
    pub after: Standing,
}

/// The plan of an `install`, before anything is written.
pub fn plan(
    mode: Mode,
    tcp: Option<SocketAddr>,
    database: &str,
    subject: &str,
    profile: &str,
) -> Result<Plan, ServiceError> {
    plan_with(mode, tcp, database, subject, profile, Standing::read(mode)?)
}

/// [`plan`] over a standing already read: `None` is a layout with no Host.
pub fn plan_with(
    mode: Mode,
    tcp: Option<SocketAddr>,
    database: &str,
    subject: &str,
    profile: &str,
    standing: Option<Standing>,
) -> Result<Plan, ServiceError> {
    let unit_path = mode.unit_path()?;
    let exec = std::env::current_exe()?;
    let init = standing.is_none().then(|| InitCommand {
        form: match mode {
            Mode::User => InitForm::User,
            Mode::System => InitForm::System,
        },
        config_dir: None,
        data_dir: None,
        socket: None,
        profile: profile.to_string(),
        database: database.to_string(),
        subject: subject.to_string(),
        tcp,
        password_stdin: true,
    });
    let config_path = standing
        .as_ref()
        .map(|standing| standing.config_path.clone())
        .unwrap_or(mode.config_path()?);
    let after = standing.unwrap_or_else(|| {
        // What `init` writes for the form: the layout's roots.
        let layout = match mode {
            Mode::User => layout::Layout::User,
            Mode::System => layout::Layout::System,
        };
        let (socket, _) = layout.runtime().unwrap_or_default();
        Standing {
            config_path: config_path.clone(),
            data_dir: layout.data_dir().unwrap_or_default(),
            socket,
            tcp,
            certificate: None,
            databases: vec![database.to_string()],
            subject: Some(subject.to_string()),
            unreadable: false,
        }
    });
    let unit = unit_text(mode, &exec, &after);
    let mut steps = Vec::new();
    if mode == Mode::System {
        let commands = system_roots_commands(false);
        steps.push(format!(
            "the service user `{SERVICE_USER}` — created when the system lacks it: {}",
            commands[0].join(" ")
        ));
        steps.push(format!(
            "the roots — `{SERVICE_USER}`'s, 0700 for the data: {}",
            commands[1..]
                .iter()
                .map(|command| command.join(" "))
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    match &init {
        Some(init) => {
            steps.push(init_argv(&exec, init).join(" "));
        }
        None => steps.push(format!(
            "the Host at {} — used as it is",
            after.data_dir.display()
        )),
    }
    if mode == Mode::User {
        // The service may write its socket's directory alone besides its
        // data: it is made before the start, when it is not there.
        steps.push(format!(
            "the socket directory {} — made when absent (0700)",
            after.socket.parent().unwrap_or(Path::new("/")).display()
        ));
    }
    steps.push(format!("write {} ({})", unit_path.display(), mode.said()));
    steps.push(format!("{} daemon-reload", mode.systemctl().join(" ")));
    steps.push(format!(
        "{} enable --now {SERVICE}",
        mode.systemctl().join(" ")
    ));
    steps.push(format!(
        "wait for the listener: socket {}{}",
        after.socket.display(),
        after
            .tcp
            .map_or_else(String::new, |addr| format!(", tcp {addr}"))
    ));
    Ok(Plan {
        mode,
        exec,
        unit_path,
        unit,
        init,
        steps,
        after,
    })
}

/// The `init` of a plan as it runs: the password on its stdin — and as the
/// service user, when the layout is the system's, for `init` never runs as
/// root.
fn init_argv(exec: &Path, init: &InitCommand) -> Vec<String> {
    let mut argv = vec![exec.display().to_string(), "init".to_string()];
    match init.form {
        InitForm::User => argv.push("--user".to_string()),
        InitForm::System => argv.push("--system".to_string()),
        _ => unreachable!("a service is installed in the user's or the system's layout"),
    }
    if let Some(addr) = init.tcp {
        argv.extend(["--tcp".to_string(), addr.to_string()]);
    }
    if init.database != init::DEFAULT_DATABASE {
        argv.extend(["--database".to_string(), init.database.clone()]);
    }
    if init.subject != init::DEFAULT_SUBJECT {
        argv.extend(["--subject".to_string(), init.subject.clone()]);
    }
    if init.profile != init::DEFAULT_PROFILE {
        argv.extend(["--profile".to_string(), init.profile.clone()]);
    }
    argv.push("--password-stdin".to_string());
    if init.form == InitForm::System {
        argv.splice(
            0..0,
            [
                "runuser".to_string(),
                "-u".to_string(),
                SERVICE_USER.to_string(),
                "--".to_string(),
            ],
        );
    }
    argv
}

/// Run a command to the end; what it said when it failed.
fn run_command(argv: &[String]) -> Result<Output, ServiceError> {
    let output = Command::new(&argv[0])
        .args(&argv[1..])
        .output()
        .map_err(ServiceError::Io)?;
    if output.status.success() {
        return Ok(output);
    }
    Err(ServiceError::Command {
        argv: argv.to_vec(),
        code: output.status.code(),
        said: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// A command started with `text` on its stdin, run to the end; what it
/// said when it failed.
fn run_with_stdin(argv: &[String], text: &str) -> Result<Output, ServiceError> {
    let mut child: Child = Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(ServiceError::Io)?;
    // The stdin was asked for above.
    let mut stdin = child
        .stdin
        .take()
        .unwrap_or_else(|| unreachable!("stdin was piped"));
    // A command that ends before it reads (a refusal of its own) closed its
    // end. What it said is the answer: the write's own failure names nothing
    // the status and the stderr do not.
    let _ = stdin.write_all(text.as_bytes());
    drop(stdin);
    let output = child.wait_with_output().map_err(ServiceError::Io)?;
    if output.status.success() {
        return Ok(output);
    }
    Err(ServiceError::Command {
        argv: argv.to_vec(),
        code: output.status.code(),
        said: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// What `systemctl` answers for the unit: its word, or what it said
/// instead; nothing when systemctl itself is not there.
fn ask(systemctl: &[String], what: &str) -> String {
    let mut argv = systemctl.to_vec();
    argv.extend([what.to_string(), SERVICE.to_string()]);
    match Command::new(&argv[0]).args(&argv[1..]).output() {
        Ok(output) => {
            let text = if output.status.success() {
                &output.stdout
            } else {
                &output.stderr
            };
            String::from_utf8_lossy(text).trim().to_string()
        }
        Err(_) => String::new(),
    }
}

/// Whether a systemd user manager answers `systemctl --user`.
fn user_manager() -> Result<(), ServiceError> {
    let argv = [
        "systemctl".to_string(),
        "--user".to_string(),
        "show-environment".to_string(),
    ];
    match Command::new(&argv[0]).args(&argv[1..]).output() {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(ServiceError::NoUserManager {
            detail: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        }),
        Err(e) => Err(ServiceError::NoUserManager {
            detail: e.to_string(),
        }),
    }
}

/// Wait until the listener answers — [`READY_WITHIN`] is the time `install`
/// gives it.
fn wait_for_ready(mode: Mode, standing: &Standing) -> Result<(), ServiceError> {
    wait_for_ready_within(mode, standing, READY_WITHIN)
}

/// Wait until the listener answers, socket and TCP both as the layout has
/// them, or `within` is up.
fn wait_for_ready_within(
    mode: Mode,
    standing: &Standing,
    within: Duration,
) -> Result<(), ServiceError> {
    let by = Instant::now() + within;
    loop {
        let socket = std::os::unix::net::UnixStream::connect(&standing.socket).is_ok();
        let tcp = standing
            .tcp
            .is_none_or(|addr| TcpStream::connect(addr).is_ok());
        if socket && tcp {
            return Ok(());
        }
        if Instant::now() >= by {
            return Err(ServiceError::Host(format!(
                "the listener did not answer within {}s — `{}` says why, and \
                 `icelatte service uninstall {}` takes the unit back",
                within.as_secs(),
                mode.status_command(),
                mode.flag()
            )));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The commands that prepare the roots of the system layout, as an
/// administrator runs them by hand (`docs/reference/cli.md`, `icelatte
/// init`): the service user when the system lacks it; then the three
/// directories, the service user's — `init` runs as that user and writes the
/// configuration into the first — and 0700 for the data.
fn system_roots_commands(service_user_exists: bool) -> Vec<Vec<String>> {
    let words = |line: String| line.split_whitespace().map(str::to_string).collect();
    let (config, data, runtime) = (
        layout::SYSTEM_CONFIG_DIR,
        layout::SYSTEM_DATA_DIR,
        layout::SYSTEM_RUNTIME_DIR,
    );
    let mut commands = Vec::new();
    if !service_user_exists {
        commands.push(words(format!(
            "useradd --system --home-dir {data} --shell /usr/sbin/nologin {SERVICE_USER}"
        )));
    }
    commands.push(words(format!("mkdir -p {config} {data} {runtime}")));
    commands.push(words(format!(
        "chown {SERVICE_USER}:{SERVICE_USER} {config} {data} {runtime}"
    )));
    commands.push(words(format!("chmod 0755 {config} {runtime}")));
    commands.push(words(format!("chmod 0700 {data}")));
    commands
}

/// Whether the system has the service user.
fn service_user_exists() -> Result<bool, ServiceError> {
    Ok(Command::new("id")
        .arg("-u")
        .arg(SERVICE_USER)
        .output()
        .map_err(ServiceError::Io)?
        .status
        .success())
}

fn make_system_roots() -> Result<(), ServiceError> {
    let commands = system_roots_commands(service_user_exists()?);
    for command in &commands {
        run_command(command)?;
    }
    Ok(())
}

fn write_unit(path: &Path, text: &str) -> Result<(), ServiceError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644))?;
    Ok(())
}

/// What `print-connection` and `install` say of a standing: the connection
/// first, and how the service is kept.
fn connection_lines(standing: &Standing, mode: Mode) -> Vec<String> {
    let url = standing.connection();
    let mut lines = vec![
        format!("service        {SERVICE} — {}", mode.said()),
        format!("host           {}", standing.data_dir.display()),
        format!("config         {}", standing.config_path.display()),
        format!("socket         {}", standing.socket.display()),
    ];
    if let Some(addr) = standing.tcp {
        lines.push(format!("tcp            {addr}   STARTTLS at origin"));
        let certificate = match &standing.certificate {
            Some(certificate) if certificate.exists() => format!(
                "certificate     {}   the development certificate — bring your own with auth.tls_cert_file",
                certificate.display()
            ),
            _ => "certificate     the configuration's auth.tls_cert_file".to_string(),
        };
        lines.push(certificate);
    }
    lines.push(format!("connect        {url}"));
    if standing.tcp.is_some() {
        lines.push(format!("export ICELATTE_URL={url}"));
    }
    lines.push(format!(
        "the password   the one given to the install — `icelatte-cli set password for user {}` changes it",
        standing
            .subject
            .clone()
            .unwrap_or_else(|| init::DEFAULT_SUBJECT.to_string())
    ));
    lines.push(format!(
        "logs           {} -u {SERVICE} -f",
        mode.journalctl().join(" ")
    ));
    lines.push(format!(
        "stop | start   {} stop | start {SERVICE}",
        mode.systemctl().join(" ")
    ));
    lines.push(format!(
        "uninstall      icelatte service uninstall {} — the configuration and the data stay",
        mode.flag()
    ));
    if mode == Mode::User {
        lines.push(
            "at every boot  `loginctl enable-linger` — a user's service runs once it lingers"
                .to_string(),
        );
    }
    lines
}

fn install(command: &ServiceCommand) -> Result<String, ServiceError> {
    let Verb::Install {
        tcp,
        database,
        subject,
        profile,
        password_stdin,
        dry_run,
    } = &command.verb
    else {
        return Err(ServiceError::Usage(USAGE.to_string()));
    };
    let mode = command.mode;
    let unit_path = mode.unit_path()?;
    if unit_path.exists() {
        return Err(ServiceError::AlreadyInstalled { unit: unit_path });
    }
    let plan = plan(mode, *tcp, database, subject, profile)?;
    if *dry_run {
        let mut text = String::from("dry run — nothing is written:\n");
        for step in &plan.steps {
            text.push_str(&format!("  {step}\n"));
        }
        text.push_str("\nthen it would print:\n");
        for line in connection_lines(&plan.after, mode) {
            text.push_str(&format!("{line}\n"));
        }
        text.push_str("\nthe unit:\n");
        text.push_str(&plan.unit);
        return Ok(text);
    }
    if mode == Mode::System && !layout::running_as_root() {
        // SAFETY: `geteuid` has no preconditions.
        return Err(ServiceError::NotRoot {
            euid: unsafe { libc::geteuid() },
        });
    }
    if mode == Mode::User {
        user_manager()?;
    }
    if std::os::unix::net::UnixStream::connect(&plan.after.socket).is_ok() {
        return Err(ServiceError::HostRunning {
            socket: plan.after.socket.clone(),
        });
    }
    let password = if plan.init.is_some() {
        // As `init` takes it: one implementation reads every password.
        Some(crate::password::read(*password_stdin)?)
    } else {
        None
    };
    if mode == Mode::System {
        make_system_roots()?;
    }
    if let Some(init) = &plan.init {
        // A command of its own, never in this process: `init` says what it
        // wrote on its own stderr — shown when it fails — and never runs
        // as root (as the service user, for the system's layout).
        run_with_stdin(
            &init_argv(&plan.exec, init),
            password.as_deref().unwrap_or(""),
        )?;
    }
    // What the layout holds now — `init` may just have written it.
    let standing = Standing::read(mode)?.unwrap_or_else(|| plan.after.clone());
    if mode == Mode::User {
        // The service writes its socket's directory besides its data: made
        // here, before the manager starts the service (0700, a runtime
        // directory is the user's alone).
        let socket_dir = standing.socket.parent().unwrap_or(Path::new("/"));
        if !socket_dir.exists() {
            std::fs::create_dir_all(socket_dir)?;
            std::fs::set_permissions(socket_dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    write_unit(&plan.unit_path, &plan.unit)?;
    // From here the unit is on disk: whatever the manager says of it, the
    // message says where it is and who tells more — `uninstall` takes it back.
    let written = |e: ServiceError| ServiceError::Command {
        argv: e.argv(),
        code: e.code(),
        said: format!(
            "{} — the unit is written at {}; `{}` says why, and `icelatte service uninstall {}` takes it back",
            e.said(),
            plan.unit_path.display(),
            mode.status_command(),
            mode.flag()
        ),
    };
    let systemctl = mode.systemctl();
    let mut reload = systemctl.clone();
    reload.push("daemon-reload".to_string());
    run_command(&reload).map_err(written)?;
    let mut enable = systemctl.clone();
    enable.extend([
        "enable".to_string(),
        "--now".to_string(),
        SERVICE.to_string(),
    ]);
    run_command(&enable).map_err(written)?;
    wait_for_ready(mode, &standing)?;
    let mut lines = vec![format!("installed: {SERVICE} — {}", mode.said())];
    lines.extend(connection_lines(&standing, mode));
    Ok(lines.join("\n") + "\n")
}

impl ServiceError {
    fn command_parts(&self) -> Option<(&[String], Option<i32>, &str)> {
        match self {
            Self::Command { argv, code, said } => Some((argv, *code, said)),
            _ => None,
        }
    }

    fn argv(&self) -> Vec<String> {
        self.command_parts()
            .map_or_else(Vec::new, |(argv, _, _)| argv.to_vec())
    }

    fn code(&self) -> Option<i32> {
        self.command_parts().and_then(|(_, code, _)| code)
    }

    fn said(&self) -> String {
        self.command_parts()
            .map_or_else(String::new, |(_, _, said)| said.to_string())
    }
}

fn status(mode: Mode) -> Result<String, ServiceError> {
    let unit = mode.unit_path()?;
    let systemctl = mode.systemctl();
    let mut lines = vec![format!("service        {SERVICE} — {}", mode.said())];
    if unit.exists() {
        lines.push(format!("unit           installed: {}", unit.display()));
        lines.push(format!("enabled        {}", ask(&systemctl, "is-enabled")));
        lines.push(format!("active         {}", ask(&systemctl, "is-active")));
        lines.push(format!(
            "logs           {} -u {SERVICE} -f",
            mode.journalctl().join(" ")
        ));
    } else {
        lines.push(format!(
            "unit           not installed — `icelatte service install {}` makes one",
            mode.flag()
        ));
    }
    match Standing::read(mode)? {
        None => lines.push(format!(
            "host           no Host in the layout — `icelatte service install {}` makes one",
            mode.flag()
        )),
        Some(standing) => lines.extend(standing_lines(&standing)),
    }
    Ok(lines.join("\n") + "\n")
}

/// What `status` says of a layout's Host: where it is, what it holds, what
/// answers, how it is reached.
fn standing_lines(standing: &Standing) -> Vec<String> {
    let mut lines = vec![format!("host           {}", standing.data_dir.display())];
    lines.push(format!(
        "databases      {}",
        if standing.unreadable {
            "not this user's to read".to_string()
        } else if standing.databases.is_empty() {
            "none registered".to_string()
        } else {
            standing.databases.join(", ")
        }
    ));
    let socket = if std::os::unix::net::UnixStream::connect(&standing.socket).is_ok() {
        "answering"
    } else {
        "silent"
    };
    let tcp = standing.tcp.map_or_else(String::new, |addr| {
        format!(
            ", tcp {addr} {}",
            if TcpStream::connect(addr).is_ok() {
                "answering"
            } else {
                "silent"
            }
        )
    });
    lines.push(format!("listener       socket {socket}{tcp}"));
    lines.push(format!("connect        {}", standing.connection()));
    lines
}

fn uninstall(mode: Mode) -> Result<String, ServiceError> {
    if mode == Mode::System && !layout::running_as_root() {
        // SAFETY: `geteuid` has no preconditions.
        return Err(ServiceError::NotRoot {
            euid: unsafe { libc::geteuid() },
        });
    }
    let unit = mode.unit_path()?;
    if !unit.exists() {
        return Err(ServiceError::Usage(format!(
            "no service is installed here ({}) — nothing to uninstall",
            unit.display()
        )));
    }
    let systemctl = mode.systemctl();
    let mut disable = systemctl.clone();
    disable.extend([
        "disable".to_string(),
        "--now".to_string(),
        SERVICE.to_string(),
    ]);
    // A unit that never ran, or whose manager is gone, still goes.
    let _ = run_command(&disable);
    std::fs::remove_file(&unit)?;
    let mut reload = systemctl.clone();
    reload.push("daemon-reload".to_string());
    run_command(&reload)?;
    let mut lines = vec![format!(
        "uninstalled: {SERVICE} — the unit {} is gone",
        unit.display()
    )];
    if let Some(standing) = Standing::read(mode)? {
        lines.push(format!(
            "the Host stays: config {}, data {} — remove them by hand when nothing else uses them",
            standing.config_path.display(),
            standing.data_dir.display()
        ));
    }
    Ok(lines.join("\n") + "\n")
}

/// Run `icelatte service` and answer what it has to say.
pub fn run(command: &ServiceCommand) -> Result<String, ServiceError> {
    match &command.verb {
        Verb::Install { .. } => install(command),
        Verb::Status => status(command.mode),
        Verb::PrintConnection => match Standing::read(command.mode)? {
            Some(standing) => Ok(connection_lines(&standing, command.mode).join("\n") + "\n"),
            None => Err(ServiceError::Host(format!(
                "the layout holds no Host: `icelatte service install {}` makes one",
                command.mode.flag()
            ))),
        },
        Verb::Uninstall => uninstall(command.mode),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_string()).collect()
    }

    #[test]
    fn a_command_names_one_mode_and_one_verb() {
        let command =
            parse_args(&args(&["install", "--user", "--password-stdin"])).expect("parsed");
        assert_eq!(command.mode, Mode::User);
        assert!(matches!(command.verb, Verb::Install { dry_run: false, .. }));
        let command = parse_args(&args(&["--system", "status"])).expect("parsed");
        assert_eq!((command.mode, command.verb), (Mode::System, Verb::Status));
        let command = parse_args(&args(&[
            "install",
            "--user",
            "--tcp",
            "127.0.0.1:7432",
            "--database",
            "ops",
            "--subject",
            "operator",
            "--profile",
            "laptop",
            "--password-stdin",
            "--dry-run",
        ]))
        .expect("parsed");
        let Verb::Install {
            tcp,
            database,
            subject,
            profile,
            password_stdin,
            dry_run,
        } = command.verb
        else {
            panic!("install");
        };
        assert_eq!(tcp, Some("127.0.0.1:7432".parse().expect("an address")));
        assert_eq!(
            (database.as_str(), subject.as_str(), profile.as_str()),
            ("ops", "operator", "laptop")
        );
        assert!(password_stdin && dry_run);
        assert_eq!(
            parse_args(&args(&["install"]))
                .expect_err("no mode")
                .to_string(),
            format!(
                "say which service: `--user` (a service of this user) or `--system` (the system's)\n\n{USAGE}"
            )
        );
        for refused in [
            vec!["--user"],
            vec!["install", "--user", "--system"],
            vec!["--user", "status", "--tcp", "127.0.0.1:7432"],
            vec!["--user", "install", "--tcp"],
            vec!["--user", "install", "--tcp", "not-an-address"],
            vec!["--user", "install", "--database", "Not a key"],
            vec!["--user", "reinstall"],
            vec!["--user", "status", "--dry-run"],
            vec!["--user", "status", "status"],
        ] {
            let words: Vec<String> = refused.iter().map(|word| (*word).to_string()).collect();
            assert!(
                matches!(parse_args(&words), Err(ServiceError::Usage(_))),
                "{refused:?}"
            );
        }
        assert_eq!(
            parse_args(&args(&["--help"]))
                .expect_err("the usage")
                .to_string(),
            USAGE.to_string()
        );
        for error in [
            ServiceError::NotRoot { euid: 1000 },
            ServiceError::AlreadyInstalled {
                unit: PathBuf::from("/u/icelatte.service"),
            },
            ServiceError::Password {
                said:
                    "no tty for a password prompt (No such device or address); use --password-stdin"
                        .to_string(),
            },
            ServiceError::HostRunning {
                socket: PathBuf::from("/run/user/1000/icelatte/icelatte.sock"),
            },
            ServiceError::NoUserManager {
                detail: "Failed to connect to bus".to_string(),
            },
        ] {
            let said = error.to_string();
            assert!(
                said.contains("`--user`")
                    || said.contains("one Host per layout")
                    || said.contains("uninstall")
                    || said.contains("--password-stdin")
                    || said.contains("none is generated")
                    || said.contains("`icelatte serve`"),
                "{said}"
            );
            // One sentence, on one line: a continuation of the source is
            // not part of what is said.
            assert!(!said.contains('\\') && !said.contains('\n'), "{said:?}");
        }
    }

    #[test]
    fn the_unit_is_hardened_and_names_the_host() {
        let standing = Standing {
            config_path: PathBuf::from("/home/me/.config/icelatte/config.toml"),
            data_dir: PathBuf::from("/home/me/.local/share/icelatte"),
            socket: PathBuf::from("/run/user/1000/icelatte/icelatte.sock"),
            tcp: None,
            certificate: None,
            databases: vec!["demo".to_string()],
            subject: Some("admin".to_string()),
            unreadable: false,
        };
        let user = unit_text(
            Mode::User,
            Path::new("/home/me/.local/bin/icelatte"),
            &standing,
        );
        // The whole unit: every line is a decision of T-430.
        assert_eq!(
            user,
            "[Unit]
Description=IcelatteDB — the Host that serves every registered database

[Service]
Type=simple
ExecStart=/home/me/.local/bin/icelatte serve
Environment=ICELATTE_CONFIG=/home/me/.config/icelatte/config.toml
ReadWritePaths=/home/me/.local/share/icelatte /run/user/1000/icelatte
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
"
        );
        let system = unit_text(Mode::System, Path::new("/usr/bin/icelatte"), &standing);
        assert!(
            system.starts_with(
                "[Unit]
Description=IcelatteDB — the Host that serves every registered database
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=icelatte
Group=icelatte
ExecStart=/usr/bin/icelatte serve
Environment=ICELATTE_CONFIG=/home/me/.config/icelatte/config.toml
StateDirectory=icelatte
RuntimeDirectory=icelatte
Restart=on-failure
"
            ),
            "{system}"
        );
        assert!(system.contains("\nProtectHome=yes\n"), "{system}");
        // The system's service is bounded to no capability; a user's unit
        // names no capability set — a user manager cannot drop one.
        assert!(
            system.contains("\nCapabilityBoundingSet=\n")
                && system.contains("\nAmbientCapabilities=\n"),
            "{system}"
        );
        // … and no option that removes one from the bounding set — by
        // itself (`CapabilityBoundingSet=`) or by what it implies.
        for implied in [
            "PrivateDevices=yes",
            "ProtectKernelModules=yes",
            "ProtectKernelLogs=yes",
            "ProtectClock=yes",
            "CapabilityBoundingSet=",
            "AmbientCapabilities=",
        ] {
            assert!(system.lines().any(|l| l == implied), "{implied}: {system}");
            assert!(
                !user.contains(implied),
                "{implied} in a user's unit: {user}"
            );
        }
        // The configuration is read to the service, never written by it
        // (DEC-63).
        assert!(!system.contains("ConfigurationDirectory="), "{system}");
        assert!(
            system.contains("\nWantedBy=multi-user.target\n"),
            "{system}"
        );
        for text in [&user, &system] {
            let service = text
                .split("\n[Service]\n")
                .nth(1)
                .and_then(|rest| rest.split("\n\n[Install]").next())
                .unwrap_or_else(|| panic!("a [Service] section: {text}"));
            for line in [
                "TimeoutStopSec=30s",
                "KillSignal=SIGTERM",
                "NoNewPrivileges=true",
                "ProtectSystem=strict",
                "PrivateTmp=yes",
                "RestrictNamespaces=yes",
                "MemoryDenyWriteExecute=yes",
                "SystemCallArchitectures=native",
                "UMask=0077",
                "StandardOutput=journal",
                "StandardError=journal",
            ] {
                assert!(
                    service.lines().any(|l| l == line),
                    "{line} is not a line of its own: {text}"
                );
            }
            // No placeholder of the manager's: the layout is the installer's.
            assert!(!text.contains('%'), "{text}");
        }
        // A user's service runs as the user; the system's as the service
        // user, over the directories the manager makes.
        assert!(!user.contains("User="), "{user}");
        assert!(!user.contains("RuntimeDirectory="), "{user}");
        assert!(!system.contains("ReadWritePaths="), "{system}");

        // A path with a space in it is one word of the unit, quoted.
        let spaced = Standing {
            config_path: PathBuf::from("/home/me/My Hosts/config.toml"),
            data_dir: PathBuf::from("/home/me/My Hosts/data"),
            socket: PathBuf::from("/run/user/1000/icelatte/icelatte.sock"),
            ..standing
        };
        let quoted = unit_text(Mode::User, Path::new("/opt/icelatte db/icelatte"), &spaced);
        assert!(
            quoted.contains("ExecStart=\"/opt/icelatte db/icelatte\" serve\n")
                && quoted
                    .contains("Environment=ICELATTE_CONFIG=\"/home/me/My Hosts/config.toml\"\n")
                && quoted.contains(
                    "ReadWritePaths=\"/home/me/My Hosts/data\" /run/user/1000/icelatte\n"
                ),
            "{quoted}"
        );
        // A quote and a backslash inside are written C-style.
        assert_eq!(word(Path::new(r#"/a "b"/c\d"#)), r#""/a \"b\"/c\\d""#);
    }

    #[test]
    fn the_connection_string_follows_the_listener() {
        let standing = Standing {
            config_path: PathBuf::from("/etc/icelatte/config.toml"),
            data_dir: PathBuf::from("/var/lib/icelatte"),
            socket: PathBuf::from("/run/icelatte/icelatte.sock"),
            tcp: None,
            certificate: None,
            databases: vec!["demo".to_string()],
            subject: Some("admin".to_string()),
            unreadable: false,
        };
        assert_eq!(
            standing.connection(),
            "icelatte://admin@/demo?host=/run/icelatte/icelatte.sock"
        );
        let standing = Standing {
            tcp: Some("127.0.0.1:7432".parse().expect("an address")),
            certificate: Some(PathBuf::from("/nowhere/server-cert.pem")),
            ..standing
        };
        assert_eq!(
            standing.connection(),
            "icelatte://admin@127.0.0.1:7432/demo?tls=require",
            "a certificate that is not there is not named"
        );
        let lines = connection_lines(&standing, Mode::User).join("\n");
        assert!(
            lines.contains("export ICELATTE_URL=icelatte://admin@127.0.0.1:7432/demo?tls=require"),
            "{lines}"
        );

        // The certificate `init` wrote is its own authority: the documented
        // form, against it.
        let scratch = icelatte_tests::scratch::Scratch::made("t430-url");
        let data = scratch.path().join("my host");
        std::fs::create_dir_all(data.join("tls")).expect("the tls directory");
        let certificate = data.join(init::TLS_CERT_FILE);
        std::fs::write(&certificate, "a certificate").expect("the certificate");
        let development = Standing {
            data_dir: data.clone(),
            certificate: Some(certificate.clone()),
            ..standing.clone()
        };
        assert_eq!(
            development.connection(),
            format!(
                "icelatte://admin@127.0.0.1:7432/demo?tls=verify_full&tls_ca={}",
                encoded(&certificate)
            )
        );
        // A `/` is a path's own; a space, a `%` and what splits a string
        // are escapes.
        let path = encoded(&certificate);
        assert!(
            path.starts_with("/tmp/icelatte-t430-url-")
                && path.ends_with("/my%20host/tls/server-cert.pem"),
            "{path}"
        );
        assert_eq!(
            encoded(Path::new("/a/b%20c@d:e?f#g&h=i[j]")),
            "/a/b%2520c%40d%3Ae%3Ff%23g%26h%3Di%5Bj%5D"
        );
        assert_eq!(encoded(Path::new("/home/é/cø")), "/home/%C3%A9/c%C3%B8");
        // The development certificate's place, and nothing in it: no
        // authority to name either.
        let elsewhere = icelatte_tests::scratch::Scratch::made("t430-url-absent");
        let missing = Standing {
            data_dir: elsewhere.path().to_path_buf(),
            certificate: Some(elsewhere.path().join(init::TLS_CERT_FILE)),
            ..standing.clone()
        };
        assert_eq!(
            missing.connection(),
            "icelatte://admin@127.0.0.1:7432/demo?tls=require"
        );
        // A certificate of the administrator's own, beside the development
        // certificate's place: an authority the configuration does not name.
        std::fs::write(data.join("tls/own-cert.pem"), "a certificate").expect("the certificate");
        let own = Standing {
            data_dir: data.clone(),
            certificate: Some(data.join("tls/own-cert.pem")),
            ..standing.clone()
        };
        assert_eq!(
            own.connection(),
            "icelatte://admin@127.0.0.1:7432/demo?tls=require"
        );
        let socket = Standing {
            socket: PathBuf::from("/run/user/1000/my sockets/icelatte.sock"),
            certificate: None,
            tcp: None,
            ..standing
        };
        assert_eq!(
            socket.connection(),
            "icelatte://admin@/demo?host=/run/user/1000/my%20sockets/icelatte.sock"
        );
        assert!(
            lines.contains("uninstall      icelatte service uninstall --user"),
            "{lines}"
        );
        assert!(
            !lines.contains("password="),
            "no password is ever printed: {lines}"
        );
    }

    /// A TCP port that is this test's for its whole run. The system hands it
    /// out and from then on nothing else may take it: reserved — bound and
    /// not listening, so every connection is refused — until
    /// [`ReservedTcp::listen`]. (A port merely asked for and released is
    /// nobody's for an instant: the binary's tests run in parallel, and a
    /// neighbor's listener lands on it.)
    struct ReservedTcp {
        fd: libc::c_int,
        addr: SocketAddr,
    }

    impl ReservedTcp {
        fn bind() -> Self {
            // SAFETY: one socket is made below and closed on every path that
            // leaves without it; each pointer is to a `sockaddr_in` of this
            // function, alive through its call, given with its size.
            unsafe {
                let failed = |what: &str| {
                    let said = std::io::Error::last_os_error();
                    panic!("{what}: {said}");
                };
                let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
                if fd < 0 {
                    failed("a socket");
                }
                let asked = libc::sockaddr_in {
                    sin_family: libc::AF_INET as libc::sa_family_t,
                    sin_port: 0,
                    sin_addr: libc::in_addr {
                        s_addr: u32::from_ne_bytes([127, 0, 0, 1]),
                    },
                    sin_zero: [0; 8],
                };
                let mut size = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
                if libc::bind(fd, (&asked as *const libc::sockaddr_in).cast(), size) != 0 {
                    libc::close(fd);
                    failed("bind");
                }
                let mut got = asked;
                if libc::getsockname(fd, (&mut got as *mut libc::sockaddr_in).cast(), &mut size)
                    != 0
                {
                    libc::close(fd);
                    failed("getsockname");
                }
                Self {
                    fd,
                    addr: SocketAddr::from((
                        std::net::Ipv4Addr::LOCALHOST,
                        u16::from_be(got.sin_port),
                    )),
                }
            }
        }

        /// From here every connection to the port is answered.
        fn listen(&self) {
            // SAFETY: `fd` is this test's open socket.
            let refused = unsafe { libc::listen(self.fd, 8) };
            let said = std::io::Error::last_os_error();
            assert_eq!(refused, 0, "listen: {said}");
        }
    }

    impl Drop for ReservedTcp {
        fn drop(&mut self) {
            // SAFETY: `fd` is this test's open socket, closed here once.
            unsafe { libc::close(self.fd) };
        }
    }

    #[test]
    fn a_reserved_port_is_the_test_s_alone() {
        // Reserved: refused to a client, and untakeable by a listener.
        let tcp = ReservedTcp::bind();
        assert_eq!(tcp.addr.ip(), std::net::Ipv4Addr::LOCALHOST);
        assert!(TcpStream::connect(tcp.addr).is_err(), "nothing answers yet");
        for asked in [
            tcp.addr,
            SocketAddr::from((std::net::Ipv4Addr::UNSPECIFIED, tcp.addr.port())),
        ] {
            let taken = std::net::TcpListener::bind(asked)
                .expect_err("the port is this test's")
                .kind();
            assert_eq!(taken, std::io::ErrorKind::AddrInUse, "{asked}");
        }
        // Listening: answered.
        tcp.listen();
        assert!(TcpStream::connect(tcp.addr).is_ok(), "it answers");
    }

    #[test]
    fn status_says_what_answers_on_each_listener() {
        let scratch = icelatte_tests::scratch::Scratch::made("t430-listener");
        let dir = scratch.path().join("run/icelatte");
        std::fs::create_dir_all(&dir).expect("the socket's directory");
        // This test's port, reserved: nobody answers on it until it listens.
        let tcp = ReservedTcp::bind();
        let addr = tcp.addr;
        let standing = Standing {
            config_path: scratch.path().join("config.toml"),
            data_dir: scratch.path().join("data"),
            socket: dir.join("icelatte.sock"),
            tcp: Some(addr),
            certificate: None,
            databases: vec!["demo".to_string()],
            subject: Some("admin".to_string()),
            unreadable: false,
        };
        // Nobody on either: silent, both named.
        assert_eq!(
            standing_lines(&standing)[2],
            format!("listener       socket silent, tcp {addr} silent")
        );
        // The socket answers, TCP does not.
        let on_socket =
            std::os::unix::net::UnixListener::bind(&standing.socket).expect("the socket");
        assert_eq!(
            standing_lines(&standing)[2],
            format!("listener       socket answering, tcp {addr} silent")
        );
        // Both.
        tcp.listen();
        assert_eq!(
            standing_lines(&standing)[2],
            format!("listener       socket answering, tcp {addr} answering")
        );
        // The socket gone (its file outlives the listener), TCP alone.
        drop(on_socket);
        std::fs::remove_file(&standing.socket).expect("the socket's file");
        assert_eq!(
            standing_lines(&standing)[2],
            format!("listener       socket silent, tcp {addr} answering")
        );
    }

    #[test]
    fn a_data_directory_not_this_user_s_to_read_is_said_not_guessed() {
        let scratch = icelatte_tests::scratch::Scratch::made("t430-locked");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&data).expect("the data directory");
        let text = crate::config::autodetect::autodetect(&crate::config::autodetect::HostSpecs {
            cpu_cores: 4,
            ram_gib: 8,
            disk_class: crate::config::autodetect::DiskClass::SataSsd,
        })
        .expect("a configuration");
        let mut config: HostConfig = parse_config(&text).expect("it reads back");
        config.host.data_dir = "data".to_string();
        config.network.listen_uds = "/run/icelatte/icelatte.sock".to_string();
        config.network.listen_tcp = String::new();
        config.auth.verifier_path = "data/secrets.toml".to_string();
        config.auth.tls_cert_file = String::new();
        let file = scratch.path().join("config.toml");
        std::fs::write(&file, config.to_toml().expect("the TOML")).expect("the file");

        // Readable, and empty: no Host, nothing registered.
        let standing = Standing::read_at(&file)
            .expect("read")
            .unwrap_or_else(|| panic!("a configuration is there"));
        assert!(!standing.unreadable);
        assert_eq!(
            standing_lines(&standing),
            [
                format!("host           {}", data.display()),
                "databases      none registered".to_string(),
                "listener       socket silent".to_string(),
                "connect        icelatte://admin@/demo?host=/run/icelatte/icelatte.sock"
                    .to_string(),
            ]
        );

        // Not this user's to read (the system layout's data is the service
        // user's alone): said — never taken for a layout without a Host.
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o000)).expect("it closes");
        let standing = Standing::read_at(&file)
            .expect("a closed directory is not an error")
            .unwrap_or_else(|| panic!("a configuration is there"));
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o700))
            .expect("it opens again");
        assert!(standing.unreadable);
        assert!(standing.databases.is_empty() && standing.subject.is_none());
        assert_eq!(
            standing_lines(&standing),
            [
                format!("host           {}", data.display()),
                "databases      not this user's to read".to_string(),
                "listener       socket silent".to_string(),
                "connect        icelatte://admin@/demo?host=/run/icelatte/icelatte.sock"
                    .to_string(),
            ]
        );
    }

    #[test]
    fn the_roots_of_the_system_layout_are_the_administrator_s_own_commands() {
        // As `docs/reference/cli.md` lists them for `icelatte init`: the
        // user when the system lacks it, the three directories to it.
        let lines = |text: &str| {
            text.lines()
                .map(|line| {
                    line.split_whitespace()
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
        let with = system_roots_commands(true);
        let without = system_roots_commands(false);
        assert_eq!(without[1..], with);
        assert_eq!(
            without[0],
            [
                "useradd".to_string(),
                "--system".to_string(),
                "--home-dir".to_string(),
                "/var/lib/icelatte".to_string(),
                "--shell".to_string(),
                "/usr/sbin/nologin".to_string(),
                "icelatte".to_string(),
            ]
        );
        assert_eq!(
            with,
            lines(
                "mkdir -p /etc/icelatte /var/lib/icelatte /run/icelatte\n\
                 chown icelatte:icelatte /etc/icelatte /var/lib/icelatte /run/icelatte\n\
                 chmod 0755 /etc/icelatte /run/icelatte\n\
                 chmod 0700 /var/lib/icelatte",
            )
        );
    }

    #[test]
    fn the_listener_is_waited_for_within_a_bound() {
        let scratch = icelatte_tests::scratch::Scratch::made("t430-ready");
        let dir = scratch.path().join("run/icelatte");
        std::fs::create_dir_all(&dir).expect("the socket's directory");
        let socket = dir.join("icelatte.sock");
        // This test's port, reserved: nobody answers on it until it listens.
        let tcp = ReservedTcp::bind();
        let standing = Standing {
            config_path: scratch.path().join("config.toml"),
            data_dir: scratch.path().join("data"),
            socket: socket.clone(),
            tcp: Some(tcp.addr),
            certificate: None,
            databases: vec!["demo".to_string()],
            subject: None,
            unreadable: false,
        };
        // Nobody answers: said within the bound, with who tells more.
        let started = Instant::now();
        let said = wait_for_ready_within(Mode::System, &standing, Duration::from_millis(300))
            .expect_err("nothing answers")
            .to_string();
        assert!(
            said.contains(
                "the listener did not answer within 0s — `systemctl status icelatte.service` says why"
            ) && said.contains("`icelatte service uninstall --system` takes the unit back"),
            "{said}"
        );
        assert!(
            started.elapsed() >= Duration::from_millis(300)
                && started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        // The socket alone is not enough while the layout has TCP too.
        let on_socket = std::os::unix::net::UnixListener::bind(&socket).expect("the socket");
        assert!(wait_for_ready_within(Mode::User, &standing, Duration::from_millis(300)).is_err());
        // Both: answered at once.
        tcp.listen();
        wait_for_ready_within(Mode::User, &standing, Duration::from_secs(30)).expect("both answer");
        // The socket gone (its file outlives the listener): TCP alone is not
        // enough either.
        drop(on_socket);
        std::fs::remove_file(&socket).expect("the socket's file");
        assert!(wait_for_ready_within(Mode::User, &standing, Duration::from_millis(300)).is_err());
        // A layout with a socket alone needs the socket alone.
        let _on_socket = std::os::unix::net::UnixListener::bind(&socket).expect("the socket");
        let socket_only = Standing {
            tcp: None,
            ..standing
        };
        wait_for_ready_within(Mode::User, &socket_only, Duration::from_secs(30))
            .expect("the socket answers");
    }

    #[test]
    fn a_command_s_failure_is_what_it_said() {
        // What a command said when it failed is the message — its status
        // and its stderr — and nothing of it is lost when it succeeds.
        let sh = |script: &str, stdin: &str| {
            run_with_stdin(
                &["sh".to_string(), "-c".to_string(), script.to_string()],
                stdin,
            )
        };
        let said = sh("echo out; echo refused >&2; exit 3", "")
            .expect_err("it failed")
            .to_string();
        assert_eq!(
            said,
            "`sh -c echo out; echo refused >&2; exit 3` failed (exit 3): refused"
        );
        let ok = sh("cat", "a password\n").expect("it ran");
        // Without a stdin, the same.
        let said = run_command(&[
            "sh".to_string(),
            "-c".to_string(),
            "echo out; echo refused >&2; exit 3".to_string(),
        ])
        .expect_err("it failed")
        .to_string();
        assert_eq!(
            said,
            "`sh -c echo out; echo refused >&2; exit 3` failed (exit 3): refused"
        );
        assert!(
            run_command(&["sh".to_string(), "-c".to_string(), "echo fine".to_string()])
                .expect("it ran")
                .status
                .success()
        );
        assert_eq!(String::from_utf8_lossy(&ok.stdout), "a password\n");
        // A command that ends before it reads (a refusal of its own) closed
        // its end: what it said is the answer, not the broken pipe.
        let said = sh("echo no host >&2; exit 1", "a password\n")
            .expect_err("it refused")
            .to_string();
        assert!(said.ends_with("failed (exit 1): no host"), "{said}");
        // Not there at all.
        let said = run_command(&["icelatte-no-such-command".to_string()])
            .expect_err("no such command")
            .to_string();
        assert!(said.starts_with("i/o: "), "{said}");
    }

    #[test]
    fn the_unit_is_written_as_the_manager_reads_it() {
        let scratch = icelatte_tests::scratch::Scratch::made("t430-write");
        let unit = scratch.path().join("deep/systemd/user/icelatte.service");
        write_unit(&unit, "[Service]\nType=simple\n").expect("written");
        assert_eq!(
            std::fs::read_to_string(&unit).expect("read"),
            "[Service]\nType=simple\n"
        );
        assert_eq!(
            std::fs::metadata(&unit)
                .expect("the file")
                .permissions()
                .mode()
                & 0o777,
            0o644,
            "readable by the manager, whoever runs it"
        );
    }

    #[test]
    fn the_first_subject_is_the_first_by_name() {
        let scratch = icelatte_tests::scratch::Scratch::made("t430-subjects");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&data).expect("the data directory");
        let text = crate::config::autodetect::autodetect(&crate::config::autodetect::HostSpecs {
            cpu_cores: 4,
            ram_gib: 8,
            disk_class: crate::config::autodetect::DiskClass::SataSsd,
        })
        .expect("a configuration");
        let mut config: HostConfig = parse_config(&text).expect("it reads back");
        config.host.data_dir = "data".to_string();
        config.network.listen_uds = "/run/user/1000/icelatte/icelatte.sock".to_string();
        config.network.listen_tcp = String::new();
        config.auth.verifier_path = "secrets.toml".to_string();
        config.auth.tls_cert_file = String::new();
        let file = scratch.path().join("config.toml");
        std::fs::write(&file, config.to_toml().expect("the TOML")).expect("the file");
        // The verifier file beside the configuration: a data directory with
        // content and no registry is not a Host's.
        let secrets_path = scratch.path().join("secrets.toml");
        let mut secrets = SecretsFile::load_or_empty(&secrets_path).expect("none yet");
        for (name, salt) in [("zoe", 1u8), ("adam", 2u8), ("mid", 3u8)] {
            secrets
                .set_password(name, "a password", &[salt; 16])
                .expect("a subject");
        }
        secrets.save(&secrets_path).expect("saved");
        let standing = Standing::read_at(&file)
            .expect("read")
            .unwrap_or_else(|| panic!("a configuration is there"));
        assert_eq!(
            standing.subject.as_deref(),
            Some("adam"),
            "by name, as `names` sorts"
        );
        let two = Standing {
            databases: vec!["ops".to_string(), "demo".to_string()],
            subject: None,
            ..standing
        };
        assert_eq!(
            two.connection(),
            "icelatte://admin@/ops?host=/run/user/1000/icelatte/icelatte.sock",
            "the first of the layout's databases"
        );
        assert_eq!(
            standing_lines(&two)[1],
            "databases      ops, demo",
            "and `status` names every one"
        );
    }

    #[test]
    fn what_install_prints_of_a_standing_is_the_connection_and_how_it_is_kept() {
        let standing = Standing {
            config_path: PathBuf::from("/home/me/.config/icelatte/config.toml"),
            data_dir: PathBuf::from("/home/me/.local/share/icelatte"),
            socket: PathBuf::from("/run/user/1000/icelatte/icelatte.sock"),
            tcp: None,
            certificate: None,
            databases: vec!["demo".to_string()],
            subject: Some("admin".to_string()),
            unreadable: false,
        };
        assert_eq!(
            connection_lines(&standing, Mode::User),
            [
                "service        icelatte.service — a service of this user (`systemctl --user`)",
                "host           /home/me/.local/share/icelatte",
                "config         /home/me/.config/icelatte/config.toml",
                "socket         /run/user/1000/icelatte/icelatte.sock",
                "connect        icelatte://admin@/demo?host=/run/user/1000/icelatte/icelatte.sock",
                "the password   the one given to the install — `icelatte-cli set password for user admin` changes it",
                "logs           journalctl --user -u icelatte.service -f",
                "stop | start   systemctl --user stop | start icelatte.service",
                "uninstall      icelatte service uninstall --user — the configuration and the data stay",
                "at every boot  `loginctl enable-linger` — a user's service runs once it lingers",
            ]
        );
        let standing = Standing {
            config_path: PathBuf::from("/etc/icelatte/config.toml"),
            data_dir: PathBuf::from("/var/lib/icelatte"),
            socket: PathBuf::from("/run/icelatte/icelatte.sock"),
            tcp: Some("127.0.0.1:7432".parse().expect("an address")),
            certificate: Some(PathBuf::from("/nowhere/server-cert.pem")),
            subject: None,
            ..standing
        };
        assert_eq!(
            connection_lines(&standing, Mode::System),
            [
                "service        icelatte.service — the system's service (the user `icelatte`)",
                "host           /var/lib/icelatte",
                "config         /etc/icelatte/config.toml",
                "socket         /run/icelatte/icelatte.sock",
                "tcp            127.0.0.1:7432   STARTTLS at origin",
                "certificate     the configuration's auth.tls_cert_file",
                "connect        icelatte://admin@127.0.0.1:7432/demo?tls=require",
                "export ICELATTE_URL=icelatte://admin@127.0.0.1:7432/demo?tls=require",
                "the password   the one given to the install — `icelatte-cli set password for user admin` changes it",
                "logs           journalctl -u icelatte.service -f",
                "stop | start   systemctl stop | start icelatte.service",
                "uninstall      icelatte service uninstall --system — the configuration and the data stay",
            ]
        );
    }

    #[test]
    fn the_plan_runs_init_only_where_no_host_stands() {
        let addr: SocketAddr = "127.0.0.1:7432".parse().expect("an address");
        let system = plan_with(
            Mode::System,
            Some(addr),
            init::DEFAULT_DATABASE,
            init::DEFAULT_SUBJECT,
            init::DEFAULT_PROFILE,
            None,
        )
        .expect("a plan");
        let steps = system.steps.join(" | ");
        assert_eq!(
            system.unit_path,
            PathBuf::from("/etc/systemd/system").join(SERVICE)
        );
        assert_eq!(system.steps.len(), 7, "{steps}");
        assert!(
            steps.starts_with(
                "the service user `icelatte` — created when the system lacks it: useradd --system --home-dir /var/lib/icelatte --shell /usr/sbin/nologin icelatte | the roots — `icelatte`'s, 0700 for the data: mkdir -p /etc/icelatte /var/lib/icelatte /run/icelatte; chown icelatte:icelatte /etc/icelatte /var/lib/icelatte /run/icelatte; chmod 0755 /etc/icelatte /run/icelatte; chmod 0700 /var/lib/icelatte | runuser -u icelatte -- ",
            ) && steps.contains(
                " init --system --tcp 127.0.0.1:7432 --password-stdin | write /etc/systemd/system/icelatte.service (the system's service (the user `icelatte`)) | systemctl daemon-reload | systemctl enable --now icelatte.service | wait for the listener: socket /run/icelatte/icelatte.sock, tcp 127.0.0.1:7432",
            ),
            "{steps}"
        );
        assert!(system.init.is_some());
        let user = plan_with(Mode::User, None, "ops", "operator", "laptop", None).expect("a plan");
        let steps = user.steps.join(" | ");
        assert!(
            user.unit_path.ends_with("systemd/user/icelatte.service"),
            "{}",
            user.unit_path.display()
        );
        assert_eq!(user.steps.len(), 6, "{steps}");
        assert!(
            user.steps[1].starts_with("the socket directory ")
                && user.steps[1].ends_with("/icelatte — made when absent (0700)"),
            "{steps}"
        );
        assert!(
            user.steps[0].ends_with(
                " init --user --database ops --subject operator --profile laptop --password-stdin"
            ) && user.steps[0].contains("icelatte"),
            "{steps}"
        );
        assert!(
            steps.contains(
                "systemctl --user daemon-reload | systemctl --user enable --now icelatte.service"
            ),
            "{steps}"
        );
        assert_eq!(user.after.databases, ["ops"], "{steps}");
        assert_eq!(user.after.tcp, None);
        assert!(user.unit.contains("WantedBy=default.target"));

        // A layout with a Host: named, served as it is, no init — and its
        // own configuration goes into the unit.
        let standing = Standing {
            config_path: PathBuf::from("/home/me/.config/icelatte/config.toml"),
            data_dir: PathBuf::from("/home/me/.local/share/icelatte"),
            socket: PathBuf::from("/run/user/1000/icelatte/icelatte.sock"),
            tcp: None,
            certificate: None,
            databases: vec!["demo".to_string()],
            subject: Some("admin".to_string()),
            unreadable: false,
        };
        let kept = plan_with(
            Mode::User,
            Some(addr),
            "ignored",
            "ignored",
            "ignored",
            Some(standing.clone()),
        )
        .expect("a plan");
        assert!(kept.init.is_none());
        assert_eq!(
            kept.steps[0],
            "the Host at /home/me/.local/share/icelatte — used as it is"
        );
        assert_eq!(
            kept.after.databases,
            ["demo"],
            "the standing's, not the flags'"
        );
        assert_eq!(kept.steps.len(), 6, "{:?}", kept.steps);
        assert_eq!(kept.unit, unit_text(Mode::User, &kept.exec, &standing));
        assert!(
            kept.unit
                .contains("Environment=ICELATTE_CONFIG=/home/me/.config/icelatte/config.toml\n")
        );

        // The init of a plan, as it runs: the password on stdin, and as the
        // service user for the system's layout.
        let system =
            plan_with(Mode::System, Some(addr), "ops", "operator", "laptop", None).expect("a plan");
        assert_eq!(
            init_argv(
                &system.exec,
                system.init.as_ref().unwrap_or_else(|| unreachable!("init"))
            ),
            [
                "runuser".to_string(),
                "-u".to_string(),
                "icelatte".to_string(),
                "--".to_string(),
                system.exec.display().to_string(),
                "init".to_string(),
                "--system".to_string(),
                "--tcp".to_string(),
                "127.0.0.1:7432".to_string(),
                "--database".to_string(),
                "ops".to_string(),
                "--subject".to_string(),
                "operator".to_string(),
                "--profile".to_string(),
                "laptop".to_string(),
                "--password-stdin".to_string(),
            ]
        );
        assert_eq!(
            system.steps[2],
            init_argv(
                &system.exec,
                system.init.as_ref().unwrap_or_else(|| unreachable!("init"))
            )
            .join(" ")
        );

        // A file that is not there is no Host: `None`, not an error.
        let scratch = icelatte_tests::scratch::Scratch::made("t430-plan");
        assert!(
            Standing::read_at(&scratch.path().join("nowhere.toml"))
                .expect("none")
                .is_none()
        );
    }
}
