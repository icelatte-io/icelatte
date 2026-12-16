//! The command table every line goes through — a one-shot command and a
//! script line share it (SPEC-02 §12.16). `mode` keeps what only a script
//! may do: an explicit txn is one session's, and a cursor id lives only as
//! long as the process that opened it.

use crate::app::CliError;
use crate::ops;
use crate::read;
use crate::schema;
use crate::session::Session;
use crate::write;
use icelatte_cli::output::Out;
use serde_json::Value as Json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    OneShot,
    Script,
    Shell,
}

/// Every verb a command line starts with — what the shell's completion
/// offers first. Kept beside [`dispatch`], which names the same verbs.
pub const VERBS: [&str; 23] = [
    "create-node",
    "delete-node",
    "link",
    "unlink",
    "set-attr",
    "append-rows",
    "append-cells",
    "action",
    "grant",
    "revoke",
    "advance-time",
    "snapshot",
    "read-node",
    "cursor",
    "blockers",
    "history",
    "watch",
    "schema",
    "checkpoint",
    "reindex",
    "status",
    "database",
    "txn",
];

/// The words that follow `txn` on a command line, as `dispatch` reads them.
pub const TXN: [&str; 3] = ["begin", "commit", "rollback"];

/// The grammar's keywords, for whatever colours the two languages of the tool
/// (`engineering/docs-delivery.md`, section 9): the words the tool's own
/// tables hold — the verbs a command line starts with, the words of a
/// transaction, and the operations of a schema file — each list sorted and
/// without a repeat, and nothing typed beside them. A test of the tool writes
/// them into `docs/grammar.json`, and the release builder carries them into
/// the manifest as it is packed.
#[cfg(test)]
fn sorted(mut words: Vec<&'static str>) -> Vec<&'static str> {
    words.sort_unstable();
    words.dedup();
    words
}

#[cfg(test)]
pub(crate) fn keywords() -> serde_json::Value {
    serde_json::json!({
        "icelatte-schema": {
            "verb": sorted(crate::schema::SCHEMA_OPERATIONS.iter().map(|(_, verb)| *verb).collect()),
            "kind": sorted(crate::schema::SCHEMA_OPERATIONS.iter().map(|(kind, _)| *kind).collect()),
        },
        "icelatte-script": {
            "command": sorted(VERBS.to_vec()),
            "txn": sorted(TXN.to_vec()),
        },
    })
}

pub fn dispatch(
    session: &mut Session,
    mode: Mode,
    words: &[String],
    out: &mut Out,
) -> Result<(), CliError> {
    let Some((verb, rest)) = words.split_first() else {
        return Err(CliError::Usage("no command on this line".into()));
    };
    if verb.starts_with("--") {
        return Err(CliError::Usage(format!(
            "global flags come before the command (`script` / `shell`), not inside it: `{verb}`"
        )));
    }
    match verb.as_str() {
        "create-node" | "delete-node" | "link" | "unlink" | "set-attr" | "append-rows"
        | "append-cells" | "action" | "grant" | "revoke" | "advance-time" => {
            write::dispatch(session, verb, rest, out)
        }
        "snapshot" | "read-node" | "cursor" | "blockers" | "history" | "watch" => {
            if mode == Mode::OneShot
                && verb == "cursor"
                && rest.first().is_some_and(|w| w == "open")
            {
                return Err(CliError::Usage(
                    "`cursor open` pages inside a script or shell; a one-shot `cursor` opens, drains and closes"
                        .into(),
                ));
            }
            read::dispatch(session, mode, verb, rest, out)
        }
        "schema" => schema::dispatch(session, rest, out),
        "checkpoint" | "reindex" | "status" => ops::dispatch(session, verb, rest, out),
        "database" if mode == Mode::Shell => session.database_client(rest, out),
        "txn" => {
            if mode == Mode::OneShot {
                return Err(CliError::Usage(
                    "`txn` exists inside a script or shell only — one process is one session"
                        .into(),
                ));
            }
            txn(session, rest, out)
        }
        "verify" => Err(CliError::Usage(
            "`verify` opens no writer and takes no session line; run it on its own".into(),
        )),
        other => Err(CliError::Usage(format!(
            "unknown command `{other}`; try --help"
        ))),
    }
}

/// `txn begin|commit|rollback` (SPEC-02 §5): the session's explicit txn. A
/// failing command inside it aborts it — the kernel's rule (WPT-5.2).
fn txn(session: &mut Session, words: &[String], out: &mut Out) -> Result<(), CliError> {
    let Some((sub, rest)) = words.split_first() else {
        return Err(CliError::Usage(
            "txn takes: begin | commit | rollback".into(),
        ));
    };
    if !rest.is_empty() {
        return Err(CliError::Usage(format!("`txn {sub}` takes no argument")));
    }
    let fields: Vec<(&str, Json)> = match sub.as_str() {
        "begin" => {
            session.begin_txn()?;
            vec![("txn", Json::String("open".into()))]
        }
        "commit" => {
            let (first, last) = session.commit_txn()?;
            vec![
                ("txn", Json::String("committed".into())),
                ("first_lsn", Json::from(first)),
                ("last_lsn", Json::from(last)),
            ]
        }
        "rollback" => {
            session.rollback_txn()?;
            vec![("txn", Json::String("rolled_back".into()))]
        }
        other => {
            return Err(CliError::Usage(format!(
                "unknown txn subcommand `{other}`; {}",
                TXN.join(" | ")
            )));
        }
    };
    out.record(&fields);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "../docs/grammar.json";

    fn lists_text() -> String {
        serde_json::to_string_pretty(&keywords()).expect("JSON") + "\n"
    }

    /// The committed lists are what the tool's tables hold; only this test
    /// writes them (`ICELATTE_BLESS_REFERENCE=1 cargo test -p icelatte-cli
    /// --bin icelatte-cli committed_lists`).
    #[test]
    fn the_committed_lists_are_what_the_tool_knows() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(PAGE);
        let text = lists_text();
        if std::env::var_os("ICELATTE_BLESS_REFERENCE").is_some() {
            std::fs::write(&path, &text).expect("the lists are written");
            return;
        }
        let committed = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            committed == text,
            "{} differs from `command::keywords` — run \
             `ICELATTE_BLESS_REFERENCE=1 cargo test -p icelatte-cli --bin icelatte-cli committed_lists` and commit it",
            PAGE
        );
    }

    /// The shape the contract names: sorted, without a repeat, and holding
    /// what each table holds.
    #[test]
    fn the_lists_have_the_shape_of_the_contract() {
        let lists = keywords();
        let words = |group: &str, class: &str| -> Vec<String> {
            lists[group][class]
                .as_array()
                .unwrap_or_else(|| panic!("{group}.{class}"))
                .iter()
                .map(|w| w.as_str().unwrap_or_else(|| panic!("a word")).to_string())
                .collect()
        };
        for class in ["verb", "kind"] {
            let mut sorted = words("icelatte-schema", class);
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(words("icelatte-schema", class), sorted);
        }
        assert_eq!(words("icelatte-schema", "kind").len(), 13);
        assert_eq!(
            words("icelatte-schema", "verb"),
            ["add", "alter", "create", "deprecate", "drop", "remove"]
        );
        assert_eq!(words("icelatte-script", "command").len(), VERBS.len());
        assert_eq!(
            words("icelatte-script", "txn"),
            ["begin", "commit", "rollback"]
        );
    }
}
