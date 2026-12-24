//! The command table every line goes through — a one-shot command and a
//! script line share it (SPEC-02 §12.16). `mode` keeps what only a script
//! may do: an explicit txn is one session's, and a cursor id lives only as
//! long as the process that opened it.

use crate::app::CliError;
use crate::ops;
use crate::read;
use crate::schema;
use crate::session::Session;
use crate::session::parse_key;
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
pub const VERBS: [&str; 28] = [
    "create-node",
    "delete-node",
    "link",
    "unlink",
    "set-attr",
    "append-rows",
    "append-cells",
    "action",
    "rename-node",
    "move-node",
    "alias",
    "context",
    "grant",
    "revoke",
    "advance-time",
    "snapshot",
    "read-node",
    "cursor",
    "blockers",
    "history",
    "alias-of",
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

/// The commands of a session alone — not verbs of the data, and no flag
/// carries a dash: `help`, `exit` and `quit` in a shell; the dotted forms
/// stay as aliases. What a completion offers after the first word.
pub const SESSION_WORDS: [&str; 3] = ["help", "exit", "quit"];

/// The usage of one command, as `<command> --help` and `help <command>` print
/// it in every mode: its line as the tool's usage writes it, and a sentence.
pub fn usage_of(verb: &str) -> Option<&'static str> {
    Some(match verb {
        "create-node" => {
            "create-node --graph g --type t [--parent <address>] [--reference <uuid>] [attr=value …]\n    \
             a node under a parent, or a root of a graph; its reference is drawn, or the one given"
        }
        "delete-node" => {
            "delete-node <address> [--cascade] — a node, by its reference; with --cascade what lies below it"
        }
        "link" => {
            "link <src> <dst> --kind k [--aux n] [--guard s,t[,lag=ms][,predicate=<key>]]\n    \
             a dependency edge of one of the eight kinds"
        }
        "unlink" => "unlink <edge> — the dependency edge by its id",
        "set-attr" => "set-attr <address> <attr> <value> — a scalar, an enum or a record cell",
        "append-rows" => {
            "append-rows <address> --set s --rows \"a=1,b=2;skip=1,a=3\"\n    \
             rows of a table set: one k for a row, the cells comma-separated"
        }
        "append-cells" => {
            "append-cells <address> <attr> [k=]value … — cells of one vector; a bare value takes the next k"
        }
        "action" => {
            "action <address> <transition> [--actor human|agent] [--payload <record>]\n    \
             fires a transition: the state moves only so"
        }
        "grant" => "grant --role r --subject s --target graph:<key>|node:<address>",
        "revoke" => "revoke --role r --subject s --target graph:<key>|node:<address>",
        "advance-time" => {
            "advance-time <to_us> — journal time, forward only; the reply lists the deadlines that fired"
        }
        "snapshot" => {
            "snapshot [--graph g] [--subtree <address>] [--at-epoch lsn] — nodes, edges and the cells at k = 0, as of one epoch"
        }
        "read-node" => "read-node <address> — the node, its scalars, and a preview of every vector",
        "cursor" => {
            "cursor --attr a [--all | --subtree <address> | --graph g | --type t | --attr-presence …]\n    \
             [--where a=min..max] [--max-rows n] [--kernel k] — over the rows of a key axis;\n    \
             in a script or the shell: cursor open <flags> · cursor fetch <id> · cursor close <id>"
        }
        "blockers" => {
            "blockers <address> — what holds the node back: guards, inhibitions, deadlines, rules"
        }
        "history" => {
            "history <address> [--from lsn] [--to lsn] — what moved the node, with the authors"
        }
        "watch" => {
            "watch [--since lsn] [--kinds state,attr,…] [--subtree <address>] [--max n] — a drain of the events;\n    \
             in the shell: watch sub … · watch unsub <id> · watch list"
        }
        "schema" => {
            "schema plan <file> [--explain] [--format compact|verbose] · schema apply <file> ·\n    \
             schema reconcile <spec> [--apply] · schema advise · schema bundle install <name> ·\n    \
             schema bundle list · schema dump"
        }
        "checkpoint" => {
            "checkpoint — folds the journal into the derived files; explicit, or automatic by size"
        }
        "reindex" => {
            "reindex — rebuilds the derived views of the declared indices from the journal"
        }
        "status" => "status — the open database's live facts",
        "database" => {
            "database create <key> · database list · database status <key> · database drop <key> —\n    \
             the databases of the Host; export, import and rebuild-from-snapshot work on the\n    \
             Host's files: run them there"
        }
        "rename-node" => {
            "rename-node <address> <name> — a node's name changes, and with it the path of every node below it"
        }
        "move-node" => {
            "move-node <address> --parent <address> — the node, with everything below it, under another parent"
        }
        "alias" => {
            "alias <alias> <address> · alias <alias> none — an alias names one node; `none` removes it"
        }
        "context" => {
            "context · context <key> <value> · context <key> — the session's context; `root` is the base of a relative path"
        }
        "txn" => {
            "txn begin | txn commit | txn rollback — the session's explicit transaction; a failing command in it aborts it"
        }
        "alias-of" => "alias-of <address> — the node's alias, or that it has none",
        _ => return None,
    })
}

/// The nearest command to a word nobody knows — by its edit distance, and
/// only when it is near (T-430.15): `statu` finds `status`.
fn nearest(word: &str) -> Option<&'static str> {
    let candidates = VERBS
        .iter()
        .copied()
        .chain(SESSION_WORDS)
        .chain(std::iter::once("txn"));
    let low = word.to_ascii_lowercase();
    let mut best: Option<(usize, &str)> = None;
    for candidate in candidates {
        let distance = edit_distance(&low, candidate);
        let near = distance <= candidate.len().clamp(1, 3);
        if near && best.is_none_or(|(d, _)| distance < d) {
            best = Some((distance, candidate));
        }
    }
    best.map(|(_, candidate)| candidate)
}

/// What the session says of a command nobody knows: the nearest, and where
/// the commands are listed.
pub fn unknown_in_session(word: &str) -> String {
    let nearest = nearest(word).map_or_else(
        || "no command is near it".to_string(),
        |found| format!("the nearest is `{found}`"),
    );
    format!(
        "unknown command `{word}` in the session; {nearest} — `.help` lists the commands of the session"
    )
}

/// The Levenshtein distance of two words, in the steps of one character.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let kept = row[j + 1];
            let cost = usize::from(ca != *cb);
            row[j + 1] = (row[j] + 1).min(kept + 1).min(previous + cost);
            previous = kept;
        }
    }
    row[b.len()]
}

/// A verb that stays on the Host's files: not a command of a session. The
/// prose is the one-shot's (`app::local_only`), said for a session.
fn host_files(verb: &str) -> Option<&'static str> {
    match verb {
        "user" => Some(
            "`user` works on the server's files and is not a command of a session: subjects are \
             made out of band, on the Host — `icelatte-cli --dir <dir> user …`",
        ),
        "audit" => Some(
            "`audit` reads the Host's log files and is not a command of a session — run it on \
             the Host: `icelatte-cli audit export --log <file>… --to <file>`",
        ),
        "script" | "shell" => Some(
            "`script` and `shell` start a session of `icelatte-cli` at the Host's prompt — this \
             is one; its commands are listed by `.help`",
        ),
        _ => None,
    }
}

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
    // `<command> --help` is the usage of that command, wherever it stands
    // (T-430.15; the human gate's H3).
    if rest.iter().any(|word| word == "--help" || word == "-h")
        && let Some(usage) = usage_of(verb)
    {
        if out.is_json() {
            out.record(&[
                ("command", Json::String(verb.to_string())),
                ("usage", Json::String(usage.to_string())),
            ]);
        } else {
            out.note(usage);
        }
        return Ok(());
    }
    if mode == Mode::Shell {
        if verb.starts_with('-') {
            return Err(CliError::Usage(format!(
                "the session takes no flags before a command: `{verb}` is a flag of the \
                 one-shot tool — `icelatte-cli --help` names them; `.help` lists the commands \
                 of the session"
            )));
        }
        if let Some(said) = host_files(verb) {
            return Err(CliError::Usage(said.to_string()));
        }
    }
    if verb.starts_with("--") {
        return Err(CliError::Usage(format!(
            "global flags come before the command (`script`), not inside it: `{verb}`"
        )));
    }
    match verb.as_str() {
        "create-node" | "delete-node" | "link" | "unlink" | "set-attr" | "append-rows"
        | "append-cells" | "action" | "rename-node" | "move-node" | "alias" | "grant"
        | "revoke" | "advance-time" => write::dispatch(session, verb, rest, out),
        "snapshot" | "read-node" | "cursor" | "blockers" | "history" | "watch" | "alias-of" => {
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
        "context" => {
            if mode == Mode::OneShot {
                return Err(CliError::Usage(
                    "`context` exists inside a script or shell only — a one-shot command begins with the context empty".into(),
                ));
            }
            context(session, rest, out)
        }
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
        other => {
            if mode == Mode::Shell {
                return Err(CliError::Usage(unknown_in_session(other)));
            }
            Err(CliError::Usage(format!(
                "unknown command `{other}`; `icelatte-cli --help` lists the commands"
            )))
        }
    }
}

/// `context` · `context <key> <value>` · `context <key>` (SPEC-02 §12.66):
/// the session's context — read whole, one entry, or set; `root` names the
/// base a relative path is read against. The session's alone: nothing
/// stored depends on it.
fn context(session: &mut Session, words: &[String], out: &mut Out) -> Result<(), CliError> {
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

#[cfg(test)]
mod session_words {
    use super::*;

    #[test]
    fn the_nearest_command_is_found_by_its_distance_and_only_when_near() {
        assert_eq!(edit_distance("statu", "status"), 1);
        assert_eq!(nearest("statu"), Some("status"));
        assert_eq!(nearest("STATUS"), Some("status"));
        assert_eq!(nearest("hlep"), Some("help"));
        assert_eq!(nearest("tx"), Some("txn"));
        assert_eq!(nearest("foobar"), None, "nothing is near");
        assert_eq!(nearest("status"), Some("status"));
        assert_eq!(edit_distance("kitten", "sitting"), 3);
    }

    #[test]
    fn every_verb_has_its_usage_and_the_session_words_are_no_verbs() {
        for verb in VERBS {
            let usage = usage_of(verb).expect("a verb has its usage");
            assert!(usage.starts_with(verb), "{verb}: {usage}");
        }
        for word in SESSION_WORDS {
            assert!(!VERBS.contains(&word), "{word} is no verb of the data");
            assert_eq!(usage_of(word), None);
        }
        assert!(usage_of("txn").is_some() && usage_of("nothere").is_none());
    }
}
