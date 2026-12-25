//! The SPEC-02 §7 write commands, one verb each: `create-node`, `delete-node`,
//! `link`, `unlink`, `set-attr`, `append-rows`, `append-cells`, `action`,
//! `grant`, `revoke`. Each builds the typed command every surface shares
//! (`icelatte_tx::Command`) and prints its reply as a record.
//!
//! `attr=value` words are parsed against the attribute's declared type
//! ([`crate::value`]). Rows are `;`-separated, their cells `,`-separated, and
//! a row may open with `skip=<n>` (the `k_skip` hole).

use crate::app::CliError;
use crate::session::{Session, parse_key, parse_node, parse_reference, parse_u64, unknown};
use icelatte_cli::args::{ArgError, Args};
use icelatte_cli::output::Out;
use icelatte_cli::value::{self, split_top_level};
use icelatte_core::value::Value;
use icelatte_engine::algebra::GuardParams;
use icelatte_engine::dispatch::kinds;
use icelatte_schema::entities::{ActorClass, AttrType, Grant, GrantTarget};
use icelatte_schema::key::Key;
use icelatte_tx::{Command, Reply, Row};
use serde_json::Value as Json;

fn arg(e: ArgError) -> CliError {
    CliError::Usage(e.to_string())
}

fn usage(message: impl Into<String>) -> CliError {
    CliError::Usage(message.into())
}

fn text(value: impl Into<String>) -> Json {
    Json::String(value.into())
}

/// The write verbs; `verb` is the first word after the globals.
pub fn dispatch(
    session: &mut Session,
    verb: &str,
    words: &[String],
    out: &mut Out,
) -> Result<(), CliError> {
    let reply = match verb {
        "create-node" => create_node(session, words)?,
        "rename-node" => rename_node(session, words)?,
        "move-node" => move_node(session, words)?,
        "alias" => set_alias(session, words)?,
        "delete-node" => {
            let args = Args::parse(words, &[], &["cascade"]).map_err(arg)?;
            let node = node_arg(&args)?;
            session.execute(Command::DeleteNode {
                node,
                cascade: args.has("cascade"),
            })?
        }
        "link" => link(session, words)?,
        "unlink" => {
            let args = Args::parse(words, &[], &[]).map_err(arg)?;
            let edge = one(&args, "edge id")?;
            session.execute(Command::Unlink {
                edge: parse_u64(edge, "an edge id")?,
            })?
        }
        "set-attr" => {
            let args = Args::parse(words, &[], &[]).map_err(arg)?;
            let [node, attr, literal] = positionals::<3>(&args, ["node id", "attribute", "value"])?;
            let (_, ty) = session.attr_type(attr)?;
            // `none` clears a `node_ref`'s cell (SPEC-02 §12.68): where that
            // is refused — `required`, another type — the kernel says so.
            if literal == "none" {
                session.execute(Command::ClearAttr {
                    node: parse_node(node)?,
                    attr: parse_key(attr)?,
                })?
            } else {
                let value = session.value(literal, &ty)?;
                session.execute(Command::AttrSet {
                    node: parse_node(node)?,
                    attr: parse_key(attr)?,
                    value,
                })?
            }
        }
        "append-rows" => append_rows(session, words)?,
        "append-cells" => append_cells(session, words)?,
        "action" => action(session, words)?,
        "grant" => {
            let args = Args::parse(words, &["role", "subject", "target"], &[]).map_err(arg)?;
            session.execute(Command::Grant {
                grant: grant(&args)?,
            })?
        }
        "revoke" => {
            let args = Args::parse(words, &["role", "subject", "target"], &[]).map_err(arg)?;
            let grant = grant(&args)?;
            session.execute(Command::Revoke {
                role: grant.role,
                subject: grant.subject,
                target: grant.target,
            })?
        }
        // Journal time (SPEC-03 §9.12): absolute, µs, forward only. The
        // Host moves it on its own interval; this verb moves it by hand.
        "advance-time" => {
            let args = Args::parse(words, &[], &[]).map_err(arg)?;
            let to_us = one(&args, "to_us (journal time, µs)")?;
            session.execute(Command::AdvanceTime {
                to_us: parse_u64(to_us, "journal time in µs")?,
            })?
        }
        other => {
            return Err(usage(format!(
                "unknown command `{other}`; `icelatte-cli --help` lists the commands"
            )));
        }
    };
    reply_record(&reply, out, session);
    Ok(())
}

fn node_arg(args: &Args) -> Result<icelatte_tx::kernel::Address, CliError> {
    parse_node(one(args, "node id")?)
}

fn one<'a>(args: &'a Args, what: &str) -> Result<&'a str, CliError> {
    args.one_positional(what).map_err(arg)
}

fn positionals<'a, const N: usize>(
    args: &'a Args,
    what: [&str; N],
) -> Result<[&'a str; N], CliError> {
    let got = args.positional();
    if got.len() != N {
        return Err(usage(format!(
            "expected {}, got {}",
            what.join(", "),
            got.len()
        )));
    }
    Ok(std::array::from_fn(|i| got[i].as_str()))
}

/// `rename-node <address> <name>` (SPEC-02 §12.65): the reply carries the
/// node and the path it has now.
fn rename_node(session: &mut Session, words: &[String]) -> Result<Reply, CliError> {
    let [node, name] = positionals_args(words, ["node id", "name"])?;
    session.execute(Command::RenameNode {
        node: parse_node(node)?,
        name: parse_key(name)?,
    })
}

/// `move-node <address> --parent <address>` (SPEC-02 §12.65).
fn move_node(session: &mut Session, words: &[String]) -> Result<Reply, CliError> {
    let args = Args::parse(words, &["parent"], &[]).map_err(arg)?;
    let node = node_arg(&args)?;
    let parent = args
        .flag("parent")
        .ok_or_else(|| usage("move-node needs --parent <address>"))?;
    session.execute(Command::MoveNode {
        node,
        parent: parse_node(parent)?,
    })
}

/// `alias <alias> <address>` · `alias <alias> none` (SPEC-02 §12.65).
pub(crate) fn set_alias(session: &mut Session, words: &[String]) -> Result<Reply, CliError> {
    let [alias, node] = positionals_args(words, ["alias", "address | none"])?;
    let node = match node {
        "none" => None,
        address => Some(parse_node(address)?),
    };
    session.execute(Command::SetAlias {
        alias: parse_key(alias)?,
        node,
    })
}

fn positionals_args<'a, const N: usize>(
    words: &'a [String],
    what: [&str; N],
) -> Result<[&'a str; N], CliError> {
    if words.len() != N {
        return Err(CliError::Usage(format!(
            "expected {}, got {}",
            what.join(", "),
            words.len()
        )));
    }
    Ok(std::array::from_fn(|i| words[i].as_str()))
}

pub(crate) fn create_node(session: &mut Session, words: &[String]) -> Result<Reply, CliError> {
    let args = Args::parse(words, &["graph", "type", "parent", "name"], &[]).map_err(arg)?;
    let required = |name: &str| -> Result<String, CliError> {
        args.flag(name)
            .map(str::to_string)
            .ok_or_else(|| usage(format!("create-node needs --{name}")))
    };
    let parent = match args.flag("parent") {
        Some(parent) => Some(parse_node(parent)?),
        None => None,
    };
    // The caller's name (SPEC-01 §19 DEC-70 (2)): a key; absent, the
    // kernel names the node by its reference.
    let name = match args.flag("name") {
        Some(name) => Some(parse_key(name)?),
        None => None,
    };
    let mut attrs = Vec::new();
    for word in args.positional() {
        // `none` on a `node_ref` leaves the cell out (SPEC-02 §12.68).
        if let Some(pair) = attr_value(session, word)? {
            attrs.push(pair);
        }
    }
    // A node under a parent is made in the parent's graph when the sentence
    // does not name one (SPEC-02 §12.67: `in graph` defaults to the parent's).
    let graph = match args.flag("graph") {
        Some(graph) => graph.to_string(),
        None => match &parent {
            Some(parent) => session
                .graph_of(parent.clone())?
                .map(|graph| graph.as_str().to_string())
                .ok_or_else(|| {
                    usage("the parent's graph is not read: name it `in graph <graph>`")
                })?,
            None => required("graph")?,
        },
    };
    session.execute(Command::CreateNode {
        graph: parse_key(&graph)?,
        node_type: parse_key(&required("type")?)?,
        parent,
        name,
        attrs,
    })
}

/// `attr=value` — the value parsed against the attribute's declared type;
/// `None` for `none` on a `node_ref`: a creation leaves the cell out, and a
/// cell is cleared by `set node <address> <attr> none` alone (SPEC-02
/// §12.68).
fn attr_value(session: &mut Session, word: &str) -> Result<Option<(Key, Value)>, CliError> {
    let Some((attr, literal)) = word.split_once('=') else {
        return Err(usage(format!(
            "`{word}` is not an attribute: expected attr=value"
        )));
    };
    let (key, ty) = session.attr_type(attr)?;
    // A cell of a row is not tokenized on its own: a quoted string is
    // unquoted here, by the tokenizer's own rules.
    let literal = match &ty {
        AttrType::Scalar(icelatte_schema::entities::ScalarType::String)
        | AttrType::Vector {
            elem:
                icelatte_schema::entities::ElemType::Scalar(
                    icelatte_schema::entities::ScalarType::String,
                ),
        } => value::unquote(literal).map_err(|e| usage(e.to_string()))?,
        _ => literal.to_string(),
    };
    if literal == "none"
        && matches!(
            ty,
            AttrType::Scalar(icelatte_schema::entities::ScalarType::NodeRef)
        )
    {
        return Ok(None);
    }
    let value = session.value(&literal, &ty)?;
    Ok(Some((key, value)))
}

/// `--guard <sigma>,<tau>[,lag=<ms>][,predicate=<key>]` — a GUARD edge's
/// params (SPEC-01 §19 DEC-13): σ first, τ second, then the named ones in
/// any order. `predicate` is the key of a rule declared in the schema —
/// never a predicate call, which would be schema defined on a command line
/// (P3); a call is refused with the way out (`rule create`).
fn guard_params(spec: &str) -> Result<GuardParams, CliError> {
    let parts: Vec<&str> = spec.split(',').map(str::trim).collect();
    let mut sigma = None;
    let mut tau = None;
    let mut lag_ms = None;
    let mut predicate = None;
    let mut index = 0;
    while let Some(part) = parts.get(index) {
        if let Some(value) = part.strip_prefix("lag=") {
            if !value.is_empty() && value.chars().all(|c| c.is_ascii_digit()) {
                lag_ms = Some(parse_u64(value, "a lag in ms")?);
            } else {
                return Err(usage(format!("`{part}` is not a lag: `with lag <ms>`")));
            }
        } else if let Some(value) = part.strip_prefix("predicate=") {
            // A call — `attr_cmp(amount,gte,5)` — is cut by the very commas
            // this grammar separates its parts with: gather it back whole.
            if value.contains('(') {
                let end = parts[index..]
                    .iter()
                    .position(|later| later.contains(')'))
                    .map_or(parts.len() - 1, |at| index + at);
                let call = parts[index..=end].join(",");
                return Err(predicate_call(
                    call.strip_prefix("predicate=").unwrap_or(&call),
                ));
            }
            predicate = Some(parse_key(value)?);
        } else if sigma.is_none() {
            sigma = Some(parse_key(part)?);
        } else if tau.is_none() {
            tau = Some(parse_key(part)?);
        } else {
            return Err(usage(format!(
                "`{part}` is neither `with lag <ms>` nor `with predicate <key>`"
            )));
        }
        index += 1;
    }
    match (sigma, tau) {
        (Some(sigma), Some(tau)) => Ok(GuardParams {
            sigma,
            tau,
            lag_ms,
            predicate,
        }),
        _ => Err(usage(
            "`with guard <value>, <value>` takes two: a state key and a transition key",
        )),
    }
}

/// The refusal of a predicate written where a rule's key goes: it names the
/// call, says why it cannot be taken, and the way out (SPEC-01 §9; P3: no
/// schema is defined on a command line).
pub(crate) fn predicate_call(call: &str) -> CliError {
    usage(format!(
        "`with predicate <key>` takes a rule's key, not a predicate call: `{call}`. \
         A predicate is declared once, in a schema file — `rule create <key> {call}` — \
         applied with `apply schema <file>`; the link then names it: \
         `link <address> to <address> as guard with guard <sigma>, <tau> with predicate <key>`"
    ))
}

fn link(session: &mut Session, words: &[String]) -> Result<Reply, CliError> {
    let args = Args::parse(words, &["kind", "aux", "guard"], &[]).map_err(arg)?;
    let [src, dst] = positionals::<2>(&args, ["source node id", "target node id"])?;
    let kind = match args.flag("kind") {
        Some("and") => kinds::AND,
        Some("or") => kinds::OR,
        Some("kofn") => kinds::KOFN,
        Some("guard") => kinds::GUARD,
        Some("inhibit") => kinds::INHIBIT,
        Some("xor") => kinds::XOR,
        Some("mirror") => kinds::MIRROR,
        Some("weighted") => kinds::WEIGHTED,
        Some(other) => {
            return Err(usage(format!(
                "`{other}` is not an edge kind: and | or | kofn | guard | inhibit | xor | mirror | weighted"
            )));
        }
        None => return Err(usage("link needs --kind")),
    };
    let aux = match args.flag("aux") {
        Some(aux) => u32::try_from(parse_u64(aux, "an edge parameter")?)
            .map_err(|_| usage("`aux` is over u32"))?,
        None => 0,
    };
    let guard = match args.flag("guard") {
        Some(spec) => Some(guard_params(spec)?),
        None => None,
    };
    session.execute(Command::Link {
        src: parse_node(src)?,
        dst: parse_node(dst)?,
        kind,
        aux,
        guard,
    })
}

fn append_rows(session: &mut Session, words: &[String]) -> Result<Reply, CliError> {
    let args = Args::parse(words, &["set", "rows"], &[]).map_err(arg)?;
    let node = node_arg(&args)?;
    let set = parse_key(
        args.flag("set")
            .ok_or_else(|| usage("append-rows needs --set <table_set>"))?,
    )?;
    let rows_text = args
        .flag("rows")
        .ok_or_else(|| usage("append-rows needs --rows `<cells>[;<cells>…]`"))?;
    let mut rows = Vec::new();
    for row in split_top_level(rows_text, ';').map_err(|e| usage(e.to_string()))? {
        if row.trim().is_empty() {
            continue;
        }
        let mut k_skip = 0u32;
        let mut cells = Vec::new();
        for cell in split_top_level(row, ',').map_err(|e| usage(e.to_string()))? {
            let cell = cell.trim();
            if let Some(skip) = cell.strip_prefix("skip=") {
                k_skip = u32::try_from(parse_u64(skip, "a k_skip")?)
                    .map_err(|_| usage("`skip` is over u32"))?;
            } else {
                cells.push(attr_value(session, cell)?.ok_or_else(|| {
                    usage("`none` clears a `node_ref`'s cell: `set node <address> <attr> none`")
                })?);
            }
        }
        rows.push(Row { k_skip, cells });
    }
    if rows.is_empty() {
        return Err(usage("--rows names no row"));
    }
    session.execute(Command::RowAppend { node, set, rows })
}

/// The cells of a sentence — `append cells to <address> <vector> [for keys
/// ( … )] values ( … )` — with the keys the sentence named, or none for the
/// next keys.
pub(crate) fn cells(
    session: &mut Session,
    node: icelatte_tx::kernel::Address,
    attr: &str,
    cells: Vec<(Option<u64>, String)>,
) -> Result<Reply, CliError> {
    let mut words = vec![node.0, attr.to_string()];
    for (k, value) in cells {
        words.push(match k {
            Some(k) => format!("{k}={value}"),
            None => value,
        });
    }
    append_cells(session, &words)
}

/// The rows of a sentence — `append rows to <address> in <table_set> rows
/// ( … )`.
pub(crate) fn rows(
    session: &mut Session,
    to: &str,
    set: &str,
    rows: &[icelatte_cli::sentence::Row],
) -> Result<Reply, CliError> {
    let mut parsed = Vec::new();
    for row in rows {
        let mut cells = Vec::new();
        for (attr, value) in &row.cells {
            cells.push(
                attr_value(session, &format!("{attr}={value}"))?.ok_or_else(|| {
                    usage("`none` clears a `node_ref`'s cell: `set node <address> <attr> none`")
                })?,
            );
        }
        parsed.push(Row {
            k_skip: row.skip,
            cells,
        });
    }
    if parsed.is_empty() {
        return Err(usage("`rows ( … )` names no row"));
    }
    session.execute(Command::RowAppend {
        node: parse_node(to)?,
        set: parse_key(set)?,
        rows: parsed,
    })
}

/// `append-cells <id> <attr> [k=]value …`: a bare value takes the next `k`
/// (one past the attribute's greatest), `k=value` names it.
pub(crate) fn append_cells(session: &mut Session, words: &[String]) -> Result<Reply, CliError> {
    let args = Args::parse(words, &[], &[]).map_err(arg)?;
    let positionals = args.positional();
    if positionals.len() < 3 {
        return Err(usage(
            "append-cells takes <node id> <attribute> and at least one [k=]value",
        ));
    }
    let node = parse_node(&positionals[0])?;
    let (attr, ty) = session.attr_type(&positionals[1])?;
    let AttrType::Vector { elem } = &ty else {
        return Err(CliError::Refused(icelatte_tx::KernelError::new(
            icelatte_tx::codes::NOT_APPENDABLE,
            format!("attribute `{attr}` is not a vector"),
            "append-cells appends to a vector attribute".to_string(),
        )));
    };
    let mut next = session.next_k(node.clone(), &attr)?;
    let mut cells = Vec::new();
    for word in &positionals[2..] {
        let (k, literal) = match word.split_once('=') {
            Some((k, literal)) => (parse_u64(k, "a key `k`")?, literal),
            None => {
                let k = next;
                next += 1;
                (k, word.as_str())
            }
        };
        let value = value::parse_elem(literal, elem, session.catalog())
            .map_err(|e| usage(e.to_string()))?;
        cells.push((k, value));
    }
    session.execute(Command::CellsAppend { node, attr, cells })
}

fn action(session: &mut Session, words: &[String]) -> Result<Reply, CliError> {
    let args = Args::parse(words, &["actor", "payload"], &[]).map_err(arg)?;
    let [node, transition] = positionals::<2>(&args, ["node id", "transition key"])?;
    let actor = match args.flag("actor") {
        None => ActorClass::Human,
        Some("human") => ActorClass::Human,
        Some("agent") => ActorClass::Agent,
        Some(other) => {
            return Err(usage(format!(
                "`{other}` is not an actor: human | agent (the engine's actors are not invoked)"
            )));
        }
    };
    let transition = parse_key(transition)?;
    let payload = match args.flag("payload") {
        None => None,
        Some(literal) => {
            let declared = session
                .catalog()
                .transitions
                .get(&transition)
                .ok_or_else(|| {
                    unknown(
                        "transition",
                        transition.as_str(),
                        session
                            .catalog()
                            .transitions
                            .keys()
                            .map(|k| k.as_str().to_string()),
                    )
                })?
                .payload_type
                .clone();
            // A payload on a transition that declares none is taken as a
            // string; whether it is admitted is the kernel's decision.
            let ty = match declared {
                Some(record) => AttrType::Record(record),
                None => AttrType::Scalar(icelatte_schema::entities::ScalarType::String),
            };
            Some(value::parse(literal, &ty, session.catalog()).map_err(|e| usage(e.to_string()))?)
        }
    };
    session.execute(Command::Action {
        node: parse_node(node)?,
        transition,
        actor,
        payload,
    })
}

/// `--role`, `--subject`, `--target` — shared by the verbs and schema files.
pub fn grant(args: &Args) -> Result<Grant, CliError> {
    let required = |name: &str| -> Result<&str, CliError> {
        args.flag(name)
            .ok_or_else(|| usage(format!("this command needs --{name}")))
    };
    let target = match required("target")? {
        "database" => GrantTarget::Database,
        other => match other.split_once(':') {
            Some(("graph", key)) => GrantTarget::Graph(parse_key(key)?),
            Some(("node", id)) => GrantTarget::Node(parse_reference(id)?),
            _ => {
                return Err(usage(
                    "--target takes `database`, `graph:<key>` or `node:<id>`",
                ));
            }
        },
    };
    Ok(Grant {
        role: parse_key(required("role")?)?,
        subject: required("subject")?.to_string(),
        target,
    })
}

/// A reply as a record — the same fields in text and JSON.
///
/// A node is printed by its reference: the text form of RFC 9562 (SPEC-01
/// §19 DEC-70 (1), (11)) — alone in a pipe and in JSON Lines; on a
/// terminal with its alias and its path beside it, where they are known
/// (TERMINAL-PRESENTATION §9).
pub(crate) fn reply_record(reply: &Reply, out: &mut Out, session: &Session) {
    let named = |node: &icelatte_core::ids::NodeRef| {
        let reference = node.text();
        if !out.is_terminal() || out.is_json() {
            return reference;
        }
        match session.describe(node) {
            described if !described.is_empty() => format!("{described} {reference}"),
            _ => reference,
        }
    };
    let fields: Vec<(&str, Json)> = match reply {
        Reply::Created(node) => vec![("node", text(named(node)))],
        Reply::Addressed { node, path } => {
            vec![("node", text(named(node))), ("path", text(path.as_str()))]
        }
        Reply::Edge(edge) => vec![("edge", Json::from(*edge))],
        Reply::Attr { node } => vec![("node", text(named(node))), ("set", Json::Bool(true))],
        Reply::Rows {
            node,
            first_k,
            count,
        } => vec![
            ("node", text(named(node))),
            ("first_k", Json::from(*first_k)),
            ("count", Json::from(*count)),
        ],
        Reply::Action {
            node,
            from,
            to,
            spawned,
            cancelled,
        } => vec![
            ("node", text(named(node))),
            ("from", text(from.as_str())),
            ("to", text(to.as_str())),
            (
                "spawned",
                Json::Array(spawned.iter().map(|n| text(n.text())).collect()),
            ),
            ("cancelled", Json::from(cancelled.len())),
        ],
        Reply::Schema { epoch } => vec![("schema_epoch", Json::from(*epoch))],
        Reply::Advanced { to_us, fired } => vec![
            ("to_us", Json::from(*to_us)),
            ("fired", Json::from(fired.len())),
            (
                "firings",
                Json::Array(
                    fired
                        .iter()
                        .map(|(node, transition)| {
                            Json::String(format!("{node}:{}", transition.as_str()))
                        })
                        .collect(),
                ),
            ),
        ],
        Reply::Ok => vec![("ok", Json::Bool(true))],
    };
    out.record(&fields);
}
