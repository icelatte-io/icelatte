//! One open database — what every data command runs against, in either mode
//! (embedded library mode, or network client mode through `icelatte-client`).
//! One-shot: opened for a command and closed with it. Script: opened once, the
//! session of every line (SPEC-02 §5: one process is one session).

use crate::app::{CliError, Global};
use crate::connect::{ClientTarget, client_error};
use icelatte::kernel_options::{kernel_options, monotonic_clock};
use icelatte_client::read::{
    AlignedCell, AlignedRow, Blocker, ColumnCursorOpen, ColumnRow, CursorDirection, CursorKernel,
    CursorPage, CursorSelector, CursorSize, DecodedSnapshot, HistoryEntry, NodeRead,
    Read as ClientRead, Scope as ClientScope, SharedCursorOpen, SharedCursorScope, SnapshotCell,
    SnapshotEdge, SnapshotNode, SnapshotVector, Vector as ClientVector, decode_watch_event,
};
use icelatte_client::request::{Actor, Guard, Request, Row as ClientRow, Target, Txn, ack_of};
use icelatte_core::ids::{NodeId, NodeRef};
use icelatte_core::value::Value;
use icelatte_schema::catalog::Catalog;
use icelatte_schema::entities::{ActorClass, AttrType, GrantTarget, ScalarType};
use icelatte_schema::key::Key;
use icelatte_schema::txn::{SchemaOp, SchemaState};
use icelatte_tx::error::HINT_LIMIT;
use icelatte_tx::kernel::Address;
use icelatte_tx::read::{AlignedFilter, KeyScope};
use icelatte_tx::{Budget, CursorFilter, EventKind, Kernel, ReadReply, Reply, Selector, Subject};

/// An address as the wire carries it (SPEC-02 §12.64 (a), §12.66): a
/// reference by its shape is a reference's 16 bytes; anything else travels
/// as it was written, for the host to resolve.
fn client_node(address: &Address) -> icelatte_client::Node {
    match NodeRef::parse_text(&address.0) {
        Some(reference) => icelatte_client::Node::Reference(reference),
        None => icelatte_client::Node::Address(address.0.clone()),
    }
}

/// The subject the embedded mode reads as: the library-mode host, trusted
/// (SPEC-02 §12.18) — the session's context is still its own.
fn host() -> Subject {
    Subject::trusted("host")
}

/// A command as the tool builds it: every node an address as it was written
/// (SPEC-02 §12.66), resolved by the kernel — or carried to the host, which
/// has the kernel resolve it — in the session's context.
pub type Command = icelatte_tx::Command<Address>;

/// A read as the tool builds it: every node an address as it was written.
pub type Read = icelatte_tx::Read<Address>;
use icelatte_wire::operator::Txn as WireTxn;
use icelatte_wire::reads::notice_tags;
use icelatte_wire::watches::EventKind as WireEventKind;

/// Unified dry-run row (same shape from embedded `OpResult` and wire `PlanRow`).
#[derive(Debug, Clone)]
pub struct PlanRowInfo {
    pub op_index: usize,
    pub accepted: bool,
    pub error: Option<String>,
    pub r13: Option<String>,
}

/// Unified `checkpoint` report.
#[derive(Debug, Clone, Copy)]
pub struct CheckpointInfo {
    pub generation: u64,
    pub snapshot_id: u64,
    pub parts: u64,
    pub cells: u64,
    pub created_lsn: u64,
}

/// Unified `reindex` report.
#[derive(Debug, Clone, Copy)]
pub struct ReindexInfo {
    pub views: u64,
    pub rebuilds: u64,
}

/// Unified `status` report.
#[derive(Debug, Clone)]
pub struct StatusInfo {
    pub key: String,
    pub version: String,
    pub database_id: u32,
    pub generation: u64,
    pub snapshot_id: u64,
    pub schema_epoch: u64,
    pub last_lsn: u64,
    pub logical_us: u64,
    pub journal_bytes_since_checkpoint: u64,
    pub auto_checkpoints: u64,
    pub checkpoint_failures: u64,
    pub cursors_open: u64,
    pub index_hits: u64,
    pub index_scans: u64,
    pub in_txn: bool,
}

/// One watch event row as rendered by `watch`.
#[derive(Debug, Clone)]
pub struct WatchRow {
    pub lsn: u64,
    pub kind: &'static str,
    pub node: NodeRef,
    pub transition: Option<String>,
    pub enabled: Option<bool>,
}

/// Answer of `watch` (embedded buffer drain or wire backlog drain).
#[derive(Debug, Clone)]
pub struct WatchDrain {
    pub since: u64,
    pub dropped: u64,
    pub rows: Vec<WatchRow>,
}

/// An active live watch subscription in an interactive shell (T-519).
#[derive(Debug, Clone)]
pub struct LiveWatch {
    pub watch_id: u64,
    pub kinds: Vec<EventKind>,
    pub include_timer: bool,
    pub subtree: Option<Address>,
    cursor_lsn: u64,
}

impl LiveWatch {
    pub fn kinds_label(&self) -> String {
        if self.kinds.is_empty() && !self.include_timer {
            return "all".to_string();
        }
        let mut names: Vec<&'static str> = self.kinds.iter().map(|k| event_kind_name(*k)).collect();
        if self.include_timer {
            names.push("timer");
        }
        names.join(",")
    }
}

/// One live watch event ready to print in the shell (T-519).
#[derive(Debug, Clone)]
pub struct LiveEvent {
    pub watch_id: u64,
    pub lsn: u64,
    pub kind: &'static str,
    pub node: NodeRef,
    pub transition: Option<String>,
    pub enabled: Option<bool>,
}

/// One flow-control watch notice from the server (SPEC-02 §6; T-519).
#[derive(Debug, Clone)]
pub struct LiveNotice {
    pub watch_id: u64,
    pub kind: &'static str,
}

/// Prompt indicator for explicit transaction state in the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxnPrompt {
    None,
    Open,
    Aborted,
}

enum Backend {
    Embedded {
        kernel: Box<Kernel>,
        subject: String,
        database: String,
        window: Budget,
    },
    Client {
        client: Option<Box<icelatte_client::Session<icelatte_client::Stream>>>,
        database: String,
        schema: Box<SchemaState>,
        opened_epoch: u64,
        server_version: String,
        txn_prompt: TxnPrompt,
    },
}

pub struct Session {
    backend: Backend,
    /// The session's context as the last `context` answer carried it
    /// (SPEC-02 §12.66) — what the prompt reads the base from.
    context: Vec<(String, String)>,
    /// The path the last answer carried with its node — a creation's, a
    /// rename's, a move's (SPEC-02 §12.65): what a terminal shows beside
    /// that node's reference in the client mode, where nothing else reads
    /// a node's path by reference.
    last_path: Option<(NodeRef, String)>,
    watches: Vec<LiveWatch>,
    next_local_watch_id: u64,
    pending_events: Vec<LiveEvent>,
    pending_notices: Vec<LiveNotice>,
}

impl Session {
    /// Open `--db <key>` under `--dir <dir>` with the config's limits (embedded mode).
    pub fn open_embedded(global: &Global) -> Result<Self, CliError> {
        let Some(key) = global.database() else {
            return Err(CliError::Usage(
                "this command acts on a database and needs --db <key>".into(),
            ));
        };
        let config = global.config()?;
        let host = icelatte::host::Host::open(global.data_dir()?)?;
        let (kernel, _) = host.open_database(key, kernel_options(&config, monotonic_clock()))?;
        let network = &config.network;
        let window = Budget {
            rows: if network.cursor_window_rows == 0 {
                usize::MAX
            } else {
                network.cursor_window_rows as usize
            },
            bytes: usize::try_from(network.cursor_window_bytes).unwrap_or(usize::MAX),
        };
        Ok(Self {
            backend: Backend::Embedded {
                kernel: Box::new(kernel),
                subject: global.subject().to_string(),
                database: key.to_string(),
                window,
            },
            context: Vec::new(),
            last_path: None,
            watches: Vec::new(),
            next_local_watch_id: 0,
            pending_events: Vec::new(),
            pending_notices: Vec::new(),
        })
    }

    /// Connect to a serving Host over the wire (client mode, T-516).
    pub fn open_client(target: &ClientTarget) -> Result<Self, CliError> {
        let mut client = crate::connect::open(target)?;
        let database = target.connection.dbname.clone().unwrap_or_default();
        let server_version = client
            .params()
            .server_version
            .clone()
            .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
        let initial = client.schema_read(None).map_err(client_error)?;
        let schema = SchemaState {
            catalog: initial.catalog,
            deprecations: initial.deprecations,
            ops_log: Vec::new(),
        };
        Ok(Self {
            backend: Backend::Client {
                client: Some(Box::new(client)),
                database,
                schema: Box::new(schema),
                opened_epoch: initial.epoch,
                server_version,
                txn_prompt: TxnPrompt::None,
            },
            context: Vec::new(),
            last_path: None,
            watches: Vec::new(),
            next_local_watch_id: 0,
            pending_events: Vec::new(),
            pending_notices: Vec::new(),
        })
    }

    pub fn database_key(&self) -> &str {
        match &self.backend {
            Backend::Embedded { database, .. } | Backend::Client { database, .. } => database,
        }
    }

    pub fn is_client(&self) -> bool {
        matches!(self.backend, Backend::Client { .. })
    }

    pub fn txn_prompt(&self) -> TxnPrompt {
        match &self.backend {
            Backend::Embedded { kernel, .. } => {
                if kernel.txn_ended(0).is_some() {
                    TxnPrompt::Aborted
                } else if kernel.in_txn(0) {
                    TxnPrompt::Open
                } else {
                    TxnPrompt::None
                }
            }
            Backend::Client { txn_prompt, .. } => *txn_prompt,
        }
    }

    /// Run `database list|status|create|drop` on the open client session (T-519).
    pub fn database_client(
        &mut self,
        words: &[String],
        out: &mut icelatte_cli::output::Out,
    ) -> Result<(), CliError> {
        match &mut self.backend {
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                crate::app::database_client(c, words, out)
            }
            Backend::Embedded { .. } => Err(CliError::Usage(
                "`database` manages the Host registry outside a single-database shell; \
                 run `icelatte-cli --dir <dir> database …`"
                    .into(),
            )),
        }
    }

    /// Open, run, close — one-shot in embedded mode.
    pub fn once_embedded<T>(
        global: &Global,
        body: impl FnOnce(&mut Session) -> Result<T, CliError>,
    ) -> Result<T, CliError> {
        let mut session = Session::open_embedded(global)?;
        let out = body(&mut session);
        let closed = session.close();
        let value = out?;
        closed?;
        Ok(value)
    }

    /// Connect, run, BYE — one-shot in client mode.
    pub fn once_client<T>(
        target: &ClientTarget,
        body: impl FnOnce(&mut Session) -> Result<T, CliError>,
    ) -> Result<T, CliError> {
        let mut session = Session::open_client(target)?;
        let out = body(&mut session);
        let closed = session.close();
        let value = out?;
        closed?;
        Ok(value)
    }

    /// Close the kernel (embedded) or send BYE (client).
    pub fn close(mut self) -> Result<(), CliError> {
        match &mut self.backend {
            Backend::Embedded { .. } => {
                if let Backend::Embedded { kernel, .. } = self.backend {
                    kernel.close()?;
                }
                Ok(())
            }
            Backend::Client { client, .. } => {
                if let Some(c) = client.take() {
                    c.bye().map_err(client_error)?;
                }
                Ok(())
            }
        }
    }

    pub fn catalog(&self) -> &Catalog {
        match &self.backend {
            Backend::Embedded { kernel, .. } => &kernel.state().schema.catalog,
            Backend::Client { schema, .. } => &schema.catalog,
        }
    }

    pub fn schema_state(&self) -> &SchemaState {
        match &self.backend {
            Backend::Embedded { kernel, .. } => &kernel.state().schema,
            Backend::Client { schema, .. } => schema.as_ref(),
        }
    }

    fn refresh_client_schema(&mut self) -> Result<(), CliError> {
        if let Backend::Client {
            client: Some(c),
            schema,
            ..
        } = &mut self.backend
        {
            let fresh = c.schema_read(None).map_err(client_error)?;
            schema.catalog = fresh.catalog;
            schema.deprecations = fresh.deprecations;
        }
        Ok(())
    }

    /// The session's context (SPEC-02 §12.66): with neither a key nor a
    /// value the whole of it, with a key alone that entry, with both the
    /// value set — the answer is what the frame carried.
    pub fn context(
        &mut self,
        key: Option<&Key>,
        value: Option<&str>,
    ) -> Result<Vec<(String, String)>, CliError> {
        let rows = match &mut self.backend {
            Backend::Embedded { kernel, .. } => kernel.context(0, key, value)?,
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let req = Request::Context {
                    key: key.map(|k| k.as_str().to_string()),
                    value: value.map(str::to_string),
                };
                let ack = ack_of(&req.send_with(c).map_err(client_error)?).map_err(client_error)?;
                ack.context
            }
        };
        // A setting or a whole reading is the context as it stands now.
        if value.is_some() || key.is_none() {
            self.context = rows.clone();
        }
        Ok(rows)
    }

    /// How a terminal names a node beside its reference (SPEC-02 §12.66;
    /// TERMINAL-PRESENTATION §9): its alias and its path where they exist,
    /// `@alias /path`; empty when neither is known here.
    pub fn describe(&self, node: &NodeRef) -> String {
        let known = match &self.backend {
            Backend::Embedded { kernel, .. } => Some(
                [
                    kernel.alias_of(node).map(|a| format!("@{a}")),
                    kernel.path_of(node).ok(),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<String>>()
                .join(" "),
            ),
            // The wire carries a path with the answers that make it — a
            // creation, a rename, a move; nothing else of a node's is read
            // by reference yet.
            Backend::Client { .. } => self
                .last_path
                .as_ref()
                .filter(|(answered, _)| answered == node)
                .map(|(_, path)| path.clone()),
        };
        known.unwrap_or_default()
    }

    /// The graph a node lives in, read by its address — `None` when the
    /// reply carries none.
    pub fn graph_of(&mut self, node: Address) -> Result<Option<Key>, CliError> {
        let graph = self.node_read(node)?.graph;
        Ok(graph.and_then(|graph| Key::parse(graph).ok()))
    }

    /// An address resolved to the node's reference: what a frame names a
    /// node by, where a command takes a reference and not an address.
    pub fn resolve(&mut self, node: Address) -> Result<NodeRef, CliError> {
        Ok(self.node_read(node)?.node)
    }

    /// A value as a line writes it (SPEC-02 §12.67 (6)): a node by its
    /// address — `@alias`, a path, a reference — or as the flags write it,
    /// `node:<address>`; resolved here, for a frame names a node by its
    /// reference (§12.66). Every other literal follows its type's grammar.
    pub fn value(&mut self, literal: &str, ty: &AttrType) -> Result<Value, CliError> {
        match ty {
            AttrType::Scalar(ScalarType::NodeRef) => {
                let address = literal.strip_prefix("node:").unwrap_or(literal);
                let address = parse_node(address).map_err(|_| {
                    CliError::Usage(format!(
                        "`{literal}` is not a node_ref: a node by its address — a reference, a UUID in \
                         version 4's layout, `@<alias>`, `/…` or `.…` — as `node:<address>` or bare"
                    ))
                })?;
                Ok(Value::NodeRef(self.resolve(address)?))
            }
            _ => icelatte_cli::value::parse(literal, ty, self.catalog())
                .map_err(|e| CliError::Usage(e.to_string())),
        }
    }

    /// A node's alias (`ALIAS_OF`, DEC-74): `None` when it has none.
    pub fn alias_of(&mut self, node: Address) -> Result<Option<String>, CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                match kernel.read_addressed(0, &host(), &Read::AliasOf { node })? {
                    ReadReply::Alias(alias) => Ok(alias.map(|alias| alias.as_str().to_string())),
                    other => Err(CliError::Internal(format!(
                        "ALIAS_OF answered another kind: {other:?}"
                    ))),
                }
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let alias =
                    icelatte_client::read::alias_of(c, client_node(&node)).map_err(client_error)?;
                Ok(alias)
            }
        }
    }

    /// The nodes of an answer as a terminal names them (TERMINAL-
    /// PRESENTATION §9; DEC-74): by reference text, `@alias /path` where
    /// they exist. The embedded mode asks the kernel; the client mode asks
    /// the host for every node, pipelined.
    pub fn labels(
        &mut self,
        nodes: &std::collections::BTreeSet<NodeRef>,
    ) -> Result<std::collections::BTreeMap<String, String>, CliError> {
        let nodes: Vec<NodeRef> = nodes.iter().copied().collect();
        let labels = match &mut self.backend {
            Backend::Embedded { kernel, .. } => nodes
                .iter()
                .map(|node| {
                    (
                        node.text(),
                        [
                            kernel.alias_of(node).map(|a| format!("@{a}")),
                            kernel.path_of(node).ok(),
                        ]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<String>>()
                        .join(" "),
                    )
                })
                .collect(),
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let labels = icelatte_client::read::labels_of(c, &nodes).map_err(client_error)?;
                nodes
                    .iter()
                    .zip(labels)
                    .map(|(node, (alias, path))| {
                        (
                            node.text(),
                            [alias.map(|a| format!("@{a}")), Some(path)]
                                .into_iter()
                                .flatten()
                                .collect::<Vec<String>>()
                                .join(" "),
                        )
                    })
                    .collect()
            }
        };
        Ok(labels)
    }

    /// What the prompt shows of the context: the base a relative path is
    /// read against, when one is named — its path (SPEC-02 §12.66).
    pub fn base_label(&self) -> String {
        let path = match &self.backend {
            Backend::Embedded { kernel, .. } => kernel
                .context_of(0)
                .base()
                .and_then(|base| kernel.path_of(&base).ok()),
            Backend::Client { .. } => None,
        };
        let written = self
            .context
            .iter()
            .find(|(key, _)| key == icelatte_tx::state::CONTEXT_ROOT)
            .map(|(_, value)| value.clone());
        path.or(written)
            .map(|base| format!(" {base}"))
            .unwrap_or_default()
    }

    /// Execute one write/meta/time command.
    pub fn execute(&mut self, command: Command) -> Result<Reply, CliError> {
        let outcome = self.execute_inner(command);
        if let Err(CliError::Refused(_)) = &outcome
            && let Backend::Client { txn_prompt, .. } = &mut self.backend
            && *txn_prompt == TxnPrompt::Open
        {
            *txn_prompt = TxnPrompt::Aborted;
        }
        outcome
    }

    fn execute_inner(&mut self, command: Command) -> Result<Reply, CliError> {
        match &mut self.backend {
            Backend::Embedded {
                kernel, subject, ..
            } => Ok(kernel.execute_addressed(0, &Subject::trusted(subject.as_str()), &command)?),
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let mut refresh = false;
                let reply: Reply = match command {
                    Command::CreateNode {
                        graph,
                        node_type,
                        parent,
                        name,
                        attrs,
                    } => {
                        let req = Request::CreateNode {
                            graph: graph.as_str().to_string(),
                            node_type: node_type.as_str().to_string(),
                            parent: parent.map(|a| client_node(&a)),
                            name: name.map(|k| k.as_str().to_string()),
                            attrs: attrs
                                .into_iter()
                                .map(|(k, v)| (k.as_str().to_string(), v))
                                .collect(),
                        };
                        let ack = ack_of(&req.send_with(c).map_err(client_error)?)
                            .map_err(client_error)?;
                        let node = ack.node.ok_or_else(|| {
                            CliError::Internal("CREATE_NODE ACK carried no node reference".into())
                        })?;
                        self.last_path = ack.path.map(|path| (node, path));
                        Reply::Created(node)
                    }
                    Command::DeleteNode { node, cascade } => {
                        let req = Request::DeleteNode {
                            node: client_node(&node),
                            cascade,
                        };
                        let _ = req.send_with(c).map_err(client_error)?;
                        Reply::Ok
                    }
                    Command::RenameNode { node, name } => {
                        let req = Request::RenameNode {
                            node: client_node(&node),
                            name: name.as_str().to_string(),
                        };
                        let ack = ack_of(&req.send_with(c).map_err(client_error)?)
                            .map_err(client_error)?;
                        let node = ack.node.ok_or_else(|| {
                            CliError::Internal("RENAME_NODE ACK carried no node".into())
                        })?;
                        let path = ack.path.ok_or_else(|| {
                            CliError::Internal("RENAME_NODE ACK carried no path".into())
                        })?;
                        self.last_path = Some((node, path.clone()));
                        Reply::Addressed { node, path }
                    }
                    Command::MoveNode { node, parent } => {
                        let req = Request::MoveNode {
                            node: client_node(&node),
                            parent: client_node(&parent),
                        };
                        let ack = ack_of(&req.send_with(c).map_err(client_error)?)
                            .map_err(client_error)?;
                        let node = ack.node.ok_or_else(|| {
                            CliError::Internal("MOVE_NODE ACK carried no node".into())
                        })?;
                        let path = ack.path.ok_or_else(|| {
                            CliError::Internal("MOVE_NODE ACK carried no path".into())
                        })?;
                        self.last_path = Some((node, path.clone()));
                        Reply::Addressed { node, path }
                    }
                    Command::SetAlias { alias, node } => {
                        let req = Request::SetAlias {
                            alias: alias.as_str().to_string(),
                            node: node.map(|a| client_node(&a)),
                        };
                        let _ = req.send_with(c).map_err(client_error)?;
                        Reply::Ok
                    }
                    Command::Link {
                        src,
                        dst,
                        kind,
                        aux,
                        guard,
                    } => {
                        let req = Request::Link {
                            src: client_node(&src),
                            dst: client_node(&dst),
                            kind,
                            aux,
                            guard: guard.map(|g| Guard {
                                sigma: g.sigma.as_str().to_string(),
                                tau: g.tau.as_str().to_string(),
                                lag_ms: g.lag_ms,
                                predicate: g.predicate.map(|p| p.as_str().to_string()),
                            }),
                        };
                        let ack = ack_of(&req.send_with(c).map_err(client_error)?)
                            .map_err(client_error)?;
                        let edge = ack.edge.ok_or_else(|| {
                            CliError::Internal("LINK ACK carried no edge id".into())
                        })?;
                        Reply::Edge(edge)
                    }
                    Command::Unlink { edge } => {
                        let _ = Request::Unlink { edge }
                            .send_with(c)
                            .map_err(client_error)?;
                        Reply::Ok
                    }
                    Command::AttrSet { node, attr, value } => {
                        let req = Request::AttrSet {
                            node: client_node(&node),
                            attr: attr.as_str().to_string(),
                            value,
                        };
                        let ack = ack_of(&req.send_with(c).map_err(client_error)?)
                            .map_err(client_error)?;
                        Reply::Attr {
                            node: ack.node.ok_or_else(|| {
                                CliError::Internal("ATTR_SET ACK carried no node".into())
                            })?,
                        }
                    }
                    Command::ClearAttr { node, attr } => {
                        let req = Request::ClearAttr {
                            node: client_node(&node),
                            attr: attr.as_str().to_string(),
                        };
                        let ack = ack_of(&req.send_with(c).map_err(client_error)?)
                            .map_err(client_error)?;
                        Reply::Attr {
                            node: ack.node.ok_or_else(|| {
                                CliError::Internal("ATTR_SET ACK carried no node".into())
                            })?,
                        }
                    }
                    Command::RowAppend { node, set, rows } => {
                        let req = Request::RowAppend {
                            node: client_node(&node),
                            table_set: set.as_str().to_string(),
                            rows: rows
                                .into_iter()
                                .map(|r| ClientRow {
                                    k_skip: r.k_skip,
                                    cells: r
                                        .cells
                                        .into_iter()
                                        .map(|(k, v)| (k.as_str().to_string(), v))
                                        .collect(),
                                })
                                .collect(),
                        };
                        let ack = ack_of(&req.send_with(c).map_err(client_error)?)
                            .map_err(client_error)?;
                        let appended = ack.appended.ok_or_else(|| {
                            CliError::Internal(
                                "ROW_APPEND ACK carried no first_k/count (host < 1.1)".into(),
                            )
                        })?;
                        Reply::Rows {
                            node: ack.node.ok_or_else(|| {
                                CliError::Internal("ROW_APPEND ACK carried no node".into())
                            })?,
                            first_k: appended.first_k,
                            count: appended.count,
                        }
                    }
                    Command::CellsAppend { node, attr, cells } => {
                        let req = Request::CellsAppend {
                            node: client_node(&node),
                            attr: attr.as_str().to_string(),
                            cells,
                        };
                        let ack = ack_of(&req.send_with(c).map_err(client_error)?)
                            .map_err(client_error)?;
                        Reply::Attr {
                            node: ack.node.ok_or_else(|| {
                                CliError::Internal("CELLS_APPEND ACK carried no node".into())
                            })?,
                        }
                    }
                    Command::Action {
                        node,
                        transition,
                        actor,
                        payload,
                    } => {
                        let wire_actor = match actor {
                            ActorClass::Human => Actor::Human,
                            ActorClass::Agent => Actor::Agent,
                            other => {
                                return Err(CliError::Usage(format!(
                                    "actor `{other:?}` cannot be invoked over the wire"
                                )));
                            }
                        };
                        let req = Request::Action {
                            node: client_node(&node),
                            transition: transition.as_str().to_string(),
                            actor: wire_actor,
                            payload,
                        };
                        let ack = ack_of(&req.send_with(c).map_err(client_error)?)
                            .map_err(client_error)?;
                        let to_text = ack.state.ok_or_else(|| {
                            CliError::Internal("ACTION ACK carried no target state".into())
                        })?;
                        let acted = ack.acted.ok_or_else(|| {
                            CliError::Internal(
                                "ACTION ACK carried no from/spawned/cancelled (host < 1.1)".into(),
                            )
                        })?;
                        let from = Key::parse(&acted.from).map_err(|e| {
                            CliError::Internal(format!("ACTION ACK bad `from`: {e}"))
                        })?;
                        let to = Key::parse(&to_text)
                            .map_err(|e| CliError::Internal(format!("ACTION ACK bad `to`: {e}")))?;
                        Reply::Action {
                            node: ack.node.ok_or_else(|| {
                                CliError::Internal("ACTION ACK carried no node".into())
                            })?,
                            from,
                            to,
                            spawned: acted.spawned,
                            cancelled: acted.cancelled,
                        }
                    }
                    Command::Grant { grant } => {
                        refresh = true;
                        let req = Request::Grant {
                            role: grant.role.as_str().to_string(),
                            subject: grant.subject,
                            target: map_target(grant.target),
                        };
                        let _ = req.send_with(c).map_err(client_error)?;
                        Reply::Ok
                    }
                    Command::Revoke {
                        role,
                        subject,
                        target,
                    } => {
                        refresh = true;
                        let req = Request::Revoke {
                            role: role.as_str().to_string(),
                            subject,
                            target: map_target(target),
                        };
                        let _ = req.send_with(c).map_err(client_error)?;
                        Reply::Ok
                    }
                    Command::SchemaTxn { ops } => {
                        refresh = true;
                        let ack = ack_of(
                            &Request::SchemaTxn { ops }
                                .send_with(c)
                                .map_err(client_error)?,
                        )
                        .map_err(client_error)?;
                        let epoch = ack.schema_epoch.ok_or_else(|| {
                            CliError::Internal("SCHEMA_TXN ACK carried no schema_epoch".into())
                        })?;
                        Reply::Schema { epoch }
                    }
                    Command::AdvanceTime { to_us } => {
                        let advanced = c.advance_time(to_us).map_err(client_error)?;
                        let mut fired = Vec::with_capacity(advanced.fired.len());
                        for (n, tr) in advanced.fired {
                            let tr = Key::parse(&tr).map_err(|e| {
                                CliError::Internal(format!("ADVANCE_TIME bad transition: {e}"))
                            })?;
                            fired.push((n, tr));
                        }
                        Reply::Advanced {
                            to_us: advanced.to_us,
                            fired,
                        }
                    }
                };
                if refresh {
                    // Refresh cached catalog only when not inside an open txn
                    // (a SCHEMA_TXN never joins a txn; a GRANT/REVOKE inside a
                    // txn takes effect on commit, where commit_txn refreshes).
                    let _ = self.refresh_client_schema();
                }
                Ok(reply)
            }
        }
    }

    /// Dry-run schema operations (`schema plan`).
    pub fn schema_plan(&mut self, ops: &[SchemaOp]) -> Result<Vec<PlanRowInfo>, CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => Ok(kernel
                .schema_plan(ops)
                .into_iter()
                .map(|r| PlanRowInfo {
                    op_index: r.op_index,
                    accepted: r.accepted,
                    error: r.error.map(|e| e.to_string()),
                    r13: r.r13.map(|v| v.to_string()),
                })
                .collect()),
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let (rows, _epoch) = c.schema_plan(ops.to_vec()).map_err(client_error)?;
                Ok(rows
                    .into_iter()
                    .map(|r| PlanRowInfo {
                        op_index: r.op_index,
                        accepted: r.accepted,
                        error: r.error,
                        r13: r.r13.map(|(rule, path)| format!("{rule}: {path}")),
                    })
                    .collect())
            }
        }
    }

    pub fn begin_txn(&mut self) -> Result<(), CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => Ok(kernel.begin_txn(0)?),
            Backend::Client {
                client, txn_prompt, ..
            } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let _ = Request::Txn(Txn::Begin)
                    .send_with(c)
                    .map_err(client_error)?;
                *txn_prompt = TxnPrompt::Open;
                Ok(())
            }
        }
    }

    pub fn commit_txn(&mut self) -> Result<(u64, u64), CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                let lsns = kernel.commit_txn(0)?;
                Ok((lsns.first, lsns.last))
            }
            Backend::Client {
                client, txn_prompt, ..
            } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let res = Request::Txn(Txn::Commit).send_with(c).map_err(client_error);
                // DEC-53: commit ends an open or aborted txn whether it succeeds or refuses.
                *txn_prompt = TxnPrompt::None;
                let ack = ack_of(&res?).map_err(client_error)?;
                let lsns = ack.lsns.ok_or_else(|| {
                    CliError::Internal("TXN_COMMIT ACK carried no LSN range".into())
                })?;
                let _ = self.refresh_client_schema();
                Ok(lsns)
            }
        }
    }

    pub fn rollback_txn(&mut self) -> Result<(), CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => Ok(kernel.rollback_txn(0)?),
            Backend::Client {
                client, txn_prompt, ..
            } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let res = Request::Txn(Txn::Rollback)
                    .send_with(c)
                    .map_err(client_error);
                *txn_prompt = TxnPrompt::None;
                let _ = res?;
                Ok(())
            }
        }
    }

    pub fn checkpoint(&mut self) -> Result<CheckpointInfo, CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                let report = kernel.checkpoint()?;
                Ok(CheckpointInfo {
                    generation: report.generation,
                    snapshot_id: report.snapshot_id,
                    parts: report.parts as u64,
                    cells: report.cells,
                    created_lsn: report.created_lsn,
                })
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let report = c.checkpoint().map_err(client_error)?;
                Ok(CheckpointInfo {
                    generation: report.generation,
                    snapshot_id: report.snapshot_id,
                    parts: report.parts,
                    cells: report.cells,
                    created_lsn: report.created_lsn,
                })
            }
        }
    }

    pub fn reindex(&mut self) -> Result<ReindexInfo, CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                kernel.rebuild_indices()?;
                let indices = kernel.state().indices();
                Ok(ReindexInfo {
                    views: indices.views().len() as u64,
                    rebuilds: indices.rebuilds(),
                })
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let report = c.reindex().map_err(client_error)?;
                Ok(ReindexInfo {
                    views: report.views,
                    rebuilds: report.rebuilds,
                })
            }
        }
    }

    pub fn status(&mut self) -> Result<StatusInfo, CliError> {
        match &mut self.backend {
            Backend::Embedded {
                kernel, database, ..
            } => {
                let manifest = kernel.manifest();
                let (generation, snapshot_id) = (manifest.generation, manifest.snapshot_id);
                let schema_epoch = kernel.state().schema.catalog.schema_epoch;
                let (auto, failed) = kernel.auto_checkpoints();
                let stats = kernel.index_stats();
                let cursors = kernel.open_cursors().len() as u64;
                let in_txn = kernel.in_txn(0);
                Ok(StatusInfo {
                    key: database.clone(),
                    version: env!("CARGO_PKG_VERSION").to_string(),
                    database_id: kernel.database_id(),
                    generation,
                    snapshot_id,
                    schema_epoch,
                    last_lsn: kernel.last_lsn(),
                    logical_us: kernel.logical_us(),
                    journal_bytes_since_checkpoint: kernel.journal_bytes_since_checkpoint(),
                    auto_checkpoints: auto,
                    checkpoint_failures: failed,
                    cursors_open: cursors,
                    index_hits: stats.from_index,
                    index_scans: stats.by_scan,
                    in_txn,
                })
            }
            Backend::Client {
                client,
                database,
                server_version,
                ..
            } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let s = c.status().map_err(client_error)?;
                Ok(StatusInfo {
                    key: database.clone(),
                    version: server_version.clone(),
                    database_id: s.database_id,
                    generation: s.generation,
                    snapshot_id: s.snapshot_id,
                    schema_epoch: s.schema_epoch,
                    last_lsn: s.last_lsn,
                    logical_us: s.logical_us,
                    journal_bytes_since_checkpoint: s.journal_bytes_since_checkpoint,
                    auto_checkpoints: s.auto_checkpoints,
                    checkpoint_failures: s.checkpoint_failures,
                    cursors_open: u64::from(s.cursors_open),
                    index_hits: s.index_hits,
                    index_scans: s.index_scans,
                    in_txn: s.txn == WireTxn::Open,
                })
            }
        }
    }

    pub fn snapshot(
        &mut self,
        graph: Option<Key>,
        subtree: Option<Address>,
        at_epoch: Option<u64>,
    ) -> Result<DecodedSnapshot, CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                let ReadReply::Snapshot(view) = kernel.read_addressed(
                    0,
                    &host(),
                    &Read::Snapshot {
                        graph,
                        subtree,
                        at_epoch,
                    },
                )?
                else {
                    return Err(CliError::Internal("SNAPSHOT answered another kind".into()));
                };
                let lineage = kernel.state().schema.attr_id_lineage();
                let attr_name = |id: icelatte_core::ids::AttrId| -> String {
                    lineage
                        .iter()
                        .find(|(_, known)| **known == id)
                        .map(|(k, _)| k.as_str().to_string())
                        .unwrap_or_default()
                };
                // The kernel's read model finds a node by its slot; the tool
                // names it by its reference (SPEC-02 §12.64 (b)).
                // The session's own view names the node: a node its open
                // transaction made is in it (SPEC-02 §12.64).
                let name = |slot: u32| kernel.read_state(0).reference_of(NodeId(slot));
                let nodes = view
                    .nodes
                    .iter()
                    .map(|n| {
                        Ok(SnapshotNode {
                            node: name(n.node)?,
                            graph: view
                                .graphs
                                .get(&n.graph)
                                .map(|k| k.as_str().to_string())
                                .unwrap_or_default(),
                            type_key: n.type_key.as_ref().map(|k| k.as_str().to_string()),
                            state: n.state_key.as_ref().map(|k| k.as_str().to_string()),
                            epoch: n.epoch,
                            parent: n.parent.map(name).transpose()?,
                        })
                    })
                    .collect::<Result<_, CliError>>()?;
                let edges = view
                    .edges
                    .iter()
                    .map(|e| {
                        Ok(SnapshotEdge {
                            edge_id: e.edge_id,
                            src: name(e.src)?,
                            dst: name(e.dst)?,
                            kind: String::new(),
                            aux: e.aux,
                            kind_id: e.kind,
                        })
                    })
                    .collect::<Result<_, CliError>>()?;
                let scalars = view
                    .scalars
                    .iter()
                    .map(|c| {
                        Ok(SnapshotCell {
                            node: name(c.node)?,
                            attr: attr_name(c.attr),
                            lsn: c.lsn,
                            value: c.value.clone(),
                        })
                    })
                    .collect::<Result<_, CliError>>()?;
                let vectors = view
                    .vectors
                    .iter()
                    .map(|((node, attr), span)| {
                        Ok(SnapshotVector {
                            node: name(*node)?,
                            attr: attr_name(*attr),
                            count: span.count,
                            first_k: span.first_k,
                            last_k: span.last_k,
                        })
                    })
                    .collect::<Result<_, CliError>>()?;
                Ok(DecodedSnapshot {
                    epoch: view.epoch,
                    nodes,
                    edges,
                    scalars,
                    vectors,
                })
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let scope = match (graph, subtree) {
                    (Some(_), Some(_)) => {
                        return Err(CliError::Refused(icelatte_tx::KernelError::new(
                            icelatte_tx::codes::INVALID_KEY,
                            "subtree or graph, not both",
                            "a snapshot's scope is one of them, or every node",
                        )));
                    }
                    (Some(g), None) => ClientScope::Graph(g.as_str().to_string()),
                    (None, Some(root)) => ClientScope::Subtree(client_node(&root)),
                    (None, None) => ClientScope::All,
                };
                ClientRead::snapshot(c, scope, at_epoch)
                    .and_then(|s| s.decode())
                    .map_err(client_error)
            }
        }
    }

    pub fn node_read(&mut self, node: Address) -> Result<NodeRead, CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                let ReadReply::Node(view) =
                    kernel.read_addressed(0, &host(), &Read::NodeRead { node })?
                else {
                    return Err(CliError::Internal("NODE_READ answered another kind".into()));
                };
                // The kernel's slots, named by their references.
                // The session's own view names the node: a node its open
                // transaction made is in it (SPEC-02 §12.64).
                let node = |slot: u32| kernel.read_state(0).reference_of(NodeId(slot));
                Ok(NodeRead {
                    node: node(view.node.node)?,
                    path: view.path.clone(),
                    graph: view.graph.map(|k| k.as_str().to_string()),
                    type_key: view.node.type_key.map(|k| k.as_str().to_string()),
                    state: view.node.state_key.map(|k| k.as_str().to_string()),
                    parent: view.node.parent.map(node).transpose()?,
                    epoch: view.node.epoch,
                    scalars: view
                        .scalars
                        .into_iter()
                        .map(|(k, v)| (k.as_str().to_string(), v))
                        .collect(),
                    vectors: view
                        .vectors
                        .into_iter()
                        .map(|v| ClientVector {
                            attr: v.attr.as_str().to_string(),
                            count: v.count,
                            first_k: v.first_k,
                            last_k: v.last_k,
                            head: v.head,
                            tail: v.tail,
                        })
                        .collect(),
                })
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                ClientRead::node(c, client_node(&node)).map_err(client_error)
            }
        }
    }

    pub fn blockers(&mut self, node: Address) -> Result<Vec<Blocker>, CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                let ReadReply::Blockers(entries) =
                    kernel.read_addressed(0, &host(), &Read::Blockers { node })?
                else {
                    return Err(CliError::Internal("BLOCKERS answered another kind".into()));
                };
                Ok(entries
                    .into_iter()
                    .map(|b| Blocker {
                        kind: b.kind.to_string(),
                        transition: b.transition.map(|t| t.as_str().to_string()),
                        detail: b.detail,
                    })
                    .collect())
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                c.blockers(client_node(&node)).map_err(client_error)
            }
        }
    }

    pub fn history(
        &mut self,
        node: Address,
        range: Option<(u64, u64)>,
    ) -> Result<Vec<HistoryEntry>, CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                let ReadReply::History(events) =
                    kernel.read_addressed(0, &host(), &Read::History { node, range })?
                else {
                    return Err(CliError::Internal("HISTORY answered another kind".into()));
                };
                Ok(events
                    .into_iter()
                    .map(|e| HistoryEntry {
                        lsn: e.lsn,
                        kind: e.kind.to_string(),
                        detail: e.detail,
                        author: e.author,
                    })
                    .collect())
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                c.history(client_node(&node), range).map_err(client_error)
            }
        }
    }

    pub fn cursor_open(
        &mut self,
        attr: Key,
        selector: Selector<Address>,
        filter: CursorFilter,
        kernel_fold: Option<icelatte_tx::read::Kernel>,
    ) -> Result<u64, CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                let ReadReply::Cursor(id) = kernel.read_addressed(
                    0,
                    &host(),
                    &Read::CursorOpen {
                        attr,
                        selector,
                        filter,
                        kernel: kernel_fold,
                    },
                )?
                else {
                    return Err(CliError::Internal(
                        "CURSOR_OPEN answered another kind".into(),
                    ));
                };
                Ok(id)
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let wire_selector = match selector {
                    Selector::All => CursorSelector::All,
                    Selector::Graph(g) => CursorSelector::Graph(g.as_str().to_string()),
                    Selector::Subtree(root) => CursorSelector::Subtree(client_node(&root)),
                    Selector::ByState { node_type, state } => CursorSelector::ByState {
                        node_type: node_type.as_str().to_string(),
                        state: state.as_str().to_string(),
                    },
                    Selector::AttrPresence { attr: presence } => {
                        if presence != attr {
                            return Err(CliError::Usage(format!(
                                "over the wire, --attr-presence filters on the cursor's own \
                                 --attr `{attr}`, not a different attribute `{presence}`"
                            )));
                        }
                        CursorSelector::AttrPresence
                    }
                    Selector::TypeScan { node_type } => CursorSelector::TypeScan {
                        node_type: node_type.as_str().to_string(),
                    },
                    Selector::SetPresence { set } => CursorSelector::SetPresence {
                        set: set.as_str().to_string(),
                    },
                };
                let wire_kernel = kernel_fold.map(|k| match k {
                    icelatte_tx::read::Kernel::LatestPerNode => CursorKernel::LatestPerNode,
                    icelatte_tx::read::Kernel::TopK { k, direction } => CursorKernel::TopK {
                        k,
                        direction: match direction {
                            icelatte_tx::read::Direction::Greatest => CursorDirection::Greatest,
                            icelatte_tx::read::Direction::Least => CursorDirection::Least,
                        },
                    },
                    icelatte_tx::read::Kernel::Aggregate { f } => CursorKernel::Aggregate {
                        func: f.name().to_string(),
                    },
                });
                let opened = c
                    .cursor_open(&ColumnCursorOpen {
                        attr: attr.as_str().to_string(),
                        selector: wire_selector,
                        k_range: filter.k,
                        value_range: filter.value,
                        kernel: wire_kernel,
                        window: CursorSize::default(),
                    })
                    .map_err(client_error)?;
                Ok(opened.cursor_id)
            }
        }
    }

    pub fn shared_cursor_open(
        &mut self,
        key_type: Key,
        attrs: Option<Vec<Key>>,
        scope: KeyScope<Address>,
        filter: AlignedFilter,
    ) -> Result<u64, CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                let ReadReply::Cursor(id) = kernel.read_addressed(
                    0,
                    &host(),
                    &Read::SharedCursorOpen {
                        key_type,
                        attrs,
                        scope,
                        filter,
                    },
                )?
                else {
                    return Err(CliError::Internal(
                        "CURSOR_OPEN answered another kind".into(),
                    ));
                };
                Ok(id)
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let wire_scope = match scope {
                    KeyScope::KeyType => SharedCursorScope::KeyType,
                    KeyScope::Subtree(root) => SharedCursorScope::Subtree(client_node(&root)),
                    KeyScope::Node(node) => SharedCursorScope::Node(client_node(&node)),
                };
                let opened = c
                    .shared_cursor_open(&SharedCursorOpen {
                        key_type: key_type.as_str().to_string(),
                        attrs: attrs
                            .map(|list| list.into_iter().map(|k| k.as_str().to_string()).collect()),
                        scope: wire_scope,
                        k_range: filter.k,
                        value_ranges: filter
                            .values
                            .into_iter()
                            .map(|(k, (from, to))| (k.as_str().to_string(), from, to))
                            .collect(),
                        window: CursorSize::default(),
                    })
                    .map_err(client_error)?;
                Ok(opened.cursor_id)
            }
        }
    }

    pub fn cursor_fetch(
        &mut self,
        cursor: u64,
        rows: Option<u64>,
        bytes: Option<u64>,
    ) -> Result<CursorPage, CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, window, .. } => {
                let budget = Budget {
                    rows: match rows {
                        Some(r) => usize::try_from(r)
                            .map_err(|_| CliError::Usage("`rows` is too large".into()))?,
                        None => window.rows,
                    },
                    bytes: match bytes {
                        Some(b) => usize::try_from(b)
                            .map_err(|_| CliError::Usage("`bytes` is too large".into()))?,
                        None => window.bytes,
                    },
                };
                let reply =
                    kernel.read_addressed(0, &host(), &Read::CursorFetch { cursor, budget })?;
                // The session's own view names the node: a node its open
                // transaction made is in it (SPEC-02 §12.64).
                let name = |slot: u32| kernel.read_state(0).reference_of(NodeId(slot));
                match reply {
                    ReadReply::Batch(batch) => Ok(CursorPage::Column {
                        attr: batch.schema.attr.as_str().to_string(),
                        rows: batch
                            .rows
                            .into_iter()
                            .map(|r| {
                                Ok(ColumnRow {
                                    node: name(r.node)?,
                                    k: r.k,
                                    lsn: r.lsn,
                                    value: r.value,
                                })
                            })
                            .collect::<Result<_, CliError>>()?,
                        remaining: batch.remaining,
                    }),
                    ReadReply::AlignedBatch(batch) => Ok(CursorPage::Aligned {
                        key_type: batch.schema.key_type.as_str().to_string(),
                        columns: batch
                            .schema
                            .columns
                            .into_iter()
                            .map(|c| c.attr.as_str().to_string())
                            .collect(),
                        rows: batch
                            .rows
                            .into_iter()
                            .map(|r| {
                                Ok(AlignedRow {
                                    node: name(r.node)?,
                                    k: r.k,
                                    cells: r
                                        .cells
                                        .into_iter()
                                        .map(|opt| {
                                            opt.map(|c| AlignedCell {
                                                lsn: c.lsn,
                                                value: c.value,
                                            })
                                        })
                                        .collect(),
                                })
                            })
                            .collect::<Result<_, CliError>>()?,
                        remaining: batch.remaining,
                    }),
                    _ => Err(CliError::Internal(
                        "CURSOR_FETCH answered another kind".into(),
                    )),
                }
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let rows_u32 = match rows {
                    Some(r) => Some(
                        u32::try_from(r)
                            .map_err(|_| CliError::Usage("`rows` exceeds u32".into()))?,
                    ),
                    None => None,
                };
                c.cursor_fetch(
                    cursor,
                    CursorSize {
                        rows: rows_u32,
                        bytes,
                    },
                )
                .map_err(client_error)
            }
        }
    }

    pub fn cursor_close(&mut self, cursor: u64) -> Result<(), CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                let ReadReply::Closed =
                    kernel.read_addressed(0, &host(), &Read::CursorClose { cursor })?
                else {
                    return Err(CliError::Internal(
                        "CURSOR_CLOSE answered another kind".into(),
                    ));
                };
                Ok(())
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                c.cursor_close(cursor).map_err(client_error)
            }
        }
    }

    pub fn watch(
        &mut self,
        since: Option<u64>,
        kinds: &[EventKind],
        subtree: Option<Address>,
        max: Option<usize>,
    ) -> Result<WatchDrain, CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                let since = since.unwrap_or(0);
                let events = kernel.watch_events_since(since, max.unwrap_or(usize::MAX));
                let dropped = kernel.watch_events_dropped();
                // The subtree's root, resolved to its slot; every node named
                // back by its reference.
                let root = subtree
                    .map(|r| kernel.resolve_address(0, &host(), &r.0))
                    .transpose()?;
                let rows = events
                    .iter()
                    .filter(|e| kinds.is_empty() || kinds.contains(&e.event.kind))
                    .filter(|e| root.is_none_or(|root| kernel.in_subtree(e.event.node, root)))
                    .map(|e| {
                        Ok(WatchRow {
                            lsn: e.lsn,
                            kind: event_kind_name(e.event.kind),
                            node: kernel.reference_of(e.event.node)?,
                            transition: e.event.transition.as_ref().map(|t| t.as_str().to_string()),
                            enabled: e.event.enabled,
                        })
                    })
                    .collect::<Result<_, CliError>>()?;
                Ok(WatchDrain {
                    since,
                    dropped,
                    rows,
                })
            }
            Backend::Client {
                client,
                opened_epoch,
                ..
            } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let mut mask = 0u64;
                for k in kinds {
                    mask |= 1u64 << (*k as u64);
                }
                let reported_since = since.unwrap_or(0);
                // When `--since` is omitted, drain events committed since this
                // session opened (matching embedded mode's process buffer).
                let min_epoch = Some(since.unwrap_or(*opened_epoch).max(1));
                // Preserve any events/notices belonging to active live watches.
                let pre_events = c.events();
                let pre_notices = c.notices();
                let sub = c
                    .watch_sub(mask, min_epoch, subtree.map(|a| client_node(&a)))
                    .map_err(client_error)?;
                // A PING round-trip forces the server to flush queued backlog
                // events before PONG returns; if WATCH_PAUSED arrived, renew
                // credit until WATCH_RESUMED clears it.
                let _ = c.ping().map_err(client_error)?;
                let mut collected = c.events();
                let mut extra_notices = pre_notices;
                loop {
                    let notices = c.notices();
                    let paused = notices.iter().any(|n| {
                        n.get(notice_tags::NOTICE)
                            == Some(&notice_tags::WATCH_PAUSED.to_le_bytes()[..])
                            && n.get_u64(notice_tags::WATCH_ID) == Some(sub.watch_id)
                    });
                    let resumed = notices.iter().any(|n| {
                        n.get(notice_tags::NOTICE)
                            == Some(&notice_tags::WATCH_RESUMED.to_le_bytes()[..])
                            && n.get_u64(notice_tags::WATCH_ID) == Some(sub.watch_id)
                    });
                    for n in notices {
                        if n.get_u64(notice_tags::WATCH_ID) != Some(sub.watch_id) {
                            extra_notices.push(n);
                        }
                    }
                    if !paused || resumed {
                        break;
                    }
                    c.renew().map_err(client_error)?;
                    let _ = c.ping().map_err(client_error)?;
                    collected.extend(c.events());
                }
                c.watch_unsub(sub.watch_id).map_err(client_error)?;
                collected.extend(c.events());

                let mut rows = Vec::new();
                for raw in pre_events.into_iter().chain(collected) {
                    let ev = decode_watch_event(&raw).map_err(client_error)?;
                    if ev.watch_id != sub.watch_id {
                        if self.watches.iter().any(|w| w.watch_id == ev.watch_id) {
                            self.pending_events.push(LiveEvent {
                                watch_id: ev.watch_id,
                                lsn: ev.lsn,
                                kind: wire_event_kind_name(ev.kind),
                                node: ev.node,
                                transition: ev.transition,
                                enabled: ev.enabled,
                            });
                        }
                        continue;
                    }
                    if ev.lsn > sub.current_epoch {
                        continue;
                    }
                    if max.is_none_or(|m| rows.len() < m) {
                        rows.push(WatchRow {
                            lsn: ev.lsn,
                            kind: wire_event_kind_name(ev.kind),
                            node: ev.node,
                            transition: ev.transition,
                            enabled: ev.enabled,
                        });
                    }
                }
                for n in extra_notices {
                    if let Some(notice) = decode_notice(&n) {
                        self.pending_notices.push(notice);
                    }
                }
                Ok(WatchDrain {
                    since: reported_since,
                    dropped: 0,
                    rows,
                })
            }
        }
    }

    /// Subscribe to a live watch inside an interactive shell (SPEC-02 §9; T-519).
    pub fn watch_sub(
        &mut self,
        since: Option<u64>,
        kinds: &[EventKind],
        include_timer: bool,
        subtree: Option<Address>,
    ) -> Result<(u64, u64), CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                self.next_local_watch_id += 1;
                let watch_id = self.next_local_watch_id;
                let current_epoch = kernel.last_lsn();
                let mut cursor_lsn = since.unwrap_or(current_epoch);
                let root_slot = subtree
                    .as_ref()
                    .map(|root| kernel.resolve_address(0, &host(), &root.0))
                    .transpose()?;
                if let Some(start) = since {
                    let backlog = kernel.watch_events_since(start, usize::MAX);
                    for e in &backlog {
                        if e.lsn <= start {
                            continue;
                        }
                        if !kinds.is_empty() && !kinds.contains(&e.event.kind) {
                            continue;
                        }
                        if root_slot.is_some_and(|root| !kernel.in_subtree(e.event.node, root)) {
                            continue;
                        }
                        self.pending_events.push(LiveEvent {
                            watch_id,
                            lsn: e.lsn,
                            kind: event_kind_name(e.event.kind),
                            node: kernel.reference_of(e.event.node)?,
                            transition: e.event.transition.as_ref().map(|t| t.as_str().to_string()),
                            enabled: e.event.enabled,
                        });
                    }
                    cursor_lsn = current_epoch.max(start);
                }
                self.watches.push(LiveWatch {
                    watch_id,
                    kinds: kinds.to_vec(),
                    include_timer,
                    subtree,
                    cursor_lsn,
                });
                Ok((watch_id, current_epoch))
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                let mut mask = 0u64;
                for k in kinds {
                    mask |= 1u64 << (*k as u64);
                }
                if include_timer {
                    mask |= 1u64 << (WireEventKind::Timer as u64);
                }
                let sub = c
                    .watch_sub(mask, since, subtree.clone().map(|a| client_node(&a)))
                    .map_err(client_error)?;
                self.watches.push(LiveWatch {
                    watch_id: sub.watch_id,
                    kinds: kinds.to_vec(),
                    include_timer,
                    subtree,
                    cursor_lsn: sub.current_epoch,
                });
                self.collect_client_live()?;
                Ok((sub.watch_id, sub.current_epoch))
            }
        }
    }

    /// Unsubscribe from a live watch (SPEC-02 §9; T-519).
    pub fn watch_unsub(&mut self, watch_id: u64) -> Result<(), CliError> {
        match &mut self.backend {
            Backend::Embedded { .. } => {
                let before = self.watches.len();
                self.watches.retain(|w| w.watch_id != watch_id);
                if self.watches.len() == before {
                    return Err(CliError::Refused(icelatte_tx::KernelError::new(
                        icelatte_tx::codes::NOT_FOUND,
                        format!("unknown watch {watch_id}"),
                        "list active subscriptions with `watch list` or `.watches`",
                    )));
                }
                Ok(())
            }
            Backend::Client { client, .. } => {
                let c = client
                    .as_mut()
                    .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
                c.watch_unsub(watch_id).map_err(client_error)?;
                self.collect_client_live()?;
                self.watches.retain(|w| w.watch_id != watch_id);
                Ok(())
            }
        }
    }

    /// Active live watch subscriptions in this session.
    pub fn active_watches(&self) -> &[LiveWatch] {
        &self.watches
    }

    /// Poll for server-pushed events, notices, and keepalive PINGs (client
    /// mode) or newly emitted kernel events (embedded mode).
    pub fn poll_live(
        &mut self,
        within: std::time::Duration,
    ) -> Result<(Vec<LiveEvent>, Vec<LiveNotice>), CliError> {
        if let Backend::Client { client, .. } = &mut self.backend {
            let c = client
                .as_mut()
                .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
            let _ = c.poll(within).map_err(client_error)?;
        }
        self.drain_live()
    }

    /// Collect any live events/notices already buffered (after a command or a poll).
    pub fn drain_live(&mut self) -> Result<(Vec<LiveEvent>, Vec<LiveNotice>), CliError> {
        match &mut self.backend {
            Backend::Embedded { kernel, .. } => {
                let last_lsn = kernel.last_lsn();
                for sub in &mut self.watches {
                    let events = kernel.watch_events_since(sub.cursor_lsn, usize::MAX);
                    for e in &events {
                        if e.lsn <= sub.cursor_lsn {
                            continue;
                        }
                        if !sub.kinds.is_empty() && !sub.kinds.contains(&e.event.kind) {
                            continue;
                        }
                        if sub
                            .subtree
                            .as_ref()
                            .map(|root| kernel.resolve_address(0, &host(), &root.0))
                            .transpose()?
                            .is_some_and(|root| !kernel.in_subtree(e.event.node, root))
                        {
                            continue;
                        }
                        self.pending_events.push(LiveEvent {
                            watch_id: sub.watch_id,
                            lsn: e.lsn,
                            kind: event_kind_name(e.event.kind),
                            node: kernel.reference_of(e.event.node)?,
                            transition: e.event.transition.as_ref().map(|t| t.as_str().to_string()),
                            enabled: e.event.enabled,
                        });
                    }
                    if last_lsn > sub.cursor_lsn {
                        sub.cursor_lsn = last_lsn;
                    }
                }
                Ok((
                    std::mem::take(&mut self.pending_events),
                    std::mem::take(&mut self.pending_notices),
                ))
            }
            Backend::Client { .. } => {
                self.collect_client_live()?;
                Ok((
                    std::mem::take(&mut self.pending_events),
                    std::mem::take(&mut self.pending_notices),
                ))
            }
        }
    }

    fn collect_client_live(&mut self) -> Result<(), CliError> {
        let Backend::Client { client, .. } = &mut self.backend else {
            return Ok(());
        };
        let c = client
            .as_mut()
            .ok_or_else(|| CliError::Internal("client session already closed".into()))?;
        let raw_events = c.events();
        let raw_notices = c.notices();
        let mut paused = false;
        for raw in raw_events {
            let ev = decode_watch_event(&raw).map_err(client_error)?;
            self.pending_events.push(LiveEvent {
                watch_id: ev.watch_id,
                lsn: ev.lsn,
                kind: wire_event_kind_name(ev.kind),
                node: ev.node,
                transition: ev.transition,
                enabled: ev.enabled,
            });
        }
        for n in raw_notices {
            if let Some(notice) = decode_notice(&n) {
                if notice.kind == "watch_paused" {
                    paused = true;
                }
                self.pending_notices.push(notice);
            }
        }
        if paused {
            c.renew().map_err(client_error)?;
        }
        Ok(())
    }

    /// The next `k` of a node's vector: one past its greatest, `0` when it
    /// holds none (SPEC-01 DEC-03: the first cell is `k = 0`).
    pub fn next_k(&mut self, node: Address, attr: &Key) -> Result<u64, CliError> {
        let view = self.node_read(node)?;
        Ok(view
            .vectors
            .iter()
            .find(|vector| vector.attr == attr.as_str())
            .and_then(|vector| vector.last_k)
            .map_or(0, |last| last + 1))
    }

    /// A declared attribute's type. An unknown key is refused with the known
    /// keys in the hint (the SPEC-02 §7 hint law, capped).
    pub fn attr_type(&self, attr: &str) -> Result<(Key, AttrType), CliError> {
        let key = parse_key(attr)?;
        match self.catalog().attributes.get(&key) {
            Some(def) => Ok((key, def.attr_type.clone())),
            None => Err(unknown(
                "attribute",
                attr,
                self.catalog()
                    .attributes
                    .keys()
                    .map(|k| k.as_str().to_string()),
            )),
        }
    }
}

fn map_target(target: GrantTarget) -> Target {
    match target {
        GrantTarget::Database => Target::Database,
        GrantTarget::Graph(k) => Target::Graph(k.as_str().to_string()),
        GrantTarget::Node(n) => Target::Node(n),
    }
}

fn event_kind_name(kind: EventKind) -> &'static str {
    match kind {
        EventKind::State => "state",
        EventKind::Attr => "attr",
        EventKind::Struct => "struct",
        EventKind::Action => "action",
        EventKind::Enabled => "enabled",
    }
}

fn wire_event_kind_name(kind: WireEventKind) -> &'static str {
    match kind {
        WireEventKind::State => "state",
        WireEventKind::Attr => "attr",
        WireEventKind::Struct => "struct",
        WireEventKind::Action => "action",
        WireEventKind::Enabled => "enabled",
        WireEventKind::Timer => "timer",
    }
}

fn decode_notice(n: &icelatte_wire::tlv::TlvMap) -> Option<LiveNotice> {
    let watch_id = n.get_u64(notice_tags::WATCH_ID)?;
    let kind = match n.get(notice_tags::NOTICE) {
        Some(b) if b == notice_tags::WATCH_PAUSED.to_le_bytes() => "watch_paused",
        Some(b) if b == notice_tags::WATCH_RESUMED.to_le_bytes() => "watch_resumed",
        _ => return None,
    };
    Some(LiveNotice { watch_id, kind })
}

/// A key outside the grammar is a malformed argument.
pub fn parse_key(text: &str) -> Result<Key, CliError> {
    Key::parse(text).map_err(|e| CliError::Usage(format!("`{text}` is not a key: {e}")))
}

/// A subject's name is a key (SPEC-01 §2; SPEC-02 §12.48): `--subject`,
/// `create user <name>`, `set password for user <name>`, `drop user <name>` and a grant's `to <subject>` all take one.
pub fn parse_subject(text: &str) -> Result<Key, CliError> {
    Key::parse(text).map_err(|e| {
        CliError::Usage(format!(
            "`{text}` is not a valid subject name — a subject's name is a key (a lowercase \
             letter, then lowercase letters, digits or `_`, up to 64): {e}"
        ))
    })
}

/// A node's reference, as a line writes it: a UUID in version 4's layout,
/// read by its shape, with no sign before it (SPEC-02 §12.64) — what a
/// grant's `node:` target takes; a reference is read, never written for a new
/// node (DEC-77).
pub fn parse_reference(text: &str) -> Result<NodeRef, CliError> {
    NodeRef::parse_text(text).ok_or_else(|| {
        CliError::Usage(format!(
            "`{text}` is not a reference: a node is named by its reference, a UUID in \
             version 4's layout (8-4-4-4-12 hexadecimal digits)"
        ))
    })
}

/// Whether a text is an address by the grammar of SPEC-02 §12.66: a
/// reference by its shape, `@<alias>`, an absolute path `/…`, or a relative
/// one `.…`.
pub fn is_address(text: &str) -> bool {
    NodeRef::parse_text(text).is_some()
        || text
            .strip_prefix('@')
            .is_some_and(|alias| Key::parse(alias).is_ok())
        || (text.starts_with('/') && text.len() > 1)
        || (text.starts_with('.') && !text.contains("//"))
}

/// A node, as a line names it: an address (SPEC-02 §12.66) — its reference
/// by the shape, `@<alias>`, `/graph/root/…/name`, or `.…`/`name` against
/// the session's base. The kernel resolves it; what is not the grammar's is
/// refused here, naming what was wrong.
pub fn parse_node(text: &str) -> Result<Address, CliError> {
    if is_address(text) {
        return Ok(Address(text.to_string()));
    }
    // Anything else is a relative path of one segment: a name — the key
    // grammar — or `..`'s like; a word outside it is refused.
    if !text.is_empty() && text.split('/').all(|s| Key::parse(s).is_ok()) {
        return Ok(Address(text.to_string()));
    }
    Err(CliError::Usage(format!(
        "`{text}` is not an address: a node is named by its reference (a UUID in version \
         4's layout, 8-4-4-4-12 hexadecimal digits), `@<alias>`, `/…` or `.…`"
    )))
}

/// An unsigned number.
pub fn parse_u64(text: &str, what: &str) -> Result<u64, CliError> {
    text.parse::<u64>()
        .map_err(|_| CliError::Usage(format!("`{text}` is not {what} (an unsigned number)")))
}

/// `NOT_FOUND` for an unknown name, with the known ones in the hint.
pub fn unknown(what: &str, name: &str, known: impl Iterator<Item = String>) -> CliError {
    let mut hints: Vec<String> = known.take(HINT_LIMIT).collect();
    hints.sort();
    CliError::Refused(icelatte_tx::KernelError::new(
        icelatte_tx::codes::NOT_FOUND,
        format!("unknown {what} `{name}`"),
        if hints.is_empty() {
            "none declared".to_string()
        } else {
            format!("known: {}", hints.join(", "))
        },
    ))
}
