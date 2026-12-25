//! The command table every line goes through — a one-shot command, a
//! script line and the shell's line share it (SPEC-02 §12.16, §12.67). The
//! words are read by the one grammar ([`icelatte_cli::sentence`]) and the
//! sentence compiles to the frames of today ([`crate::compile`]). `mode`
//! keeps what only a script or the shell may do: an explicit txn is one
//! session's, and a cursor id lives only as long as the process that opened
//! it.

use crate::app::CliError;
use crate::compile;
use crate::session::Session;
use crate::session::parse_key;
use icelatte_cli::output::Out;
use icelatte_cli::sentence;
use serde_json::Value as Json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    OneShot,
    Script,
    Shell,
}

/// The words a transaction ends with, as a sentence names it: `begin txn`,
/// `commit txn`, `rollback txn`.
pub const TXN: [&str; 3] = ["begin", "commit", "rollback"];

/// What the session says of a line that is not a command (T-430.15): the
/// nearest, and where the commands are listed; `script` and `shell` start a
/// session — this is one. A line that is a command's words and does not
/// parse keeps the grammar's own refusal, which names the slot.
pub fn session_refusal(words: &[String], usage: &sentence::Usage) -> String {
    let Some((verb, _)) = words.split_first() else {
        return usage.to_string();
    };
    if matches!(verb.as_str(), "script" | "shell") {
        return "`script` and `shell` start a session of `icelatte-cli` at the Host's prompt — this \
                 is one"
            .to_string();
    }
    let said = usage.0.strip_prefix("unknown command `");
    match said.and_then(|said| said.find("`;").map(|at| &said[..at])) {
        Some(_) => {
            let nearest = sentence::nearest(words).map_or_else(
                || "no command is near it".to_string(),
                |verb| format!("the nearest is `{}`", verb.words.join(" ")),
            );
            let unknown = words.join(" ");
            format!(
                "unknown command `{unknown}` in the session; {nearest} — `.help` lists the commands of the session"
            )
        }
        None => usage.to_string(),
    }
}

/// The usage of one command — `help <command>`, `.help <command>` and
/// `<command> --help` print the same: the sentence, its slots, an address, a
/// value and one example, read off the table (SPEC-02 §12.67).
pub fn help(words: &[String], out: &mut Out) -> Result<(), CliError> {
    // The words are the verb's, whole: `status extra` is no command.
    let verb = sentence::by_phrase(words);
    let Some(verb) = verb else {
        let said = words.join(" ");
        return Err(CliError::Usage(format!("unknown command `{said}`")));
    };
    let help = sentence::help(verb);
    if out.is_json() {
        out.record(&[
            ("command", Json::String(verb.words.join(" "))),
            ("help", Json::String(help)),
        ]);
    } else {
        out.note(help.trim_end_matches('\n'));
    }
    Ok(())
}

/// The grammar's keywords, for whatever colours the two languages of the tool
/// (`engineering/docs-delivery.md`, section 5): the words the tool's own
/// tables hold — the operations of a schema file; the commands of a script,
/// each a verb's words joined by a space (`create node`), the words a
/// transaction ends with, and the published reserved set, the introducers —
/// each list sorted and without a repeat, and nothing typed beside them. A
/// test of the tool writes them into `docs/grammar.json`, and the release
/// builder carries them into the manifest as it is packed.
#[cfg(test)]
fn sorted(mut words: Vec<&'static str>) -> Vec<&'static str> {
    words.sort_unstable();
    words.dedup();
    words
}

#[cfg(test)]
fn sorted_owned(mut words: Vec<String>) -> Vec<String> {
    words.sort();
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
            "command": sorted_owned(sentence::VERBS.iter().map(|verb| verb.words.join(" ")).collect()),
            "txn": sorted(TXN.to_vec()),
            "introducer": sorted(sentence::introducers()),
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
    if mode == Mode::Shell && verb.starts_with('-') {
        return Err(CliError::Usage(format!(
            "the session takes no flags before a command: `{verb}` is a flag of the \
             one-shot tool — `icelatte-cli --help` names them; `.help` lists the commands \
             of the session"
        )));
    }
    // `<command> --help` is the usage of that command, wherever it stands
    // (T-430.15; the human gate's H3).
    if let Some(at) = rest
        .iter()
        .position(|word| word == "--help" || word == "-h")
    {
        return help(&words[..=at], out);
    }
    let line = sentence::parse(words).map_err(|usage| {
        CliError::Usage(if mode == Mode::Shell {
            session_refusal(words, &usage)
        } else {
            usage.to_string()
        })
    })?;
    compile::run(session, mode, &line, out)
}

/// `context` · `context <key> <value>` · `context <key>` (SPEC-02 §12.66):
/// the session's context — read whole, one entry, or set; `root` names the
/// base a relative path is read against. The session's alone: nothing
/// stored depends on it.
pub(crate) fn context(
    session: &mut Session,
    words: &[String],
    out: &mut Out,
) -> Result<(), CliError> {
    let rows = match words {
        [] => session.context(None, None)?,
        [key] => session.context(Some(&parse_key(key)?), None)?,
        [key, value] => session.context(Some(&parse_key(key)?), Some(value.as_str()))?,
        _ => {
            return Err(CliError::Usage(
                "context takes: nothing, a key, or a key and a value".into(),
            ));
        }
    };
    for (key, value) in rows {
        out.record(&[
            ("key", key.as_str().into()),
            ("value", value.as_str().into()),
        ]);
    }
    Ok(())
}

/// `txn begin|commit|rollback` (SPEC-02 §5): the session's explicit txn. A
/// failing command inside it aborts it — the kernel's rule (WPT-5.2).
pub(crate) fn txn(session: &mut Session, words: &[String], out: &mut Out) -> Result<(), CliError> {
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
        for (group, class) in [
            ("icelatte-schema", "verb"),
            ("icelatte-schema", "kind"),
            ("icelatte-script", "command"),
            ("icelatte-script", "txn"),
            ("icelatte-script", "introducer"),
        ] {
            let mut sorted = words(group, class);
            sorted.sort();
            sorted.dedup();
            assert_eq!(words(group, class), sorted, "{group}.{class}");
        }
        assert_eq!(words("icelatte-schema", "kind").len(), 13);
        assert_eq!(
            words("icelatte-schema", "verb"),
            [
                "add",
                "alter",
                "alter-codec",
                "alter-unique",
                "create",
                "deprecate",
                "drop",
                "remove"
            ]
        );
        let commands = words("icelatte-script", "command");
        assert_eq!(commands.len(), sentence::VERBS.len());
        assert!(commands.contains(&"create node".to_string()));
        assert!(commands.contains(&"append cells".to_string()));
        assert!(
            !commands.contains(&"create-node".to_string()),
            "the hyphen retired"
        );
        assert_eq!(
            words("icelatte-script", "txn"),
            ["begin", "commit", "rollback"]
        );
        assert_eq!(
            words("icelatte-script", "introducer"),
            sentence::introducers()
        );
    }
}

#[cfg(test)]
mod session_words {
    use super::*;

    fn words(items: &[&str]) -> Vec<String> {
        items.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn the_nearest_command_is_found_by_its_distance_and_only_when_near() {
        assert_eq!(
            sentence::nearest(&words(&["statu"])).map(|v| v.id),
            Some("status")
        );
        assert_eq!(
            sentence::nearest(&words(&["creat", "node"])).map(|v| v.id),
            Some("create-node")
        );
        assert_eq!(
            sentence::nearest(&words(&["hlep"])).map(|v| v.id),
            Some("help")
        );
        assert_eq!(
            sentence::nearest(&words(&["foobar"])),
            None,
            "nothing is near"
        );
    }
}
