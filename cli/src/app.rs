//! The CLI's verbs (SPEC-02 §12.16): global flags first, then one command.
//!
//! A database is addressed by KEY under a Host directory (`--host <dir>
//! --db <key>`; ARCHITECTURE §4). The host config is explicit — a profile or
//! a file — because every kernel tunable comes from it (SPEC-03 §9.13) and a
//! default profile would be a silent default.

use crate::command::Mode;
use icelatte::config::HostConfig;
use icelatte::host::Host;
use icelatte::kernel_options::{kernel_options, monotonic_clock};
use icelatte_cli::args::Args;
use icelatte_cli::output::{Dual, Format, FormatError, Out};
use icelatte_cli::sentence::{self, Line, Lives};
use icelatte_storage::manifest::{self, ManifestError};
use icelatte_tx::KernelError;
use serde_json::Value;
use std::fmt;
use std::path::{Path, PathBuf};

pub const USAGE: &str = "\
icelatte-cli — drives an IcelatteDB database (network client or embedded)

USAGE:
    icelatte-cli [GLOBAL] <sentence>                  one command, one process
    icelatte-cli [GLOBAL] script <file> | script -    many commands, one session
    icelatte-cli [GLOBAL] shell                       interactive session

A command is a sentence: a verb and its slots, every slot introduced by a word, in a fixed
order; a value is one token, a string in single quotes, a node by its address — a UUID,
@alias, /path, ./… — and the comma is the one separator. `help <command>` prints a sentence
with its slots, an address, a value and one example.

WRITES                                    READS AND WATCHES
    create node <name> of type <type>        snapshot [in graph <graph>] [under <address>]
        [under <address>] [in graph <graph>]        [at epoch <lsn>]
        [with alias <alias>]                   read node <address>
        [with reference <uuid>]                blockers of <address>
        [set <scalar> <value> {, …}]           history of <address> [from <lsn>] [to <lsn>]
    set node <address> <scalar> <value> {, …} cursor of column <attr> [of type <type>] …
    delete node <address> [with cascade]      cursor of key type <key_type> [showing <attr> {, …}] …
    rename node <address> to <name>           watch [since <lsn>] [kinds <kind> {, …}] [under <address>]
    move node <address> under <address>
    alias <alias> <address> · alias <alias> none
    link <address> to <address> as <kind>    RIGHTS AND TIME
        [with aux <n>] [with guard <sigma>, <tau>]        grant <role> to <subject> on <target>
        [with lag <ms>] [with predicate <key>]            revoke <role> from <subject> on <target>
    unlink edge <edge_id>                     advance time to <µs>
    append cells to <address> <vector>
        [for keys ( <k> {, <k>} )] values ( <value> {, <value>} )
    append rows to <address> in <set> rows ( <row> {, <row>} )
    fire <transition> on <address> [as human | agent] [with <payload>]

SCHEMA                                   OPS
    plan schema <file> [with explain]        checkpoint · reindex · status
        [in compact | verbose]               verify — on the Host: it opens the database's files
    apply schema <file>
    reconcile schema <spec> [with apply]
    advise schema · dump schema
    install bundle <name> · list bundles

DATABASES — on the Host, or the shell over the wire      SUBJECTS AND AUDIT — on the Host
    create database <key> · list databases               create user <name>
    drop database <key> · status of database <key>       set password for user <name>
    export database <key> to <dir>                       drop user <name> [of database <key>]
    import database <key> from <dir>                     list users
    rebuild database <key> from snapshot [with confirm]  export audit from <file> {, <file>} to <file>
                                                        verify audit <file>

SCRIPT / SHELL (one process = one session)
    context [<key> [<value>]] · begin txn | commit txn | rollback txn
    open cursor … · fetch cursor <cursor_id> [rows <n>] [bytes <n>] · close cursor <cursor_id>
    watch … subscribes and stays open · end watch <watch_id> · list watches    (shell)
    help [<command>] · exit | quit                                           (shell)
    .help · .format [text|json] · .watches · .quit | .exit                   (shell)
    .timing on|off · .headers on|off · .theme [plain|color]                  (shell)
    on a terminal: arrows and Ctrl keys edit the line, history is kept across sessions,
    Tab completes a verb, its introducers, a choice's word and a value's key out of the
    catalog, a line ending in \\ continues

GLOBAL:
    --dir <dir>         the Host's data directory, instead of the one the configuration
                        names (host.data_dir); --host is its older name
    --db <key>          the database to act on
    --profile <name>    a shipped config profile: dev | laptop | server | analytics
    --config <file>     a host config file
    --format <f>        text (default) | json — JSON Lines, one object per record
    --no-color          plain text on a terminal too (what NO_COLOR in the environment asks)
    --subject <name>    the author named in ACTION records (default: host): a label, not a login
    --secrets <file>    the secrets file (default: the config's auth.verifier_path)
    --password-stdin    with `create user <name>` and `set password for user <name>`: the
                        password is read from standard input, once, instead of typed twice
    --connect \"<s>\"     the client mode: the connection string
                        icelatte://[user@][host][:port][/database][?key=value…] or
                        key=value words; ICELATTE_URL when the flag is absent. A password
                        in the string is refused: a prompt, ICELATTE_PASSWORD, a password
                        file. A TCP host has its tls said — disable, require, verify_ca,
                        verify_full — or the string is refused: there is no default
    --password-file <f> file holding the client-mode SCRAM password (or ICELATTE_PASSWORD_FILE)
    --help              this text

THE CONFIGURATION AND THE DATA. Every command that creates or opens a database —
and every command of the subjects, `create user`, `set password for user` and
`drop user`, which is audited — needs a host config; the config
names the data directory (host.data_dir), and --dir overrides it. The config is
found by the search order, the first found taken: --config <file>, then
ICELATTE_CONFIG, then /etc/icelatte/config.toml, then
~/.config/icelatte/config.toml. A relative path in a config file is relative
to the directory of that file. `icelatte init` writes a config and everything
a Host needs: `icelatte init` (system: /etc/icelatte, /var/lib/icelatte,
/run/icelatte), `--user` (under ~/.config, ~/.local/share), or `--dir <dir>`
(a portable one, configuration beside data). A custom configuration file starts from
`icelatte config show <profile>`; an annotated example ships with the package:
examples/audit-log.toml.

Embedded mode trusts the operating-system user. The tool works on the database's
files directly, with the rights of the user running it: it asks for no password
and checks no grant — what that user may do to the directory, the tool does.
`--subject` only names the author of an action. `create user` and `grant`
define subjects and rights that act on network sessions (`icelatte serve`), not here.
";

/// One failure of a verb; reported on stderr with its exit status.
#[derive(Debug)]
pub enum CliError {
    /// The command line or a script line does not parse.
    Usage(String),
    /// A host config that does not load — a startup error naming the key.
    Config(icelatte::config::ConfigError),
    /// The database refused the command: `CODE: hint — detail`.
    Refused(KernelError),
    /// The Host refused (unknown key, open elsewhere…), or the kernel failed.
    Host(Box<icelatte::host::HostError>),
    Kernel(icelatte_tx::TxError),
    /// The secrets file refused (malformed, too open…).
    Secrets(Box<icelatte_wire::secrets::SecretsError>),
    /// The command ran and its answer is no: a verification failed, a plan
    /// has rejected ops. Exit 1.
    Failed(String),
    /// I/O, or something the CLI did not expect.
    Internal(String),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => f.write_str(message),
            Self::Config(e) => write!(f, "config: {e}"),
            Self::Refused(e) => match (e.hint.is_empty(), e.detail.is_empty()) {
                (false, false) => write!(f, "{}: {} — {}", e.code_name(), e.hint, e.detail),
                (true, false) => write!(f, "{}: {}", e.code_name(), e.detail),
                _ => write!(f, "{}: {}", e.code_name(), e.hint),
            },
            Self::Host(e) => write!(f, "{e}"),
            Self::Kernel(e) => write!(f, "{e}"),
            Self::Secrets(e) => write!(f, "{e}"),
            Self::Failed(message) => f.write_str(message),
            Self::Internal(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for CliError {}

impl CliError {
    /// 0 ok · 1 refused · 2 usage · 3 i/o or internal (the 0 is the caller's).
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Usage(_) | Self::Config(_) => 2,
            Self::Refused(_) | Self::Host(_) | Self::Kernel(_) | Self::Failed(_) => 1,
            Self::Secrets(e) => match e.as_ref() {
                icelatte_wire::secrets::SecretsError::Io { .. }
                | icelatte_wire::secrets::SecretsError::Random { .. } => 3,
                _ => 1,
            },
            Self::Internal(_) => 3,
        }
    }
}

impl From<icelatte::host::HostError> for CliError {
    fn from(e: icelatte::host::HostError) -> Self {
        // A key outside the grammar is a malformed argument, not a refusal.
        match e {
            icelatte::host::HostError::InvalidKey { .. } => Self::Usage(e.to_string()),
            other => Self::Host(Box::new(other)),
        }
    }
}

impl From<icelatte_tx::TxError> for CliError {
    fn from(e: icelatte_tx::TxError) -> Self {
        Self::Kernel(e)
    }
}

impl From<KernelError> for CliError {
    fn from(e: KernelError) -> Self {
        Self::Refused(e)
    }
}

impl From<icelatte::config::ConfigError> for CliError {
    fn from(e: icelatte::config::ConfigError) -> Self {
        Self::Config(e)
    }
}

impl From<ManifestError> for CliError {
    fn from(e: ManifestError) -> Self {
        Self::Internal(format!("MANIFEST: {e}"))
    }
}

impl From<std::io::Error> for CliError {
    fn from(e: std::io::Error) -> Self {
        Self::Internal(format!("i/o: {e}"))
    }
}

/// The usage text, with the version `--version` prints.
fn usage_text() -> String {
    USAGE.replacen(
        "icelatte-cli — drives",
        &format!("icelatte-cli {} — drives", env!("CARGO_PKG_VERSION")),
        1,
    )
}

/// The global flags, resolved. The configuration and the data directory
/// are found together, once, by the search order (SPEC-02 §12.49 — DEC-49
/// D3–D5; `icelatte::locate`): a command that needs neither (`audit`)
/// never looks.
#[derive(Debug, Clone)]
pub struct Global {
    db: Option<String>,
    subject: Option<String>,
    secrets: Option<PathBuf>,
    /// Whether `host.config` was logged: once per process.
    said: std::cell::Cell<bool>,
    request: icelatte::locate::Request,
    /// Taken once: the configuration and the data directory it names.
    located: std::cell::OnceCell<Result<icelatte::locate::Located, String>>,
}

impl Global {
    /// The configuration taken by the search order, and the data directory
    /// it names (`--dir` overrides it).
    pub fn located(&self) -> Result<&icelatte::locate::Located, CliError> {
        let taken = self
            .located
            .get_or_init(|| icelatte::locate::locate(&self.request).map_err(|e| e.to_string()));
        match taken {
            Ok(located) => Ok(located),
            Err(message) => Err(CliError::Usage(message.clone())),
        }
    }

    /// The Host's data directory: `--dir <dir>` when it was given — the
    /// registry's commands then need no configuration — else the one the
    /// configuration names.
    pub fn data_dir(&self) -> Result<&Path, CliError> {
        match &self.request.dir {
            Some(dir) => Ok(dir.as_path()),
            None => Ok(&self.located()?.data_dir),
        }
    }

    /// A path from the configuration, by the one rule (DEC-49 D4).
    pub fn resolve(&self, path: &str) -> Result<PathBuf, CliError> {
        Ok(self.located()?.resolve(path))
    }

    /// `--db <key>`, when given.
    pub fn database(&self) -> Option<&str> {
        self.db.as_deref()
    }

    /// `--subject <name>`; `host` when not given — a constant, never a value
    /// derived from the environment (SPEC-02 §12.15).
    pub fn subject(&self) -> &str {
        self.subject.as_deref().unwrap_or("host")
    }

    /// `--secrets <file>`, when given.
    pub fn secrets(&self) -> Option<PathBuf> {
        self.secrets.clone()
    }

    /// The host config — and, the first time it is asked for in this
    /// process, the log subscriber it fixes (ARCHITECTURE §12.1), so the
    /// kernel and audit events of the command go somewhere, and the line
    /// that says which configuration was taken and where the data is.
    pub fn config(&self) -> Result<HostConfig, CliError> {
        let located = self.located()?;
        let config = located.config().clone();
        match icelatte::logging::init(&config.logging_config()?) {
            Ok(()) | Err(icelatte::logging::LoggingError::AlreadyInitialized) => {}
            Err(e) => return Err(CliError::Internal(format!("logging: {e}"))),
        }
        if !self.said.get() {
            self.said.set(true);
            tracing::info!(
                target: "icelatte::host",
                event = "host.config",
                source = %located.source(),
                data = %located.data_dir.display(),
                data_from = match located.data_source {
                    icelatte::locate::DataSource::Config => "host.data_dir",
                    icelatte::locate::DataSource::Flag => "--dir",
                }
            );
        }
        Ok(config)
    }
}

/// An error as it is reported: one line on a pipe and in a file —
/// `icelatte-cli: CODE: hint — detail` — and, when the error stream is a
/// terminal with a width, the first line and the detail on a line of its own,
/// introduced by the one line's separator and wrapped under itself
/// (`engineering/TERMINAL-PRESENTATION.md` §5). The words do not change.
fn reported(error: &CliError) -> String {
    let Some(width) = icelatte_cli::present::stderr_width() else {
        return format!("icelatte-cli: {error}\n");
    };
    match error {
        CliError::Refused(e) if !e.hint.is_empty() && !e.detail.is_empty() => {
            let mut text = format!("icelatte-cli: {}: {}\n", e.code_name(), e.hint);
            let room = width.saturating_sub(2).max(1);
            for (n, line) in icelatte_cli::present::wrap(&format!("— {}", e.detail), room, 2)
                .into_iter()
                .enumerate()
            {
                if n > 0 {
                    text.push_str("  ");
                }
                text.push_str(&line);
                text.push('\n');
            }
            text
        }
        CliError::Refused(e) => format!("icelatte-cli: {e}\n"),
        other => {
            let said = other.to_string();
            let lead = "icelatte-cli: ";
            let hang = icelatte_cli::present::columns(lead);
            let room = width.saturating_sub(hang).max(1);
            let mut text = String::from(lead);
            text.push_str(
                &icelatte_cli::present::wrap(&said, room, 0)
                    .join(&format!("\n{}", " ".repeat(hang))),
            );
            text.push('\n');
            text
        }
    }
}

/// The whole CLI: parse, run, write stdout, report on stderr — and write
/// the log out before the process ends (ARCHITECTURE §12.1: the file writer
/// is non-blocking, and a one-shot command would take its last lines with it).
pub fn run(argv: Vec<String>) -> u8 {
    let mut stdout = std::io::stdout();
    let code = match dispatch(&argv, &mut stdout) {
        Ok(()) => 0,
        Err(e) => {
            eprint!("{}", reported(&e));
            e.exit_code()
        }
    };
    if let Err(e) = icelatte::logging::flush() {
        eprintln!("icelatte-cli: {e}");
        return 3;
    }
    code
}

fn write_text(sink: &mut dyn std::io::Write, text: &str) -> Result<(), CliError> {
    sink.write_all(text.as_bytes())
        .and_then(|()| sink.flush())
        .map_err(|e| CliError::Internal(format!("stdout: {e}")))
}

fn dispatch(argv: &[String], sink: &mut dyn std::io::Write) -> Result<(), CliError> {
    let leading = Args::parse(
        &global_words(argv)?,
        &GLOBAL_VALUES,
        &["help", "version", "no-color", "password-stdin"],
    )
    .map_err(|e| CliError::Usage(e.to_string()))?;
    if leading.has("password-stdin")
        && !matches!(
            argv.get(global_len(argv)).map(String::as_str),
            Some("create" | "set")
        )
    {
        return Err(CliError::Usage(
            "--password-stdin goes with `create user <name>` and `set password for user <name>`"
                .into(),
        ));
    }
    if leading.has("version") {
        return write_text(
            sink,
            &format!("icelatte-cli {}\n", env!("CARGO_PKG_VERSION")),
        );
    }
    if leading.has("help") {
        return write_text(sink, &usage_text());
    }
    let format = match leading.flag("format") {
        None => Format::Text,
        Some(text) => Format::parse(text)
            .ok_or_else(|| CliError::Usage(FormatError(text.into()).to_string()))?,
    };
    if leading.has("dir") && leading.has("host") {
        return Err(CliError::Usage(
            "--dir and --host are one flag: name the data directory once".into(),
        ));
    }
    if leading.flag("profile").is_some() && leading.flag("config").is_some() {
        return Err(CliError::Usage(
            "--profile and --config are alternatives, not a pair".into(),
        ));
    }
    // The client mode's door (SPEC-02 §12.43 — DEC-43): the connection
    // string is read first; a password in it never reaches a command.
    if let Some(text) = crate::connect::given(leading.flag("connect")) {
        return client_mode(&text, &leading, format, argv, sink);
    }
    if leading.has("password-file") {
        return Err(CliError::Usage(
            "--password-file is for the client mode (--connect / ICELATTE_URL)".into(),
        ));
    }
    let dir = leading
        .flag("dir")
        .or(leading.flag("host"))
        .map(PathBuf::from);
    let global = Global {
        db: leading.flag("db").map(str::to_string),
        subject: leading.flag("subject").map(str::to_string),
        secrets: leading.flag("secrets").map(PathBuf::from),
        said: std::cell::Cell::new(false),
        located: std::cell::OnceCell::new(),
        request: icelatte::locate::Request {
            config: leading.flag("config").map(PathBuf::from),
            profile: leading.flag("profile").map(str::to_string),
            dir,
        },
    };
    if let Some(subject) = leading.flag("subject") {
        // `--subject` names a subject, and a subject's name is a key.
        crate::session::parse_subject(subject)?;
    }
    if !leading.positional().is_empty() {
        return Err(CliError::Usage(format!(
            "unexpected argument `{}` before the command",
            leading.positional()[0]
        )));
    }
    let command = &argv[global_len(argv)..];
    let Some((verb, rest)) = command.split_first() else {
        return Err(CliError::Usage(format!("no command; try --help\n{USAGE}")));
    };
    let mut stream = Out::for_process(format, leading.has("no-color"));
    // `<command> --help` is the usage of that command, wherever it stands
    // (T-430.15): the words before the flag are the command's.
    if let Some(at) = rest
        .iter()
        .position(|word| word == "--help" || word == "-h")
        && verb != "script"
        && verb != "shell"
    {
        let shown = crate::command::help(&command[..=at], &mut stream);
        let flushed = stream
            .flush_to(sink)
            .map_err(|e| CliError::Internal(format!("stdout: {e}")));
        return shown.and(flushed);
    }
    let result = match verb.as_str() {
        "help" if rest.is_empty() => write_text(sink, &usage_text()),
        "help" => crate::command::help(rest, &mut stream),
        "script" => crate::script::run(&global, rest, &mut stream, sink),
        "shell" => crate::shell::run(&global, rest, &mut stream, sink),
        // Every sentence: read by the one grammar, then run where it lives.
        _ => sentence::parse(command)
            .map_err(|usage| CliError::Usage(usage.to_string()))
            .and_then(|line| match line.verb.lives {
                Lives::Host => {
                    host_sentence(&global, &line, leading.has("password-stdin"), &mut stream)
                }
                // `status` alone is the open database's; with `of database` it is the
                // registry's, and lives with the database's verbs.
                Lives::Database if line.verb.id != "status" || line.has("database") => {
                    database(&global, &database_words(&line), &mut stream)
                }
                _ => crate::session::Session::once_embedded(&global, |session| {
                    crate::compile::run(session, Mode::OneShot, &line, &mut stream)
                }),
            }),
    };
    // What ran is printed whatever happens to the rest: e.g. `schema plan`
    // prints its rejection table before returning exit 1.
    let flushed = stream
        .flush_to(sink)
        .map_err(|e| CliError::Internal(format!("stdout: {e}")));
    result?;
    flushed
}

/// The client mode (SPEC-02 §12.43, R5; TASKS.md T-516): one connection, one
/// session, the same verbs as the embedded mode — through `icelatte-client`.
/// The verbs that stay local (the server's files: `verify`, export/import,
/// `user *`, `audit *`, `rebuild-from-snapshot`) refuse by name and say so.
fn client_mode(
    text: &str,
    leading: &Args,
    format: Format,
    argv: &[String],
    sink: &mut dyn std::io::Write,
) -> Result<(), CliError> {
    let mut connection =
        crate::connect::read(text).map_err(|refusal| CliError::Usage(refusal.to_string()))?;
    if leading.has("dir") || leading.has("host") {
        return Err(CliError::Usage(
            "--dir/--host name the embedded mode's data directory; --connect is the client \
             mode: one of them"
                .into(),
        ));
    }
    for (flag, why) in [
        ("profile", "a host profile applies to embedded mode only"),
        ("config", "a host config file applies to embedded mode only"),
        (
            "secrets",
            "a local secrets file applies to embedded mode only",
        ),
        (
            "subject",
            "in client mode the subject comes from authentication (`user=<name>` or certificate), not --subject",
        ),
    ] {
        if leading.has(flag) {
            return Err(CliError::Usage(format!(
                "--{flag} cannot be used with --connect: {why}"
            )));
        }
    }
    let password_file = leading.flag("password-file").map(PathBuf::from);
    if let Some(db) = leading.flag("db") {
        match &connection.dbname {
            Some(existing) if existing != db => {
                return Err(CliError::Usage(format!(
                    "the connection string names database `{existing}` and --db names `{db}`: name it once"
                )));
            }
            None => connection.dbname = Some(db.to_string()),
            Some(_) => {}
        }
    }
    if !leading.positional().is_empty() {
        return Err(CliError::Usage(format!(
            "unexpected argument `{}` before the command",
            leading.positional()[0]
        )));
    }
    let command = &argv[global_len(argv)..];
    let Some((verb, rest)) = command.split_first() else {
        return Err(CliError::Usage(format!("no command; try --help\n{USAGE}")));
    };
    if verb == "help" && rest.is_empty() {
        return write_text(sink, &usage_text());
    }
    if verb == "help" {
        let mut stream = Out::for_process(format, leading.has("no-color"));
        let shown = crate::command::help(rest, &mut stream);
        let flushed = stream
            .flush_to(sink)
            .map_err(|e| CliError::Internal(format!("stdout: {e}")));
        return shown.and(flushed);
    }
    let target = crate::connect::ClientTarget {
        connection,
        password_file,
    };
    let mut stream = Out::for_process(format, leading.has("no-color"));
    let result = match verb.as_str() {
        "script" => crate::script::run_client(&target, rest, &mut stream, sink),
        "shell" => crate::shell::run_client(&target, rest, &mut stream, sink),
        // Every sentence: read by the one grammar, then run where it lives.
        _ => sentence_over_the_wire(&target, command, &mut stream),
    };
    let flushed = stream
        .flush_to(sink)
        .map_err(|e| CliError::Internal(format!("stdout: {e}")));
    result?;
    flushed
}

/// A sentence in the client mode (SPEC-02 §12.43): the commands of the data
/// and of the session through one connection; the databases' create, list,
/// drop and status over the wire; what works on the server's files refuses
/// by name.
fn sentence_over_the_wire(
    target: &crate::connect::ClientTarget,
    command: &[String],
    stream: &mut Out,
) -> Result<(), CliError> {
    if let Some(at) = command[1..]
        .iter()
        .position(|word| word == "--help" || word == "-h")
    {
        return crate::command::help(&command[..=at], stream);
    }
    let line = sentence::parse(command).map_err(|usage| CliError::Usage(usage.to_string()))?;
    let written = line.verb.words.join(" ");
    if line.verb.lives == Lives::Host {
        return Err(CliError::Usage(format!(
            "`{written}` works on the server's files and is not a client-mode command: \
             run it on the Host"
        )));
    }
    let of_the_host =
        line.verb.lives == Lives::Database && (line.verb.id != "status" || line.has("database"));
    if !of_the_host {
        return crate::session::Session::once_client(target, |session| {
            crate::compile::run(session, Mode::OneShot, &line, stream)
        });
    }
    if matches!(
        line.verb.id,
        "export-database" | "import-database" | "rebuild-database"
    ) {
        return Err(CliError::Usage(
            "`export database`, `import database` and `rebuild database` work on the server's \
             files and are not client-mode commands: run them on the Host"
                .into(),
        ));
    }
    let mut client = crate::connect::open(target)?;
    let outcome = database_client(&mut client, &database_words(&line), stream);
    let closed = client.bye().map_err(crate::connect::client_error);
    outcome.and(closed)
}

/// The words the handlers of a database's frames have always taken.
fn database_words(line: &Line) -> Vec<String> {
    let one = |name: &str| line.one(name).unwrap_or_default().to_string();
    match line.verb.id {
        "create-database" => vec!["create".to_string(), one("key")],
        "list-databases" => vec!["list".to_string()],
        "drop-database" => vec!["drop".to_string(), one("key")],
        "status" => vec!["status".to_string(), one("database")],
        "export-database" => vec![
            "export".to_string(),
            one("key"),
            format!("--to={}", one("to")),
        ],
        "import-database" => vec![
            "import".to_string(),
            one("key"),
            format!("--from={}", one("from")),
        ],
        "rebuild-database" => {
            let mut words = vec!["rebuild-from-snapshot".to_string(), one("key")];
            if line.has("confirm") {
                words.push("--yes".to_string());
            }
            words
        }
        // Not a sentence of the databases: the handler refuses the empty line.
        _ => Vec::new(),
    }
}

/// A sentence of the Host's files: run on the Host, in one process, with no
/// session — the databases' export, import and rebuild, the subjects, the
/// audit export and the replay identity.
fn host_sentence(
    global: &Global,
    line: &Line,
    password_stdin: bool,
    stream: &mut Out,
) -> Result<(), CliError> {
    let one = |name: &str| line.one(name).unwrap_or_default().to_string();
    let words = |items: &[&str]| items.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    match line.verb.id {
        "export-database" | "import-database" | "rebuild-database" => {
            database(global, &database_words(line), stream)
        }
        "verify" => crate::ops::verify(global, stream),
        "create-user" | "set-password" => {
            let sub = if line.verb.id == "create-user" {
                "create"
            } else {
                "passwd"
            };
            let mut argv = words(&[sub, &one("name")]);
            if password_stdin {
                argv.push("--password-stdin".to_string());
            }
            crate::user::run(global, &argv, stream)
        }
        "drop-user" => {
            // `of database <key>` names the database whose grants are
            // checked — the one-shot's `--db` when the sentence does not.
            let mut global = Global {
                db: global.db.clone(),
                subject: global.subject.clone(),
                secrets: global.secrets.clone(),
                said: std::cell::Cell::new(false),
                request: global.request.clone(),
                located: std::cell::OnceCell::new(),
            };
            if let Some(key) = line.one("database") {
                global.db = Some(key.to_string());
            }
            crate::user::run(&global, &words(&["drop", &one("name")]), stream)
        }
        "list-users" => crate::user::run(global, &words(&["list"]), stream),
        "export-audit" => {
            let mut argv = vec!["export".to_string()];
            for file in line.list("from") {
                argv.push(format!("--log={file}"));
            }
            argv.push(format!("--to={}", one("to")));
            crate::audit::run(&argv, stream)
        }
        "verify-audit" => crate::audit::run(&words(&["verify", &one("file")]), stream),
        other => Err(CliError::Usage(format!(
            "`{}` is not a sentence of the Host's files",
            sentence::verb(other)
                .map(|verb| verb.words.join(" "))
                .unwrap_or_else(|| other.to_string())
        ))),
    }
}

/// `database …` over the wire: the operator block's lifecycle frames
/// (SPEC-02 §12.54, §12.56 — DEC-44, DEC-54); the file-only subcommands
/// refuse by name.
pub(crate) fn database_client(
    client: &mut icelatte_client::Session<icelatte_client::Stream>,
    words: &[String],
    o: &mut Out,
) -> Result<(), CliError> {
    const LOCAL: &str = "`database export|import|rebuild-from-snapshot` work on the server's \
                         files and are not client-mode commands: run them on the Host";
    let Some((sub, rest)) = words.split_first() else {
        return Err(CliError::Usage(
            "database takes: create <key> | list | drop <key> | status <key>".into(),
        ));
    };
    let client = &mut *client;
    match sub.as_str() {
        "list" => {
            Args::parse(rest, &[], &[]).map_err(|e| CliError::Usage(e.to_string()))?;
            let listed = client
                .database_list()
                .map_err(crate::connect::client_error)?;
            let rows: Vec<Vec<Dual>> = listed
                .iter()
                .map(|d| {
                    vec![
                        s(d.key.clone()).into(),
                        n(u64::from(d.database_id)).into(),
                        s(d.path.clone()).into(),
                        Value::Bool(d.present).into(),
                    ]
                })
                .collect();
            o.table(&["key", "database_id", "path", "present"], &rows);
        }
        "status" => {
            let args = Args::parse(rest, &[], &[]).map_err(|e| CliError::Usage(e.to_string()))?;
            let key = args
                .one_positional("database key")
                .map_err(|e| CliError::Usage(e.to_string()))?;
            let status = client
                .database_status(key)
                .map_err(crate::connect::client_error)?;
            let mut fields = vec![
                ("key", s(status.key.clone())),
                ("database_id", n(u64::from(status.database_id))),
                ("path", s(status.path.clone())),
            ];
            match status.manifest {
                Some(m) => {
                    fields.push(("generation", n(m.generation)));
                    fields.push(("snapshot_id", n(m.snapshot_id)));
                    fields.push(("schema_epoch", n(m.schema_epoch)));
                    fields.push(("journal_offset", n(m.journal_offset)));
                    fields.push(("parts", n(m.parts)));
                }
                None if !status.present() => fields.push(("present", Value::Bool(false))),
                None => {}
            }
            o.record(&fields);
        }
        "create" => {
            let args = Args::parse(rest, &[], &[]).map_err(|e| CliError::Usage(e.to_string()))?;
            let key = args
                .one_positional("database key")
                .map_err(|e| CliError::Usage(e.to_string()))?;
            let created = client
                .database_create(key)
                .map_err(crate::connect::client_error)?;
            o.record(&[
                ("key", s(created.key.clone())),
                ("database_id", n(u64::from(created.database_id))),
                ("path", s(created.path.clone())),
                ("served", s("at once")),
            ]);
        }
        "drop" => {
            let args = Args::parse(rest, &[], &[]).map_err(|e| CliError::Usage(e.to_string()))?;
            let key = args
                .one_positional("database key")
                .map_err(|e| CliError::Usage(e.to_string()))?;
            let dropped = client
                .database_drop(key)
                .map_err(crate::connect::client_error)?;
            o.record(&[
                ("key", s(dropped.key.clone())),
                ("database_id", n(u64::from(dropped.database_id))),
                ("dropped", Value::Bool(true)),
            ]);
        }
        "export" | "import" | "rebuild-from-snapshot" => return Err(CliError::Usage(LOCAL.into())),
        other => {
            return Err(CliError::Usage(format!(
                "unknown database subcommand `{other}`; create <key> | list | drop <key> | status <key>"
            )));
        }
    }
    Ok(())
}

/// The global flags that take a value.
pub const GLOBAL_VALUES: [&str; 10] = [
    "dir",
    "host",
    "db",
    "profile",
    "config",
    "format",
    "subject",
    "secrets",
    "connect",
    "password-file",
];

/// How many leading words of `argv` are global flags (with their values).
fn global_len(argv: &[String]) -> usize {
    let mut index = 0;
    while let Some(word) = argv.get(index) {
        if !word.starts_with("--") {
            break;
        }
        let name = word.trim_start_matches('-').split('=').next().unwrap_or("");
        index += 1;
        if GLOBAL_VALUES.contains(&name) && !word.contains('=') {
            index += 1;
        }
    }
    index
}

/// The leading global flags, each value flag followed by its value. A value
/// flag without a value — or with another flag where its value should be —
/// is a usage error.
fn global_words(argv: &[String]) -> Result<Vec<String>, CliError> {
    let end = global_len(argv);
    let mut words = Vec::new();
    let mut index = 0;
    while index < end {
        let word = &argv[index];
        let name = word.trim_start_matches('-').split('=').next().unwrap_or("");
        if GLOBAL_VALUES.contains(&name) && !word.contains('=') {
            match argv.get(index + 1) {
                Some(value) if !value.starts_with("--") => {
                    words.push(word.clone());
                    words.push(value.clone());
                }
                Some(value) => {
                    return Err(CliError::Usage(format!(
                        "flag `{word}` needs a value, not `{value}`"
                    )));
                }
                None => return Err(CliError::Usage(format!("flag `{word}` needs a value"))),
            }
            index += 2;
        } else {
            words.push(word.clone());
            index += 1;
        }
    }
    Ok(words)
}

fn s(text: impl Into<String>) -> Value {
    Value::String(text.into())
}

fn n(value: u64) -> Value {
    Value::from(value)
}

fn database(global: &Global, words: &[String], o: &mut Out) -> Result<(), CliError> {
    const SUBS: &str = "database takes: create <key> | list | drop <key> | status <key> | export <key> --to <dir> | import <key> --from <dir> | rebuild-from-snapshot <key> --yes";
    let Some((sub, rest)) = words.split_first() else {
        return Err(CliError::Usage(SUBS.into()));
    };
    match sub.as_str() {
        "create" => {
            let args = Args::parse(rest, &[], &[]).map_err(|e| CliError::Usage(e.to_string()))?;
            let key = args
                .one_positional("database key")
                .map_err(|e| CliError::Usage(e.to_string()))?;
            let config = global.config()?;
            let mut host = Host::open(global.data_dir()?)?;
            let created = host.create_database(key, &kernel_options(&config, monotonic_clock()))?;
            o.record(&[
                ("key", s(created.key)),
                ("database_id", n(u64::from(created.database_id))),
                ("path", s(created.path.display().to_string())),
                ("served", s("when the Host next starts")),
            ]);
        }
        "list" => {
            Args::parse(rest, &[], &[]).map_err(|e| CliError::Usage(e.to_string()))?;
            let host = Host::open(global.data_dir()?)?;
            let rows: Vec<Vec<Dual>> = host
                .list()
                .into_iter()
                .map(|d| {
                    vec![
                        s(d.key).into(),
                        n(u64::from(d.database_id)).into(),
                        s(d.path.display().to_string()).into(),
                        Value::Bool(d.present).into(),
                    ]
                })
                .collect();
            o.table(&["key", "database_id", "path", "present"], &rows);
        }
        "drop" => {
            let args = Args::parse(rest, &[], &[]).map_err(|e| CliError::Usage(e.to_string()))?;
            let key = args
                .one_positional("database key")
                .map_err(|e| CliError::Usage(e.to_string()))?;
            let mut host = Host::open(global.data_dir()?)?;
            let dropped = host.drop_database(key)?;
            o.record(&[
                ("key", s(dropped.key)),
                ("database_id", n(u64::from(dropped.database_id))),
                ("dropped", Value::Bool(true)),
            ]);
        }
        // SPEC-03 §8, SFT-8.2: the operator's override when the journal is
        // corrupt. Everything committed after the last good snapshot is
        // LOST; the verb says how much, and refuses without `--yes`.
        "rebuild-from-snapshot" => {
            let args =
                Args::parse(rest, &[], &["yes"]).map_err(|e| CliError::Usage(e.to_string()))?;
            let key = args
                .one_positional("database key")
                .map_err(|e| CliError::Usage(e.to_string()))?;
            if !args.has("yes") {
                return Err(CliError::Usage(
                    "rebuild-from-snapshot LOSES every txn committed after the last good snapshot — repeat with --yes"
                        .into(),
                ));
            }
            let config = global.config()?;
            let host = Host::open(global.data_dir()?)?;
            let (database_id, path) = host.resolve(key)?;
            let (kernel, report) = icelatte_tx::Kernel::open_rebuild_from_snapshot(
                &path,
                kernel_options(&config, monotonic_clock()),
            )?;
            kernel.close()?;
            o.record(&[
                ("key", s(key)),
                ("database_id", n(u64::from(database_id))),
                ("snapshot_id", n(report.snapshot_id)),
                ("kept_through_lsn", n(report.kept_through_lsn)),
                ("lost_from_lsn", n(report.lost_from_lsn)),
                (
                    "lost_through_lsn",
                    report.lost_through_lsn.map_or(Value::Null, n),
                ),
                ("quarantined_segments", n(report.quarantined.len() as u64)),
                ("rebuilt", Value::Bool(true)),
            ]);
        }
        // SPEC-02 §12.28, §12.42 (DEC-42): the backup — one checkpoint, then
        // a copy of the live file set with its EXPORT; and the restore — the
        // export verified, copied, opened under SPEC-03 §8, registered, and
        // replayed twice like `verify`.
        "export" => {
            let args =
                Args::parse(rest, &["to"], &[]).map_err(|e| CliError::Usage(e.to_string()))?;
            let key = args
                .one_positional("database key")
                .map_err(|e| CliError::Usage(e.to_string()))?;
            let Some(to) = args.flag("to") else {
                return Err(CliError::Usage(
                    "`database export` needs --to <dir>: where the export goes".into(),
                ));
            };
            let config = global.config()?;
            let host = Host::open(global.data_dir()?)?;
            let (mut kernel, _) =
                host.open_database(key, kernel_options(&config, monotonic_clock()))?;
            let report = kernel.export(Path::new(to))?;
            o.record(&[
                ("key", s(key)),
                ("database_id", n(u64::from(report.manifest.database_id))),
                ("generation", n(report.manifest.generation)),
                ("snapshot_id", n(report.manifest.snapshot_id)),
                ("created_lsn", n(report.manifest.created_lsn)),
                ("files", n(report.manifest.files.len() as u64)),
                ("bytes", n(report.manifest.bytes())),
                ("list_crc", s(format!("{:08x}", report.manifest.list_crc()))),
                ("path", s(report.dir.display().to_string())),
            ]);
        }
        "import" => {
            let args =
                Args::parse(rest, &["from"], &[]).map_err(|e| CliError::Usage(e.to_string()))?;
            let key = args
                .one_positional("database key")
                .map_err(|e| CliError::Usage(e.to_string()))?;
            let Some(from) = args.flag("from") else {
                return Err(CliError::Usage(
                    "`database import` needs --from <dir>: the export to restore".into(),
                ));
            };
            let config = global.config()?;
            let mut host = Host::open(global.data_dir()?)?;
            let imported = host.import_database(
                key,
                Path::new(from),
                &kernel_options(&config, monotonic_clock()),
            )?;
            // Replay identity (SPEC-03 D2) on the restored database — `verify`'s check.
            let base = std::env::temp_dir().join(format!(
                "icelatte-import-{}-{}",
                std::process::id(),
                imported.database_id
            ));
            let checked = crate::ops::verify_copies(&imported.path, &base, &config);
            let _ = std::fs::remove_dir_all(&base);
            let (last_lsn, tag) = checked.map_err(|e| match e {
                    CliError::Failed(reason) => CliError::Failed(format!(
                        "the database was restored and registered, but two replays of it disagree: {reason}"
                    )),
                    other => other,
                })?;
            o.record(&[
                ("key", s(key)),
                ("database_id", n(u64::from(imported.database_id))),
                ("generation", n(imported.generation)),
                ("snapshot_id", n(imported.snapshot_id)),
                ("created_lsn", n(imported.created_lsn)),
                ("files", n(imported.files as u64)),
                ("bytes", n(imported.bytes)),
                ("last_lsn", n(last_lsn)),
                ("state", s(tag)),
                ("path", s(imported.path.display().to_string())),
                ("verified", Value::Bool(true)),
                ("served", s("when the Host next starts")),
            ]);
        }
        "status" => {
            let args = Args::parse(rest, &[], &[]).map_err(|e| CliError::Usage(e.to_string()))?;
            let key = args
                .one_positional("database key")
                .map_err(|e| CliError::Usage(e.to_string()))?;
            let host = Host::open(global.data_dir()?)?;
            let (database_id, path) = host.resolve(key)?;
            let mut fields = vec![
                ("key", s(key)),
                ("database_id", n(u64::from(database_id))),
                ("path", s(path.display().to_string())),
            ];
            if path.join("MANIFEST").exists() {
                let m = manifest::read_manifest(&path)?;
                fields.push(("generation", n(m.generation)));
                fields.push(("snapshot_id", n(m.snapshot_id)));
                fields.push(("schema_epoch", n(m.schema_epoch)));
                fields.push(("journal_offset", n(m.journal_offset)));
                fields.push(("parts", n(m.parts.len() as u64)));
            } else {
                fields.push(("present", Value::Bool(false)));
            }
            o.record(&fields);
        }
        other => {
            return Err(CliError::Usage(format!(
                "unknown database subcommand `{other}`; {SUBS}"
            )));
        }
    }
    Ok(())
}
