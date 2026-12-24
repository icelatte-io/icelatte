//! A sentence compiles to the frames of today (SPEC-02 §12.67 (10)): what
//! [`icelatte_cli::sentence::parse`] reads is handed, as the words the
//! handlers of the frames have always taken, to those handlers — one line to
//! one or more frames, in the order of the sentence. The outputs are the
//! frames' own: a pipe, JSON Lines and the compact table do not change with
//! the grammar (§12.16).
//!
//! A sentence of several frames is not one transaction: `create node … with
//! alias … set <vector> for keys ( … ) values ( … )` is `CREATE_NODE`, then
//! `SET_ALIAS`, then `CELLS_APPEND`, and a refusal of a later frame leaves
//! the earlier ones written — as the three lines it compiles to always were.

use crate::app::CliError;
use crate::command::Mode;
use crate::session::{Session, parse_node};
use crate::{command, ops, read, schema, write};
use icelatte_cli::output::Out;
use icelatte_cli::sentence::{Line, Lives, Pair, Value};

/// The words a handler of the frames takes.
#[derive(Default)]
struct Words(Vec<String>);

impl Words {
    /// A flag with its value, written whole — a value is never read as a
    /// flag, whatever it starts with.
    fn flag(&mut self, name: &str, value: &str) {
        self.0.push(format!("--{name}={value}"));
    }

    /// A switch.
    fn switch(&mut self, name: &str) {
        self.0.push(format!("--{name}"));
    }

    /// A word as the handler reads it after its flags.
    fn word(&mut self, word: &str) {
        self.0.push(word.to_string());
    }

    /// Everything that follows is a positional, whatever it starts with.
    fn positionals(&mut self, words: &[&str]) {
        self.0.push("--".to_string());
        self.0.extend(words.iter().map(|word| word.to_string()));
    }

    fn done(self) -> Vec<String> {
        self.0
    }
}

/// The one value of a slot, as the sentence holds it.
fn one(line: &Line, name: &str) -> String {
    line.one(name).unwrap_or_default().to_string()
}

fn usage(message: impl Into<String>) -> CliError {
    CliError::Usage(message.into())
}

/// Run a sentence that parses: where it lives is checked first, then it is
/// compiled and its frames are handed to their handlers, in order.
pub fn run(session: &mut Session, mode: Mode, line: &Line, out: &mut Out) -> Result<(), CliError> {
    let written = line.verb.words.join(" ");
    // `status` alone is the open database's; with `of database` it is the
    // registry's, and lives where the database's verbs do.
    let of_the_host =
        line.verb.lives == Lives::Database && (line.verb.id != "status" || line.has("database"));
    let lives = if line.verb.lives == Lives::Database && !of_the_host {
        Lives::Data
    } else {
        line.verb.lives
    };
    match (lives, mode) {
        (Lives::Host, _) => {
            return Err(usage(format!(
                "`{written}` works on the Host's files: it is a one-shot command run on the \
                 Host, and no session carries it"
            )));
        }
        (Lives::Database, Mode::Shell) => return database_over_the_wire(session, line, out),
        (Lives::Database, Mode::OneShot) => {
            return Err(usage(format!(
                "`{written}` names a database of the Host: it is run without a session"
            )));
        }
        (Lives::Database, Mode::Script) => {
            return Err(usage(format!(
                "`{written}` is not a line of a script: a database is made, listed, dropped \
                 and asked outside a session, or in the shell"
            )));
        }
        (Lives::Session, Mode::OneShot) | (Lives::Shell, _) if mode != Mode::Shell => {
            let why = match line.verb.id {
                "open-cursor-column" | "open-cursor-key" | "fetch-cursor" | "close-cursor" => {
                    "a cursor's id lives as long as the process that opened it; a one-shot \
                     `cursor of …` opens, drains and closes"
                }
                "context" => "a one-shot command begins with the context empty",
                "begin-txn" | "commit-txn" | "rollback-txn" => "one process is one session",
                "end-watch" | "list-watches" => "a subscription stays open inside a shell",
                _ => "one process is one session",
            };
            let where_ = if matches!(line.verb.lives, Lives::Shell) {
                "inside an interactive `shell`"
            } else {
                "inside a script or a shell"
            };
            return Err(usage(format!(
                "`{written}` exists {where_} only — {why}; start one with `icelatte-cli … shell`"
            )));
        }
        _ => {}
    }
    match line.verb.id {
        "create-node" => create_node(session, line, out),
        "read-node" | "blockers" | "alias-of" => {
            let mut words = Words::default();
            words.positionals(&[one(line, "address").as_str()]);
            read::dispatch(session, mode, line.verb.id, &words.done(), out)
        }
        "set-node" => set_node(session, line, out),
        "rename-node" => {
            // The handler reads these words whole: a key is never a flag.
            write::dispatch(
                session,
                "rename-node",
                &[one(line, "address"), one(line, "name")],
                out,
            )
        }
        "move-node" => {
            let mut words = Words::default();
            words.word(&one(line, "address"));
            words.flag("parent", &one(line, "parent"));
            write::dispatch(session, "move-node", &words.done(), out)
        }
        "delete-node" => {
            let mut words = Words::default();
            if line.has("cascade") {
                words.switch("cascade");
            }
            words.positionals(&[one(line, "address").as_str()]);
            write::dispatch(session, "delete-node", &words.done(), out)
        }
        "alias" => {
            // An alias is a key and an address begins with a letter, `@`, `/`
            // or `.`: neither is read as a flag.
            write::dispatch(
                session,
                "alias",
                &[one(line, "alias"), one(line, "address")],
                out,
            )
        }
        "link" => link(session, line, out),
        "unlink" => {
            let mut words = Words::default();
            words.positionals(&[one(line, "edge").as_str()]);
            write::dispatch(session, "unlink", &words.done(), out)
        }
        "append-cells" => append_cells(session, line, out),
        "append-rows" => append_rows(session, line, out),
        "fire" => fire(session, line, out),
        "grant" | "revoke" => {
            let mut words = Words::default();
            words.flag("role", &one(line, "role"));
            words.flag("subject", &one(line, "subject"));
            words.flag("target", &target(session, line)?);
            write::dispatch(session, line.verb.id, &words.done(), out)
        }
        "advance-time" => {
            let mut words = Words::default();
            words.positionals(&[one(line, "to_us").as_str()]);
            write::dispatch(session, "advance-time", &words.done(), out)
        }
        "snapshot" => {
            let mut words = Words::default();
            given(line, &mut words, "graph", "graph");
            given(line, &mut words, "subtree", "subtree");
            given(line, &mut words, "epoch", "at-epoch");
            read::dispatch(session, mode, "snapshot", &words.done(), out)
        }
        "history" => {
            let mut words = Words::default();
            given(line, &mut words, "from", "from");
            given(line, &mut words, "to", "to");
            words.positionals(&[one(line, "address").as_str()]);
            read::dispatch(session, mode, "history", &words.done(), out)
        }
        "watch" => watch(session, mode, line, out),
        "end-watch" => {
            let mut words = Words::default();
            words.word("unsub");
            words.word(&one(line, "watch"));
            read::dispatch(session, mode, "watch", &words.done(), out)
        }
        "list-watches" => {
            let mut words = Words::default();
            words.word("list");
            read::dispatch(session, mode, "watch", &words.done(), out)
        }
        "cursor-column" | "cursor-key" | "open-cursor-column" | "open-cursor-key" => {
            let mut words = Words::default();
            if line.verb.id.starts_with("open") {
                words.word("open");
            }
            cursor(line, &mut words);
            read::dispatch(session, mode, "cursor", &words.done(), out)
        }
        "fetch-cursor" => {
            let mut words = Words::default();
            words.word("fetch");
            given(line, &mut words, "rows", "rows");
            given(line, &mut words, "bytes", "bytes");
            words.positionals(&[one(line, "cursor").as_str()]);
            read::dispatch(session, mode, "cursor", &words.done(), out)
        }
        "close-cursor" => {
            let mut words = Words::default();
            words.word("close");
            words.positionals(&[one(line, "cursor").as_str()]);
            read::dispatch(session, mode, "cursor", &words.done(), out)
        }
        "context" => {
            let words: Vec<String> = ["key", "value"]
                .iter()
                .filter_map(|slot| line.one(slot).map(str::to_string))
                .collect();
            command::context(session, &words, out)
        }
        "begin-txn" | "commit-txn" | "rollback-txn" => {
            let sub = line.verb.id.split('-').next().unwrap_or_default();
            command::txn(session, &[sub.to_string()], out)
        }
        "checkpoint" | "reindex" | "status" => ops::dispatch(session, line.verb.id, &[], out),
        "plan-schema" => {
            let mut words = Words::default();
            words.word("plan");
            words.word(&one(line, "file"));
            if line.has("explain") {
                words.switch("explain");
            }
            given(line, &mut words, "shape", "format");
            schema::dispatch(session, &words.done(), out)
        }
        "apply-schema" => schema::dispatch(session, &["apply".to_string(), one(line, "file")], out),
        "advise-schema" => schema::dispatch(session, &["advise".to_string()], out),
        "reconcile-schema" => {
            let mut words = Words::default();
            words.word("reconcile");
            words.word(&one(line, "file"));
            if line.has("apply") {
                words.switch("apply");
            }
            if line.has("explain") {
                words.switch("explain");
            }
            given(line, &mut words, "shape", "format");
            schema::dispatch(session, &words.done(), out)
        }
        "install-bundle" => schema::dispatch(
            session,
            &[
                "bundle".to_string(),
                "install".to_string(),
                one(line, "name"),
            ],
            out,
        ),
        "list-bundles" => {
            schema::dispatch(session, &["bundle".to_string(), "list".to_string()], out)
        }
        "dump-schema" => schema::dispatch(session, &["dump".to_string()], out),
        other => Err(usage(format!(
            "`{}` is not a command of a session",
            sentence::verb_name(other)
        ))),
    }
}

mod sentence {
    pub fn verb_name(id: &str) -> String {
        icelatte_cli::sentence::verb(id)
            .map(|verb| verb.words.join(" "))
            .unwrap_or_else(|| id.to_string())
    }
}

/// A slot's value as a flag, when the slot is given.
fn given(line: &Line, words: &mut Words, slot: &str, flag: &str) {
    if let Some(value) = line.one(slot) {
        words.flag(flag, value);
    }
}

/// `on <target>` as the frames write it: a node's address is resolved to
/// its reference first — the frame names a node by it (SPEC-01 §19 DEC-70).
fn target(session: &mut Session, line: &Line) -> Result<String, CliError> {
    let target = one(line, "target");
    match target.strip_prefix("node:") {
        Some(address) => Ok(format!(
            "node:{}",
            session.resolve(parse_node(address)?)?.text()
        )),
        None => Ok(target),
    }
}

/// `create node …` (SPEC-02 §12.67): `CREATE_NODE` with the scalars; then
/// `SET_ALIAS` for `with alias`; then a `CELLS_APPEND` for every vector of
/// `set` — each on the node the creation answered.
fn create_node(session: &mut Session, line: &Line, out: &mut Out) -> Result<(), CliError> {
    let mut words = Words::default();
    words.flag("type", &one(line, "type"));
    words.flag("name", &one(line, "name"));
    given(line, &mut words, "parent", "parent");
    given(line, &mut words, "graph", "graph");
    given(line, &mut words, "reference", "reference");
    let mut scalars = Vec::new();
    let mut vectors = Vec::new();
    if let Some(Value::Pairs(pairs)) = line.slots.get("set") {
        for pair in pairs {
            match pair {
                Pair::Scalar(attr, value) => scalars.push(format!("{attr}={value}")),
                Pair::Vector(attr, keys, values) => {
                    let cells: Vec<String> = keys
                        .iter()
                        .zip(values)
                        .map(|(k, value)| format!("{k}={value}"))
                        .collect();
                    vectors.push((attr.clone(), cells));
                }
            }
        }
    }
    words.positionals(&scalars.iter().map(String::as_str).collect::<Vec<_>>());
    let node = write::create_node(session, &words.done())?;
    write::reply_record(&node, out, session);
    let node = created(&node)?;
    if let Some(alias) = line.one("alias") {
        write::set_alias(session, &[alias.to_string(), node.text()])?;
    }
    for (attr, cells) in vectors {
        let mut words = vec![node.text(), attr];
        words.extend(cells);
        let reply = write::append_cells(session, &words)?;
        write::reply_record(&reply, out, session);
    }
    Ok(())
}

/// The node a creation answered.
fn created(reply: &icelatte_tx::Reply) -> Result<icelatte_core::ids::NodeRef, CliError> {
    match reply {
        icelatte_tx::Reply::Created(node) => Ok(*node),
        other => Err(CliError::Internal(format!(
            "CREATE_NODE answered another kind: {other:?}"
        ))),
    }
}

/// `set node <address> <scalar> <value> {, …}`: an `ATTR_SET` a pair.
fn set_node(session: &mut Session, line: &Line, out: &mut Out) -> Result<(), CliError> {
    let address = one(line, "address");
    let pairs = match line.slots.get("set") {
        Some(Value::Pairs(pairs)) => pairs,
        _ => return Err(usage("`set node` names no cell")),
    };
    for pair in pairs {
        let (attr, value) = match pair {
            Pair::Scalar(attr, value) => (attr, value),
            Pair::Vector(attr, _, _) => {
                return Err(usage(format!(
                    "`{attr}` is written with cells: `append cells to {address} {attr} for \
                     keys ( … ) values ( … )`"
                )));
            }
        };
        let mut words = Words::default();
        words.positionals(&[address.as_str(), attr, value]);
        write::dispatch(session, "set-attr", &words.done(), out)?;
    }
    Ok(())
}

/// `link <address> to <address> as <kind> …` — `LINK`.
fn link(session: &mut Session, line: &Line, out: &mut Out) -> Result<(), CliError> {
    let mut words = Words::default();
    given(line, &mut words, "aux", "aux");
    if let Some(Value::Pair(sigma, tau)) = line.slots.get("guard") {
        let mut guard = format!("{sigma},{tau}");
        if let Some(lag) = line.one("lag") {
            guard.push_str(&format!(",lag={lag}"));
        }
        if let Some(predicate) = line.one("predicate") {
            // A call where a rule's key goes is refused with the way out.
            if predicate.contains('(') {
                return Err(write::predicate_call(predicate));
            }
            guard.push_str(&format!(",predicate={predicate}"));
        }
        words.flag("guard", &guard);
    }
    words.flag("kind", &one(line, "kind"));
    words.positionals(&[one(line, "from").as_str(), one(line, "to").as_str()]);
    write::dispatch(session, "link", &words.done(), out)
}

/// `append cells to <address> <vector> [for keys ( … )] values ( … )`.
fn append_cells(session: &mut Session, line: &Line, out: &mut Out) -> Result<(), CliError> {
    // `for keys ( … )` names the keys; absent, the cells take the next keys.
    let keys = line.list("keys");
    let cells: Vec<(Option<u64>, String)> = line
        .list("values")
        .iter()
        .zip(keys.iter().map(Some).chain(std::iter::repeat(None)))
        .map(|(value, key)| (key.and_then(|k| k.parse().ok()), value.clone()))
        .collect();
    let reply = write::cells(
        session,
        parse_node(&one(line, "to"))?,
        &one(line, "vector"),
        cells,
    )?;
    write::reply_record(&reply, out, session);
    Ok(())
}

/// `append rows to <address> in <table_set> rows ( … )`.
fn append_rows(session: &mut Session, line: &Line, out: &mut Out) -> Result<(), CliError> {
    let rows = match line.slots.get("rows") {
        Some(Value::Rows(rows)) => rows,
        _ => return Err(usage("`append rows` names no row")),
    };
    let reply = write::rows(session, &one(line, "to"), &one(line, "set"), rows)?;
    write::reply_record(&reply, out, session);
    Ok(())
}

/// `fire <transition> on <address> [as …] [with <payload>]` — `ACTION`.
fn fire(session: &mut Session, line: &Line, out: &mut Out) -> Result<(), CliError> {
    let mut words = Words::default();
    given(line, &mut words, "actor", "actor");
    given(line, &mut words, "payload", "payload");
    words.positionals(&[one(line, "node").as_str(), one(line, "transition").as_str()]);
    write::dispatch(session, "action", &words.done(), out)
}

/// `watch …`: in the shell it subscribes and stays open; in a script and a
/// one-shot command it drains the retained buffer and ends.
fn watch(session: &mut Session, mode: Mode, line: &Line, out: &mut Out) -> Result<(), CliError> {
    let mut words = Words::default();
    if mode == Mode::Shell {
        words.word("sub");
    }
    given(line, &mut words, "since", "since");
    if line.has("kind") {
        words.flag("kinds", &line.list("kind").join(","));
    }
    given(line, &mut words, "subtree", "subtree");
    read::dispatch(session, mode, "watch", &words.done(), out)
}

/// The flags of a cursor: a column's or a key type's.
fn cursor(line: &Line, words: &mut Words) {
    if line.verb.id.ends_with("column") {
        words.flag("attr", &one(line, "attr"));
        if let Some((node_type, state)) = line.one("type").zip(line.one("state")) {
            words.flag("state", &format!("{node_type},{state}"));
        }
        given(line, words, "subtree", "subtree");
        given(line, words, "graph", "graph");
        given(line, words, "presence", "attr-presence");
        given(line, words, "set", "set");
        given(line, words, "k from", "k-min");
        given(line, words, "k to", "k-max");
        given(line, words, "value from", "v-min");
        given(line, words, "value to", "v-max");
        if let Some(kernel) = line.one("kernel") {
            // `aggregate <fn>` is the frames' `agg:<fn>`.
            let kernel = match kernel.strip_prefix("aggregate:") {
                Some(function) => format!("agg:{function}"),
                None => kernel.to_string(),
            };
            words.flag("kernel", &kernel);
        }
        given(line, words, "limit", "max-rows");
        return;
    }
    words.flag("key-type", &one(line, "key_type"));
    if line.has("showing") {
        words.flag("attrs", &line.list("showing").join(","));
    }
    if let Some(node) = line.one("of") {
        words.flag("scope", &format!("node:{node}"));
    }
    if let Some(root) = line.one("under") {
        words.flag("scope", &format!("subtree:{root}"));
    }
    if let Some(Value::Ranges(ranges)) = line.slots.get("where") {
        for (attr, min, max) in ranges {
            words.flag("where", &format!("{attr}={min}..{max}"));
        }
    }
    given(line, words, "limit", "max-rows");
}

/// `create database <key>` · `list databases` · `drop database <key>` ·
/// `status of database <key>` — in the shell, over the wire.
fn database_over_the_wire(
    session: &mut Session,
    line: &Line,
    out: &mut Out,
) -> Result<(), CliError> {
    let mut words = Words::default();
    match line.verb.id {
        "create-database" => {
            words.word("create");
            words.word(&one(line, "key"));
        }
        "list-databases" => words.word("list"),
        "drop-database" => {
            words.word("drop");
            words.word(&one(line, "key"));
        }
        "status" => {
            words.word("status");
            words.word(&one(line, "database"));
        }
        other => {
            return Err(usage(format!(
                "`{}` works on the Host's files: run it on the Host",
                sentence::verb_name(other)
            )));
        }
    }
    session.database_client(&words.done(), out)
}
