//! Typed write commands (SPEC-02 §7) and their replies — the kernel's
//! library-mode surface.
//!
//! Every surface builds THESE: the wire layer decodes TLV frames into them,
//! the CLI builds them directly. One command semantics for library calls,
//! UDS and TCP (SPEC-02 §1, WPT-1.1). Schema transactions and grants ride
//! the same surface — a command is whatever becomes one journal txn.

use crate::kernel::NodeArg;
use crate::records::{Cell, Row};
use icelatte_core::ids::NodeRef;
use icelatte_core::value::Value;
use icelatte_engine::algebra::GuardParams;
use icelatte_schema::entities::{ActorClass, Grant, GrantTarget};
use icelatte_schema::key::Key;
use icelatte_schema::txn::SchemaOp;

/// A write command. `Δstructure` · `Δattributes` · `εactions`, plus schema
/// and authorization mutations (SPEC-02 §7).
///
/// A node is named by `N`: a [`NodeRef`] — what every surface and every
/// caller names a node by (SPEC-01 §19 DEC-70 (1)) — or, inside the kernel
/// and in its own tests, the slot the reference resolved to ([`NodeArg`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Command<N: NodeArg = NodeRef> {
    /// `CREATE_NODE {graph, type_key, parent?, name?, initial_attrs}` — the
    /// reference is the kernel's alone to draw (SPEC-01 §19 DEC-70 (1),
    /// DEC-77): no surface takes one for a new node, and the reply carries
    /// the one drawn; `name` is the caller's: absent, the kernel names the
    /// node `n` and the reference's digits (SPEC-01 §19 DEC-70 (2)).
    CreateNode {
        graph: Key,
        node_type: Key,
        parent: Option<N>,
        name: Option<Key>,
        attrs: Vec<(Key, Value)>,
    },
    /// `RENAME_NODE {node, name}` — the node's name changes, and with it
    /// the path of every node below it; no cell, edge or grant does
    /// (SPEC-02 §12.65).
    RenameNode { node: N, name: Key },
    /// `MOVE_NODE {node, parent}` — the node, with everything below it,
    /// under another parent (SPEC-02 §12.65).
    MoveNode { node: N, parent: N },
    /// `SET_ALIAS {alias, node?}` — the alias is set on the node, or moved
    /// to it; without a node, removed (SPEC-02 §12.65).
    SetAlias { alias: Key, node: Option<N> },
    /// `DELETE_NODE {node, cascade}`.
    DeleteNode { node: N, cascade: bool },
    /// `LINK {src, dst, kind, params}`. `guard` = a GUARD edge's params —
    /// σ, τ, an optional lag from arming and an optional predicate on the
    /// source (SPEC-01 §19 DEC-13); other kinds carry their params in `aux`.
    Link {
        src: N,
        dst: N,
        kind: u8,
        aux: u32,
        guard: Option<GuardParams>,
    },
    /// `UNLINK {edge}`.
    Unlink { edge: u64 },
    /// `ATTR_SET {node, attr, value}` — scalar / enum / record cells (k = 0).
    AttrSet { node: N, attr: Key, value: Value },
    /// `ATTR_SET {node, attr, value: none}` (SPEC-02 §12.68; SPEC-01 §19
    /// DEC-70 (6)): the `node_ref` cell of an attribute that is not
    /// `required` is cleared — absent from its LSN on, by a journaled record
    /// (SPEC-03 §9.17 (d)). On a `required` attribute, a vector or any other
    /// type it is refused `SCHEMA`, naming the rule.
    ClearAttr { node: N, attr: Key },
    /// `CELLS_APPEND {node, attr, cells}` — point appends to one column.
    CellsAppend {
        node: N,
        attr: Key,
        cells: Vec<Cell>,
    },
    /// `ROW_APPEND {node, table_set, rows}`.
    RowAppend { node: N, set: Key, rows: Vec<Row> },
    /// `ACTION {node, transition_key, payload?, actor_hint}`.
    Action {
        node: N,
        transition: Key,
        actor: ActorClass,
        payload: Option<Value>,
    },
    /// `SCHEMA_TXN {ops}` — atomic; one schema epoch per commit.
    SchemaTxn { ops: Vec<SchemaOp> },
    /// `GRANT {role, subject, target}`.
    Grant { grant: Grant },
    /// `REVOKE {role, subject, target}`.
    Revoke {
        role: Key,
        subject: String,
        target: GrantTarget,
    },
    /// `ADVANCE_TIME {to_us}` — journal time (SPEC-03 §9.12). Monotone: the
    /// Host advances it from its monotonic clock; a `to_us` at or before the
    /// current journal time is refused `NOT_MONOTONE`. Never joins an
    /// explicit txn: time is a global fact, not a session's private view. A
    /// grant-checked subject — a client's word — asks `administer` at the
    /// database (SPEC-02 §12.54, DEC-44).
    AdvanceTime { to_us: u64 },
}

/// The reply to an accepted command (SPEC-04 §3 "Returns" column). A node
/// is named as the command named it — by its reference, what a surface
/// prints and a frame carries (SPEC-01 §19 DEC-70 (1)), never otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply<N: NodeArg = NodeRef> {
    Created(N),
    /// `RENAME_NODE`'s and `MOVE_NODE`'s: the node and the path it has now.
    Addressed {
        node: N,
        path: String,
    },
    Edge(u64),
    Attr {
        node: N,
    },
    Rows {
        node: N,
        first_k: u64,
        count: u32,
    },
    Action {
        node: N,
        from: Key,
        to: Key,
        spawned: Vec<N>,
        cancelled: Vec<(N, String)>,
    },
    Schema {
        epoch: u64,
    },
    /// The time reached and every deadline that fired, in firing order.
    Advanced {
        to_us: u64,
        fired: Vec<(N, Key)>,
    },
    Ok,
}
