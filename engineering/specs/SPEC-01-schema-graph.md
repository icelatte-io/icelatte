# SPEC-01 — Schema Graph Specification

> IcelatteDB v1 · Emergenta · 2026-11-26 · Status: **FROZEN v1.0 — contract**
> All micro-decisions accepted (§18). Post-freeze changes require a formal
> decision entry (DEC), never silent modification.
> Constitution: MANIFEST v0.3 + ARCHITECTURE.md. Companion specs: SPEC-02 Wire Protocol,
> SPEC-03 Storage Format, SPEC-04 MCP Surface.
> Normative keywords MUST / MUST NOT / SHOULD / MAY per RFC 2119.

---

## 1. Scope and model

The **catalog** is the meta-schema graph of a Database. Every typed entity — scalar types,
enums, records, key types, attributes, attribute sets, state models, states, transitions,
node types, index definitions, named rules, roles, grants, graph schemas — exists **only**
as catalog data. There are no inline definitions anywhere: a write request MUST reference
catalog entities by `key`, never declare structure ad hoc.

The catalog itself is stored as graph data and mutated exclusively through **schema
transactions** (§16). Every committed schema transaction bumps `schema_epoch`. The schema
compiler (ARCHITECTURE §7) recompiles masks/read-sets per epoch; replay applies schema
transactions in journal order, so facts validate against the epoch active at their write.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-1.1 | Schema lives in the catalog, not inline | write with undeclared attribute key | rejected `SCHEMA` (R6), DB state unchanged (verify via epoch + node cell count) | unit |
| SGT-1.2 | Schema transactions bump epochs | commit any catalog op | `schema_epoch` increments by exactly 1; journal contains one SchemaTxn record | unit |

## 2. Naming and key grammar

- **Key** (identifier, referenced by writes): MUST match `^[a-z][a-z0-9_]{0,63}$`
  (lowercase, starts with a letter, `snake_case`, ≤ 64 chars). Unique **within its parent
  entity's namespace** (e.g., state keys unique per state model; attribute keys unique per
  node type; record field names unique per record).
- **Display name**: free UTF-8, ≤ 256 bytes, not an identifier, MAY change freely.
- Keys are **immutable after creation** (rename = deprecate + create).
- **The name of a node and an alias follow this grammar** (DEC-70 (2), (3), §19): a
  node's name is unique among the children of one parent, an alias in the Database, and
  neither is a reserved word of the command grammar (SPEC-02 §12.67). A node's name is
  renamable — it is not a key of the catalog.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-2.1 | Key grammar enforced | create type with key `9bad`, `Bad`, `a-b` | each rejected `INVALID_KEY`; catalog epoch unchanged | unit |
| SGT-2.2 | Key uniqueness per namespace | create two node types keyed `task` | second rejected `ALREADY_EXISTS`; first unaffected | unit |
| SGT-2.3 | Keys immutable | attempt rename op | no such op exists in the op registry (compile-time), alter rejected | unit |
| SGT-2.4 | A name or an alias is a key outside the reserved words | create a node named `Bad`, `9bad`, or a reserved word of the command grammar | each refused `INVALID_KEY` at the boundary, naming the word; nothing journaled | unit |

## 3. Scalar types (built-in, fixed set)

| Type | Backing | Semantics / constraints |
|---|---|---|
| `bool` | u8 (0/1) | |
| `i64` | i64 | signed 64-bit |
| `f64` | IEEE-754 double | MUST NOT be used for monetary values (validator MAY warn; decimal is the money type) |
| `decimal(p,s)` | i128 scaled by 10^s | fixed-point; p ∈ [1,38], s ∈ [0,p]; exact arithmetic only |
| `string` | UTF-8 | ≤ 65536 bytes per value |
| `bytes` | raw | ≤ 1048576 bytes per value (quota system scales later); large payloads stay external by manifest non-goal |
| `timestamp` | i64 | microseconds since Unix epoch, UTC |
| `duration` | i64 | microseconds |
| `node_ref` | 16 bytes — a 128-bit reference (DEC-70 (1); `u32` before it) | the reference of a node; MUST reference an existing node in the same Database at write time (R6); deleting a referenced node MUST be rejected `HAS_DEPENDENTS`, naming the holders and the way out (DEC-70 (7)); a cell may be `none` — absent (DEC-70 (6)) |

Built-in scalars are non-deletable and present in every fresh Database.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-3.1 | decimal exactness | write `decimal(10,2)` = 0.1+0.2, read back | cell equals `0.30` exactly (i128 30), no float drift | unit |
| SGT-3.2 | decimal range guard | write value exceeding p digits | rejected `SCHEMA` with range hint | unit |
| SGT-3.3 | node_ref integrity | write ref → delete referenced node without cascade | deletion rejected `HAS_DEPENDENTS`; ref node intact | integration |
| SGT-3.4 | string cap | write 65537-byte string | rejected `SCHEMA` (size), node untouched | unit |
| SGT-3.5 | The reference is the kernel's to draw (DEC-70 (1); DEC-77) | thousands of creations, from several writers; a reference given for a new node on every surface — the sentence, the frame, the library's command; the seeded source asked for one seed at many positions and from a floor | every reference is 16 bytes and prints as the text form of RFC 9562, version 4, never the nil UUID, and no two nodes share one; the random bits hold no bias a run of thousands can see; no surface takes a reference for a new node — each refuses it by name, and nothing is journaled; the seeded source answers a function of the seed and the position, the same on every machine, and never below the floor | unit |
| SGT-3.6 | A reference names any node of the Database (DEC-70 (1)) | a `node_ref` whose value is its own holder, an ancestor, a descendant, a node of another graph of the Database, and one that names no node | the first four accepted, each reading back the reference it was written; the last refused `NOT_FOUND` naming the address | unit |
| SGT-3.7 | The name of a node (DEC-70 (2)) | two children of one parent with one name; two roots of one graph with one name; a creation that gives no name; `rename node` on a node with children and a grant | each duplicate refused `ALREADY_EXISTS` naming the holder; the unnamed node is named `n` and the 32 hexadecimal digits of its reference; the rename changes the path of the subtree and no grant, cell or edge | integration |
| SGT-3.8 | An alias (DEC-70 (3)) | set an alias on a node; set a second on it; set the same alias on another node; move it; remove it | the second refused `ALREADY_EXISTS`; the alias names the second node alone; `alias <alias> none` makes it resolve no more — `NOT_FOUND` naming it | integration |
| SGT-3.9 | A node that others reference is not deleted (DEC-70 (7)) | three nodes hold a `node_ref` to one node; delete it without and with `cascade`; clear the three by `none`; delete again | `HAS_DEPENDENTS` both times: the hint says how many hold a reference, the detail names them — five at most — by reference, path and attribute, and the command that clears one; nothing deleted either time; the last deletion succeeds | integration |
| SGT-3.10 | `none` clears a reference (DEC-70 (6)) | `set node <address> <attr> none` on a `node_ref` that is not required, then on one that is required, then on a `string` | the first leaves no cell and the node reads `none`; the other two refused `SCHEMA`, naming the rule; the cleared cell can be written again | unit |

## 4. EnumType

Entity: `{key, values: [value_key]}`, `values` unique, non-empty, ≤ 256 (u8-backed; dict
encoded in parts). `AddEnumValue` is additive. Value removal follows §16 R13 (no live
usage: no cell, no rule param, no default). Enums are referenced by AttributeDef and
RecordType fields.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-4.1 | enum value lifecycle | add value → write cell → attempt remove | removal rejected `R13_IN_USE` (cell references value) | integration |
| SGT-4.2 | enum bounds | declare 257 values | rejected at op validation `SCHEMA` | unit |
| SGT-4.3 | unused value drains | deprecate value → no cells/rules → remove | removal succeeds; historical journal intact; compaction drops nothing but the dict entry maps away | integration |

## 5. RecordType

Entity: `{key, fields: [{name, type}]}` where field type ∈ scalar ∪ enum. Constraints:
flat only (depth 1 — no record fields, no vector fields), 1 ≤ field count ≤ 64, field
names follow §2 key grammar.

**Absence semantics:** each stored record cell carries a **presence bitmask** (u64, one
bit per declared field position). Fields added after a cell was written read as *absent*
in that cell (bit unset). Defaults, if declared on the field, evaluate at read time and
never backfill. Field type changes MUST be rejected (R13); field removal is allowed only
when no NamedRule/transition/index references the field (§16) — orphaned bytes in
historical cells stay until part merge purges them.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-5.1 | absence on added fields | write cell under 2-field record → add field → read old cell | added field reads `absent`, others intact; presence bit unset | integration |
| SGT-5.2 | default-at-read | field with default → old cell read | value returned = default; underlying cell bytes unchanged (verify via CRC) | unit |
| SGT-5.3 | depth guard | declare record with a record field | rejected `SCHEMA` | unit |
| SGT-5.4 | field removal gating | remove field still referenced by a NamedRule | rejected `R13_IN_USE`; after rule removal → succeeds | integration |

## 6. KeyType and vector attributes

Entity: `{key, kind: dense | sparse, axis: ordinal | temporal}`.

- **One key axis per node.** A NodeType declares exactly one KeyType; every vector
  attribute of nodes of that type is indexed by that axis.
- `dense` (default): `k` is a per-node monotone counter; offset arithmetic locates cells —
  no per-key index. `sparse` (explicit only): sorted-run index built per part.
- `axis: temporal` declares k semantics as time (timestamp domain); `ordinal` as sequence.
  This is documentation + default codec selection (delta-of-delta for temporal), not a
  separate storage path.
- **Row append (default):** a command MAY append a *row* — addressing an **AttributeSet of
  kind `table`** (§7): `k` increments once and the addressed vector attributes receive a
  cell at that `k`; unaddressed attributes of the set get an absent cell. **Point append:**
  writing a single attribute uses `k = next` for that attribute or explicit
  `k > current_max` (upsert above max). Writes to `k` below current max MUST be rejected
  `NOT_APPENDABLE` (append-only axis; retro-edit belongs to a re-run/new node).

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-6.1 | row append alignment | append row {time[k], value[k]} | both columns return cells at identical k; absent attrs reported absent | unit |
| SGT-6.2 | dense offset addressing | 10k row appends, read latest of 1 attr | O(1)-ish read (assert via op counter budget), correct value | integration |
| SGT-6.3 | append-only axis | explicit k below current max | rejected `NOT_APPENDABLE`; existing cells byte-identical (CRC) | unit |
| SGT-6.4 | sparse KeyType declared | declare sparse axis, write irregular ks | reads return sorted present cells only; dense counter untouched | integration |

## 7. AttributeDef and AttributeSet

- **AttributeDef** `{key, type: scalar | enum | record | vector<T>, required: bool,
  default: literal?, codec_override: codec?, monotonicity: none | increasing | decreasing,
  write_scope: scope?, unique: none | parent | graph | node | shared_key}` — `unique` is
  DEC-70 (5): `none | parent | graph` for a member of a `scalar_set`, `none | node |
  shared_key` for a member of a `table_set`. `monotonicity` MUST be set when the attribute is read by guard
  predicates (§13) — writes violating the declared direction are rejected (R6 family);
  this is the structural guarantee behind predicate monotonicity. `write_scope`, if set,
  requires the acting subject to hold that scope beyond the usual write-attribute scope.
- **AttributeSet** `{key, kind: scalar_set | table_set, members: [attr_key],
  write_scope: scope?}` — a **first-class logical entity**, not UI sugar: the unit of
  scope elevation, attribute locking, and indexing. Sets are **shared across node types**
  (e.g., `general_attr_set` {name, description, author} referenced by many types), and a
  node's effective attributes = union of its type's sets. Sets are **homogeneous** —
  `scalar_set` (all members scalar/enum/record: the node's "metadata row" — k=0 columns)
  or `table_set` (all members `vector<T>`: the node's *table definition*, target of
  row-append commands, §6). **Mixed sets MUST be rejected** (`SCHEMA`): homogeneity keeps
  row-append targeting unambiguous and per-set indexing well-defined. Grouping across
  kinds for display/search is the job of **AttributeGroups** (below), never mixed sets.
  NodeTypes reference sets; **attribute locking** = state→set writability mapping on the
  NodeType (§11). Node state motion (transitions) changes the writable set automatically —
  locks are a consequence of state, never edited directly.
- **AttributeGroup** `{key, display_name, members: [attr_key]}` — a **UI-only entity**:
  categorizes attributes for SPA presentation and search (e.g., "generic", "lengths",
  "sensor-signals"). Groups carry **zero engine semantics** — no scope, no lock, no index
  behavior; the validator enforces key grammar + uniqueness only. Engine code MUST NOT
  branch on group membership (enforced by the closed op registry: no rule/transition/index
  may reference a group).
- **Indexing over sets:** `set_presence` (§12) answers "all nodes whose types use
  `general_attr_set`" / "nodes carrying all of {name, description, author}" — attribute
  sets, not groups, are the indexing basis.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-7.1 | monotone write guard | attr `monotonicity: increasing`, write lower value | rejected `NOT_MONOTONE`; higher value accepted | unit |
| SGT-7.2 | scope elevation | subject without `set.write_scope` writes member attr | rejected `FORBIDDEN`; with scope → accepted; both denials+allows journaled | integration |
| SGT-7.3 | lock follows state | type maps state A→set₁ writable, B→set₂; transition A→B applied | write to set₁ attr now rejected; set₂ accepted — no manual lock op exists | integration |
| SGT-7.4 | Each scope of `unique` (DEC-70 (5)) | for each of `parent`, `graph`, `node`, `shared_key`: write a value, write it again inside the scope and outside it, on a node with no cell of the attribute | inside: refused `ALREADY_EXISTS` naming the holder, nothing journaled; outside: accepted; the node without the cell meets no rule | unit |
| SGT-7.5 | The tightening refuses and counts (DEC-70 (5); AGENTS rule 12) | write a duplicate, then `AlterAttributeUnique` on the attribute; then with no duplicate; then back to `none` | with a duplicate: refused, naming how many stand, the schema epoch unchanged, nothing deleted; with none: accepted; to `none`: accepted | unit |
| SGT-7.6 | `vector<node_ref>` is not offered (DEC-70 (8)) | `CreateAttribute` with the type `vector<node_ref>` | refused `SCHEMA` at the schema transaction, naming the reason; the epoch unchanged | unit |

## 8. StateModel and States

Entity: `{key, class: finalizing | endless, states: [State], initial: state_key}`.
**State** `{key, name, success_terminal: bool, failure_terminal: bool}`.

- `finalizing`: MUST declare ≥ 1 success terminal and ≥ 1 failure terminal (aggregation
  well-definedness). Participates in AND/OR/k-of-n as source and target.
- `endless`: MUST declare **no** terminals; cycles among states legal; motion only by
  transitions (actions/guards/timers). Endless-typed nodes MUST NOT be sources/targets of
  boolean aggregations (AND/OR/k-of-n edges to/from them rejected at insert, R1 family);
  GUARD, MIRROR, WEIGHTED edges are allowed.
- `initial` MUST reference a declared, non-terminal state.
- **Ranks (backward prohibition is a fixed feature, not a flag).** For `finalizing`
  models the transition graph reachable from `initial` MUST be a **DAG** (validated at
  schema commit); each state's `rank` = longest-path depth from `initial`. Every
  transition MUST go to a strictly greater rank — backward motion is structurally
  impossible (R4). Backward *need* is served by the **re-run pattern**: a new instance
  (sibling or spawned child) with fresh state; per-instance history stays linear and
  absorbing terminals stay absorbing. **Cycles** are legal only in `endless` models
  (§8, fact-driven A→B→C→A).
- **Model shape guidance (SHOULD, not MUST):** branching is legal wherever the real
  process branches — mid-chain forward branching (e.g., `running → review | autoapprove`)
  is valid because every branch is a strictly forward path. Models SHOULD stay as linear
  as the process demands; anything that wants to go backward belongs in a re-run instance
  or an endless sibling node, never in backward edges.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-8.1 | terminal class rules | finalizing model without failure terminal | rejected `SCHEMA` | unit |
| SGT-8.2 | endless purity | edge AND from endless-typed node | insert rejected `INVALID_KIND_PARAMS`; GUARD edge to same node accepted | unit |
| SGT-8.3 | cycle legality in endless | transitions A→B→A | accepted; fact-driven round trip A→B→A via actions succeeds twice | integration |
| SGT-8.4 | backward prohibition | finalizing model with transition to equal/lower rank | rejected at schema commit `BACKWARD_RANK`; no runtime retraction machinery exists | unit |
| SGT-8.5 | rank assignment | diamond model A→B, A→C, B→D, C→D | ranks: A=0, B=C=1, D=2; all transitions strictly increasing | unit |

## 9. Transition (the central object)

Entity: `{key, model, from, to, requirements: [rule_key], actors: [human | agent |
system | timer | guard]⁰..., payload_type: record_key?, timing: {lag_ms?, deadline_ms?,
on_deadline: transition_key?}, effects: [effect]⁰...}`.

- **Requirements** — NamedRules (§13); a transition is *enabled* iff all hold at
  evaluation; enabled-ness feeds the built-in enabled-action index.
- **Actors** — non-empty ⇒ the transition is invokable as an **action** by those actor
  classes; `guard`/`system`/`timer` never appear alone in a user-invokable set. Empty
  actors ⇒ engine-only transition (guard/timer armed).
- **Timing** — `lag_ms`: minimum delay after arming before the transition MAY fire
  (guard lags, SLA slack). `deadline_ms` + `on_deadline`: if not fired within deadline
  after arming, the engine fires the `on_deadline` transition (typically to a failure
  terminal or a degraded state of endless models).
- **Effects** (v1): `spawn {instance_of: node_type}` — creates a child instance under the
  acting node; `select_branch` — decision semantics, cancels XOR siblings (validated:
  acting type has XOR edges); `cancel_siblings`. Engine-applied structure ops are journal
  facts authored by the engine — monotone-safe.
- A fired transition appends an **Action journal record**: `{lsn, node, transition,
  actor_class, subject, payload?, from, to}` — the only way state motion enters history.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-9.1 | requirement gate | action with unmet requirement | rejected `REQUIREMENTS_UNMET` listing failing rules; enabled-action index shows disabled | unit |
| SGT-9.2 | requirement met → state motion | fill attributes to satisfy rules, apply action | state = `to`; journal contains Action record with actor+payload; enabled index flips | integration |
| SGT-9.3 | deadline path | transition armed with deadline 100 ms + on_deadline | after expiry engine fires on_deadline (author=timer); original transition now rejected (from-state left) | integration |
| SGT-9.4 | lag respects slack | guard-armed transition lag 15m | fires no earlier than +15m (± timer granularity) | integration |
| SGT-9.5 | spawn effect | action with spawn(instance_of) | child node exists under actor, typed correctly, journal shows engine-authored AddVertex in same txn | integration |
| SGT-9.6 | select_branch cancels siblings | decision node with XOR edges, action select A | branch A enabled, siblings cancelled; cancellation reasons recorded | integration |
| SGT-9.7 | terminal absorbing | any action targeting a terminal-state node | rejected `TERMINAL` (R5) | unit |

## 10. EdgeKind registry (fixed)

`AND · OR · KOFN · GUARD · INHIBIT · XOR · MIRROR · WEIGHTED` — engine constants, not
catalog entities. Per-kind params (validated R1): KOFN `{k: u32, weights?}`, GUARD
`{sigma: state_key, tau: transition_key, lag_ms?, deadline_ms?, predicate: rule_key?}`,
INHIBIT `{activation: on_source_final | while_source_active}`, MIRROR `{filter?}`,
WEIGHTED `{weight: decimal(6,4)}`, XOR `{}`, AND `{}`, OR `{}`. New kinds are new engine
versions — reducibility discipline (P4) applies at design review, not in catalog.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-10.1 | param range | KOFN k=3 over 2 sources | rejected `INVALID_KIND_PARAMS` | unit |
| SGT-10.2 | weights normalization | WEIGHTED edges on one target summing to 1.0001 | rejected; summing to 1.0000 accepted | unit |
| SGT-10.3 | guard param resolution | GUARD sigma=unknown state | rejected `SCHEMA` (unresolved reference) | unit |

## 11. NodeType

Entity: `{key, display_name, parent_type: type_key?, state_model: model_key,
attribute_sets: [set_key], key_type: keytype_key}`.

- Type forest: `parent_type` forms a tree (acyclic, single inheritance); node containment
  follows the type forest exactly (UVFlow rule): node with parent p ⟹ `type(p) =
  node_type.parent_type` — enforced at node creation.
- Effective attributes = union of `attribute_sets` members (plus inherited sets from
  parent chain, first declaration wins on conflicts).
- Writability map compiled per (type, state) from all sets × state-lock mapping.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-11.1 | containment enforcement | create child of type T2 under node of type T1 where T2.parent=T3 | rejected `CONTAINMENT` | unit |
| SGT-11.2 | inheritance | child node sees parent-type attribute sets | write to inherited attr succeeds; attr not shadowed by child sets | unit |
| SGT-11.3 | type cycle | parent_type chain A→B→A | rejected `SCHEMA` | unit |

## 12. IndexDef

Entity: `{key, kind: by_state | attr_presence | set_presence, params}` — declared,
rebuildable derived views (never journaled). `action_enabled` index is built-in, not
declarable. `set_presence {set_key}` indexes nodes whose types reference an attribute set
(§7) — the basis for "all nodes with name/description/author" queries. Drop/recreate is
safe anytime; rebuild source = journal.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-12.1 | by_state correctness | 100 nodes, mixed states, index query | result set equals manual filter exactly; index drop+rebuild reproduces identical result | integration |
| SGT-12.2 | rebuild safety | the index is a derived view, never persisted: dropped and recreated, reopened after a restart, rebuilt on request | every selector answers identically before and after; each rebuild of the live views is logged (`kernel.index_rebuilt`; at open the count rides on `kernel.opened`) — DEC-09 | integration |

## 13. Predicate forms (whitelist) and NamedRules

Allowed monotone forms (v1 registry — closed; each form documents its monotone direction;
attributes referenced MUST declare compatible `monotonicity` §7):

1. `attr_cmp {attr, op ∈ eq|ne|gt|gte|lt|lte, value}` — monotone per attr direction
2. `attr_present {attr}`
3. `cell_count_gte {attr, k}`
4. `cell_field_count_gte {attr, field, value, min}` (record/enum tag counting)
5. `latest_cmp {attr, op, value}` — monotone attrs only
6. `epoch_gte {attr, age_us}` — staleness via journal time (not wall clock)
7. `children_state {terminal_class: success|failure, expect_all: bool}` — aggregation form
8. `set_member {attr, values[]}`
9. `str_eq {attr, value}` / `str_prefix {attr, value}`

**NamedRule** `{key, form, params}` — reusable; referenced by transitions, GUARD
predicates, INHIBIT activations. Free-form code MUST be rejected (`NON_MONOTONE_PREDICATE`,
R7).

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-13.1 | whitelist closed | rule with unknown form / embedded expression; a transition naming a rule key that does not exist | an unknown form or an expression cannot be built (the whitelist is closed by construction): the grammar refuses it and names the whitelist; a missing rule key is rejected `SCHEMA` at the schema txn — no code `NON_MONOTONE_PREDICATE` exists (DEC-14) | unit |
| SGT-13.2 | monotone attr pairing | rule `latest_cmp` over non-monotone attr | rejected at rule creation `SCHEMA` | unit |
| SGT-13.3 | wall-clock ban | attempt time-based rule via non-catalog means | no such form compiles; only `epoch_gte` (journal time) accepted | unit |
| SGT-13.4 | children aggregation | rule `children_state(success, all)` over 3 children | transitions false→true exactly when 3rd child reaches success terminal | integration |

## 14. Roles and Grants (in-Database authorization)

- **Role** `{key, scopes: [read_subtree | write_structure | write_attribute |
  invoke_action | administer]}`.
- **Grant** `{role, subject (host-level id string), target: graph_key | node_ref}` — a
  node target is the node's reference, never an alias or a path (DEC-70 (3), §19) —
  journaled; every allow/deny decision lands in the journal next to the operation (P9).
- Subjects themselves live at Host level (policy table); the catalog holds bindings only.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-14.1 | grant scope enforcement | subject with read-only grant invokes action | rejected `FORBIDDEN`; journal contains deny record | integration |
| SGT-14.2 | subtree binding | grant scoped to subtree S | write inside S allowed; sibling subtree rejected | integration |
| SGT-14.3 | revoke mid-flight | revoke while action in flight | in-flight txn completes (validated at sequencing); next command denied | integration |
| SGT-14.4 | A grant holds the reference (DEC-70 (3)) | `grant` on `@alias`; move the alias to another node | the grant's target is the first node's reference; the right stays on the first node and is not on the second | integration |

## 15. Graph schema entity

`{key, display_name, created_at}` — unique per Database (§2 grammar). Composition edges
MUST stay inside their graph; dependency edges MAY cross graphs within the Database
(global acyclicity per Database, R3). No cross-Database references exist.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-15.1 | cross-graph dependency | dep edge from graph A node to graph B node | accepted; acyclicity check global | integration |
| SGT-15.2 | cross-graph composition | composition edge across graphs | rejected `MULTI_PARENT`/`CONTAINMENT` | unit |
| SGT-15.3 | cycle across graphs | dep cycle spanning 2 graphs | second edge rejected `CYCLE` with offending path | integration |

## 16. Schema transactions and guarded evolution (R13)

**Op registry (closed):** CreateGraph, DropGraph, CreateEnum, AddEnumValue,
DeprecateEnumValue, RemoveEnumValue, CreateRecord, AddRecordField, RemoveRecordField,
CreateKeyType, CreateAttribute, AlterAttributeCodec, CreateAttributeSet,
CreateStateModel, AddState, AddTransition, AlterTransitionTiming, DeprecateState,
RemoveState, CreateNodeType, DeprecateNodeType, CreateIndex, DropIndex, CreateRule,
RemoveRule, CreateRole, Grant, Revoke, AlterAttributeUnique (DEC-70 (5)) — 32 ops.

**R13 guarded-evolution rejections** (checked against live-reference counts at op
validation): remove occupied state; remove attribute referenced by any rule/transition/
index/set; remove enum value with live cells/rule params; alter KeyType of a populated
axis; alter record field type; re-parent a type with existing nodes; deprecate the model
of a live type. **Discipline: deprecate → drain → remove.** Additive ops are free
(absence semantics §5). Tightening binds future writes only. Deletion is logical forever.

**Dry-run:** `plan_schema_txn(ops)` performs full validation without commit and returns
per-op accept/reject with live-reference paths and impact counts (nodes, rules, indices).

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-16.1 | R13 matrix | each destructive op against a live reference | every case rejected with rule id + path; catalog epoch unchanged | integration |
| SGT-16.2 | drain then remove | deprecate → migrate live nodes via script → remove | removal succeeds; journal history intact; replay reproduces all epochs | integration |
| SGT-16.3 | dry-run fidelity | plan(ops) then commit(ops) | plan accept/reject set identical to actual commit result | unit |
| SGT-16.4 | tightening grandfathering | tighten requirement while nodes in prior states hold violating data | existing states unaffected; next transition blocked until data fixed; no retro-validation | integration |
| SGT-16.5 | replay across epochs | random ops+facts log → replay on fresh node | bit-identical state incl. catalog (determinism oracle) | fuzz |
| SGT-16.6 | The live-data guard of `AlterAttributeUnique` (DEC-70 (5); AGENTS rule 12) | the op on an attribute whose live cells hold a duplicate, on one with none, and to `none`; in a plan and in a commit | a duplicate: refused naming the count — the plan and the commit agree; with none: accepted; to `none`: accepted; no cell is deleted in any case | unit |

## 17. Bootstrap and template bundles

A fresh Database contains: built-in scalar types (§3), the fixed edge-kind registry (§10),
empty user catalog, zero graphs, `schema_epoch = 0`. **The kernel ships no business
content** (P11, domain neutrality) — initialization responsibility lives with the SDK/CLI.

**Template bundles** — versioned, ordered batches of schema transactions shipped with
SDK/CLI releases (the migration-tooling pattern, never kernel-seeded):

- `process-mgmt` — work/task lifecycle models, review patterns, spawn templates (states primary);
- `state-driver` — minimal driver models for BI / technological state engines;
- `analytics` — dataset/series patterns (vectors primary, states secondary).

Mechanics: bundles are idempotent (re-install = no-op), resumable via epoch checkpoints,
immutable once published (a new template version = a new bundle), and installable only by
a subject holding `administer` scope. **Active meta-schema mode:** the engine does not
distinguish "fixed after init" from "continuously evolved" catalogs — any subject holding
`administer` mutates the catalog via schema transactions whenever needed (R13 guards live
references; dry-run plans the change). Determinism holds across arbitrary schema history
(SGT-16.5), so a tenant-managed, constantly evolving catalog is a supported mode, not an
exception.

### Tests

| ID | Purpose | Principal target | Expected outcome | Level |
|---|---|---|---|---|
| SGT-17.1 | fresh DB shape | create database, dump catalog | exactly built-in scalars + registry; zero graphs; epoch 0 | unit |
| SGT-17.2 | bundle idempotence | install bundle twice | second run is a no-op (all entities exist); state unchanged; epoch grew only once | integration |
| SGT-17.3 | bundle install correctness | install `process-mgmt` | all declared types/models/transitions exist; sample graph instantiable per bundle docs | integration |
| SGT-17.4 | active meta-schema | tenant (administer scope) evolves catalog over service lifetime | schema txns succeed across epochs; live facts unaffected; replay reproduces full history | integration |

## 18. Micro-Decisions Log (Accepted 2026-11-26)

1. **Single key axis per node** — CONFIRMED. Node = "extended table": every SQL table has
   exactly one primary key; `k` is that key; composition of data = a new node type, never
   a second axis.
2. **Append-only `k`** — CONFIRMED. `k` is the primary key of the node-table; PKs are
   immutable; corrections = re-run instance.
3. **Row append** — CONFIRMED, refined: row-append targets an **AttributeSet of kind
   `table_set`** (vector-only set = the table definition); payload may omit columns
   (absent cells); `k` advances once per row.
4. **decimal(p,s), p ≤ 38** — CONFIRMED. Matches i128 backing; exceeds SQL Server
   DECIMAL(38,s) and IEEE-754 decimal128 (p=34); covers ISO-20022 money amounts (≤ 18
   digits) with headroom. Industry-standard for money.
5. **Finalizing requires both terminal classes** — CONFIRMED. Models are linear-forward
   with legal mid-chain branching (forward paths); no "branching only at the end"
   restriction — real processes branch where they branch (§8 guidance added).
6. **Backward motion / cyclic SMs** — RESOLVED by research (§8): backward is structurally
   impossible in finalizing models (rank = longest-path depth, strictly increasing
   transitions, fixed invariant — no configuration flag); cycles legal only in endless models;
   backward *need* served by the re-run pattern. No retraction machinery ever exists.
7. **Monotonicity flag on attributes** (`increasing|decreasing|none`, required when a
   guard predicate reads the attribute) — ACCEPTED. Gates attribute
   write direction so predicate monotonicity stays provable; R7's structural guarantee.
8. **Effects v1 `{spawn, select_branch, cancel_siblings}`** — CONFIRMED. All three are
   live patterns from the base report (3.4 race resolution, 3.5 decision records, 5.2
   instance expansion); `cancel_siblings` reuses `select_branch` machinery.
9. **Bootstrap via template bundles (not kernel seed)** — ACCEPTED:
   SDK/CLI ship **versioned template bundles** for the usage-case families
   (process-mgmt / state-driver / analytics); advanced deployments (UVFlow-style) run
   **active meta-schema mode** — continuously evolved catalogs via schema transactions
   (§17). Kernel stays empty per P11 + domain neutrality.
10. **Presence bitmask (u64, ≤64 fields)** — CONFIRMED. Industry-standard absence
    mechanism (PostgreSQL row null-bitmaps, Arrow validity buffers, protobuf presence);
    alternatives (sentinel values, per-cell epoch tags, side tables) are strictly worse.

## 19. Post-freeze decision log

- **DEC-01 (Accepted, 2026-11-26):** attribute-set finalization. Sets are
  first-class logical entities (scope + locks + indexing basis), homogeneous
  (`scalar_set` | `table_set`, mixed rejected), shared across node types; **AttributeGroup**
  added as a UI-only catalog entity with zero engine semantics; `set_presence` IndexDef
  kind added. Rationale: sets drive logic/indexing; groups drive
  presentation. Affected sections: §7, §12.
- **DEC-02 (Accepted, 2026-11-28):** record field position is the field's DECLARATION order in the
  record type; it is never derived from the field's key text (§5, §13). Rationale: the
  presence bitmask is "one bit per declared field position".
- **DEC-03 (Accepted, 2026-11-28):** a vector's first cell has `k = 0`, the first element of its axis —
  the same rule that puts a scalar's single cell at k = 0 (SPEC-03 §9.1). One key axis
  per node (§6) spans every table set of the node: the next `k` is one past the greatest
  `k` of ANY of the node's vectors.
- **DEC-04 (Accepted, 2026-11-28):** a point append at exactly `k == current_max` is refused
  `NOT_APPENDABLE` — the axis is append-only (§6, §18.2).
- **DEC-05 (Accepted, 2026-11-28):** `DropGraph` is rejected `R13_IN_USE` while the graph has live nodes
  (§16: deprecate → drain → remove). The check runs where node counts live (the kernel).
- **DEC-06 (Accepted, 2026-11-28 — SQ-18/19/20):** `required` means "has a value
  before the node leaves its initial state"; `default` is returned by reads when the cell
  is absent and is never stored; `write_scope` names one of the five kernel scopes; an
  action payload must conform to its transition's `payload_type`. Implementation: T-317/318.
- **DEC-07 (Accepted, 2026-11-28 — SQ-01):** the op registry grows by two: `DeprecateAttribute {attr_key}` and
  `RemoveAttribute {attr_key}` — the drain discipline for attributes, as for every other
  entity. Removal is rejected `R13_IN_USE` while any rule, transition, index or set
  references the attribute or any live cell holds it (SQ-01). The registry is 30 ops.
- **DEC-08 (Accepted, 2026-11-28 — SQ-02):** `AlterNodeType {type_key, add_sets, remove_sets}` — attach sets to a
  live type; removing a set whose attributes have live cells is `R13_IN_USE` (SQ-02). 31 ops.
  Implementation of both: T-317.
- **DEC-09 (Accepted, 2026-11-29 — SQ-53):** an IndexDef view is derived state and is never persisted in v1 — the ED-10
  precedent for compiled masks: rebuilt in full at open and after every schema txn, so
  "rebuild source = journal" holds by construction and there are no index bytes to corrupt.
  SGT-12.2 therefore tests what it protects in the form v1 can honour (the row is reworded
  in §12): no answer depends on an index being intact — dropped and recreated, reopened,
  rebuilt on request all answer identically, and each rebuild is logged. Its corrupt-INPUT
  half is the storage format's own self-healing (SPEC-03 §8: SFT-3.2, SFT-8.1), after which
  the views are rebuilt from the healed inputs at open. A persisted index image, with the
  CRC handling the original row describes, is reintroduced only by a later DEC naming its
  home in SPEC-03 — when open stops being O(cells), or when a measured open at the SQ-43
  scale shows the view rebuild dominating.
- **DEC-10 (Accepted, 2026-11-29 — ED-34):** a GUARD is evaluated whenever an input of its truth changes, exactly as
  a transition's requirement gate is: when the edge is asserted, when the source moves,
  and when a cell that σ's predicate or τ's requirements read is written — on the source
  or on the target. A MIRROR copies when the edge is asserted and when the source moves.
  So an edge asserted while its condition already holds is evaluated at once (a guard on a
  source already in σ is armed immediately; a mirror whose states already differ copies
  immediately), and an armed guard blocked at arming — by unmet requirements, or by the
  target sitting outside τ's from-state — fires the moment the block clears. `lag_ms` is
  measured from arming (§9). Rationale: §10's "when the source reaches σ" does not say
  whether a source already in σ counts, but derived recomputation is order-insensitive
  (ARCHITECTURE §5.1, P15) — under the other reading two independent writes give different
  outcomes in different orders, a guard on a source in a terminal σ could never fire, and
  `BLOCKERS` (level-triggered) would disagree with the firing path. Implementation:
  `ADD_EDGE` of a GUARD or MIRROR puts the source on the propagation worklist; a dirty node
  re-evaluates the guards it touches on both sides (T-315 follow-up). The lag / deadline
  arming path (T-317) builds on this rule.
- **DEC-11 (Accepted, 2026-11-30 — SQ-60):** effects are a property of the TRANSITION, not of who fires it: `spawn`,
  `select_branch` and `cancel_siblings` (§9) apply to every firing — invoked by a user or
  an agent, fired by a timer (`on_deadline`) or by a guard. A firing by the engine is
  authored by the engine: a timer-fired transition's `spawn` is an engine-authored
  `ADD_VERTEX` journaled after the `ACTION` record and meets R2 containment like any
  other creation; a guard-fired transition's effects are derived state (P7, P9) —
  recomputed by the propagation fixpoint, never journaled, and replay reproduces them
  exactly (SPEC-03 D1–D4). Rationale: §9 defines effects on the transition entity and
  says of timing only "the engine fires the `on_deadline` transition"; the engine (T-204,
  T-205) fired engine-authored transitions as state motion only, and nothing recorded
  that as a decision — an escalation deadline that declares a spawn silently spawned
  nothing. Implementation: T-324 — landed 2026-11-30. Two consequences written down
  with it: `select_branch` reads its branch from a payload, so it needs an invoker (the
  compiler refuses it on an engine-only transition and on an `on_deadline` target); and
  where the engine fires, containment (ED-17) is checked where the firing is decided —
  at the link for a guard's τ, as a refusal of the `ADVANCE_TIME` unit for a deadline.
- **DEC-12 (Accepted, 2026-11-30 — ED-39):** a guard blocked by its τ's lag is an armed, blocked guard: `LINK` succeeds,
  `BLOCKERS` reports `lag_pending`, and the lag elapsing — an `ADVANCE_TIME` unit — is an
  evaluation point for every guard pointing at the node, so it fires the moment the block
  clears (DEC-10). The lag in question is τ's own `timing.lag_ms`, measured from the
  target entering τ's from-state (§9: arming = entering the from-state) — the only lag a
  guard has until the edge-level fields are decided (SQ-61). Implementation: T-317.
- **DEC-13 (Accepted, 2026-11-30 — SQ-61):** a GUARD edge carries `{sigma, tau, lag_ms?,
  predicate?}`. From this decision §10's GUARD params read: `predicate` is a NamedRule
  evaluated on the SOURCE — the guard's condition is "the source is in σ and the rule
  holds on it", evaluated at DEC-10's points including every cell the rule reads on the
  source. `lag_ms` is the EDGE's lag, counted from arming — the source moving into σ, or
  the edge being asserted while its condition already holds (DEC-10) — and its elapsing
  is an evaluation point (DEC-12). While it runs the guard is armed and blocked; if the
  condition stops holding before it elapses, the guard disarms and forgets the elapsed
  time (level-triggered, like `BLOCKERS`). `deadline_ms` leaves the GUARD entity: §9's
  deadline belongs to a transition and names an `on_deadline` to fire — an edge has
  nothing to fire, and nothing in the contract said what it would do. τ's own
  `timing.lag_ms` keeps its §9 meaning (DEC-12); both gates hold before a guard fires.
  Every GUARD edge on a pair is evaluated, never only the first (ED-40). Rationale: with
  timing only on τ, two everyday patterns end in a silent wrong outcome unless the
  schema carries a workaround — "approved AND within the limit" auto-pays the invoice
  over the limit, and "N after the event" fires at once whenever the target was already
  waiting (BACKLOG SQ-61, the worked examples run on the kernel). Implementation: T-325
  in two stages — the predicate first, then the edge lag. Record layout 3 gains optional
  fields; the arming moment is machine-local state on the edge and is made durable
  together with the timers (BACKLOG ED-15).
- **DEC-14 (Accepted, 2026-11-30 — SQ-59):** the SGT-13.1 row named a code the registry does not have — a slip, and
  one that describes the NEXT row's case. The whitelist is a closed set: an unknown form
  or an embedded expression cannot be constructed; the grammar refuses it and names the
  whitelist, and a transition naming a rule key that does not exist is rejected `SCHEMA`
  at the schema txn. Monotonicity stays where SGT-13.2 puts it. The row above is
  corrected in place. With SPEC-02 §12.17, the registry discipline: one code per KIND of
  failure; a new code needs a kind nothing existing describes.
- **DEC-15 (Accepted, 2026-11-30 — SQ-58):** **a schema update never deletes data.** Definitions may be added,
  deprecated, tightened, restructured and removed; a removal is refused `R13_IN_USE`
  while live data depends on it, and a definition nothing holds is the only thing a
  schema op may remove. Data dies only with an explicit data command — `DELETE_NODE`
  (with its subtree, cells and edges) or `UNLINK` — never as a side effect of a schema
  txn. This is what §16's "deprecate → drain → remove" and R13 already say, made one rule
  every future op must satisfy: a new op states its live-data guard, or deletes nothing.
  Audit at decision time (T-317): every removing or altering op in the registry is
  guarded or touches no data — `DropGraph` (live nodes); `RemoveEnumValue`,
  `RemoveRecordField`, `RemoveAttribute`, `AlterNodeType {remove_sets}` (live cells);
  `RemoveState` (occupied); `RemoveRule` and `DropIndex` (definitions — an index is
  derived state, DEC-09); `AlterAttributeCodec` (a part records the codec it was written
  with); `AlterTransitionTiming` (future arming only). No op drops a node type, a model,
  an enum, a record or a set. Consequence, accepted for v1 (SQ-58): an attribute that
  ever joined a set stays, because no op edits a set's members. Until a command clears a
  cell — none exists in v1, and it would be a data command needing its own decision
  (BACKLOG ED-41) — "ever used by a live node" and "holds a live cell" are the same fact,
  which is what `RemoveAttribute` checks.

- **DEC-16 (Accepted, 2026-12-01 — `engineering/ACCESS-CONTROL.md` §5.1, D1):** a Grant's target is `Database`, `Graph(key)` or `Node(id)`, and a grant covers its target and everything structurally below it: `Node(n)` — `n` and every descendant of `n`; `Graph(g)` — every node of `g`, and the right to create roots in `g`; `Database` — everything. §14's entity reads `target: database | graph_key | node_ref` from this decision. Rationale: the containment tree is the hierarchy, nothing moves a node between parents, and a node created below a node of a subtree is in that subtree — so "a grant on a node is a grant on its subtree" needs no bookkeeping (containment invariant).
- **DEC-17 (Accepted, 2026-12-01 — `engineering/ACCESS-CONTROL.md` §5.3–5.4, D2, D9):** `administer` is database-wide only — schema txns, `SCHEMA_PLAN`, `GRANT`, `REVOKE` need it at the `Database` target; a grant of it at a graph or node target is refused when used. There is no GRANT OPTION in v1: an administer holder may grant any declared role to any subject, themselves included; their own actions stay bounded by their session ceiling (SPEC-02 §12.18).
- **DEC-18 (Accepted, 2026-12-01 — `engineering/ACCESS-CONTROL.md` §5.4–5.5, D3, D5):** no explicit deny in v1 — roles union, default deny, a second grant can only add. No attribute-level grants in v1: a target is on the tree; an attribute's `write_scope` (DEC-06) is a second scope on the SAME node. What each scope allows, operation by operation, and the boundary rules — a crossing edge needs `write_structure` on both ends; derived effects are the engine's, authorized where they were defined; a spawn is the engine's; a cascade may remove edges whose other end is outside the grant but never an outside node's own data — are `engineering/ACCESS-CONTROL.md` §5.3–5.4, made binding by this decision.
- **DEC-62 (Accepted, 2026-12-15 — SQ-88, T-429): a declarative spec is the schema file's grammar read as desired state, and reconciling it compiles the registry's own ops.** *Why.* `schema apply` is a list of operations; a schema kept as a declaration of what the catalog should hold could not be applied twice nor grown incrementally without editing operations by hand (the second audit's S13). *The rules, each decided by the owner.* **(1) A spec is the file of §16–§17 read another way:** the lines that declare — `graph create`, `key-type create`, `enum create`, `record create`, `attr create`, `set create`, `model create`, `state add`, `transition add`, `node-type create`, `index create`, `rule create`, `role create` — say what the catalog is to hold. A spec holds no operation (`drop`, `remove`, `deprecate`, an alter): one is refused by name at its line, and belongs to `schema apply`. No second grammar is taken (MANIFEST P11); other formats for a spec — YAML, TOML, an extended DSL — are a post-V1 project. **(2) Canonical equality is semantic, on the declared fields.** Two definitions of one key are the same when every field the spec names reads the same: keys and display names by text; types, flags and numbers by value; enum values, set members, a node type's sets, a role's scopes and a transition's requirements as sets, their order carrying no meaning; a record's fields and a model's states in order, where the order is the definition (DEC-02, the ranks). A field the spec does not name keeps the catalog's value — `attr create title string` says nothing of `required`. **(3) Omission removes nothing.** A catalog object the spec does not name is left as it is and reported; so is what a declared object holds beyond the spec (an enum's extra value, a type's extra set). Removal stays the explicit discipline of DEC-15 — `deprecate → drain → remove` — by hand; a prune that deprecates the unnamed is post-V1. **(4) What reconciling compiles.** Absent: the create op as declared. Different: the op that alters that field in place — `AlterAttributeCodec`, `AlterNodeType` (`add_sets`), `AddEnumValue`, `AddRecordField` (the catalog's fields continued), `AddState`, `AlterTransitionTiming` (field by field); an index whose form differs, and a rule that no transition requires — the spec's own included — are removed and declared again, two ops, the validator's gates standing. Where no op alters a field that differs, the edit is incompatible: the spec is refused as a whole (nothing compiled, nothing committed) and each incompatibility names its way out, the discipline of DEC-15 where a deprecate exists. The compiled ops are ops like any other — the catalog's verdicts, the planner's words and the advisor (T-428) — and commit as one schema txn (§16's atomic txn, epoch +1); a converged spec compiles 0 ops and answers `in sync`, the epoch as it was. **(5)** No wire or storage format changes: the catalog is read as every read of it is (`SCHEMA_READ`), and the ops travel as `SCHEMA_TXN`. *Tests.* `icelatte-schema` `reconcile`: a converged spec compiles nothing; an empty catalog takes the whole spec and the applied result is in sync; incremental edits compile the least ops (each kind of in-place op) and converge in one apply; a field the spec does not name keeps the catalog's value; an edit no op makes refuses the whole spec and names the discipline; what the catalog holds beyond the spec is kept and reported; a rule nothing requires and an index are replaced; a duplicate and an operation are refused. `icelatte-cli` `reconcile`: through the binary — the whole spec, the double apply (0 ops, the epoch unchanged), the grown spec in one apply, four incompatibilities with nothing committed, an operation at its line, the unnamed left as it is, the unnamed field kept; `client_mode`: in sync, grown, refused alike through both modes.
- **DEC-70 (Accepted, 2026-12-20 — SQ-93, SQ-94, SQ-96, SQ-97, `BL-21`; the owner's decisions on the proposal of node addressing, analysed in `engineering/NODE-ADDRESSING.md` and researched in `engineering/research/node-identity-survey.md`, `engineering/research/command-grammar-survey.md` and `engineering/research/node-references-survey.md`; written into the four specifications by `T-430.23`, implemented by `T-430.24`–`T-430.27`).** *Why.* A node was identified by a 32-bit number that was also the index of its slot — a number no reader outside the store could tell from any other, with no readable name, no handle, and no way to write down a reference that survives a rename. *Decision — eight parts, each stated where it binds and collected here.* **(1) The reference (§3; SQ-93).** A node is identified by its *reference*: a 128-bit UUID in the layout of version 4 (RFC 9562) — 122 random bits between a fixed version and a fixed variant. It is assigned once, at the node's creation — drawn by the kernel from the operating system's secure source, through an option as the clock is an option — and never changes. *(Amended by `DEC-77`: never supplied by a caller; no command of any surface takes a reference for a new node.)* It is unique in the Database by the contract: a draw that would repeat a reference a node holds is drawn again, never written over or refused to the caller's command. *(So `DEC-77`; before it a caller's held reference was refused `ALREADY_EXISTS`, naming the holder.)* It is unique across every host in practice, so no allocator is designed before `M6` and `SQ-51` no longer depends on the identifier. The nil UUID is not a reference. The dense 32-bit slot stays what it was — the node's index in the kernel's arrays and in the files' dense structures — carried by no frame and named by no reply (SPEC-02 §12.64, SPEC-03 §9.17); a database may create at most 2^32 nodes ever, as today. `node_ref`'s backing widens from `u32` to 16 bytes: a `node_ref` value is a reference. A reference may name any node of the same Database — its own holder, an ancestor, a descendant, a node of any type and of any graph: it is a value and not an edge, R2 and R3 do not read it, and its target is found by a lookup, never by a walk (`engineering/research/node-references-survey.md`, C4). **(2) The name of a node (§2; SQ-94).** Every node has a *name*: a key by §2's grammar, and not a reserved word of the command grammar (SPEC-02 §12.67). It is unique among the children of one parent — for a root, among the roots of its graph. It is given at creation; a creation that gives none is named by the kernel `n` followed by the 32 lower-case hexadecimal digits of the node's reference, which no sibling shares. It changes by `rename node` alone — `RENAME_NODE`, SPEC-02 §12.65 — which re-addresses the path of the node and of every node below it, and no stored value: a grant, a `node_ref` cell and an edge name the same reference before and after. A name is not an attribute; a free-text title stays one. **(3) The alias and the path — the address book (§14; SQ-94; `BL-10`).** An *alias* is a key by §2's grammar and not a reserved word, unique in the Database and naming exactly one node; a node has at most one. It is set, moved and removed by `alias` (`SET_ALIAS`, SPEC-02 §12.65): to set or move it the subject holds `write_structure` on the node it names; `alias <alias> none` removes it. It lives in the address book alone — a lookup table of references — and in no cell, grant or edge. A *path* is derived and never stored: `/<graph>/<root>/…/<name>`. **(4) The address (SPEC-02 §12.66; SQ-94).** An *address* is what a command names a node by: a reference by its shape — the text form of RFC 9562, with no sign before it —, `@<alias>`, an absolute path, or a relative one read against the session context's base. One function resolves an address to a reference at the boundary of every command, before any check; an alias, a path and the context are stored nowhere. What does not resolve is `NOT_FOUND`, naming the address; a node the subject may not read is `FORBIDDEN`, by name — never an empty answer (`engineering/ACCESS-CONTROL.md` §5.1, §5.4). The three views — reference to slot, parent and name to node, alias to node — are derived state, rebuilt from the journal as every view is (DEC-09, DEC-71 (3)). **(5) `unique` on `AttributeDef` (§7; SQ-96).** `unique`, default `none`: for a member of a `scalar_set` — a scalar, an enum, a record or a `node_ref` — `none | parent | graph`; for a member of a `table_set` — a vector — `none | node | shared_key`. A declared scope makes a value unique among the holders of the attribute: `parent`, among the nodes that are children of one parent (a root's group is the roots of its graph); `graph`, among the nodes of one graph; `node`, among the cells of one node's vector; `shared_key`, among the cells at one `k` of every vector whose nodes' types declare the KeyType (§6) — so at a `k` a value names one `(node, k)`, the second key of the proposal. An absent cell holds nothing and meets no rule. The rule is enforced through a derived view from a value to its holder — rebuilt from the journal, never journaled — and a write that would add a second holder is refused `ALREADY_EXISTS` naming the holder, before anything is journaled. To declare it on an attribute whose live cells hold a duplicate is a tightening (AGENTS rule 12): refused, naming how many duplicates stand, nothing deleted; any scope back to `none` is free. One op alters it on a live attribute, `AlterAttributeUnique {attr_key, unique}` (§16 — 32 ops); its live-data guard is the refusal just stated, which `plan_schema_txn` reports with the count (SGT-16.6). A node's name is the first instance of `parent`. **(6) `none` for a `node_ref` (§3; SQ-97; `ED-41` in part).** A `node_ref` cell may be cleared: `set node <address> <attr> none` — `ATTR_SET` carrying the value `none` (SPEC-02 §12.64) — on an attribute that is not `required`. The cell is absent afterwards, as a cell never written is, by a journaled record (SPEC-03 §9.17); it can be written again, and it reads as `none` — null — never as the nil UUID. On a `required` attribute, or on an attribute of any other type, `none` is refused `SCHEMA`, naming the rule: the clearing of any other cell stays post-V1. **(7) The refusal that names the holders (§3; SQ-97).** `DELETE_NODE` of a node that a `node_ref` cell of another node names is refused `HAS_DEPENDENTS`, with or without `cascade` — the cascade is composition's and reaches children, never a holder. The hint says how many nodes hold a reference; the detail names up to five of them by reference, path and the attribute that holds it — a count that is a shape of the message, as the fifty of the wire's hint law, not a tunable — and the command that clears one. When the last reference is cleared the deletion is allowed. No dangling value exists: a reference always names a node. **(8) `vector<node_ref>` is not offered in v1 (§7; SQ-97).** `CreateAttribute` with the type `vector<node_ref>` is refused `SCHEMA` at the schema transaction, naming the reason: a reference inside an append-only vector could not be cleared, so its target could never be deleted. References between nodes beyond the scalar cell — a typed target, a list of references, an explicit setting-to-none on the delete — are researched (`engineering/research/node-references-survey.md`) and undecided (`BL-26`, `SQ-102`–`SQ-104`). *Tests.* SGT-2.4, SGT-3.5–SGT-3.10, SGT-7.4–SGT-7.6, SGT-14.4, SGT-16.6; the wire's and the files' are SPEC-02 §12.64–§12.68 and SPEC-03 §9.17.
- **DEC-77 (Accepted, 2026-12-25 — the owner's decision; implementation `T-430.26.1`): a node's reference is the kernel's alone to draw.** *Why.* `DEC-70` (1) let a caller supply a reference in `CREATE_NODE`, and the sentence had `with reference <uuid>`: a reference is an identity the database guarantees — drawn once, from the operating system's secure source, never changed — and a reference a person or a program picks is none of that: it can repeat, be guessed, collide across databases and be mistaken for a name. A reference is read, never written: from the reply of the creation, an answer, an event, a column, the files. *Decision.* **(1) No surface takes a reference for a new node.** The sentence has no `with reference`; the frame `CREATE_NODE` carries no `0x01C1` — a frame that carries it is refused `INVALID_KEY`, naming the tag (SPEC-02 §12.64 (e), §12.71); the library's command has no reference field; no test-only field stays behind. **(2) The kernel draws, and draws again.** A drawn reference is checked as `DEC-70` (1) says a reference is checked — version 4's layout, not the nil UUID — and one a node holds is drawn again; a source that answers nothing, or a reference that is not one, is a failure inside the kernel (`INTERNAL`), never a default and never a command refused for the caller's part. **(3) The generator is the tested thing** (SGT-3.5): the operating system's source over thousands of draws — distinct, version 4, never nil, with no bias a run can see — and the seeded source the determinism oracle feeds (SPEC-03 §9.17 (e)): a function of the seed and the position, the same on every machine, never below the floor. *Superseded:* `DEC-70` (1)'s "or supplied by the caller in `CREATE_NODE`" and its `ALREADY_EXISTS` for a caller's held reference; SPEC-02 §12.64 (e) and §12.65's `reference` field; §12.67's slot; SPEC-03 §9.17 (b), (e) "the caller's or the kernel's"; SFT-1.4's "a caller's reference on some". *Tests.* SGT-3.5; SPEC-02's WPT-7.7; SPEC-03's SFT-1.4.
