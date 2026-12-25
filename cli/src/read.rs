//! The SPEC-02 §8 reads and the §9 watch, in both library and client modes:
//! `snapshot`, `read-node`, `cursor`, `blockers`, `history`, `watch`.
//!
//! Every cursor kind is one ascending `(node_id, k)` sequence over every
//! graph (SPEC-02 §12.13). A one-shot `cursor` opens, drains every page and
//! closes (`--max-rows` bounds it); in a script `cursor open|fetch|close`
//! pages by id. `watch` drains retained events from an LSN.

use crate::app::CliError;
use crate::command::Mode;
use crate::session::{Session, parse_key, parse_node, parse_u64};
use icelatte_cli::args::{ArgError, Args};
use icelatte_cli::output::{Dual, Out, absent};
use icelatte_cli::value::{self, to_json};
use icelatte_client::read::{
    AlignedRow, ColumnRow, CursorPage, DecodedSnapshot, SnapshotCell, SnapshotVector,
};
use icelatte_core::ids::NodeRef;
use icelatte_core::value::Value;
use icelatte_schema::entities::AttrType;
use icelatte_schema::key::Key;
use icelatte_tx::read::{AlignedFilter, KeyScope};
use icelatte_tx::{CursorFilter, EventKind, Selector};
use serde_json::Value as Json;
use std::collections::BTreeMap;

fn arg(e: ArgError) -> CliError {
    CliError::Usage(e.to_string())
}

fn usage(message: impl Into<String>) -> CliError {
    CliError::Usage(message.into())
}

/// `None` is a JSON null — an empty cell in text.
fn nullable(text: Option<impl Into<Json>>) -> Json {
    text.map(Into::into).unwrap_or(Json::Null)
}

/// The type of an attribute by key, for rendering enum/record cells by value.
fn ty_of(session: &Session, attr: &str) -> Option<AttrType> {
    let key = Key::parse(attr).ok()?;
    session
        .catalog()
        .attributes
        .get(&key)
        .map(|def| def.attr_type.clone())
}

pub fn dispatch(
    session: &mut Session,
    mode: Mode,
    verb: &str,
    words: &[String],
    out: &mut Out,
) -> Result<(), CliError> {
    match verb {
        "snapshot" => snapshot(session, words, out),
        "read-node" => {
            let args = Args::parse(words, &[], &[]).map_err(arg)?;
            let node = parse_node(args.one_positional("node id").map_err(arg)?)?;
            node_read(session, node, out)
        }
        "cursor" => cursor(session, mode, words, out),
        "blockers" => {
            let args = Args::parse(words, &[], &[]).map_err(arg)?;
            let node = parse_node(args.one_positional("node id").map_err(arg)?)?;
            let entries = session.blockers(node)?;
            let rows: Vec<Vec<Dual>> = entries
                .iter()
                .map(|b| {
                    vec![
                        b.kind.clone().into(),
                        nullable(b.transition.clone()).into(),
                        b.detail.clone().into(),
                    ]
                })
                .collect();
            out.table(&["kind", "transition", "detail"], &rows);
            Ok(())
        }
        "history" => {
            let args = Args::parse(words, &["from", "to"], &[]).map_err(arg)?;
            let node = parse_node(args.one_positional("node id").map_err(arg)?)?;
            let range = match (args.flag("from"), args.flag("to")) {
                (None, None) => None,
                (from, to) => Some((
                    from.map(|v| parse_u64(v, "an LSN"))
                        .transpose()?
                        .unwrap_or(0),
                    to.map(|v| parse_u64(v, "an LSN"))
                        .transpose()?
                        .unwrap_or(u64::MAX),
                )),
            };
            let events = session.history(node, range)?;
            let rows: Vec<Vec<Dual>> = events
                .iter()
                .map(|e| {
                    vec![
                        e.lsn.into(),
                        e.kind.clone().into(),
                        e.detail.clone().into(),
                        nullable(e.author.clone()).into(),
                    ]
                })
                .collect();
            out.table(&["lsn", "kind", "detail", "author"], &rows);
            Ok(())
        }
        "alias-of" => alias_of(session, words, out),
        "watch" => watch(session, mode, words, out),
        other => Err(usage(format!(
            "unknown command `{other}`; `icelatte-cli --help` lists the commands"
        ))),
    }
}

// -- snapshot ---------------------------------------------------------------

const NODE_COLUMNS: [&str; 7] = ["kind", "node", "graph", "type", "state", "epoch", "parent"];

/// The nodes an answer names, as a terminal shows them beside their
/// references — `@alias /path` where they exist (TERMINAL-PRESENTATION §9;
/// DEC-74). Read for this answer alone; a pipe and JSON Lines are shown
/// nothing of it.
fn name_nodes(
    session: &mut Session,
    nodes: impl IntoIterator<Item = NodeRef>,
    out: &mut Out,
) -> Result<(), CliError> {
    if !out.is_terminal() || out.is_json() {
        return Ok(());
    }
    let nodes: std::collections::BTreeSet<NodeRef> = nodes.into_iter().collect();
    out.name_nodes(session.labels(&nodes)?);
    Ok(())
}

/// `alias-of <address>` (DEC-74): the node's alias, or that it has none.
fn alias_of(session: &mut Session, words: &[String], out: &mut Out) -> Result<(), CliError> {
    let args = Args::parse(words, &[], &[]).map_err(arg)?;
    let node = parse_node(args.one_positional("node id").map_err(arg)?)?;
    let alias = session.alias_of(node)?;
    let said = |none: Json| match &alias {
        Some(alias) => Json::String(alias.clone()),
        None if out.is_json() => none,
        None => Json::String("none".to_string()),
    };
    out.record(&[("alias", said(Json::Null))]);
    Ok(())
}
const EDGE_COLUMNS: [&str; 6] = ["kind", "edge", "src", "dst", "kind_id", "aux"];
const SCALAR_COLUMNS: [&str; 6] = ["kind", "node", "attr", "k", "lsn", "value"];

fn snapshot(session: &mut Session, words: &[String], out: &mut Out) -> Result<(), CliError> {
    let args = Args::parse(words, &["graph", "subtree", "at-epoch"], &[]).map_err(arg)?;
    args.no_positionals().map_err(arg)?;
    let graph = args.flag("graph").map(parse_key).transpose()?;
    let subtree = args.flag("subtree").map(parse_node).transpose()?;
    let at_epoch = args
        .flag("at-epoch")
        .map(|v| parse_u64(v, "an epoch (a COMMIT LSN)"))
        .transpose()?;
    let view = session.snapshot(graph, subtree, at_epoch)?;
    name_nodes(
        session,
        view.nodes
            .iter()
            .flat_map(|n| [Some(n.node), n.parent])
            .flatten()
            .chain(view.edges.iter().flat_map(|e| [e.src, e.dst]))
            .chain(view.scalars.iter().map(|c| c.node))
            .chain(view.vectors.iter().map(|v| v.node)),
        out,
    )?;
    out.record(&[
        ("kind", Json::String("snapshot".into())),
        ("epoch", Json::from(view.epoch)),
    ]);
    let nodes: Vec<Vec<Dual>> = view
        .nodes
        .iter()
        .map(|n| {
            vec![
                "node".into(),
                n.node.into(),
                nullable((!n.graph.is_empty()).then(|| n.graph.clone())).into(),
                nullable(n.type_key.clone()).into(),
                nullable(n.state.clone()).into(),
                n.epoch.into(),
                n.parent
                    .map(|r| Json::String(r.text()))
                    .unwrap_or(Json::Null)
                    .into(),
            ]
        })
        .collect();
    let edges: Vec<Vec<Dual>> = view
        .edges
        .iter()
        .map(|e| {
            vec![
                "edge".into(),
                e.edge_id.into(),
                e.src.into(),
                e.dst.into(),
                e.kind_id.into(),
                e.aux.into(),
            ]
        })
        .collect();
    section(out, "nodes", &NODE_COLUMNS, &nodes);
    section(out, "edges", &EDGE_COLUMNS, &edges);
    cells(session, out, &view);
    Ok(())
}

/// The rows of the `scalars` section, in the order they are printed: every
/// cell at `k = 0` and every vector's span, by `(node, attr)` — the node by
/// its row in `nodes`, where the kernel lists it, and the attribute by its
/// key (SPEC-02 §12.47, T-521). A reference orders nothing: it is the
/// kernel's to draw (DEC-77), and two databases that hold the same work list
/// their cells alike.
fn cell_rows(view: &DecodedSnapshot) -> Vec<((NodeRef, String), Option<&SnapshotCell>)> {
    // A node's place is its row in `nodes`: the kernel's own order.
    let place = |node: &NodeRef| {
        view.nodes
            .iter()
            .position(|n| n.node == *node)
            .unwrap_or(usize::MAX)
    };
    let mut by_key: Vec<((NodeRef, String), Option<&SnapshotCell>)> = Vec::new();
    for cell in &view.scalars {
        by_key.push(((cell.node, cell.attr.clone()), Some(cell)));
    }
    for v in &view.vectors {
        let key = (v.node, v.attr.clone());
        if !by_key
            .iter()
            .any(|((node, attr), _)| *node == key.0 && *attr == key.1)
        {
            by_key.push((key, None));
        }
    }
    by_key.sort_by(|((node, attr), _), ((other, other_attr), _)| {
        (place(node), attr).cmp(&(place(other), other_attr))
    });
    by_key
}

/// The `scalars` section: every cell at `k = 0`, each as the attribute's
/// one value — or, for a vector, as the first of the cells it holds, with
/// their count; a vector with no cell at `k = 0` is listed by its count
/// alone. The rows come from [`cell_rows`]: the same in both modes.
fn cells(session: &Session, out: &mut Out, view: &DecodedSnapshot) {
    let mut spans: BTreeMap<(NodeRef, String), &SnapshotVector> = BTreeMap::new();
    for v in &view.vectors {
        spans.insert((v.node, v.attr.clone()), v);
    }
    let by_key = cell_rows(view);
    let mut rows: Vec<Vec<Dual>> = Vec::new();
    for ((node, attr), cell) in by_key {
        let ty = ty_of(session, &attr);
        let span = spans.get(&(node, attr.clone())).copied();
        let (kind, marker) = match (span, cell) {
            (Some(s), Some(_)) => (
                "vector",
                Some(format!(
                    "the first cell of a vector of {}, k {}…{}",
                    s.count, s.first_k, s.last_k
                )),
            ),
            (Some(s), None) => (
                "vector",
                Some(format!(
                    "a vector of {}, k {}…{} — none at k = 0",
                    count_text(s.count),
                    s.first_k,
                    s.last_k
                )),
            ),
            (None, _) => ("scalar", None),
        };
        let shown = cell.map(|c| {
            let literal = value::render(&c.value, ty.as_ref(), session.catalog());
            Dual(
                to_json(&c.value, ty.as_ref(), session.catalog()),
                match &marker {
                    Some(marker) => format!("{literal} ({marker})"),
                    None => literal,
                },
            )
        });
        let attr_field = (!attr.is_empty()).then(|| Json::String(attr.clone()));
        if out.is_json() {
            let mut fields: Vec<(&str, Json)> = vec![
                ("kind", Json::String(kind.into())),
                ("node", Json::String(node.text())),
                ("attr", nullable(attr_field)),
                ("k", cell.map_or(Json::Null, |_| Json::from(0u64))),
                ("lsn", cell.map_or(Json::Null, |c| Json::from(c.lsn))),
                ("value", shown.as_ref().map_or(Json::Null, |v| v.0.clone())),
            ];
            if let Some(s) = span {
                fields.extend([
                    ("count", Json::from(s.count)),
                    ("first_k", Json::from(s.first_k)),
                    ("last_k", Json::from(s.last_k)),
                ]);
            }
            out.record(&fields);
        } else {
            rows.push(vec![
                kind.into(),
                node.into(),
                nullable(attr_field).into(),
                cell.map_or_else(absent, |_| 0u64.into()),
                cell.map_or_else(absent, |c| c.lsn.into()),
                shown.unwrap_or_else(|| {
                    marker.map_or_else(absent, |m| Dual(Json::Null, format!("({m})")))
                }),
            ]);
        }
    }
    if !rows.is_empty() {
        out.note("scalars:");
        out.table(&SCALAR_COLUMNS, &rows);
    }
}

/// `2 cells`, `1 cell`.
fn count_text(count: u64) -> String {
    match count {
        1 => "1 cell".to_string(),
        n => format!("{n} cells"),
    }
}

/// A section of one shape: a heading line in text, nothing in JSON (the
/// `kind` field already says it).
fn section(out: &mut Out, title: &str, columns: &[&str], rows: &[Vec<Dual>]) {
    if rows.is_empty() {
        return;
    }
    out.note(&format!("{title}:"));
    out.table(columns, rows);
}

// -- read-node --------------------------------------------------------------

fn node_read(
    session: &mut Session,
    node: icelatte_tx::kernel::Address,
    out: &mut Out,
) -> Result<(), CliError> {
    let view = session.node_read(node)?;
    name_nodes(
        session,
        [Some(view.node), view.parent].into_iter().flatten(),
        out,
    )?;
    let mut fields: Vec<(&str, Json)> = vec![
        ("node", Json::String(view.node.text())),
        ("path", Json::String(view.path.clone())),
        ("graph", nullable(view.graph.clone())),
        ("type", nullable(view.type_key.clone())),
        ("state", nullable(view.state.clone())),
        ("epoch", Json::from(view.epoch)),
        (
            "parent",
            view.parent
                .map(|r| Json::String(r.text()))
                .unwrap_or(Json::Null),
        ),
    ];
    if out.is_json() {
        let scalars: serde_json::Map<String, Json> = view
            .scalars
            .iter()
            .map(|(attr, value)| {
                (
                    attr.clone(),
                    to_json(value, ty_of(session, attr).as_ref(), session.catalog()),
                )
            })
            .collect();
        let vectors: Vec<Json> = view
            .vectors
            .iter()
            .map(|v| {
                let ty = ty_of(session, &v.attr);
                let pair = |(k, value): &(u64, Value)| {
                    serde_json::json!([k, to_json(value, ty.as_ref(), session.catalog())])
                };
                serde_json::json!({
                    "attr": v.attr,
                    "count": v.count,
                    "first_k": v.first_k,
                    "last_k": v.last_k,
                    "head": v.head.iter().map(pair).collect::<Vec<_>>(),
                    "tail": v.tail.iter().map(pair).collect::<Vec<_>>(),
                })
            })
            .collect();
        fields.push(("scalars", Json::Object(scalars)));
        fields.push(("vectors", Json::Array(vectors)));
        out.record(&fields);
        return Ok(());
    }
    out.record(&fields);
    let scalars: Vec<Vec<Dual>> = view
        .scalars
        .iter()
        .map(|(attr, value)| {
            let literal = value::render(value, ty_of(session, attr).as_ref(), session.catalog());
            vec![attr.clone().into(), Dual(Json::Null, literal)]
        })
        .collect();
    section(out, "scalars", &["attr", "value"], &scalars);
    let vectors: Vec<Vec<Dual>> = view
        .vectors
        .iter()
        .map(|v| {
            let ty = ty_of(session, &v.attr);
            let list = |cells: &[(u64, Value)]| -> String {
                cells
                    .iter()
                    .map(|(k, value)| {
                        format!(
                            "{k}:{}",
                            value::render(value, ty.as_ref(), session.catalog())
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let (head, tail) = (list(&v.head), list(&v.tail));
            vec![
                v.attr.as_str().into(),
                v.count.into(),
                nullable(v.first_k).into(),
                nullable(v.last_k).into(),
                Dual(Json::String(head.clone()), head),
                Dual(Json::String(tail.clone()), tail),
            ]
        })
        .collect();
    section(
        out,
        "vectors",
        &["attr", "count", "first_k", "last_k", "head", "tail"],
        &vectors,
    );
    Ok(())
}

// -- cursors ----------------------------------------------------------------

const CURSOR_FLAGS: [&str; 17] = [
    "attr",
    "kernel",
    "key-type",
    "attrs",
    "scope",
    "where",
    "max-rows",
    "subtree",
    "graph",
    "type",
    "state",
    "attr-presence",
    "set",
    "k-min",
    "k-max",
    "v-min",
    "v-max",
];
const FETCH_FLAGS: [&str; 2] = ["rows", "bytes"];

enum OpenSpec {
    Column {
        attr: Key,
        selector: Selector<icelatte_tx::kernel::Address>,
        filter: CursorFilter,
        kernel: Option<icelatte_tx::read::Kernel>,
    },
    Shared {
        key_type: Key,
        attrs: Option<Vec<Key>>,
        scope: KeyScope<icelatte_tx::kernel::Address>,
        filter: AlignedFilter,
    },
}

fn open_cursor(session: &mut Session, spec: OpenSpec) -> Result<u64, CliError> {
    match spec {
        OpenSpec::Column {
            attr,
            selector,
            filter,
            kernel,
        } => session.cursor_open(attr, selector, filter, kernel),
        OpenSpec::Shared {
            key_type,
            attrs,
            scope,
            filter,
        } => session.shared_cursor_open(key_type, attrs, scope, filter),
    }
}

fn cursor(
    session: &mut Session,
    mode: Mode,
    words: &[String],
    out: &mut Out,
) -> Result<(), CliError> {
    let (first, rest) = words.split_first().ok_or_else(|| {
        usage("cursor takes: <flags> (one-shot) | open <flags> | fetch <id> | close <id>")
    })?;
    let rest: Vec<String> = rest.to_vec();
    match first.as_str() {
        "fetch" => {
            let args = Args::parse(&rest, &FETCH_FLAGS, &[]).map_err(arg)?;
            let id = parse_u64(
                args.one_positional("cursor id").map_err(arg)?,
                "a cursor id",
            )?;
            let (rows, bytes) = fetch_budget(&args)?;
            let (page_rows, remaining) = fetch(session, id, rows, bytes, None, out)?;
            if mode == Mode::Shell && page_rows == 0 && !remaining {
                out.note("(end of cursor)");
            }
            Ok(())
        }
        "close" => {
            let args = Args::parse(&rest, &[], &[]).map_err(arg)?;
            let id = parse_u64(
                args.one_positional("cursor id").map_err(arg)?,
                "a cursor id",
            )?;
            session.cursor_close(id)?;
            out.record(&[("cursor", Json::from(id)), ("closed", Json::Bool(true))]);
            Ok(())
        }
        "open" => {
            let (spec, _) = parse_open(session, &rest)?;
            let id = open_cursor(session, spec)?;
            out.record(&[("cursor", Json::from(id))]);
            Ok(())
        }
        // One-shot: open, drain every page, close.
        _ => {
            let words: Vec<String> = std::iter::once(first.clone()).chain(rest).collect();
            let (spec, max_rows) = parse_open(session, &words)?;
            let id = open_cursor(session, spec)?;
            let mut printed = 0usize;
            loop {
                let left = max_rows.map(|max| max.saturating_sub(printed));
                let (page_rows, remaining) = fetch(session, id, None, None, left, out)?;
                printed += page_rows;
                if !remaining || page_rows == 0 || max_rows.is_some_and(|max| printed >= max) {
                    break;
                }
            }
            session.cursor_close(id)?;
            Ok(())
        }
    }
}

/// `--kernel latest | top:<k>:<greatest|least> | agg:<sum|avg|min|max|count|first|latest>`
/// — the per-node fold over a column cursor's cells (SPEC-02 §12.14).
fn kernel(args: &Args) -> Result<Option<icelatte_tx::read::Kernel>, CliError> {
    let Some(spec) = args.flag("kernel") else {
        return Ok(None);
    };
    let fns = "sum|avg|min|max|count|first|latest";
    let parsed = match spec.split_once(':') {
        None if spec == "latest" => icelatte_tx::read::Kernel::LatestPerNode,
        Some(("top", rest)) => {
            let (k, direction) = rest
                .split_once(':')
                .ok_or_else(|| usage("--kernel top takes `top:<k>:<greatest|least>`"))?;
            if !k.chars().all(|c| c.is_ascii_digit()) || k.is_empty() {
                return Err(usage(format!(
                    "`{k}` is not a count: --kernel top:<k>:<greatest|least>"
                )));
            }
            let direction = icelatte_tx::read::Direction::parse(direction)
                .ok_or_else(|| usage("--kernel top takes `top:<k>:<greatest|least>`"))?;
            let k =
                u32::try_from(parse_u64(k, "a count")?).map_err(|_| usage("`k` is over u32"))?;
            icelatte_tx::read::Kernel::TopK { k, direction }
        }
        Some(("agg", f)) => icelatte_tx::read::Kernel::Aggregate {
            f: icelatte_tx::read::AggFn::parse(f)
                .ok_or_else(|| usage(format!("`{f}` is not an aggregate: {fns}")))?,
        },
        _ => {
            return Err(usage(format!(
                "`{spec}` is not a kernel: latest | top:<k>:<greatest|least> | agg:<{fns}>"
            )));
        }
    };
    Ok(Some(parsed))
}

/// The open request from `--attr …` (a column cursor) or `--key-type …`
/// (the key-aligned cursor), and the row cap if any.
fn parse_open(session: &Session, words: &[String]) -> Result<(OpenSpec, Option<usize>), CliError> {
    let args = Args::parse_with(words, &CURSOR_FLAGS, &[], &["where"]).map_err(arg)?;
    args.no_positionals().map_err(arg)?;
    let max_rows = match args.flag("max-rows") {
        Some(rows) => Some(
            usize::try_from(parse_u64(rows, "a row count")?)
                .map_err(|_| usage("`max-rows` is too large"))?,
        ),
        None => None,
    };
    let spec = match (args.flag("attr"), args.flag("key-type")) {
        (Some(attr), None) => {
            let (attr, ty) = session.attr_type(attr)?;
            OpenSpec::Column {
                attr,
                selector: selector(&args)?,
                filter: filter(session, &args, &ty)?,
                kernel: kernel(&args)?,
            }
        }
        (None, Some(key_type)) => {
            if args.has("v-min") || args.has("v-max") {
                return Err(usage(
                    "a key-aligned cursor filters per attribute: --where attr=min..max",
                ));
            }
            if args.flag("kernel").is_some() {
                return Err(usage(
                    "--kernel folds one attribute's cells: it goes with --attr, not --key-type",
                ));
            }
            let attrs = match args.flag("attrs") {
                Some(list) => Some(
                    list.split(',')
                        .map(parse_key)
                        .collect::<Result<Vec<Key>, CliError>>()?,
                ),
                None => None,
            };
            let scope = match args.flag("scope") {
                None | Some("all") => KeyScope::KeyType,
                Some(scope) => match scope.split_once(':') {
                    Some(("node", id)) => KeyScope::Node(parse_node(id)?),
                    Some(("subtree", id)) => KeyScope::Subtree(parse_node(id)?),
                    _ => {
                        return Err(usage("--scope takes `all`, `node:<id>` or `subtree:<id>`"));
                    }
                },
            };
            let mut aligned = AlignedFilter::default();
            if args.has("k-min") || args.has("k-max") {
                aligned.k = Some((
                    args.flag("k-min")
                        .map(|v| parse_u64(v, "a key"))
                        .transpose()?
                        .unwrap_or(0),
                    args.flag("k-max")
                        .map(|v| parse_u64(v, "a key"))
                        .transpose()?
                        .unwrap_or(u64::MAX),
                ));
            }
            for clause in args.all("where") {
                let Some((attr, bounds)) = clause.split_once('=') else {
                    return Err(usage(format!("`{clause}` is not a filter: attr=min..max")));
                };
                let (attr, ty) = session.attr_type(attr)?;
                let (lo, hi) = bounds
                    .split_once("..")
                    .ok_or_else(|| usage(format!("`{clause}` takes attr=min..max")))?;
                let parse = |literal: &str| -> Result<Value, CliError> {
                    value::parse(literal, &ty, session.catalog())
                        .map_err(|e| usage(format!("`{clause}`: {e}")))
                };
                aligned.values.insert(attr, (parse(lo)?, parse(hi)?));
            }
            OpenSpec::Shared {
                key_type: parse_key(key_type)?,
                attrs,
                scope,
                filter: aligned,
            }
        }
        (Some(_), Some(_)) => {
            return Err(usage(
                "a cursor reads one attribute (--attr) or a key type (--key-type), not both",
            ));
        }
        (None, None) => return Err(usage("a cursor needs --attr <key> or --key-type <key>")),
    };
    Ok((spec, max_rows))
}

/// The node selector flags — one at a time.
fn selector(args: &Args) -> Result<Selector<icelatte_tx::kernel::Address>, CliError> {
    let mut chosen = Vec::new();
    if let Some(s) = args.flag("subtree") {
        chosen.push(Selector::Subtree(parse_node(s)?));
    }
    if let Some(g) = args.flag("graph") {
        chosen.push(Selector::Graph(parse_key(g)?));
    }
    if let Some(t) = args.flag("type") {
        chosen.push(Selector::TypeScan {
            node_type: parse_key(t)?,
        });
    }
    if let Some(s) = args.flag("state") {
        let (node_type, state) = s
            .split_once(',')
            .ok_or_else(|| usage("--state takes `<type>,<state>`"))?;
        chosen.push(Selector::ByState {
            node_type: parse_key(node_type)?,
            state: parse_key(state)?,
        });
    }
    if let Some(a) = args.flag("attr-presence") {
        chosen.push(Selector::AttrPresence {
            attr: parse_key(a)?,
        });
    }
    if let Some(s) = args.flag("set") {
        chosen.push(Selector::SetPresence { set: parse_key(s)? });
    }
    match chosen.len() {
        0 => Ok(Selector::All),
        1 => Ok(chosen.pop().unwrap_or(Selector::All)),
        _ => Err(usage(
            "a cursor takes one selector: --subtree, --graph, --type, --state, --attr-presence or --set",
        )),
    }
}

/// `--k-min/--k-max` is the key range; a value range needs BOTH `--v-min`
/// and `--v-max`, parsed like the column's cells.
fn filter(session: &Session, args: &Args, ty: &AttrType) -> Result<CursorFilter, CliError> {
    let mut filter = CursorFilter::default();
    if args.has("k-min") || args.has("k-max") {
        filter.k = Some((
            args.flag("k-min")
                .map(|v| parse_u64(v, "a key"))
                .transpose()?
                .unwrap_or(0),
            args.flag("k-max")
                .map(|v| parse_u64(v, "a key"))
                .transpose()?
                .unwrap_or(u64::MAX),
        ));
    }
    match (args.flag("v-min"), args.flag("v-max")) {
        (None, None) => {}
        (Some(lo), Some(hi)) => {
            let parse = |literal: &str, name: &str| -> Result<Value, CliError> {
                value::parse(literal, ty, session.catalog())
                    .map_err(|e| usage(format!("--{name}: {e}")))
            };
            filter.value = Some((parse(lo, "v-min")?, parse(hi, "v-max")?));
        }
        _ => return Err(usage("a value range needs both --v-min and --v-max")),
    }
    Ok(filter)
}

fn fetch_budget(args: &Args) -> Result<(Option<u64>, Option<u64>), CliError> {
    let rows = args
        .flag("rows")
        .map(|text| parse_u64(text, "a row count"))
        .transpose()?;
    let bytes = args
        .flag("bytes")
        .map(|text| parse_u64(text, "a byte count"))
        .transpose()?;
    Ok((rows, bytes))
}

/// One page of a cursor; returns `(rows_printed, remaining)`.
/// `limit` caps the rows printed from this page (a one-shot `--max-rows`).
fn fetch(
    session: &mut Session,
    id: u64,
    rows: Option<u64>,
    bytes: Option<u64>,
    limit: Option<usize>,
    out: &mut Out,
) -> Result<(usize, bool), CliError> {
    match session.cursor_fetch(id, rows, bytes)? {
        CursorPage::Column {
            attr,
            rows,
            remaining,
        } => {
            column_rows(session, &attr, &rows, limit, out)?;
            Ok((limit.unwrap_or(usize::MAX).min(rows.len()), remaining))
        }
        CursorPage::Aligned {
            columns,
            rows,
            remaining,
            ..
        } => {
            aligned_rows(session, &columns, &rows, limit, out)?;
            Ok((limit.unwrap_or(usize::MAX).min(rows.len()), remaining))
        }
    }
}

/// A column batch rendered through its column's type.
fn column_rows(
    session: &mut Session,
    attr: &str,
    batch_rows: &[ColumnRow],
    limit: Option<usize>,
    out: &mut Out,
) -> Result<(), CliError> {
    name_nodes(session, batch_rows.iter().map(|row| row.node), out)?;
    let ty = ty_of(session, attr);
    let rows: Vec<Vec<Dual>> = batch_rows
        .iter()
        .take(limit.unwrap_or(usize::MAX))
        .map(|row| {
            let literal = value::render(&row.value, ty.as_ref(), session.catalog());
            vec![
                row.node.into(),
                row.k.into(),
                row.lsn.into(),
                Dual(to_json(&row.value, ty.as_ref(), session.catalog()), literal),
            ]
        })
        .collect();
    out.table(&["node", "k", "lsn", "value"], &rows);
    Ok(())
}

/// A key-aligned batch: `node`, `k`, then one column per attribute in the
/// cursor's order; an absent cell is empty (text) or null (JSON). A present
/// cell carries its LSN — `value@lsn` in text, `{"lsn","value"}` in JSON.
fn aligned_rows(
    session: &mut Session,
    attr_columns: &[String],
    batch_rows: &[AlignedRow],
    limit: Option<usize>,
    out: &mut Out,
) -> Result<(), CliError> {
    name_nodes(session, batch_rows.iter().map(|row| row.node), out)?;
    let mut columns: Vec<&str> = vec!["node", "k"];
    columns.extend(attr_columns.iter().map(String::as_str));
    let rows: Vec<Vec<Dual>> = batch_rows
        .iter()
        .take(limit.unwrap_or(usize::MAX))
        .map(|row| {
            let mut cells: Vec<Dual> = vec![row.node.into(), row.k.into()];
            for (attr, present) in attr_columns.iter().zip(&row.cells) {
                let ty = ty_of(session, attr);
                match present {
                    Some(aligned) => {
                        let literal = value::render(&aligned.value, ty.as_ref(), session.catalog());
                        cells.push(Dual(
                            serde_json::json!({
                                "lsn": aligned.lsn,
                                "value": to_json(&aligned.value, ty.as_ref(), session.catalog()),
                            }),
                            format!("{literal}@{}", aligned.lsn),
                        ));
                    }
                    None => cells.push(absent()),
                }
            }
            cells
        })
        .collect();
    out.table(&columns, &rows);
    Ok(())
}

// -- watch --------------------------------------------------------------

fn watch(
    session: &mut Session,
    mode: Mode,
    words: &[String],
    out: &mut Out,
) -> Result<(), CliError> {
    if let Some((first, rest)) = words.split_first()
        && matches!(first.as_str(), "sub" | "unsub" | "list")
    {
        if mode != Mode::Shell {
            return Err(usage(format!(
                "`watch {first}` lives inside an interactive `shell` session — start one with `icelatte-cli … shell`"
            )));
        }
        return match first.as_str() {
            "sub" => {
                let args = Args::parse(rest, &["since", "kinds", "subtree"], &[]).map_err(arg)?;
                args.no_positionals().map_err(arg)?;
                let since = args
                    .flag("since")
                    .map(|v| parse_u64(v, "an LSN"))
                    .transpose()?;
                let (kinds, include_timer) = match args.flag("kinds") {
                    Some(list) => parse_live_kinds(list)?,
                    None => (Vec::new(), false),
                };
                let subtree = args.flag("subtree").map(parse_node).transpose()?;
                let (watch_id, current_epoch) =
                    session.watch_sub(since, &kinds, include_timer, subtree)?;
                out.record(&[
                    ("watch_id", Json::from(watch_id)),
                    ("current_epoch", Json::from(current_epoch)),
                    ("subscribed", Json::Bool(true)),
                ]);
                Ok(())
            }
            "unsub" => {
                let args = Args::parse(rest, &[], &[]).map_err(arg)?;
                let id = parse_u64(args.one_positional("watch id").map_err(arg)?, "a watch id")?;
                session.watch_unsub(id)?;
                out.record(&[
                    ("watch_id", Json::from(id)),
                    ("unsubscribed", Json::Bool(true)),
                ]);
                Ok(())
            }
            "list" => {
                Args::parse(rest, &[], &[])
                    .map_err(arg)?
                    .no_positionals()
                    .map_err(arg)?;
                list_watches(session, out);
                Ok(())
            }
            _ => Ok(()),
        };
    }

    let args = Args::parse(words, &["since", "kinds", "subtree", "max"], &[]).map_err(arg)?;
    args.no_positionals().map_err(arg)?;
    let since = args
        .flag("since")
        .map(|v| parse_u64(v, "an LSN"))
        .transpose()?;
    let max = args
        .flag("max")
        .map(|v| parse_u64(v, "an event count"))
        .transpose()?
        .and_then(|max| usize::try_from(max).ok());
    let kinds: Vec<EventKind> = match args.flag("kinds") {
        Some(list) => list.split(',').map(event_kind).collect::<Result<_, _>>()?,
        None => Vec::new(),
    };
    let subtree = args.flag("subtree").map(parse_node).transpose()?;
    let drain = session.watch(since, &kinds, subtree, max)?;
    name_nodes(session, drain.rows.iter().map(|e| e.node), out)?;
    out.record(&[
        ("kind", Json::String("watch".into())),
        ("since", Json::from(drain.since)),
        ("events", Json::from(drain.rows.len())),
        ("dropped", Json::from(drain.dropped)),
    ]);
    let rows: Vec<Vec<Dual>> = drain
        .rows
        .iter()
        .map(|e| {
            vec![
                e.lsn.into(),
                e.kind.into(),
                e.node.into(),
                nullable(e.transition.clone()).into(),
                nullable(e.enabled.map(|b| b.to_string())).into(),
            ]
        })
        .collect();
    out.table(&["lsn", "kind", "node", "transition", "enabled"], &rows);
    Ok(())
}

/// Print active live watch subscriptions (used by `watch list` and `.watches`).
pub fn list_watches(session: &Session, out: &mut Out) {
    let watches = session.active_watches();
    if watches.is_empty() {
        out.note("(no active watches)");
        return;
    }
    let rows: Vec<Vec<Dual>> = watches
        .iter()
        .map(|w| {
            vec![
                w.watch_id.into(),
                w.kinds_label().into(),
                match &w.subtree {
                    Some(n) => n.0.as_str().into(),
                    None => Dual(Json::Null, "all".into()),
                },
            ]
        })
        .collect();
    out.table(&["watch_id", "kinds", "subtree"], &rows);
}

fn parse_live_kinds(list: &str) -> Result<(Vec<EventKind>, bool), CliError> {
    let mut kinds = Vec::new();
    let mut timer = false;
    for name in list.split(',') {
        match name {
            "timer" => timer = true,
            other => kinds.push(event_kind(other)?),
        }
    }
    Ok((kinds, timer))
}

fn event_kind(name: &str) -> Result<EventKind, CliError> {
    Ok(match name {
        "state" => EventKind::State,
        "attr" => EventKind::Attr,
        "struct" => EventKind::Struct,
        "action" => EventKind::Action,
        "enabled" => EventKind::Enabled,
        other => {
            return Err(usage(format!(
                "`{other}` is not an event kind: state, attr, struct, action, enabled"
            )));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use icelatte_client::read::{DecodedSnapshot, SnapshotNode, SnapshotVector};

    fn reference(bits: u128) -> NodeRef {
        NodeRef::from_random_bits(bits)
    }

    fn node(reference: NodeRef) -> SnapshotNode {
        SnapshotNode {
            node: reference,
            graph: "pm".into(),
            type_key: Some("task".into()),
            state: Some("open".into()),
            epoch: 1,
            parent: None,
        }
    }

    /// The cells follow the `nodes` rows whatever the references' text: a
    /// reference is the kernel's to draw, and orders nothing (DEC-77).
    #[test]
    fn the_scalars_follow_the_nodes_rows_not_the_references_text() {
        // The first node's reference sorts after the second's by its text.
        let (first, second) = (reference(u128::MAX - 7), reference(3));
        assert!(first > second);
        let cell = |node: NodeRef, attr: &str| SnapshotCell {
            node,
            attr: attr.into(),
            lsn: 1,
            value: icelatte_core::value::Value::I64(1),
        };
        let view = DecodedSnapshot {
            epoch: 9,
            nodes: vec![node(first), node(second)],
            edges: Vec::new(),
            scalars: vec![
                cell(second, "zeta"),
                cell(first, "title"),
                cell(first, "amount"),
            ],
            vectors: vec![
                SnapshotVector {
                    node: second,
                    attr: "log".into(),
                    count: 3,
                    first_k: 0,
                    last_k: 2,
                },
                SnapshotVector {
                    node: first,
                    attr: "aaa".into(),
                    count: 1,
                    first_k: 5,
                    last_k: 5,
                },
            ],
        };
        let rows = cell_rows(&view);
        let said: Vec<(&str, &str, bool)> = rows
            .iter()
            .map(|((node, attr), cell)| {
                let name = if *node == first { "first" } else { "second" };
                (name, attr.as_str(), cell.is_some())
            })
            .collect();
        assert_eq!(
            said,
            [
                ("first", "aaa", false),
                ("first", "amount", true),
                ("first", "title", true),
                ("second", "log", false),
                ("second", "zeta", true),
            ],
            "by the node's row, then the attribute's key"
        );
    }
}
