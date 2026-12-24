//! `create user`, `set password for user`, `drop user`, `list users` (SPEC-02 §12.15): the host operator's
//! subjects — SCRAM verifiers in the secrets file. Out of band by design:
//! never over the data plane, never on the admin plane.
//!
//! - The password comes from the tty (twice, for `create`) or from stdin
//!   with `--password-stdin`; never from an argument.
//! - Every change is one `security.*` event — the subject and the file,
//!   never a verifier.
//! - `drop` names the database whose grants are checked and is refused
//!   `HAS_DEPENDENTS` while the subject holds one.

use crate::app::{CliError, Global};
use icelatte::host::Host;
use icelatte::kernel_options::{kernel_options, monotonic_clock};
use icelatte_cli::args::Args;
use icelatte_cli::output::{Dual, Out};
use icelatte_tx::{KernelError, codes};
use icelatte_wire::secrets::{SecretsError, SecretsFile, random_salt};
use serde_json::Value;
use std::path::{Path, PathBuf};

const SUBS: &str = "user takes: create <name> | passwd <name> | drop <name> --db <key> | list";

impl From<SecretsError> for CliError {
    fn from(e: SecretsError) -> Self {
        Self::Secrets(Box::new(e))
    }
}

pub fn run(global: &Global, words: &[String], out: &mut Out) -> Result<(), CliError> {
    let Some((sub, rest)) = words.split_first() else {
        return Err(CliError::Usage(SUBS.into()));
    };
    // Every `user` command is audited: the config is loaded first, which
    // installs the log subscriber its events go to.
    global.config()?;
    let args = Args::parse(rest, &[], &["password-stdin"]).map_err(arg)?;
    match sub.as_str() {
        "list" => {
            args.no_positionals().map_err(arg)?;
            list(global, out)
        }
        "create" | "passwd" | "drop" => {
            let name = args
                .one_positional("subject name")
                .map_err(arg)?
                .to_string();
            // Every subject has a key for a name (SPEC-02 §12.48): checked
            // before the file is touched, for all three verbs.
            crate::session::parse_subject(&name)?;
            match sub.as_str() {
                "create" => create(global, &name, args.has("password-stdin"), out),
                "passwd" => passwd(global, &name, args.has("password-stdin"), out),
                _ => drop(global, &name, out),
            }
        }
        other => Err(CliError::Usage(format!(
            "unknown user subcommand `{other}`; {SUBS}"
        ))),
    }
}

fn arg(e: icelatte_cli::args::ArgError) -> CliError {
    CliError::Usage(e.to_string())
}

/// The secrets file: `--secrets`, else the config's `auth.verifier_path`.
fn secrets_path(global: &Global) -> Result<PathBuf, CliError> {
    match global.secrets() {
        Some(path) => Ok(path),
        None => global.resolve(&global.config()?.auth.verifier_path),
    }
}

fn refused(code: u16, hint: String, detail: String) -> CliError {
    CliError::Refused(KernelError::new(code, hint, detail))
}

fn audit(event: &str, subject: &str, path: &Path) {
    tracing::info!(
        target: "icelatte::security",
        event,
        subject,
        path = %path.display()
    );
}

/// One password: from stdin with `--password-stdin`, else typed twice on
/// the tty — read as `icelatte init` reads it, in one place.
fn new_password(stdin: bool) -> Result<String, CliError> {
    icelatte::password::read(stdin).map_err(|e| match e {
        icelatte::password::PasswordError::Refused(message) => CliError::Usage(message),
        icelatte::password::PasswordError::Failed(message) => CliError::Internal(message),
    })
}

fn load_existing(global: &Global, path: &Path) -> Result<SecretsFile, CliError> {
    SecretsFile::load(path).map_err(|e| match e {
        SecretsError::Missing { path } => match global.secrets() {
            Some(_) => CliError::Secrets(Box::new(SecretsError::Missing { path })),
            None => {
                let raw = global
                    .config()
                    .map(|c| c.auth.verifier_path)
                    .unwrap_or_default();
                let source = global
                    .located()
                    .map(|l| l.source().to_string())
                    .unwrap_or_default();
                CliError::Failed(format!(
                    "secrets file {} does not exist (auth.verifier_path = `{raw}`, resolved from {source}) — \
                     run `icelatte init`, pass `--secrets <file>`, or set auth.verifier_path to the Host's secrets file",
                    path.display()
                ))
            }
        },
        other => CliError::Secrets(Box::new(other)),
    })
}

fn create(global: &Global, name: &str, stdin: bool, out: &mut Out) -> Result<(), CliError> {
    let path = secrets_path(global)?;
    // Only `--secrets <file>` may create a new secrets file; a path taken from
    // `auth.verifier_path` must already exist so a relocated config file never
    // silently creates a split-brain credential store (SPEC-02 §12.62, DEC-61).
    let mut file = if global.secrets().is_some() {
        SecretsFile::load_or_empty(&path)?
    } else {
        load_existing(global, &path)?
    };
    if file.contains(name) {
        return Err(refused(
            codes::ALREADY_EXISTS,
            format!("subject `{name}` already exists"),
            String::new(),
        ));
    }
    let password = new_password(stdin)?;
    file.set_password(name, &password, &random_salt()?)?;
    file.save(&path)?;
    audit("security.subject_created", name, &path);
    out.record(&[
        ("subject", Value::from(name)),
        ("path", Value::from(path.display().to_string())),
    ]);
    Ok(())
}

fn passwd(global: &Global, name: &str, stdin: bool, out: &mut Out) -> Result<(), CliError> {
    let path = secrets_path(global)?;
    let mut file = load_existing(global, &path)?;
    if !file.contains(name) {
        return Err(refused(
            codes::NOT_FOUND,
            format!("unknown subject `{name}`"),
            format!("subjects: {}", subjects_list(&file)),
        ));
    }
    let password = new_password(stdin)?;
    file.set_password(name, &password, &random_salt()?)?;
    file.save(&path)?;
    audit("security.subject_password_changed", name, &path);
    out.record(&[("subject", Value::from(name))]);
    Ok(())
}

fn subjects_list(file: &SecretsFile) -> String {
    let names = file.names();
    if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    }
}

/// `DROP` refuses while the named database holds a grant for the subject:
/// the per-database check PostgreSQL makes. REVOKE first.
fn drop(global: &Global, name: &str, out: &mut Out) -> Result<(), CliError> {
    let Some(database) = global.database() else {
        return Err(CliError::Usage(
            "user drop needs --db <key>: the database whose grants are checked".into(),
        ));
    };
    let path = secrets_path(global)?;
    let config = global.config()?;
    let host = Host::open(global.data_dir()?)?;
    let (kernel, _) = host.open_database(database, kernel_options(&config, monotonic_clock()))?;
    let grants: Vec<String> = kernel
        .state()
        .catalog()
        .grants
        .iter()
        .filter(|grant| grant.subject == name)
        .map(|grant| {
            let target = match &grant.target {
                icelatte_schema::entities::GrantTarget::Database => String::from("the database"),
                icelatte_schema::entities::GrantTarget::Graph(key) => format!("graph `{key}`"),
                icelatte_schema::entities::GrantTarget::Node(node) => format!("node {node}"),
            };
            format!("`{}` on {target}", grant.role)
        })
        .collect();
    kernel.close()?;
    if !grants.is_empty() {
        return Err(refused(
            codes::HAS_DEPENDENTS,
            format!(
                "subject `{name}` holds {} grant(s) in database `{database}` — REVOKE first",
                grants.len()
            ),
            grants.join("; "),
        ));
    }
    let mut file = load_existing(global, &path)?;
    if !file.remove(name) {
        return Err(refused(
            codes::NOT_FOUND,
            format!("unknown subject `{name}`"),
            format!("subjects: {}", subjects_list(&file)),
        ));
    }
    file.save(&path)?;
    audit("security.subject_dropped", name, &path);
    out.record(&[
        ("subject", Value::from(name)),
        ("dropped", Value::Bool(true)),
    ]);
    Ok(())
}

fn list(global: &Global, out: &mut Out) -> Result<(), CliError> {
    let path = secrets_path(global)?;
    let file = load_existing(global, &path)?;
    let rows: Vec<Vec<Dual>> = file
        .names()
        .into_iter()
        .map(|name| vec![Value::from(name).into()])
        .collect();
    out.table(&["subject"], &rows);
    Ok(())
}
