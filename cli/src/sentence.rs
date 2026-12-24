//! The sentence — the one grammar of a command line (SPEC-02 §12.67, DEC-70
//! (5), (6); `engineering/NODE-ADDRESSING.md` §5; C1–C8 of
//! `engineering/research/command-grammar-survey.md`). A line is a verb and
//! its slots: every slot is introduced by a word, the order is fixed, a slot
//! that may be absent is omitted whole, the comma is the one separator, a
//! value is one token, and an attribute list is pairs to the end of the
//! line. The three readers — a one-shot command, a script line, the shell —
//! hand their words to [`parse`]; the usage, the help and what Tab offers
//! are printed from the same table ([`usage`], [`help`], [`expecting`]). A
//! line compiles to the frames of today and nothing on the wire changes
//! with the grammar (`SPEC-02` §12.67 (10)).
//!
//! The grammar is code-owned: this module is its only implementation, and
//! `tests/sentence_golden.rs` pins the parse of every sentence of the table.

use std::collections::BTreeMap;
use std::fmt;

/// A line that does not parse against the grammar: a usage error (exit 2,
/// SPEC-02 §12.16) naming the slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage(pub String);

impl fmt::Display for Usage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Usage {}

/// What a value is — the help says it, a completion offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of {
    /// Any one token.
    Any,
    /// A key: a node's name, an alias, a graph's key, a rule's.
    Key,
    /// A node's address (SPEC-02 §12.66): a reference, `@alias`, `/path`, `./…`.
    Address,
    /// A node type's key.
    Type,
    /// A graph's key.
    Graph,
    /// An attribute's key.
    Attr,
    /// An attribute set's key.
    Set,
    /// A state's key.
    State,
    /// A role's key.
    Role,
    /// A subject's name.
    Subject,
    /// A transition's key.
    Transition,
    /// A key type's key.
    KeyType,
    /// An unsigned integer.
    Number,
    /// A file's path.
    File,
    /// A directory's path.
    Dir,
    /// A UUID, in the layout of version 4.
    Uuid,
}

/// How a slot's value is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One token.
    One,
    /// One of the words listed.
    Choice(&'static [&'static str]),
    /// The introducer alone: given or omitted.
    Flag,
    /// `a, b, c` — to the next slot or the end of the line.
    List,
    /// `a, b, c` — each one of the words listed.
    Choices(&'static [&'static str]),
    /// `( a, b, c )`.
    Parens,
    /// `a, b` — two values and the comma between.
    Pair,
    /// `<scalar> <value> {, …}` to the end of the line, a vector's cells as
    /// `<vector> for keys ( … ) values ( … )`.
    Pairs,
    /// `( <row> {, <row>} )`, a row `( [<n> {,}] <scalar> <value> {, …} )`.
    Rows,
    /// `database` · `graph <key>` · `<address>`.
    Target,
    /// `<attr> from <min> to <max> {, …}`.
    Ranges,
    /// `latest` · `top <n> greatest | least` · `aggregate <fn>`.
    Kernel,
    /// Every word to the end of the line.
    Rest,
}

/// One slot of a sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    /// The word or words that introduce it; none for the verb's object,
    /// which stands first.
    pub intro: &'static [&'static str],
    /// Its name — in the usage, in the help and in a refusal.
    pub name: &'static str,
    pub kind: Kind,
    pub of: Of,
    /// A slot in `[ ]` may be omitted whole.
    pub required: bool,
    /// What it is, as `help` prints it.
    pub help: &'static str,
}

/// Where a sentence lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lives {
    /// A command of the data — in every reader.
    Data,
    /// A script's and the shell's: a one-shot command is one process, one session.
    Session,
    /// The shell's alone.
    Shell,
    /// On the Host's files: a one-shot command run on the Host; no session carries it.
    Host,
    /// A one-shot command on the Host, or the shell over the wire.
    Database,
}

/// A sentence of the table: its words, its slots, where it lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verb {
    /// A stable name — what the tests pin and the compile matches on.
    pub id: &'static str,
    /// The words a line starts with.
    pub words: &'static [&'static str],
    /// What the sentence does, in a line.
    pub about: &'static str,
    pub slots: &'static [Slot],
    pub lives: Lives,
    /// One line as it is written.
    pub example: &'static str,
}

macro_rules! slot {
    ($intro:expr, $name:expr, $kind:expr, $of:expr, opt, $help:expr) => {
        Slot {
            intro: &$intro,
            name: $name,
            kind: $kind,
            of: $of,
            required: false,
            help: $help,
        }
    };
    ($intro:expr, $name:expr, $kind:expr, $of:expr, $help:expr) => {
        Slot {
            intro: &$intro,
            name: $name,
            kind: $kind,
            of: $of,
            required: true,
            help: $help,
        }
    };
}

const EDGE_KINDS: &[&str] = &[
    "and", "or", "kofn", "guard", "inhibit", "xor", "mirror", "weighted",
];
const EVENT_KINDS: &[&str] = &["state", "attr", "struct", "action", "enabled", "timer"];
const ACTORS: &[&str] = &["human", "agent"];
const SHAPES: &[&str] = &["compact", "verbose"];
const DIRECTIONS: &[&str] = &["greatest", "least"];
const AGGREGATES: &[&str] = &["sum", "avg", "min", "max", "count", "first", "latest"];

const SET_ASSIGNMENTS: Kind = Kind::Pairs;
const ADDRESS: Of = Of::Address;

/// `of column <attr> …` — the slots after the attribute (SPEC-02 §12.67).
const COLUMN_SLOTS: &[Slot] = &[
    slot!(
        [],
        "attr",
        Kind::One,
        Of::Attr,
        "the attribute whose cells are read, node by node"
    ),
    slot!(
        ["of", "type"],
        "type",
        Kind::One,
        Of::Type,
        opt,
        "the node type, a key of the catalog"
    ),
    slot!(
        ["in", "state"],
        "state",
        Kind::One,
        Of::State,
        opt,
        "a state of that type; with `of type`, the `by_state` selector — one state"
    ),
    slot!(
        ["under"],
        "subtree",
        Kind::One,
        ADDRESS,
        opt,
        "the nodes below a node"
    ),
    slot!(
        ["in", "graph"],
        "graph",
        Kind::One,
        Of::Graph,
        opt,
        "the nodes of a graph"
    ),
    slot!(
        ["with", "attr"],
        "presence",
        Kind::One,
        Of::Attr,
        opt,
        "the nodes that hold a cell of an attribute"
    ),
    slot!(
        ["in", "set"],
        "set",
        Kind::One,
        Of::Set,
        opt,
        "the nodes that hold the set"
    ),
    slot!(
        ["from"],
        "k from",
        Kind::One,
        Of::Number,
        opt,
        "the first key read"
    ),
    slot!(
        ["to"],
        "k to",
        Kind::One,
        Of::Number,
        opt,
        "the last key read"
    ),
    slot!(
        ["on", "value", "from"],
        "value from",
        Kind::One,
        Of::Any,
        opt,
        "the least value read; with `on value to`"
    ),
    slot!(
        ["on", "value", "to"],
        "value to",
        Kind::One,
        Of::Any,
        opt,
        "the greatest value read; with `on value from`"
    ),
    slot!(
        ["with", "kernel"],
        "kernel",
        Kind::Kernel,
        Of::Any,
        opt,
        "the fold over each node's cells of the column"
    ),
    slot!(
        ["limit"],
        "limit",
        Kind::One,
        Of::Number,
        opt,
        "the most rows a one-shot cursor prints"
    ),
];

/// `of key type <key_type> …` — the slots after the key type.
const KEY_SLOTS: &[Slot] = &[
    slot!(
        [],
        "key_type",
        Kind::One,
        Of::KeyType,
        "the key type: every attribute of that key axis is read together"
    ),
    slot!(
        ["showing"],
        "showing",
        Kind::List,
        Of::Attr,
        opt,
        "the attributes read, in their order; every one when omitted"
    ),
    slot!(
        ["of"],
        "of",
        Kind::One,
        ADDRESS,
        opt,
        "one node; not with `under`"
    ),
    slot!(
        ["under"],
        "under",
        Kind::One,
        ADDRESS,
        opt,
        "the nodes below a node; not with `of`"
    ),
    slot!(
        ["where"],
        "where",
        Kind::Ranges,
        Of::Attr,
        opt,
        "an attribute's cells between two values: `<attr> from <min> to <max>`"
    ),
    slot!(
        ["limit"],
        "limit",
        Kind::One,
        Of::Number,
        opt,
        "the most rows a one-shot cursor prints"
    ),
];

/// Every sentence, in the order of the table. Where two share their first
/// words, the longer is tried first.
pub static VERBS: &[Verb] = &[
    Verb {
        id: "create-node",
        words: &["create", "node"],
        about: "make a node, under a parent or as a root of a graph",
        slots: &[
            slot!(
                [],
                "name",
                Kind::One,
                Of::Key,
                "the node's name — the key grammar; unlike the name of any sibling"
            ),
            slot!(
                ["of", "type"],
                "type",
                Kind::One,
                Of::Type,
                "the node type, a key of the catalog"
            ),
            slot!(
                ["under"],
                "parent",
                Kind::One,
                ADDRESS,
                opt,
                "the parent; absent makes the node a root"
            ),
            slot!(
                ["in", "graph"],
                "graph",
                Kind::One,
                Of::Graph,
                opt,
                "the graph; absent takes the parent's, and is required for a root"
            ),
            slot!(
                ["with", "alias"],
                "alias",
                Kind::One,
                Of::Key,
                opt,
                "an alias for the node; unlike any alias, at most one to a node"
            ),
            slot!(
                ["with", "reference"],
                "reference",
                Kind::One,
                Of::Uuid,
                opt,
                "the reference the node is given, in place of the one drawn"
            ),
            slot!(
                ["set"],
                "set",
                SET_ASSIGNMENTS,
                Of::Attr,
                opt,
                "the node's cells: `<scalar> <value>`, or a vector's `<vector> for keys ( … ) values ( … )`"
            ),
        ],
        lives: Lives::Data,
        example: "create node task_42 of type task under /pm/projects/alpha set title 'Fix the tap', amount 12",
    },
    Verb {
        id: "read-node",
        words: &["read", "node"],
        about: "read a node: its state, its scalars, a preview of every vector",
        slots: &[slot!([], "address", Kind::One, ADDRESS, "the node")],
        lives: Lives::Data,
        example: "read node @backlog",
    },
    Verb {
        id: "set-node",
        words: &["set", "node"],
        about: "set cells of a node — one write a pair",
        slots: &[
            slot!([], "address", Kind::One, ADDRESS, "the node"),
            slot!(
                [],
                "set",
                SET_ASSIGNMENTS,
                Of::Attr,
                "the cells: `<scalar> <value> {, <scalar> <value>}`; a node reference is an address, or `none`"
            ),
        ],
        lives: Lives::Data,
        example: "set node /pm/projects/alpha title 'Alpha', owner @bob",
    },
    Verb {
        id: "rename-node",
        words: &["rename", "node"],
        about: "change a node's name, and with it the path of every node below it",
        slots: &[
            slot!([], "address", Kind::One, ADDRESS, "the node"),
            slot!(
                ["to"],
                "name",
                Kind::One,
                Of::Key,
                "the name it takes; unlike the name of any sibling"
            ),
        ],
        lives: Lives::Data,
        example: "rename node @backlog to release",
    },
    Verb {
        id: "move-node",
        words: &["move", "node"],
        about: "move a node, with everything below it, under another parent",
        slots: &[
            slot!([], "address", Kind::One, ADDRESS, "the node"),
            slot!(
                ["under"],
                "parent",
                Kind::One,
                ADDRESS,
                "the parent it goes under"
            ),
        ],
        lives: Lives::Data,
        example: "move node /pm/release/docs under /pm/guide",
    },
    Verb {
        id: "delete-node",
        words: &["delete", "node"],
        about: "delete a node; with `with cascade`, what lies below it too",
        slots: &[
            slot!([], "address", Kind::One, ADDRESS, "the node"),
            slot!(
                ["with", "cascade"],
                "cascade",
                Kind::Flag,
                Of::Any,
                opt,
                "what lies below the node goes with it"
            ),
        ],
        lives: Lives::Data,
        example: "delete node /pm/projects/old with cascade",
    },
    Verb {
        id: "alias-of",
        words: &["alias", "of"],
        about: "read a node's alias, or that it has none",
        slots: &[slot!([], "address", Kind::One, ADDRESS, "the node")],
        lives: Lives::Data,
        example: "alias of /pm/projects/alpha",
    },
    Verb {
        id: "alias",
        words: &["alias"],
        about: "set an alias for a node, or remove it",
        slots: &[
            slot!(
                [],
                "alias",
                Kind::One,
                Of::Key,
                "the alias; unlike any alias in the database"
            ),
            slot!(
                [],
                "address",
                Kind::One,
                ADDRESS,
                "the node it names; `none` removes the alias"
            ),
        ],
        lives: Lives::Data,
        example: "alias backlog /pm/projects/alpha",
    },
    Verb {
        id: "link",
        words: &["link"],
        about: "make a dependency edge between two nodes",
        slots: &[
            slot!([], "from", Kind::One, ADDRESS, "the source node"),
            slot!(["to"], "to", Kind::One, ADDRESS, "the target node"),
            slot!(
                ["as"],
                "kind",
                Kind::Choice(EDGE_KINDS),
                Of::Any,
                "the kind of the edge; a guard's source state first"
            ),
            slot!(
                ["with", "aux"],
                "aux",
                Kind::One,
                Of::Number,
                opt,
                "the edge's parameter"
            ),
            slot!(
                ["with", "guard"],
                "guard",
                Kind::Pair,
                Of::Key,
                opt,
                "a guard's σ and τ: a state key, then a transition key"
            ),
            slot!(
                ["with", "lag"],
                "lag",
                Kind::One,
                Of::Number,
                opt,
                "the guard's lag in milliseconds"
            ),
            slot!(
                ["with", "predicate"],
                "predicate",
                Kind::One,
                Of::Key,
                opt,
                "the key of a rule the guard waits on"
            ),
        ],
        lives: Lives::Data,
        example: "link /pm/tasks/1 to /pm/tasks/2 as guard with guard running, done with lag 500",
    },
    Verb {
        id: "unlink",
        words: &["unlink", "edge"],
        about: "remove a dependency edge",
        slots: &[slot!([], "edge", Kind::One, Of::Number, "the edge's id")],
        lives: Lives::Data,
        example: "unlink edge 7",
    },
    Verb {
        id: "append-cells",
        words: &["append", "cells"],
        about: "append cells to a vector attribute",
        slots: &[
            slot!(["to"], "to", Kind::One, ADDRESS, "the node"),
            slot!([], "vector", Kind::One, Of::Attr, "the vector attribute"),
            slot!(
                ["for", "keys"],
                "keys",
                Kind::Parens,
                Of::Number,
                opt,
                "the keys of the cells, as many as the values; absent, the next keys"
            ),
            slot!(
                ["values"],
                "values",
                Kind::Parens,
                Of::Any,
                "the cells, in the order of their keys"
            ),
        ],
        lives: Lives::Data,
        example: "append cells to /pm/sensors/7 log for keys (0, 1, 2) values (20.1, 20.2, 20.9)",
    },
    Verb {
        id: "append-rows",
        words: &["append", "rows"],
        about: "put rows into a table set of a node",
        slots: &[
            slot!(["to"], "to", Kind::One, ADDRESS, "the node"),
            slot!(["in"], "set", Kind::One, Of::Set, "the table set"),
            slot!(
                ["rows"],
                "rows",
                Kind::Rows,
                Of::Attr,
                "the rows: `( <scalar> <value> {, <scalar> <value>} )`; a row that opens with a bare number skips that many keys"
            ),
        ],
        lives: Lives::Data,
        example: "append rows to /pm/sensors/7 in samples rows ( ( ts 1000, temp 20.1 ), ( 2, ts 1003, temp 20.3 ) )",
    },
    Verb {
        id: "fire",
        words: &["fire"],
        about: "fire a transition on a node — the state moves only so",
        slots: &[
            slot!(
                [],
                "transition",
                Kind::One,
                Of::Transition,
                "the transition"
            ),
            slot!(["on"], "node", Kind::One, ADDRESS, "the node"),
            slot!(
                ["as"],
                "actor",
                Kind::Choice(ACTORS),
                Of::Any,
                opt,
                "who fires it; `human` when omitted"
            ),
            slot!(
                ["with"],
                "payload",
                Kind::One,
                Of::Any,
                opt,
                "the transition's payload, by the literal grammar of its record"
            ),
        ],
        lives: Lives::Data,
        example: "fire complete on /pm/tasks/1 as human with '{ score = 5 }'",
    },
    Verb {
        id: "grant",
        words: &["grant"],
        about: "give a role to a subject on a target",
        slots: &[
            slot!([], "role", Kind::One, Of::Role, "the role"),
            slot!(["to"], "subject", Kind::One, Of::Subject, "the subject"),
            slot!(
                ["on"],
                "target",
                Kind::Target,
                Of::Any,
                "`database`, `graph <key>`, or a node's address"
            ),
        ],
        lives: Lives::Data,
        example: "grant viewer to bob on graph pm",
    },
    Verb {
        id: "revoke",
        words: &["revoke"],
        about: "take a role back from a subject on a target",
        slots: &[
            slot!([], "role", Kind::One, Of::Role, "the role"),
            slot!(["from"], "subject", Kind::One, Of::Subject, "the subject"),
            slot!(
                ["on"],
                "target",
                Kind::Target,
                Of::Any,
                "`database`, `graph <key>`, or a node's address"
            ),
        ],
        lives: Lives::Data,
        example: "revoke viewer from bob on database",
    },
    Verb {
        id: "snapshot",
        words: &["snapshot"],
        about: "nodes, edges and the cells at k = 0, as of one epoch",
        slots: &[
            slot!(
                ["in", "graph"],
                "graph",
                Kind::One,
                Of::Graph,
                opt,
                "one graph"
            ),
            slot!(
                ["under"],
                "subtree",
                Kind::One,
                ADDRESS,
                opt,
                "the nodes below a node"
            ),
            slot!(
                ["at", "epoch"],
                "epoch",
                Kind::One,
                Of::Number,
                opt,
                "an epoch — a COMMIT's LSN; read back to the last checkpoint"
            ),
        ],
        lives: Lives::Data,
        example: "snapshot in graph pm under /pm/projects",
    },
    Verb {
        id: "blockers",
        words: &["blockers", "of"],
        about: "what holds a node back: guards, inhibitions, deadlines, rules",
        slots: &[slot!([], "address", Kind::One, ADDRESS, "the node")],
        lives: Lives::Data,
        example: "blockers of /pm/tasks/1",
    },
    Verb {
        id: "history",
        words: &["history", "of"],
        about: "what moved a node, with the authors",
        slots: &[
            slot!([], "address", Kind::One, ADDRESS, "the node"),
            slot!(
                ["from"],
                "from",
                Kind::One,
                Of::Number,
                opt,
                "the first LSN read"
            ),
            slot!(
                ["to"],
                "to",
                Kind::One,
                Of::Number,
                opt,
                "the last LSN read"
            ),
        ],
        lives: Lives::Data,
        example: "history of /pm/tasks/1 from 100 to 200",
    },
    Verb {
        id: "watch",
        words: &["watch"],
        about: "the events since an LSN — a drain that ends; in the shell, a subscription that stays",
        slots: &[
            slot!(
                ["since"],
                "since",
                Kind::One,
                Of::Number,
                opt,
                "the first LSN read"
            ),
            slot!(
                ["kinds"],
                "kind",
                Kind::Choices(EVENT_KINDS),
                Of::Any,
                opt,
                "the kinds read: state, attr, struct, action, enabled, timer"
            ),
            slot!(
                ["under"],
                "subtree",
                Kind::One,
                ADDRESS,
                opt,
                "the nodes below a node"
            ),
        ],
        lives: Lives::Data,
        example: "watch since 120 kinds state, attr under /pm/projects",
    },
    Verb {
        id: "end-watch",
        words: &["end", "watch"],
        about: "end one subscription of the shell",
        slots: &[slot!([], "watch", Kind::One, Of::Number, "the watch's id")],
        lives: Lives::Shell,
        example: "end watch 1",
    },
    Verb {
        id: "list-watches",
        words: &["list", "watches"],
        about: "the subscriptions of the shell",
        slots: &[],
        lives: Lives::Shell,
        example: "list watches",
    },
    Verb {
        id: "cursor-column",
        words: &["cursor", "of", "column"],
        about: "read the cells of one attribute, node by node — one-shot: opened, drained, closed",
        slots: COLUMN_SLOTS,
        lives: Lives::Data,
        example: "cursor of column amount of type task in state running under /pm/projects limit 20",
    },
    Verb {
        id: "cursor-key",
        words: &["cursor", "of", "key", "type"],
        about: "read every attribute of a key type together, key by key — one-shot",
        slots: KEY_SLOTS,
        lives: Lives::Data,
        example: "cursor of key type ordinal showing log, reading under /pm/sensors",
    },
    Verb {
        id: "open-cursor-column",
        words: &["open", "cursor", "of", "column"],
        about: "open a cursor over one attribute, to fetch page by page",
        slots: COLUMN_SLOTS,
        lives: Lives::Session,
        example: "open cursor of column amount of type task",
    },
    Verb {
        id: "open-cursor-key",
        words: &["open", "cursor", "of", "key", "type"],
        about: "open a key-aligned cursor, to fetch page by page",
        slots: KEY_SLOTS,
        lives: Lives::Session,
        example: "open cursor of key type ordinal showing log",
    },
    Verb {
        id: "fetch-cursor",
        words: &["fetch", "cursor"],
        about: "fetch one page of an open cursor",
        slots: &[
            slot!([], "cursor", Kind::One, Of::Number, "the cursor's id"),
            slot!(
                ["rows"],
                "rows",
                Kind::One,
                Of::Number,
                opt,
                "the most rows of the page"
            ),
            slot!(
                ["bytes"],
                "bytes",
                Kind::One,
                Of::Number,
                opt,
                "the most bytes of the page"
            ),
        ],
        lives: Lives::Session,
        example: "fetch cursor 1 rows 100",
    },
    Verb {
        id: "close-cursor",
        words: &["close", "cursor"],
        about: "close an open cursor",
        slots: &[slot!(
            [],
            "cursor",
            Kind::One,
            Of::Number,
            "the cursor's id"
        )],
        lives: Lives::Session,
        example: "close cursor 1",
    },
    Verb {
        id: "context",
        words: &["context"],
        about: "the session's context: read whole, one entry, or set",
        slots: &[
            slot!(
                [],
                "key",
                Kind::One,
                Of::Key,
                opt,
                "one entry; `root` is the base of a relative path"
            ),
            slot!(
                [],
                "value",
                Kind::One,
                Of::Any,
                opt,
                "what the entry is set to"
            ),
        ],
        lives: Lives::Session,
        example: "context root /pm/projects",
    },
    Verb {
        id: "begin-txn",
        words: &["begin", "txn"],
        about: "open the session's explicit transaction",
        slots: &[],
        lives: Lives::Session,
        example: "begin txn",
    },
    Verb {
        id: "commit-txn",
        words: &["commit", "txn"],
        about: "commit the session's transaction",
        slots: &[],
        lives: Lives::Session,
        example: "commit txn",
    },
    Verb {
        id: "rollback-txn",
        words: &["rollback", "txn"],
        about: "roll the session's transaction back",
        slots: &[],
        lives: Lives::Session,
        example: "rollback txn",
    },
    Verb {
        id: "checkpoint",
        words: &["checkpoint"],
        about: "fold the journal into the derived files",
        slots: &[],
        lives: Lives::Data,
        example: "checkpoint",
    },
    Verb {
        id: "reindex",
        words: &["reindex"],
        about: "rebuild the derived views of the indices from the journal",
        slots: &[],
        lives: Lives::Data,
        example: "reindex",
    },
    Verb {
        id: "verify",
        words: &["verify"],
        about: "the replay identity of a database: two fresh copies digest the same",
        slots: &[],
        lives: Lives::Host,
        example: "verify",
    },
    Verb {
        id: "advance-time",
        words: &["advance", "time"],
        about: "move journal time forward; the reply lists the deadlines that fired",
        slots: &[slot!(
            ["to"],
            "to_us",
            Kind::One,
            Of::Number,
            "journal time, in microseconds; forward only"
        )],
        lives: Lives::Data,
        example: "advance time to 1700000000000000",
    },
    Verb {
        id: "status",
        words: &["status"],
        about: "the open database's live facts; with `of database`, a database's standing in the registry",
        slots: &[slot!(
            ["of", "database"],
            "database",
            Kind::One,
            Of::Key,
            opt,
            "a database of the Host, named by its key"
        )],
        lives: Lives::Database,
        example: "status",
    },
    Verb {
        id: "create-database",
        words: &["create", "database"],
        about: "make a database under the Host's directory",
        slots: &[slot!([], "key", Kind::One, Of::Key, "the database's key")],
        lives: Lives::Database,
        example: "create database demo",
    },
    Verb {
        id: "list-databases",
        words: &["list", "databases"],
        about: "the databases of the Host",
        slots: &[],
        lives: Lives::Database,
        example: "list databases",
    },
    Verb {
        id: "drop-database",
        words: &["drop", "database"],
        about: "drop a database",
        slots: &[slot!([], "key", Kind::One, Of::Key, "the database's key")],
        lives: Lives::Database,
        example: "drop database demo",
    },
    Verb {
        id: "export-database",
        words: &["export", "database"],
        about: "copy a database's files to a directory — on the Host",
        slots: &[
            slot!([], "key", Kind::One, Of::Key, "the database's key"),
            slot!(
                ["to"],
                "to",
                Kind::One,
                Of::Dir,
                "the directory the files go to"
            ),
        ],
        lives: Lives::Host,
        example: "export database demo to /backup/demo",
    },
    Verb {
        id: "import-database",
        words: &["import", "database"],
        about: "bring a database's files from a directory — on the Host",
        slots: &[
            slot!([], "key", Kind::One, Of::Key, "the database's key"),
            slot!(
                ["from"],
                "from",
                Kind::One,
                Of::Dir,
                "the directory the files come from"
            ),
        ],
        lives: Lives::Host,
        example: "import database demo from /backup/demo",
    },
    Verb {
        id: "rebuild-database",
        words: &["rebuild", "database"],
        about: "rebuild a database from its snapshot and its parts — on the Host",
        slots: &[
            slot!([], "key", Kind::One, Of::Key, "the database's key"),
            slot!(
                ["from", "snapshot"],
                "from snapshot",
                Kind::Flag,
                Of::Any,
                "the source is the snapshot"
            ),
            slot!(
                ["with", "confirm"],
                "confirm",
                Kind::Flag,
                Of::Any,
                opt,
                "the question is answered yes"
            ),
        ],
        lives: Lives::Host,
        example: "rebuild database demo from snapshot with confirm",
    },
    Verb {
        id: "plan-schema",
        words: &["plan", "schema"],
        about: "the catalog's verdict on every operation of a schema file; nothing is applied",
        slots: &[
            slot!(
                [],
                "file",
                Kind::One,
                Of::File,
                "the schema file; `-` reads standard input"
            ),
            slot!(
                ["with", "explain"],
                "explain",
                Kind::Flag,
                Of::Any,
                opt,
                "a sentence per operation"
            ),
            slot!(
                ["in"],
                "shape",
                Kind::Choice(SHAPES),
                Of::Any,
                opt,
                "the plan's shape; `verbose` on a terminal, `compact` in a pipe"
            ),
        ],
        lives: Lives::Data,
        example: "plan schema schema.txt with explain",
    },
    Verb {
        id: "apply-schema",
        words: &["apply", "schema"],
        about: "apply a schema file in one transaction",
        slots: &[slot!([], "file", Kind::One, Of::File, "the schema file")],
        lives: Lives::Data,
        example: "apply schema schema.txt",
    },
    Verb {
        id: "advise-schema",
        words: &["advise", "schema"],
        about: "the Advisor over the live catalog — a lint, never a gate",
        slots: &[],
        lives: Lives::Data,
        example: "advise schema",
    },
    Verb {
        id: "reconcile-schema",
        words: &["reconcile", "schema"],
        about: "bring the catalog to a spec file's desired state; with `with apply`, in one transaction",
        slots: &[
            slot!([], "file", Kind::One, Of::File, "the spec file"),
            slot!(
                ["with", "apply"],
                "apply",
                Kind::Flag,
                Of::Any,
                opt,
                "apply what the plan compiles to"
            ),
            slot!(
                ["with", "explain"],
                "explain",
                Kind::Flag,
                Of::Any,
                opt,
                "a sentence per operation"
            ),
            slot!(
                ["in"],
                "shape",
                Kind::Choice(SHAPES),
                Of::Any,
                opt,
                "the plan's shape; `verbose` on a terminal, `compact` in a pipe"
            ),
        ],
        lives: Lives::Data,
        example: "reconcile schema spec.txt",
    },
    Verb {
        id: "install-bundle",
        words: &["install", "bundle"],
        about: "install a shipped bundle in one transaction; what the catalog holds is skipped",
        slots: &[slot!([], "name", Kind::One, Of::Key, "the bundle's name")],
        lives: Lives::Data,
        example: "install bundle tracker",
    },
    Verb {
        id: "list-bundles",
        words: &["list", "bundles"],
        about: "the shipped bundles",
        slots: &[],
        lives: Lives::Data,
        example: "list bundles",
    },
    Verb {
        id: "dump-schema",
        words: &["dump", "schema"],
        about: "the live catalog as a schema file",
        slots: &[],
        lives: Lives::Data,
        example: "dump schema",
    },
    Verb {
        id: "create-user",
        words: &["create", "user"],
        about: "make a subject on the Host — on the Host's files",
        slots: &[slot!(
            [],
            "name",
            Kind::One,
            Of::Subject,
            "the subject's name, a key"
        )],
        lives: Lives::Host,
        example: "create user bob",
    },
    Verb {
        id: "set-password",
        words: &["set", "password", "for", "user"],
        about: "set a subject's password — on the Host's files",
        slots: &[slot!(
            [],
            "name",
            Kind::One,
            Of::Subject,
            "the subject's name"
        )],
        lives: Lives::Host,
        example: "set password for user bob",
    },
    Verb {
        id: "drop-user",
        words: &["drop", "user"],
        about: "drop a subject — on the Host's files; the grants it holds are checked first",
        slots: &[
            slot!([], "name", Kind::One, Of::Subject, "the subject's name"),
            slot!(
                ["of", "database"],
                "database",
                Kind::One,
                Of::Key,
                opt,
                "the database whose grants are checked; else the open database's"
            ),
        ],
        lives: Lives::Host,
        example: "drop user bob of database demo",
    },
    Verb {
        id: "list-users",
        words: &["list", "users"],
        about: "the subjects of the Host",
        slots: &[],
        lives: Lives::Host,
        example: "list users",
    },
    Verb {
        id: "export-audit",
        words: &["export", "audit"],
        about: "export the audit records of the Host's log files into one file — on the Host",
        slots: &[
            slot!(["from"], "from", Kind::List, Of::File, "the log files read"),
            slot!(
                ["to"],
                "to",
                Kind::One,
                Of::File,
                "the file the export goes to"
            ),
        ],
        lives: Lives::Host,
        example: "export audit from host.1.log, host.2.log to audit.jsonl",
    },
    Verb {
        id: "verify-audit",
        words: &["verify", "audit"],
        about: "read an audit export back: the count, the digest, every line",
        slots: &[slot!([], "file", Kind::One, Of::File, "the export")],
        lives: Lives::Host,
        example: "verify audit audit.jsonl",
    },
    Verb {
        id: "help",
        words: &["help"],
        about: "the commands, or one sentence of the grammar",
        slots: &[slot!(
            [],
            "command",
            Kind::Rest,
            Of::Any,
            opt,
            "a command's words: `create node`"
        )],
        lives: Lives::Shell,
        example: "help create node",
    },
    Verb {
        id: "exit",
        words: &["exit"],
        about: "end the shell",
        slots: &[],
        lives: Lives::Shell,
        example: "exit",
    },
    Verb {
        id: "quit",
        words: &["quit"],
        about: "end the shell",
        slots: &[],
        lives: Lives::Shell,
        example: "quit",
    },
];

/// The verb of an id.
pub fn verb(id: &str) -> Option<&'static Verb> {
    VERBS.iter().find(|verb| verb.id == id)
}

/// The verb whose words are these, whole.
pub fn by_phrase(words: &[String]) -> Option<&'static Verb> {
    VERBS.iter().find(|verb| {
        verb.words.len() == words.len() && verb.words.iter().zip(words).all(|(a, b)| a == b)
    })
}

/// The published reserved set: every introducer of the table (SPEC-02
/// §12.67 (8)). A node's name and an alias stand outside it; a type's key,
/// a graph's key, a transition's and an attribute's may be any of them.
pub fn introducers() -> Vec<&'static str> {
    let mut words: Vec<&'static str> = VERBS
        .iter()
        .flat_map(|verb| verb.slots.iter())
        .flat_map(|slot| slot.intro.iter().copied())
        .chain(["for", "keys", "values", "none"])
        .collect();
    words.sort_unstable();
    words.dedup();
    words
}

/// The usage of a sentence: its words and its slots, `[ ]` a slot omitted
/// whole, `{, }` a list — as the table states it.
pub fn usage(verb: &Verb) -> String {
    let mut said = String::new();
    for word in verb.words {
        said.push_str(word);
        said.push(' ');
    }
    said.pop();
    for slot in verb.slots {
        said.push(' ');
        if !slot.required {
            said.push('[');
        }
        slot_usage(&mut said, slot);
        if !slot.required {
            said.push(']');
        }
    }
    said
}

/// How a slot's value is written in the usage: by what it is, else by the
/// slot's name; where the table writes it otherwise, as the table does.
fn placeholder(slot: &Slot) -> &str {
    const AS_WRITTEN: &[(&str, Of, &str)] = &[
        ("since", Of::Number, "lsn"),
        ("epoch", Of::Number, "lsn"),
        ("from", Of::Number, "lsn"),
        ("to", Of::Number, "lsn"),
        ("lag", Of::Number, "ms"),
        ("to_us", Of::Number, "µs"),
        ("value from", Of::Any, "v"),
        ("value to", Of::Any, "v"),
        ("predicate", Of::Key, "key"),
        ("edge", Of::Number, "edge_id"),
        ("watch", Of::Number, "watch_id"),
        ("cursor", Of::Number, "cursor_id"),
    ];
    if let Some((_, _, shown)) = AS_WRITTEN
        .iter()
        .find(|(name, of, _)| *name == slot.name && *of == slot.of)
    {
        return shown;
    }
    match slot.of {
        Of::Address => "address",
        Of::Uuid => "uuid",
        Of::Type => "type",
        Of::Graph => "graph",
        Of::Attr => "attr",
        Of::Set => "set",
        Of::State => "state",
        Of::Role => "role",
        Of::Transition => "transition",
        Of::KeyType => "key_type",
        Of::Number => "n",
        Of::File => "file",
        Of::Dir => "dir",
        Of::Key | Of::Any | Of::Subject => slot.name,
    }
}

/// `<name>` · `of type <type>` · `[under <address>]`.
fn slot_usage(said: &mut String, slot: &Slot) {
    let intro = slot.intro.join(" ");
    if !intro.is_empty() {
        said.push_str(&intro);
        if slot.kind != Kind::Flag {
            said.push(' ');
        }
    }
    let one = |said: &mut String| {
        said.push('<');
        said.push_str(placeholder(slot));
        said.push('>');
    };
    match slot.kind {
        Kind::One | Kind::Target => one(said),
        Kind::Choice(words) => said.push_str(&words.join(" | ")),
        Kind::Flag => {}
        Kind::List | Kind::Choices(_) => {
            one(said);
            said.push_str(" {, ");
            one(said);
            said.push('}');
        }
        Kind::Parens => said.push_str("( <value> {, <value>} )"),
        Kind::Pair => said.push_str("<value>, <value>"),
        Kind::Pairs if slot.intro.is_empty() => {
            said.push_str("<scalar> <value> {, <scalar> <value>}")
        }
        Kind::Pairs => said.push_str("<assignment> {, <assignment>}"),
        Kind::Rows => said.push_str("( <row> {, <row>} )"),
        Kind::Ranges => said.push_str("<attr> from <min> to <max> {, …}"),
        Kind::Kernel => said.push_str("latest | top <n> greatest | top <n> least | aggregate <fn>"),
        Kind::Rest => one(said),
    }
}

// -- the lexer -------------------------------------------------------------

/// A token of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tok {
    /// A bare word.
    Word(String),
    /// A string: one word in single quotes, its quotes off.
    Str(String),
    /// `(`.
    Open,
    /// `)`.
    Close,
    /// `,`.
    Comma,
}

impl Tok {
    /// The token as a value; a bracket is none.
    fn value(&self) -> Option<String> {
        match self {
            Tok::Word(word) | Tok::Str(word) => Some(word.clone()),
            _ => None,
        }
    }

    fn show(&self) -> String {
        match self {
            Tok::Word(word) => format!("`{word}`"),
            Tok::Str(text) => format!("`'{text}'`"),
            Tok::Open => "`(`".to_string(),
            Tok::Close => "`)`".to_string(),
            Tok::Comma => "`,`".to_string(),
        }
    }
}

/// The words of a line as tokens: a string token is a value whatever it
/// says; in a bare word a leading `(`, a trailing `)` and every comma are
/// tokens of their own — `(0,1,2)` is `(`, `0`, `,`, `1`, `,`, `2`, `)`.
pub fn lex(words: &[String]) -> Vec<Tok> {
    let mut out = Vec::new();
    for word in words {
        if crate::syntax::is_string(word) {
            out.push(Tok::Str(crate::syntax::string(word).into_owned()));
            continue;
        }
        let mut rest = word.as_str();
        while let Some(after) = rest.strip_prefix('(').or_else(|| rest.strip_prefix(',')) {
            out.push(if rest.starts_with('(') {
                Tok::Open
            } else {
                Tok::Comma
            });
            rest = after;
        }
        let edge = rest.len() - rest.trim_end_matches([',', ')']).len();
        let (middle, tail) = rest.split_at(rest.len() - edge);
        if crate::syntax::is_string(middle) {
            out.push(Tok::Str(crate::syntax::string(middle).into_owned()));
        } else {
            // The comma is the one separator, wherever it stands in a bare
            // word: `(0,1,2)` is `(`, `0`, `,`, `1`, `,`, `2`, `)`.
            for piece in middle.split(',') {
                if crate::syntax::is_string(piece) {
                    out.push(Tok::Str(crate::syntax::string(piece).into_owned()));
                } else if !piece.is_empty() {
                    out.push(Tok::Word(piece.to_string()));
                }
                out.push(Tok::Comma);
            }
            out.pop();
        }
        for ch in tail.chars() {
            out.push(if ch == ',' { Tok::Comma } else { Tok::Close });
        }
    }
    out
}

// -- the parser ------------------------------------------------------------

/// What a slot holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// One value; a choice's word; a target as `database`, `graph:<key>`,
    /// `node:<address>`; a kernel as `latest`, `top:<n>:<direction>`,
    /// `aggregate:<fn>`.
    One(String),
    /// A slot that stands by its introducer.
    Flag,
    /// A list, a parenthesised list, every word to the end.
    List(Vec<String>),
    /// Two values and the comma between.
    Pair(String, String),
    /// The attribute pairs to the end of the line.
    Pairs(Vec<Pair>),
    /// The rows of a table set.
    Rows(Vec<Row>),
    /// `<attr> from <min> to <max>`.
    Ranges(Vec<(String, String, String)>),
}

/// One assignment of an attribute list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pair {
    /// A scalar, an enum or a record: the attribute and its value.
    Scalar(String, String),
    /// A vector: the attribute, its keys and its values, as many of one as
    /// of the other.
    Vector(String, Vec<String>, Vec<String>),
}

/// One row of a table set: how many keys it skips, and its cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub skip: u32,
    pub cells: Vec<(String, String)>,
}

/// A line that parses: its verb and what each slot holds, by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub verb: &'static Verb,
    pub slots: BTreeMap<&'static str, Value>,
}

impl Line {
    /// The one value of a slot.
    pub fn one(&self, name: &str) -> Option<&str> {
        match self.slots.get(name) {
            Some(Value::One(value)) => Some(value.as_str()),
            _ => None,
        }
    }

    /// Whether a slot is given.
    pub fn has(&self, name: &str) -> bool {
        self.slots.contains_key(name)
    }

    /// The list of a slot.
    pub fn list(&self, name: &str) -> &[String] {
        match self.slots.get(name) {
            Some(Value::List(values)) => values,
            _ => &[],
        }
    }
}

/// What may come next on a line — what Tab offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// A word of the grammar: a verb's, an introducer's, a choice's.
    Word(&'static str),
    /// A value, of a kind.
    Value(Of),
    /// One of a choice's words.
    OneOf(&'static [&'static str]),
}

enum Stop {
    /// The line ended inside the sentence: what it lacks.
    End(String),
    /// A usage error, naming the slot.
    Failed(Usage),
}

struct Cursor<'a> {
    toks: &'a [Tok],
    at: usize,
    next: Vec<Next>,
}

impl<'a> Cursor<'a> {
    fn peek(&self) -> Option<&'a Tok> {
        self.toks.get(self.at)
    }

    fn take(&mut self) -> Option<&'a Tok> {
        let tok = self.toks.get(self.at);
        if tok.is_some() {
            self.at += 1;
        }
        tok
    }

    fn at_end(&self) -> bool {
        self.at >= self.toks.len()
    }

    /// The next token as a value. A word the sentence keeps for a later
    /// slot is no value: the slot's is missing.
    fn value(&mut self, slot: &Slot, guard: &[&str]) -> Result<String, Stop> {
        match self.peek() {
            None => {
                self.next.push(Next::Value(slot.of));
                Err(Stop::End(missing(slot)))
            }
            Some(Tok::Word(word)) if guard.contains(&word.as_str()) => {
                Err(Stop::Failed(Usage(format!(
                    "{}: `{word}` is a word of the sentence, not a value",
                    missing(slot)
                ))))
            }
            Some(Tok::Word(word)) => {
                self.at += 1;
                Ok(word.clone())
            }
            Some(Tok::Str(text)) => {
                self.at += 1;
                Ok(text.clone())
            }
            Some(other) => Err(Stop::Failed(Usage(format!(
                "{}: {} is not a value",
                missing(slot),
                other.show()
            )))),
        }
    }

    /// A word of the sentence: an introducer's, a literal's.
    fn word(&mut self, wanted: &'static str) -> Result<(), Stop> {
        match self.peek() {
            None => {
                self.next.push(Next::Word(wanted));
                Err(Stop::End(format!(
                    "`{wanted}` is expected, and the line ends"
                )))
            }
            Some(Tok::Word(word)) if word == wanted => {
                self.at += 1;
                Ok(())
            }
            Some(other) => Err(Stop::Failed(Usage(format!(
                "`{wanted}` is expected here, not {}",
                other.show()
            )))),
        }
    }

    /// `(`, `)` or `,`.
    fn punct(&mut self, wanted: &Tok, slot: &Slot) -> Result<(), Stop> {
        match self.peek() {
            None => Err(Stop::End(format!(
                "{} is expected after `{}`, and the line ends",
                wanted.show(),
                said(slot)
            ))),
            Some(tok) if tok == wanted => {
                self.at += 1;
                Ok(())
            }
            Some(other) => Err(Stop::Failed(Usage(format!(
                "{} is expected after `{}`, not {}",
                wanted.show(),
                said(slot),
                other.show()
            )))),
        }
    }

    fn comma(&self) -> bool {
        matches!(self.peek(), Some(Tok::Comma))
    }
}

/// What the line lacks at a slot's value: `<name>` for the verb's object,
/// `` `under` needs a value `` for a slot with an introducer.
fn missing(slot: &Slot) -> String {
    if slot.intro.is_empty() {
        format!("<{}> is missing", slot.name)
    } else {
        format!("`{}` needs a value", said(slot))
    }
}

/// A slot as it is written, its value named: `under <address>`,
/// `of type <type>`, `with cascade`.
fn said(slot: &Slot) -> String {
    let mut said = String::new();
    slot_usage(&mut said, slot);
    said
}

/// Parse the words of a line — as the three readers hand them, a string
/// still in its single quotes.
pub fn parse(words: &[String]) -> Result<Line, Usage> {
    let toks = lex(words);
    let mut failure: Option<(usize, Usage)> = None;
    let mut tried = false;
    for verb in VERBS {
        if !phrase_matches(verb, &toks) {
            continue;
        }
        tried = true;
        let mut cursor = Cursor {
            toks: &toks,
            at: verb.words.len(),
            next: Vec::new(),
        };
        match slots(verb, &mut cursor).and_then(|held| check(verb, &held).map(|()| held)) {
            Ok(slots) if cursor.at_end() => return Ok(Line { verb, slots }),
            Ok(_) => unreachable!("every slot read, a token stands"),
            Err(Stop::Failed(said)) => keep(
                &mut failure,
                cursor.at,
                Usage(format!("{said} — the sentence is: {}", usage(verb))),
            ),
            Err(Stop::End(lacks)) => keep(
                &mut failure,
                cursor.at,
                Usage(format!("{lacks} — the sentence is: {}", usage(verb))),
            ),
        }
    }
    if !tried {
        return Err(unknown(&toks));
    }
    Err(failure.map_or_else(usage_first, |(_, said)| said))
}

fn keep(best: &mut Option<(usize, Usage)>, at: usize, said: Usage) {
    if best.as_ref().is_none_or(|(furthest, _)| at > *furthest) {
        *best = Some((at, said));
    }
}

fn usage_first() -> Usage {
    Usage("a command is missing on this line; `help` lists them".to_string())
}

/// Whether the line begins with the verb's words, whole.
fn phrase_matches(verb: &Verb, toks: &[Tok]) -> bool {
    toks.len() >= verb.words.len()
        && toks
            .iter()
            .zip(verb.words)
            .all(|(tok, word)| matches!(tok, Tok::Word(w) if w == word))
}

/// A line that begins with no word of the table — or with the first word
/// of a verb whose next word is not the line's.
fn unknown(toks: &[Tok]) -> Usage {
    let Some(first) = toks.first() else {
        return Usage("no command on this line".to_string());
    };
    let word = match first {
        Tok::Word(word) => word,
        other => {
            return Usage(format!(
                "a line begins with a command, not {}",
                other.show()
            ));
        }
    };
    let after: Vec<&str> = VERBS
        .iter()
        .filter(|verb| verb.words[0] == word.as_str() && verb.words.len() > 1)
        .filter(|verb| {
            toks.get(1)
                .is_none_or(|second| second != &Tok::Word(verb.words[1].to_string()))
        })
        .map(|verb| verb.words[1])
        .collect();
    if after.is_empty() {
        let words: Vec<String> = toks.iter().filter_map(|tok| tok.value()).take(4).collect();
        let near = match nearest(&words) {
            Some(verb) => format!("the nearest is `{}` — ", verb.words.join(" ")),
            None => String::new(),
        };
        return Usage(format!(
            "unknown command `{word}`; {near}`help` lists the commands"
        ));
    }
    let mut known: Vec<&str> = VERBS
        .iter()
        .filter(|verb| verb.words[0] == word.as_str() && verb.words.len() > 1)
        .map(|verb| verb.words[1])
        .collect();
    known.sort_unstable();
    known.dedup();
    Usage(format!(
        "`{word}` is the first word of a command; after it: {}",
        known
            .iter()
            .map(|w| format!("`{w}`"))
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

/// The slots of a verb, in their fixed order. An object stands first; a
/// slot with an introducer is given when its first word is next.
fn slots(verb: &Verb, cursor: &mut Cursor<'_>) -> Result<BTreeMap<&'static str, Value>, Stop> {
    let mut held = BTreeMap::new();
    let mut index = 0;
    while let Some(slot) = verb.slots.get(index) {
        let later: Vec<&'static str> = verb.slots[index + 1..]
            .iter()
            .filter_map(|later| later.intro.first().copied())
            .collect();
        if slot.intro.is_empty() {
            // The verb's object: what stands there.
            if slot.required || !cursor.at_end() {
                held.insert(slot.name, take(slot, cursor, &later)?);
            } else {
                cursor.next.push(Next::Value(slot.of));
            }
            index += 1;
            continue;
        }
        let rest = &cursor.toks[cursor.at..];
        let shared = rest.len().min(slot.intro.len());
        let agrees = |upto: usize| {
            rest[..upto]
                .iter()
                .zip(slot.intro)
                .all(|(tok, word)| matches!(tok, Tok::Word(w) if w == word))
        };
        let given = rest.len() >= slot.intro.len() && agrees(slot.intro.len());
        // The line may end inside an introducer: its next word is offered.
        if !given && !rest.is_empty() && rest.len() < slot.intro.len() && agrees(shared) {
            cursor.next.push(Next::Word(slot.intro[shared]));
            return Err(Stop::End(format!("`{}` is not written whole", said(slot))));
        }
        if !given {
            if slot.required {
                if cursor.at_end() {
                    cursor.next.push(Next::Word(slot.intro[0]));
                    return Err(Stop::End(format!("`{}` is missing", said(slot))));
                }
                return Err(Stop::Failed(Usage(format!(
                    "`{}` is missing — it comes before {}",
                    said(slot),
                    cursor.peek().map_or_else(String::new, Tok::show)
                ))));
            }
            if cursor.at_end() {
                cursor.next.push(Next::Word(slot.intro[0]));
            }
            index += 1;
            continue;
        }
        for word in slot.intro {
            cursor.word(word)?;
        }
        held.insert(slot.name, take(slot, cursor, &later)?);
        index += 1;
    }
    if cursor.at_end() {
        Ok(held)
    } else {
        Err(Stop::Failed(leftover(verb, cursor, &held)))
    }
}

/// What a sentence says that its words alone cannot: a count that must
/// match, a slot that needs another, a root's graph.
fn check(verb: &Verb, held: &BTreeMap<&'static str, Value>) -> Result<(), Stop> {
    let refused = |message: String| Stop::Failed(Usage(message));
    let counted = |keys: &[String], values: &[String]| {
        format!(
            "{} key{} and {} value{} — as many of one as of the other",
            keys.len(),
            if keys.len() == 1 { "" } else { "s" },
            values.len(),
            if values.len() == 1 { "" } else { "s" }
        )
    };
    match verb.id {
        "cursor-column" | "open-cursor-column" => {
            if held.contains_key("value from") != held.contains_key("value to") {
                return Err(refused(
                    "`on value from <v>` and `on value to <v>`: one needs the other".to_string(),
                ));
            }
            if held.contains_key("state") && !held.contains_key("type") {
                return Err(refused(
                    "`in state <state>` comes with `of type <type>`".to_string(),
                ));
            }
        }
        "cursor-key" | "open-cursor-key" => {
            if held.contains_key("of") && held.contains_key("under") {
                return Err(refused(
                    "`of <address>` and `under <address>`: one of the two".to_string(),
                ));
            }
        }
        "create-node" if !held.contains_key("parent") && !held.contains_key("graph") => {
            return Err(refused("a root is made `in graph <graph>`".to_string()));
        }
        "append-cells" => {
            if let (Some(Value::List(keys)), Some(Value::List(values))) =
                (held.get("keys"), held.get("values"))
                && keys.len() != values.len()
            {
                return Err(refused(format!(
                    "`for keys ( … )` and `values ( … )`: {}",
                    counted(keys, values)
                )));
            }
        }
        _ => {}
    }
    for value in held.values() {
        if let Value::Pairs(pairs) = value {
            for pair in pairs {
                if let Pair::Vector(attr, keys, values) = pair
                    && keys.len() != values.len()
                {
                    return Err(refused(format!(
                        "`{attr}` for keys ( … ) and values ( … ): {}",
                        counted(keys, values)
                    )));
                }
            }
        }
    }
    Ok(())
}

/// What stands after the last slot: a slot out of its order, one given
/// twice, an introducer without its value, or a word nobody knows.
fn leftover(verb: &Verb, cursor: &Cursor<'_>, held: &BTreeMap<&'static str, Value>) -> Usage {
    let _ = verb;
    let rest = &cursor.toks[cursor.at..];
    let opens = |slot: &Slot| {
        !slot.intro.is_empty()
            && rest.len() >= slot.intro.len()
            && rest
                .iter()
                .zip(slot.intro)
                .all(|(tok, word)| matches!(tok, Tok::Word(w) if w == word))
    };
    if let Some(slot) = verb.slots.iter().find(|slot| opens(slot)) {
        return Usage(format!(
            "`{}` {}",
            said(slot),
            if held.contains_key(slot.name) {
                "is given twice"
            } else {
                "comes earlier in the sentence"
            }
        ));
    }
    if let Some(Tok::Word(word)) = rest.first()
        && verb
            .slots
            .iter()
            .any(|slot| !slot.intro.is_empty() && slot.intro[0] == word.as_str())
    {
        let ends: Vec<String> = verb
            .slots
            .iter()
            .filter(|slot| !slot.intro.is_empty() && slot.intro[0] == word.as_str())
            .map(|slot| format!("`{}`", slot.intro.join(" ")))
            .collect();
        return Usage(format!(
            "`{word}` begins a slot and is not written whole here: {}",
            ends.join(", ")
        ));
    }
    let shown: Vec<String> = rest.iter().map(Tok::show).collect();
    Usage(format!("{}: unknown here", shown.join(" ")))
}

impl From<&Verb> for Usage {
    fn from(verb: &Verb) -> Self {
        Usage(usage(verb))
    }
}

/// The value of a slot, by its kind.
fn take(slot: &Slot, cursor: &mut Cursor<'_>, guard: &[&str]) -> Result<Value, Stop> {
    Ok(match slot.kind {
        Kind::One => Value::One(cursor.value(slot, guard)?),
        Kind::Flag => Value::Flag,
        Kind::Choice(words) => {
            if cursor.at_end() {
                cursor.next.push(Next::OneOf(words));
            }
            let word = cursor.value(slot, guard)?;
            if !words.contains(&word.as_str()) {
                return Err(Stop::Failed(Usage(format!(
                    "`{}`: `{word}` is not one of: {}",
                    said(slot),
                    words.join(" | ")
                ))));
            }
            Value::One(word)
        }
        Kind::List => {
            let mut values = vec![cursor.value(slot, guard)?];
            while cursor.comma() {
                cursor.take();
                values.push(cursor.value(slot, &[])?);
            }
            Value::List(values)
        }
        Kind::Choices(words) => {
            if cursor.at_end() {
                cursor.next.push(Next::OneOf(words));
            }
            let mut values = Vec::new();
            loop {
                let word = cursor.value(slot, &[])?;
                if !words.contains(&word.as_str()) {
                    return Err(Stop::Failed(Usage(format!(
                        "`{}`: `{word}` is not one of: {}",
                        said(slot),
                        words.join(" | ")
                    ))));
                }
                values.push(word);
                if !cursor.comma() {
                    break;
                }
                cursor.take();
            }
            Value::List(values)
        }
        Kind::Parens => {
            cursor.punct(&Tok::Open, slot)?;
            let mut values = vec![cursor.value(slot, &[])?];
            while cursor.comma() {
                cursor.take();
                values.push(cursor.value(slot, &[])?);
            }
            cursor.punct(&Tok::Close, slot)?;
            Value::List(values)
        }
        Kind::Pair => {
            let first = cursor.value(slot, guard)?;
            cursor.punct(&Tok::Comma, slot)?;
            let second = cursor.value(slot, &[])?;
            Value::Pair(first, second)
        }
        Kind::Target => {
            let first = cursor.value(slot, guard)?;
            if first == "graph" {
                Value::One(format!("graph:{}", cursor.value(slot, &[])?))
            } else if first == "database" {
                Value::One(first)
            } else {
                Value::One(format!("node:{first}"))
            }
        }
        Kind::Pairs => {
            let mut pairs = Vec::new();
            let mut after_comma = false;
            loop {
                let attr = cursor.value(slot, &[]).map_err(|stop| match stop {
                    Stop::End(_) => Stop::End(if after_comma {
                        "an attribute is missing after `,`".to_string()
                    } else {
                        "an attribute is missing".to_string()
                    }),
                    other => other,
                })?;
                if matches!(cursor.peek(), Some(Tok::Word(word)) if word == "for") {
                    cursor.take();
                    cursor.word("keys")?;
                    let keys = parenthesised(cursor, slot)?;
                    cursor.word("values")?;
                    let values = parenthesised(cursor, slot)?;
                    pairs.push(Pair::Vector(attr, keys, values));
                } else {
                    let value = cursor.value(slot, &[]).map_err(|stop| match stop {
                        Stop::End(_) => Stop::End(format!("a value is missing after `{attr}`")),
                        other => other,
                    })?;
                    pairs.push(Pair::Scalar(attr, value));
                }
                if !cursor.comma() {
                    break;
                }
                cursor.take();
                after_comma = true;
            }
            Value::Pairs(pairs)
        }
        Kind::Rows => {
            cursor.punct(&Tok::Open, slot)?;
            let mut rows = Vec::new();
            loop {
                rows.push(row(cursor, slot)?);
                if !cursor.comma() {
                    break;
                }
                cursor.take();
            }
            cursor.punct(&Tok::Close, slot)?;
            Value::Rows(rows)
        }
        Kind::Ranges => {
            let mut ranges = Vec::new();
            loop {
                let attr = cursor.value(slot, &[])?;
                cursor.word("from")?;
                let min = cursor.value(slot, &[])?;
                cursor.word("to")?;
                let max = cursor.value(slot, &[])?;
                ranges.push((attr, min, max));
                if !cursor.comma() {
                    break;
                }
                cursor.take();
            }
            Value::Ranges(ranges)
        }
        Kind::Kernel => {
            let first = cursor.value(slot, guard)?;
            if first == "latest" {
                Value::One(first)
            } else if first == "top" {
                let count = cursor.value(slot, &[])?;
                if count.is_empty() || !count.chars().all(|c| c.is_ascii_digit()) {
                    return Err(Stop::Failed(Usage(format!(
                        "`top` takes a count: `top <n> greatest | least`, not `{count}`"
                    ))));
                }
                let direction = cursor.value(slot, &[])?;
                if !DIRECTIONS.contains(&direction.as_str()) {
                    return Err(Stop::Failed(Usage(format!(
                        "`top {count}`: `{direction}` is not one of: {}",
                        DIRECTIONS.join(" | ")
                    ))));
                }
                Value::One(format!("top:{count}:{direction}"))
            } else if first == "aggregate" {
                let function = cursor.value(slot, &[])?;
                if !AGGREGATES.contains(&function.as_str()) {
                    return Err(Stop::Failed(Usage(format!(
                        "`aggregate`: `{function}` is not one of: {}",
                        AGGREGATES.join(" | ")
                    ))));
                }
                Value::One(format!("aggregate:{function}"))
            } else {
                return Err(Stop::Failed(Usage(format!(
                    "`with kernel`: `{first}` is not one of: latest | top <n> greatest | top <n> least | aggregate <fn>"
                ))));
            }
        }
        Kind::Rest => {
            let mut words = Vec::new();
            while let Some(tok) = cursor.take() {
                match tok.value() {
                    Some(word) => words.push(word),
                    None => {
                        return Err(Stop::Failed(Usage(format!(
                            "{} is not a word of a command",
                            tok.show()
                        ))));
                    }
                }
            }
            Value::List(words)
        }
    })
}

/// `( a, b, c )` after the keys' or the values' word.
fn parenthesised(cursor: &mut Cursor<'_>, slot: &Slot) -> Result<Vec<String>, Stop> {
    cursor.punct(&Tok::Open, slot)?;
    let mut values = vec![cursor.value(slot, &[])?];
    while cursor.comma() {
        cursor.take();
        values.push(cursor.value(slot, &[])?);
    }
    cursor.punct(&Tok::Close, slot)?;
    Ok(values)
}

/// One row: `( [<n> {,}] <scalar> <value> {, <scalar> <value>} )`.
fn row(cursor: &mut Cursor<'_>, slot: &Slot) -> Result<Row, Stop> {
    cursor.punct(&Tok::Open, slot)?;
    let mut skip = 0u32;
    // A bare number and a comma open a row: that many keys are skipped
    // before its first cell.
    if let Some(Tok::Word(word)) = cursor.peek()
        && !word.is_empty()
        && word.chars().all(|c| c.is_ascii_digit())
        && matches!(cursor.toks.get(cursor.at + 1), Some(Tok::Comma))
    {
        let count = cursor.value(slot, &[])?;
        skip = u32::try_from(count.parse::<u64>().map_err(|_| {
            Stop::Failed(Usage(format!(
                "`{count}`: the keys a row skips are a count"
            )))
        })?)
        .map_err(|_| {
            Stop::Failed(Usage(format!(
                "`{count}`: the keys a row skips are under 2^32"
            )))
        })?;
        cursor.take();
    }
    let mut cells = Vec::new();
    loop {
        let attr = cursor.value(slot, &[])?;
        let value = cursor.value(slot, &[])?;
        cells.push((attr, value));
        if !cursor.comma() {
            break;
        }
        cursor.take();
    }
    cursor.punct(&Tok::Close, slot)?;
    Ok(Row { skip, cells })
}

/// What may come next on a line whose words so far are `before`: the next
/// word of a verb, an introducer, a choice's word, or a value of a kind.
pub fn expecting(before: &[String]) -> Vec<Next> {
    let toks = lex(before);
    let mut next: Vec<Next> = Vec::new();
    if toks.is_empty() {
        for verb in VERBS {
            next.push(Next::Word(verb.words[0]));
        }
    } else {
        for verb in VERBS {
            let shared = toks.len().min(verb.words.len());
            let agrees = toks[..shared]
                .iter()
                .zip(verb.words)
                .all(|(tok, word)| matches!(tok, Tok::Word(w) if w == word));
            if !agrees {
                continue;
            }
            if verb.words.len() > toks.len() {
                next.push(Next::Word(verb.words[toks.len()]));
                continue;
            }
            let mut cursor = Cursor {
                toks: &toks,
                at: verb.words.len(),
                next: Vec::new(),
            };
            let _ = slots(verb, &mut cursor);
            next.extend(cursor.next.iter().copied());
        }
    }
    next.sort_by_key(|next| match next {
        Next::Word(word) => (0, *word, ""),
        Next::OneOf(words) => (1, words[0], ""),
        Next::Value(_) => (2, "\u{10FFFF}", ""),
    });
    next.dedup();
    next
}

// -- the help --------------------------------------------------------------

const ADDRESS_HELP: &str = "  <reference>         16 bytes as a UUID        06c92459-307a-4a60-92e0-35877d28b227\n  \
     @<alias>            an alias of the database  @backlog\n  \
     /<path>             from the root             /pm/projects/alpha\n  \
     .  ..  <name>  <name>/…                      from the context's base: ../beta, ./task_1";
const VALUE_HELP: &str = "  number              12   12.5   -3\n  \
     boolean             true   false\n  \
     string              'text'      ('' is a quote inside)\n  \
     enum, record        the literal grammar of the attribute's type — a record in single quotes\n  \
     node reference      an address, or none";

/// The help of one verb — its sentence, its slots, an address, a value and
/// one example; the shape of `engineering/NODE-ADDRESSING.md` §5.2.
pub fn help(verb: &Verb) -> String {
    let mut said = format!(
        "{} — {}\n\nUSAGE\n  {}\n",
        verb.words.join(" "),
        verb.about,
        usage(verb)
    );
    if !verb.slots.is_empty() {
        said.push_str("\nSLOTS\n");
        for slot in verb.slots {
            let mut name = String::new();
            if slot.intro.is_empty() {
                name.push('<');
                name.push_str(placeholder(slot));
                name.push('>');
            } else {
                if !slot.required {
                    name.push('[');
                }
                slot_usage(&mut name, slot);
                if !slot.required {
                    name.push(']');
                }
            }
            if name.len() > 17 {
                said.push_str(&format!(
                    "  {name}\n{:20}{}\n",
                    "",
                    wrap_at(slot.help, 54, 20)
                ));
            } else {
                said.push_str(&format!("  {name:<17} {}\n", wrap_at(slot.help, 54, 20)));
            }
        }
    }
    if verb.slots.iter().any(|slot| slot.of == Of::Address) {
        said.push_str("\nADDRESS\n");
        said.push_str(ADDRESS_HELP);
        said.push('\n');
    }
    if verb.slots.iter().any(|slot| slot.kind == Kind::Pairs) {
        said.push_str("\nVALUE\n");
        said.push_str(VALUE_HELP);
        said.push('\n');
    }
    said.push_str("\nEXAMPLES\n  ");
    said.push_str(verb.example);
    said.push('\n');
    said
}

/// One paragraph wrapped at `width` columns, its continuation lines
/// indented by `indent`.
fn wrap_at(text: &str, width: usize, indent: usize) -> String {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    lines.push(line);
    lines.join(&format!("\n{}", " ".repeat(indent)))
}

/// The verb nearest to words nobody knows — by the edit distance of their
/// joined phrase, and only when it is near: `creat node` finds `create node`.
pub fn nearest(words: &[String]) -> Option<&'static Verb> {
    let said = words.join(" ");
    let low = said.to_ascii_lowercase();
    let mut best: Option<(usize, &Verb)> = None;
    for verb in VERBS {
        let phrase = verb.words.join(" ");
        let distance = edit_distance(&low, &phrase);
        let near = distance <= phrase.len().clamp(1, 3);
        if near && best.is_none_or(|(d, _)| distance < d) {
            best = Some((distance, verb));
        }
    }
    best.map(|(_, verb)| verb)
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
