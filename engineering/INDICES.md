# The indices of IcelatteDB — an inventory

> **Status:** Inventory and proposal (2026-12-20), at the owner's direction: "a full
> inventory with existing and future indices, starting from the graph itself", so that
> the constraints gained with node addressing (`DEC-70`) — names, references, unique
> values — are used for secondary indices, for the indexing of paths, and for text. The
> owner's premise is recorded here as it was given: the path to a node is the key of the
> natural index — the graph itself — because a node is looked for by walking the tree.
> What is proposed and not decided is marked; the questions are `SQ-99`.

## 1. What an index is here

Every index is **derived state**: a view rebuilt from the journal, never a second source
of what happened (MANIFEST P7). A declared index is an `IndexDef` — "declared, rebuildable
derived views (never journaled) … Drop/recreate is safe anytime; rebuild source = journal"
(SPEC-01 §12) — and is not persisted in v1: it is rebuilt at open and after every schema
transaction (DEC-09). So the inventory is an inventory of *views*: what each one maps,
and which question it answers.

The structures of group A are not `IndexDef`s: they are the primary layout, and every
other index resolves through them.

## 2. The inventory

**A. The primary structures — existing.**

| # | Structure | Maps | Answers |
|---|---|---|---|
| A1 | The containment tree — the composition forest: parent → children, child → parent | a node to its children and its parent | where a node sits; the subtree under it; **the path**: resolved by walking it, one name to a child at each step |
| A2 | The dependency graph — out and in adjacency of every node | a node to the edges it sends and receives | the blockers of a node, the guards that may fire on it |
| A3 | The slot arrays — parent, graph, type, state, epoch, count per node | a node's slot to its facts | what a node is, in one step |
| A4 | The cells — dense by offset arithmetic, sparse by a sorted run per part; columnar parts per graph and attribute, sorted by node and key | (node, attribute, k) to a value | a cell, the latest of a vector, a range of `k` |
| A5 | The catalog — every entity by key | a key to its definition | what a type, an attribute, a model is |

**B. Declared and built-in views — existing.**

| # | View | Maps | Answers |
|---|---|---|---|
| B1 | `type_scan` | a node type to its nodes | every node of a type |
| B2 | `IndexDef by_state {type}` | (type, state) to nodes | the tasks that are open |
| B3 | `IndexDef attr_presence {attr}` | an attribute to the nodes holding a cell of it | who has a value at all |
| B4 | `IndexDef set_presence {set}` | an attribute set to the nodes whose types use it | every node with a name, a description, an author |
| B5 | `action_enabled` — built-in | a transition to the nodes it may fire on | what is ready to act on |
| B6 | The ledger of derived motions (`HISTORY`) | a unit's LSN to the guards it fired | why a node moved |

**C. The key — existing.**

| # | View | Maps | Answers |
|---|---|---|---|
| C1 | The `shared_key` cursor | `k` to the cells of every vector whose nodes' types declare the KeyType | the key-aligned cells of several series — the merge-join on the key |

**D. With node addressing — `DEC-70`, `T-430.24`–`T-430.27`.**

| # | View | Maps | Answers |
|---|---|---|---|
| D1 | The reference | a 128-bit reference to the node's slot | who is this reference |
| D2 | The path index | (parent, name) to the node | **the filesystem's index**: the one child of this parent with this name; a path in one walk |
| D3 | The address book | an alias to a node | who is `@backlog` |
| D4 | Unique scalar values | a value to the one node holding it (`parent \| graph`) | the node whose invoice number is this |
| D5 | Unique vector values | a value to the one `(node, k)` holding it (`node \| shared_key`) — the second key | the series and the moment whose label is this |
| D6 | The holders | a node to the nodes whose cells reference it | who holds a reference to this node — for the refusal on delete, and to walk a reference backwards |

**E. Proposed — for the first SDK's 80 per cent.**

| # | Index | Maps | Answers | Built from |
|---|---|---|---|---|
| E1 | The value index — `IndexDef {kind: attr_value, attr}` | a value to every node holding it | the tasks with state `open` — the equality of `select` | D4 without uniqueness |
| E2 | The ordered index — `IndexDef {kind: attr_order, attr}` | a rank to the nodes by a numeric or temporal value | `amount above 5`; the ten largest; `order by` without a sort | sorted structure over a scalar; B-tree's "equality and range queries on data that can be sorted into some ordering" [1] |
| E3 | The name index | a name to every node carrying it, in any parent | every node called `task_1` | D2 without the parent — a file-name index, the database `locate` keeps |
| E4 | The trigram index | every three-character group of a string to the nodes holding it | `title contains 'tap'`, `like`, `matches` — candidates, then the exact check | PostgreSQL's `pg_trgm`: "index operator classes that support fast searching for similar strings … trigram-based index searches for LIKE, ILIKE, ~, ~* and =" [2]; SQLite's FTS5: "The trigram tokenizer, which treats each contiguous sequence of three characters as a token, allowing FTS5 to support more general substring matching" [3] |
| E5 | The compound index | (attr₁, attr₂, …) to nodes, with a prefix rule: the first attribute alone may be searched | `state = 'open' and amount above 5` in one lookup | the composite index of [4] |

**F. Named, to be excluded or deferred.**

| # | Index | Why not now |
|---|---|---|
| F1 | A word index — tokenized text, ranked retrieval (BM25) | **of the 1.0.0 scope** (`DEC-72`: the non-goal is amended — *v1* is the 1.0.0 scope, not `0.1`), built through the index-module seam after the first SDK and before the gate (`BL-25`; the stage `M5.1`, `DEC-75`); E4 serves substring and pattern meanwhile |
| F2 | A vector-similarity index (ANN) | **of the 1.0.0 scope** (`DEC-72`, amended 2026-12-21: "vector search is one of the important features"), on the 0.9 line before the gate — not before the first SDK (`BL-25`; the stage `M5.1`, `DEC-75`) |
| F3 | A geospatial index | nothing in the model is a point |
| F4 | A graph-pattern index (paths as first-class matches) | the non-goal "no query planner": a path is resolved, never searched for by shape |

## 3. What the paradigm constrains

- **No planner.** An index is used when a sentence names it — the attribute of a predicate
  has a declared index — and never by a cost model's choice. Cloud Firestore is the strict
  form of the same rule: it "ensures query performance by requiring an index for every
  query", with single-field indexes automatic and composite ones manual [4]. Here a
  predicate without an index is a filter over the scope, and `explain` says so
  (`QUERYING.md` §1).
- **The unique constraint is what makes an index cheap to keep honest.** D4 and D5 are
  one-entry maps because the qualifier forbids the second holder; E1 is the multi-entry
  form of the same map.
- **A path is not stored.** D2 indexes names per parent; the path is the walk. A path
  search by suffix (E3) is a different index, over names alone.

## 4. Rebuilding

Every view is rebuilt from the journal at open (DEC-09). That is cheap for B and D; for
E1–E5 it grows with the data — a trigram index over a million titles is rebuilt token by
token. The question follows: may a checkpoint carry a view, as it carries the parts —
reopening `ED-32` for the indices that need it. Not decided (`SQ-99`).

## 5. The necessary set — recommendation

For the first SDK: **A, B, C, D** (already contracted), **E1** (equality), **E2** (range
and order), **E3** (names), **E4** (text: substring, pattern). **E5** after the first SDK,
when two-predicate selects are met in practice; **F1** by a decision if ranked text search
is wanted before V1; F2–F4 as named.

## 6. Sources

All read on 2026-12-20.

| # | Source |
|---|---|
| 1 | PostgreSQL documentation, *Index Types* — <https://www.postgresql.org/docs/current/indexes-types.html> |
| 2 | PostgreSQL documentation, *F.37. pg_trgm* — <https://www.postgresql.org/docs/current/pgtrgm.html> |
| 3 | SQLite, *SQLite FTS5 Extension* — <https://www.sqlite.org/fts5.html>: *The Trigram Tokenizer* |
| 4 | Firebase documentation, *Index types in Cloud Firestore* — <https://firebase.google.com/docs/firestore/query-data/indexing> |
