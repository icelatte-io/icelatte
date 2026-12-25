# MANIFEST — IcelatteDB

> Codename: `uvdb` · Product: **IcelatteDB** · Organization: **Emergenta** · Version **0.3** · 2026-11-26
> Status: **FROZEN** — all architectural discussions closed (Q10 closed 2026-11-27).
> Supporting research in `engineering/research/`.

---

## 1. Identity

IcelatteDB is a compact, standalone, **general-purpose**, multi-graph, stateful database:

- **Grand-Index architecture**: a forest axis (composition), a DAG axis (dependency),
  columnar attribute parts, derived secondary indices — the database itself is the index;
  reads go through cursors composing a closed kernel set; there is no query planner.
- typed graph schema held **as graph data** (self-describing, kernel-validated, dry-runnable).
- **scalar + vector attributes** (per-node key axis → a node is a columnar table),
  enum types, flat record types. JSON is a string plus a decompose-to-records pattern.
- per-node state machines: **state is always derived, never written** — actions are the
  only state-moving input class.
- persisted as an immutable snapshot + **deterministic replay journal** (schema changes
  included); every other structure is a rebuildable projection.
- **concurrent subtree-locked writers** over a single journal sequencer.
- surfaces: native wire protocol + Kotlin SDK (first), first-party pooler, MCP tools for
  AI agents, REST/WS for humans.

One sentence: **a multi-graph, schema-typed, stateful graph database with scalar and vector
attributes, deterministic derived state, and kernel-enforced schema evolution — the
database itself is the index.**

Target domains: project/task management (OLTP) · ETL & analytics (OLAP-lite + series) ·
BI / technological state engines · financial decision support (series + audit + gates).

**Brand assets (2026-11-26; amended 2026-12-19 by `DEC-67`; 2026-12-24, the site's `DEC-29`).** Umbrella organization — an
independent research group, not a company:
**Emergenta** — bare, no suffixes; products endorsed "*… by Emergenta*". Domains:
`emergenta.dev` (canonical) + `emergenta.io` (alias redirect) + `icelatte.io` (product;
the former product domain is withdrawn and is not redirected). GitHub: org `icelatte-io`
(product repos); organization-level handle pattern `emergenta-io`. Internal repo codename:
`uvdb`.

## 2. Lineage

1. **UVFlow Outcome** (deprecated, `../uvflow`) — mutator-centralization; "the engine
   deserves to be a real DB"; attributes/sets/groups/state-model vocabulary; origin of the
   UV naming: **U = trees (composition), V = the DAG inside/between (dependency)**.
2. **Technical Design Report** (2026-11) — the founding design document: graph model,
   dependency algebra, monotone FSMs, snapshot+WAL storage, R1–R12 validation,
   kernel/shell access control, dual surfaces. Its content is carried, as decided, by this
   constitution, `ARCHITECTURE.md` and the four specifications.
3. **Work-Graph research** — agent-first coordination demand; shapes *sufficiency
   requirements*, not shipped features.
4. **In-project research** (formal reports under `engineering/research/`, indexed in
   `engineering/research/README.md`) — `column-store-comparison.md` (storage: D-10.x),
   `schema-evolution-survey.md` (evolution: D-4.x), `identity-auth-survey.md` (identity:
   Q10), `sharding-survey.md` (sharding: M6, `engineering/SHARDING.md`).

## 3. Pillars

- **P1 — A real database (Rust).** Standalone, compact, no host DB. Library mode = plain
  function calls. Own storage: snapshot + journal + manifest, CRC-per-block, group commit,
  mmap reads, immutable columnar parts with background merges.
- **P2 — State is derived, never written.** Write domain = **three classes**:
  Δstructure · Δattributes · εactions. Schema defines *what can happen* (transitions),
  requirement rules define *when it is allowed*, actors (human / agent / guard / timer)
  and guard edges define *when it happens*. Decision records collapse into select-branch
  transition semantics; evidence reduces to attributes + rules; recurrence to spawn
  transitions.
- **P3 — Schema is a graph, compiled.** Node types, key types, attribute defs/sets, state
  models, transitions, edge kinds, index defs, named rules, policies — all schema data.
  A schema compiler builds dispatch masks, requirement read-sets and the enabled-action
  index at each schema commit; runtime checks are bitmask tests. Schema transactions are
  dry-runnable (impact report) before commit.
- **P4 — Fixed algebra, reducibility discipline.** AND, OR, k-of-n, GUARD, INHIBIT, XOR,
  MIRROR, WEIGHTED + whitelisted monotone predicate forms. Every proposed new kind starts
  as a composition until proven irreducible.
- **P5 — Scalar + vector attributes; enums and records.** Fixed scalar set (bool, i64, f64,
  fixed-point decimal, string, bytes, timestamp, duration, node_ref); EnumType (closed
  value sets); RecordType (flat, depth-1, scalar/enum fields → per-field sub-columns);
  Vector\<T\> along the node-local **KeyType** axis (dense by default, sparse by
  declaration). No JSON type, no JSON indices — `json_data: string` +
  `indexed_json_data: record`.
- **P6 — Host → Database → Graph → forest.** Full containment hierarchy (the PostgreSQL
  analogy, extended): a **Host** (instance; listeners, auth policy, subject domain) hosts
  **Databases** — isolated storage domains (own catalog, journal, node-id space; no
  cross-Database references). Each Database carries a **catalog** (the meta-schema graph:
  types, state models, transitions, index defs, rules) and named **graph schemas** — one
  graph each; the graph schema is the namespace (a Department in UV terms). Each graph
  holds a composition **forest** (multiple roots) of **node tables** (key + columns,
  logical view) typed by the catalog. Composition edges live strictly inside their graph;
  dependency edges may cross graph schemas within a Database (the cross-schema FK
  analogy), acyclic per Database.
- **P7 — The journal is the only authority.** Facts, structure ops, actions and schema
  transactions are journaled; epochs order the world; recovery replays to bit-identical
  state. Columns, secondary indices, compiled masks — all rebuildable projections;
  self-healing via CRC + transparent rebuild from journal.
- **P8 — Monotone core, facts at the edge, one time source.** Derived state is a unique
  monotone fixpoint for **finalizing** state models; **endless** models (no terminals,
  cycles legal) are fact/guard/timer-driven event sources that feed the world but are never
  boolean-aggregated. Time enters only through the engine's timer wheel — wall-clock
  predicates are structurally impossible.
- **P9 — Unbypassable kernel, volatile shell.** Scope checks in-transaction (R11); guarded
  schema evolution (R13) with reference counting; rich, volatile policy in gateways
  (pooler, MCP, REST); every allow/deny journaled.
- **P10 — Polyglot law.** Rust = core, storage, engine, wire protocol (CPU-bound).
  JVM/Kotlin = SDK, gateways, business services. SDK roadmap: **Kotlin first**; Java, Node,
  Python, Rust, C/C++, bash/CLI after first beta.
- **P11 — Compact.** Everything fights for its bytes; nothing enters the core that can live
  above it. Business-layer concerns (comments, documents, bundles, notifications UX) are
  not core features — the DB stays domain-ignorant.
- **P12 — Surfaces from day one.** Native protocol is primary; SDKs stay thin; MCP and
  REST/WS gateways are protocol clients, never parallel paths; bulk cursor reads carry
  Arrow-compatible payloads (zero-copy for JVM/Python/Rust).
- **P13 — Connectivity law.** See §6.
- **P14 — Grand Index.** Attribute data lives in immutable columnar parts ordered by
  (node_id, k) with CSR node-run offsets; derived secondary indices (same-type, (type,
  state), attribute-presence, shared-key, action-enabled) are rebuildable views; cursors
  compose the closed kernel set (scan, filter, aggregate, merge-join-on-key,
  latest-per-node, top-k) over fixed vectorized batches.
- **P15 — Composed writes.** Action validation is node-local; propagation is confluent
  (order-insensitive fixpoint). Concurrent writers lock subtrees (U-locks); V-edges carry
  only derived effects, never locks; a single sequencer gives the journal its total order
  and preserves per-node fact order.
- **P16 — Event discipline.** Outer events = **commands** (the only non-derivable input,
  acked with epoch/LSN, batchable). Inner events = **derivations** (transitions, guard
  armings, requirement enable/disable, timer firings; journaled only for observability).
  Egress = **watches**: one emission point at the journal append, epoch-ordered, resumable,
  filterable; queue bridges (Kafka/NATS) are post-beta accessories.

## 4. Non-goals

- No SQL, no query planner, no general OLAP engine (OLAP-lite = cursors + kernels).
- No JSON type, no JSON indices; no general document store.
- No manual state management; no state-write API.
- No arbitrary user code — whitelisted monotone predicate forms only.
- No wall-clock predicates; no timers outside the engine's timer wheel.
- No in-kernel backfill state machines; no shadow-table migrations; no migration DSL.
- No search of the *core* before the search milestone: vector similarity (ANN) and a ranked
  full-text index (BM25) **are of the 1.0.0 scope** — `DEC-72` (2026-12-20), the owner's
  correction: *v1* is the 1.0.0 scope, the database become an enterprise database and its
  first LTS — a far target, not `0.1` — and "vector search is one of the important
  features"; both are built through the pluggable index-module seam before the gate, on
  the 0.9 line, and not before the first SDK (`BL-25`).
- No shared-memory IPC until a measured, money-relevant latency requirement exists.
- No L7 anything in the data path.
- No distributed multi-master in v1 (per-graph sharding seam documented, no work).
- No materialized rollups / continuous aggregates in v1 (parked: future computed-attribute
  kind).

## 5. Data model

**Graph.** Containment hierarchy: Host → Database → Graph schema → composition forest →
node. One engine (Host), many Databases (isolated: own catalog, journal, node-id space),
each Database with a catalog (meta-schema graph) and named graph schemas (namespaces /
Departments), each graph a composition forest with multiple roots. Composition edges
(E_C) stay inside their graph; dependency edges (E_D) may cross graph schemas within a
Database, acyclic per Database; no cross-Database references.

**Write classes.** Δstructure · Δattributes · εactions — plus reads (queries, cursors,
watches). No state writes exist.

**Edge algebra.** AND, OR, k-of-n (quorum/weighted), GUARD (σ, τ, lag, deadline), INHIBIT,
XOR, MIRROR, WEIGHTED; monotone predicates attachable to edges and transitions.

**State models.** Per type, in schema. **Finalizing**: monotone forward chain, success/
failure terminal classes, participates in aggregation. **Endless**: no terminals, cycles
legal, motion only by actions/guards/timers; may feed guards, weighted progress and vector
reads. The **transition** is the central schema object: from→to, requirement rules,
actor classes {human, agent, system, timer, guard}, effects (spawn(instance_of),
select-branch, cancel-siblings, attribute-lock remap), timer bindings. A transition with
non-empty actor classes *is* an action type.

**Schema inventory (closed list).** ScalarType (built-in set) · EnumType · RecordType ·
Vector\<T\> · KeyType · AttributeDef · AttributeSet · StateModel · Transition · EdgeKind
(fixed registry) · NodeType · IndexDef · NamedRule/Policy · Graph namespace.

**Schema evolution.** Schema ops are journal transactions bumping **schema epochs**; the
compiler rebuilds masks incrementally; replay validates every fact against its epoch.
R13: kernel-enforced reference counting rejects breaking ops (occupied states, referenced
attributes/rules/indices, used enum values, populated key axes) — discipline:
**deprecate → drain → remove**. Additive changes are free with absence semantics
(defaults at read). Loosening applies immediately; tightening binds future writes only.
Deletion is logical forever. Migrations = resumable, idempotent transaction scripts
(epoch checkpoints), audited by the journal. `plan_schema_txn` dry-run returns per-op
accept/reject with live-reference paths and impact counts.

**Storage.** Structural SoA/CSR arrays (base) · immutable columnar parts per
(graph, attribute), cells sorted by (node_id, k) (base data layout) · zone maps mandatory,
per-type codec registry (delta, delta-of-delta, Gorilla, dict/RLE, bit-pack, zstd) ·
background size-tiered merges · secondary indices and compiled masks = derived views ·
journal = WAL duality: the only authority; parts rebuild transparently on CRC failure.

## 6. Connectivity & transport

**One binary, three sockets:** UDS (same-host, SCM_CREDENTIALS) · TCP data plane (mTLS,
TLS-at-origin, PROXY v2 tolerated) · gRPC admin (DDL, metrics, ops).

**By reach distance:** in-process = function calls · same host = UDS · in-cluster =
TCP+mTLS · cross-region/edge = TCP (QUIC post-1.0, ALPN reserved).

**Wire protocol (Postgres-v3 discipline):** `[u8 type][u32 len][payload]` framing ·
HELLO → PARAMS → [STARTTLS, when granted] → SCRAM-style AUTH handshake · capability negotiation
in-handshake (STARTTLS's place: SPEC-02 §12.25, §12.31) ·
credit-based flow control · pipelining (session = connection, frames in flight) ·
out-of-band cancellation via session secret · protocol-level keepalive · opaque resume
tokens integrated with epochs · cursor fetch payloads = Arrow IPC chunks.

**Deployment shape:** app → UDS → sidecar pooler (first-party component: identity
translation, churn absorption, credential mapping) → mTLS → L4 LB (dumb pipes, NLB /
Gateway API TLSRoute) → IcelatteDB. **Identity is phased** (see
`engineering/research/identity-auth-survey.md`): fixed kernel contract = subjects {user | agent |
service} × scope sets bound to Database/Graph/subtree, host-level pg_hba-style policy
table (listener × subject × source × tls-state → method); **v1** = SCRAM-SHA-256 +
client-cert (subject in CN, pg_ident-style map) + UDS peer-cred map + TLS
require/verify-ca/verify-full; **v1.x** = OIDC/LDAP federation at gateways with
pooler-issued short-lived DB tokens riding the SCRAM password field (Aurora pattern) +
MCP tool→scope binding; **v2** = SPIFFE/SPIRE workload identity on the pooler→DB hop +
cloud IAM federation. Host-level subjects (PG cluster-role precedent), DB/graph-level
grants; authn failures → security log, in-DB allow/deny → journal.

## 7. Domain neutrality

The DB ships primitives; domains name them. Sufficiency examples (all expressible, none
built-in): evidence-based closure (vector attrs + requirement rules) · approvals (actions
+ k-of-n) · decision inbox (enabled-action index + watches) · recurrence (spawn
transitions + timer) · claims/leases (action + timer-bound release) · review patterns ·
ETL lineage (E_D) · quality gates (requirements on transitions) · risk vetoes (INHIBIT) ·
compliance time-travel (epoch reads + audit).

## 8. Milestones

- **M1 — Graph core + storage + schema graph.** Structural arrays, snapshot/journal/
  manifest, columnar parts skeleton, schema compiler, CLI smoke test.
- **M2 — Semantics engine.** Full algebra, FSMs (finalizing/endless), worklist, timer
  wheel, validation R1–R13, dry-run API, determinism fuzz.
- **M3 — Working database core + full CLI + native wire listeners.** Kernel assembly
  behind the library-mode API (write path, recovery), full CLI in library mode, UDS + TCP
  listeners: framing, handshake, pipelining, cancel, keepalive, resume; concurrent
  subtree-locked writers + sequencer; socket-level protocol acceptance.
- **M4 — The client/server product, SDKs and gateways** (aligned 2026-12-12 into
  three strict sub-stages, §10):
  - **M4.1 — Client/server database, CLI, shell, Docker & second audit kit:** the
    gRPC admin plane, TLS-at-origin, PROXY v2, first-party pooler, Arrow bulk reads,
    `icelatte-client`, `icelatte init`, the full CLI as network client and embedded
    tool, streaming scripts, interactive shell, Docker server + client stack, and
    release-binary test evidence (`004-2026-12-12-second-audit-kit`).
  - **M4.2 — Second-audit operational fixes:** hot reload of `secrets.toml`,
    missing-secrets refusal, `--lag` vs `--deadline` docs/hints, uniform non-oracle
    `AUTH_FAILED` hint, demand-driven journal clock, derived guard/mirror `HISTORY`,
    and persisted shell evidence transcripts.
  - **M4.2.1 — Node addressing and its sentences (`DEC-70`, `DEC-71`; inserted
    between `M4.2` and `M4.3`):** the reference of a node in every frame and file, the
    names, the alias, the path and the context, the sentence grammar of the tool,
    `unique`, `none`, the indices of the first SDK and the select — `T-430.23`–`T-430.29`,
    so that no SDK is written against the identifier of today.
  - **M4.2.2 — The kit of the audit that gates the SDK (`DEC-73`):** `T-430.30`, built
    from the release that carries `M4.2.1`; the auditor reads it before `T-431` opens.
  - **M4.3 — SDKs and gateways (before M5):** Java/Kotlin SDK first, then MCP
    gateway, REST/WS gateway, SPA read views, and Rust, Python, Node.js, C++ SDKs.
    Executing M4.3 before M5 closes every `MCT-*` and JVM `WPT-8.3` test ID so M5's
    Supervisor gate (`T-505`) can close V1.0.0 whole.
- **M5 — Hardening & V1 Supervisor gate.** Scale/performance targets (`T-500`),
  compaction under load + soak/crash matrix (`T-501`), full audit & segment
  retention (`T-503`), index-module seam (`T-504`), optional in-process logs /
  fuzz campaign (`T-504.1`–`T-504.2`), and full Supervisor sign-off (`T-505`) →
  **V1.0.0** (includes server, CLI, first SDK and gateways).
  - **M5.1 — Search before 1.0.0 (`DEC-75` (3); `BL-25`):** the ranked full-text index
    (BM25) and vector similarity (ANN), built through the index-module seam of `T-504` —
    after it and before the gate (`T-505`), on the 0.9 line; tasks numbered when the
    stage opens; the cut of `v0.9.0` closes it.
- **M6 — Sharding and replication (planned, post-V1).** Replica sets per shard
  group; sibling segments for long vectors; graph / domain shards; horizontal,
  vertical and subtree-cut sharding. Opens only when scale targets demand it.
  Design: `engineering/SHARDING.md`.

## 9. Open questions

- **Q4 — CLOSED.** Containment hierarchy frozen (P6, §5): Host → Database → Graph schema
  (namespace) → forest → node. Cross-schema E_D allowed within a Database; acyclic per
  Database; no cross-Database references.
- **Q10 — CLOSED (2026-11-27).** v1 identity method set confirmed (per
  `engineering/research/identity-auth-survey.md` §4, SPEC-02 §4): SCRAM-SHA-256 (+ `scram_plus`
  channel binding on TLS) · client-cert (CN/SAN URI → subject map) · UDS peer-cred ·
  TLS require/verify-ca/verify-full · trust (library mode only). Host-level subjects
  (PG cluster-role precedent); policy table = host config, hot-reloadable, evaluated
  once per connection. Federation (OIDC/LDAP + pooler-issued short tokens) stays v1.x;
  SPIFFE/SPIRE + cloud IAM stays v2.
- **Q12 — CLOSED.** Product: **IcelatteDB** (codename `uvdb`). Organization: **Emergenta** — an independent
  research group (amended 2026-12-24: the site's `DEC-29`)
  (bare; "by Emergenta" endorsements). Assets registered 2026-11-26: emergenta.io/.dev
  (canonical .dev, .io alias), icelatte.io, GitHub `icelatte-io`. emergenta.com parked
  by reseller — later negotiation target.
  **Amended 2026-12-19 (`DEC-67`):** the product is renamed **IcelatteDB**; the former
  name is withdrawn wherever it was published.

## 10. Architecture Decision Log (Summary)

- **Write domain & state machines (2026-11-26):** evidence reduces to attributes +
  rules; write domain is strictly three classes; decisions ≡ actions (select-branch
  semantics); attribute locking (state↔set mapping); transition requirements as
  first-class rules; endless state models; vectors justified by wide-domain mission;
  sample-as-node only when samples require identity/states.
- **Grand Index storage layout (2026-11-26, D-10.1–D-10.8):** catalog→namespace→node-table
  model; attribute-major columnar parts + codecs + zone maps + closed kernel set; Arrow
  payloads; pluggable index-module seam (ANN and BM25 in the 1.0.0 scope by `DEC-72`, on the 0.9 line); no query planner.
- **Composed writes (2026-11-26):** subtree-locked writers + single sequencer; node-local
  validation; confluence guarantees.
- **Event taxonomy (2026-11-26):** commands / derivations / watches; single emission point.
- **Schema inventory (2026-11-26):** closed schema inventory; JSON = string + records;
  Transition/ActionType unified; IndexDef in schema; KeyType dense default.
- **Schema evolution (2026-11-26, D-4.1–D-4.7):** schema transactions + epochs; R13
  kernel-enforced guarded evolution; absence semantics; loosen/tighten asymmetry; dry-run
  impact API; resumable migration scripts; logical deletion only.
- **Transport (2026-11-26):** three sockets; Postgres-v3 framing; TLS-at-origin; PROXY v2;
  pooler = first-party identity gateway.
- **Execution model (2026-11-27):** dedicated OS thread pools in all kernel crates
  (sequencer, workers, merge pool) — no async runtime in core/engine/storage/tx. One
  process: the Host owns its listeners; there is no edge↔kernel IPC hop (required by v1
  auth — UDS peer-cred and TLS-at-origin identify the client only when the DB process
  terminates the connection — and by P12: gateways are protocol clients, no second path
  into the core). Session tasks submit commands to the synchronous kernel via bounded
  queues at the sequencing point; gateways/pooler stay external protocol clients. Pool
  sizes and budgets live in SPEC-02 §10 configuration (profiles + autodetect).
- **Pre-implementation decisions (2026-11-27):** wire runtime = tokio, confined to
  `icelatte-wire`/`icelatte-admin` (SPEC-02 §12.8; amended 2026-12-01 — data-plane listener
  session tasks are threads until SPEC-02 §12.24's trigger); global allocator = mimalloc
  default, build-feature-selectable, tunables in §10 config (SPEC-02 §12.9); journal I/O
  = buffered writes + `fdatasync` (default) at the group-commit boundary, `O_DIRECT`
  deferred behind an M5 evidence gate (SPEC-03 §9.8); Q10 closed — see §9.
- **Core-first build sequence (2026-11-28):** the database core is assembled, verified,
  and stabilized before wiring external surfaces. **M3** covers kernel assembly behind the
  library-mode API, full CLI, native listeners (UDS/TCP), and socket-level protocol
  acceptance; **M4** covers external protocol surfaces (P12). Rationale: library mode is a
  first-class reach distance (SPEC-02 §1, WPT-1.1), proving command semantics end-to-end
  over the durable journal before exposing network surfaces.
- **Client/server product scope (2026-12-08):** the standalone database server, default
  Host bootstrap (`icelatte init`), connection string (`DEC-43`), client library
  (`icelatte-client`), full network + embedded CLI (`icelatte-cli`), streaming scripts,
  interactive shell, operator wire frames (`DEC-44`/`DEC-45`), and container distribution
  are completed and externally audited before SDK implementation begins. Eight decisions
  accepted: D1 connection string (URL and `key=value`, password prohibited on CLI); D2
  `icelatte-client` crate; D3 dual-mode CLI (embedded + network client); D4 V1 query
  surface stays on closed-kernel cursors (declarative query language parked in `BACKLOG.md`
  BL-06); D5 `icelatte init` Host bootstrap generator; D6 interactive shell; D7 additive
  operator control frames (`status`, `checkpoint`, `advance-time`, `reindex`, database
  lifecycle); D8 complete wire reply fields.
- **Milestone sequence alignment & numbering law (2026-12-12):** milestone and task
  numbers encode a strict 1-to-1 execution sequence (AGENTS rule 16) — never non-monotonic
  labels. **`M7` is removed**; M4 is structured in strict order as **`M4.1`** (client/server
  core, CLI, shell, Docker, second audit — complete), **`M4.2`** (second-audit operational
  fixes `T-421`–`T-426`), **`M4.2.1`** (node addressing, the indices and the select,
  `T-430.23`–`T-430.29` — `DEC-70`, `DEC-71`), **`M4.2.2`** (the kit of the audit that gates
  the SDK, `T-430.30` — `DEC-73`), and **`M4.3`** (SDKs & gateways `T-431`–`T-439`, starting with
  Java/Kotlin before M5 so `MCT-*` and JVM `WPT-8.3` close before the V1 gate), followed by
  **M5** (hardening & V1.0.0 Supervisor gate, `T-500 → T-505`) and **M6** (sharding &
  replication, post-V1). Inserted steps use dot sub-numbering (`M4.2`, `T-421.1`).
- **Structured logging (2026-11-28):** structured `tracing` events, JSON Lines by default,
  channel per concern, a `security` audit channel with an `info` floor that global log
  levels cannot silence, and a strict no-secrets rule (ARCHITECTURE §12.1; modeled on
  PostgreSQL 16 `jsonlog` + pgAudit, CockroachDB, and ClickHouse). `observability.log_level`
  is the single level knob.
- **Sharding architecture (2026-11-28):** design plan for post-V1 M6 (`engineering/SHARDING.md`);
  v1 remains single-shard. Shards are cuts in the composition forest; long vectors split
  into sibling nodes of the same type (never a second key axis); horizontal sharding =
  sibling segments, vertical = co-keyed attribute groups, domain = graph-to-shard
  placement. Phased as M6.0–M6.5; only readiness seams (§6) apply in M1–M5.
- **Host database registry (2026-11-29, SQ-07):** v1 is multi-Database (P6). A Host
  directory holds one database directory per key plus `databases.toml` (monotonic
  `database_id`, never reissued), and the kernel holds an exclusive single-writer lock
  (`<db_dir>/LOCK`) per database (ARCHITECTURE §4).
- **Frozen invariants:** timer-only time · timer wheel owns deadlines/lags · domain terms
  are labels, not entities · business layer owns ergonomics.
- **Naming & assets (2026-11-26; amended 2026-12-24):** organization **Emergenta** — an
  independent research group, not a company (the site's `DEC-29`) —, product **IcelatteDB**; domains
  `emergenta.dev` (canonical) / `emergenta.io` (alias) / `icelatte.io`; GitHub
  `icelatte-io`; containment hierarchy Host → Database → Graph schema → forest → node
  (Q4); phased identity model v1/v1.x/v2 (Q10).
- **Canonical model reference (2026-11-28):** `engineering/MODEL.md` is the unified non-normative
  reading of the constitution, architecture, and specifications (every statement labelled
  stated `[S]`, derived `[D]`, or open `[O]`). Specifications take precedence on any
  conflict; undefined concepts must be formalized via a Decision entry rather than
  inferred from identifiers.
- **Wire registries and session model (2026-12-01, SQ-32, SQ-64, SQ-65):** wire tags,
  codes and the inline value codec are specified in SPEC-02 §12.22 with a golden test;
  journal byte layouts are code-owned with golden tests. Control tags are pinned with
  reserved ranges at `0x0100+`; `RESUME` sits between `PARAMS` and `AUTH` (§12.23).
  Data-plane listener session tasks run on OS threads until SPEC-02 §12.24's session
  target or QUIC trigger applies (amending §12.8).
  QUIC requires a runtime — the model is host configuration (§12.24, amending §12.8).
- **Repository presentation and documentation delivery (2026-12-13, T-420):** the public
  repository is the product's first presentation. `README.md` is the customer's landing
  page; `docs/` is the published product documentation and the single source of truth
  per product version — Markdown with a front matter, a manifest, examples embedded
  verbatim and three reference pages generated from the code; `engineering/` holds the
  contract, the design documents, the research reports and the ledgers, and is never
  published. A gate in CI refuses internal vocabulary, a link into `engineering/` or a
  pronoun in what is published; every release attaches a reproducible documentation
  bundle for the documentation site, which is a separate repository and a consumer of
  it (`engineering/docs-delivery.md`). The community health files and `DEVELOPMENT.md`
  at the root are the public doors to the engineering documentation. The survey it rests
  on is `engineering/research/readme-and-docs-survey.md`.
- **Second-audit V1 scope alignment and DEC-57..59 (2026-12-13):** approved `DEC-57`
  (`SQ-85`, demand-driven `ADVANCE_TIME` keeping existing record format), `DEC-58`
  (`SQ-86`, derived transitions in `HISTORY` via `HistoryIndex` seam + pre-decode filtering
  + `advance-time` guard reporting; 1M+ adaptive history index research in `M5` `T-500.1`),
  and `DEC-59` (IANA User Port registration for `icelatte` / `24042/tcp` per
  `engineering/IANA-PORT-REGISTRATION.md`; client default port deferred to v1.x `BL-12`).
  Extended `M4.2` (`T-420`–`T-430`) with interactive shell UX + shared TTY renderer
  (`T-427`), verbose schema planner + `--explain` + non-blocking Schema Advisor (`T-428`),
  Stage 1 declarative idempotent schema compiler (`T-429`), and host service installer +
  one-line bootstrap (`T-430`), plus `M5` V1 release packaging (`T-504.3`, closing `BL-07`).
  Deferred to v1.x (`BL-08`–`BL-12`): standalone TUI shell product, Stage 2 kernel schema
  spec ledger, core DB-managed node aliases (external atomic `alias <-> NodeId` map with
  zero node-model mutation), native OS/crates/Alpine packaging, and client default port.
  `T-421` landed the same day as `DEC-60` (`SPEC-02 §12.61`): a serving Host reads its
  secrets file and identity map again when they change — a replacement that does not
  load changes nothing, and `ReloadPolicyTable` reads the three auth files all-or-nothing.
  `DEC-61` (`SPEC-02 §12.62`, `T-422`): a missing secrets file is refused by name, and
  `AUTH_FAILED` carries one uniform hint. `DEC-62` (`SPEC-01 §19`, SQ-88, `T-429`): a
  declarative spec is the schema file's grammar read as desired state — semantic equality on
  the declared fields, omission removes nothing, reconciling compiles the registry's own ops;
  other spec formats and a prune are post-V1 (`BL-13`). `T-430` closed `M4.2` the same day:
  the Host as a systemd service (`icelatte service`), the `install.sh` bootstrap, and no
  port defaulted before the IANA assignment (`DEC-59`). `DEC-63` (`engineering/INSTALLATION.md`
  §5.4, SQ-90, owner's decision): the system unit carries no `ConfigurationDirectory=` — the
  running Host never writes `/etc/icelatte`.
  `DEC-64` (2026-12-16, `T-430.1`–`T-430.4`; agreed with the architect of `icelatte.io` and
  approved by the owner — the documentation the site needs): the release archive
  `icelatte-<tag>-<target triple>.tar.gz` with its `.sha256`; six fence tags (`sh`, `text`,
  `toml`, `json`, `icelatte-schema`, `icelatte-script`) and five rules of the gate; change notices
  as the site schemes them, `since` resolved by the builder and `features` derived into the packed
  manifest; the keyword lists generated from the tool's own tables; `llms.txt` and `llms-full.txt`
  in every bundle; the site's addresses as it serves them; classes of system and no competitor in
  the   documentation; the diagrams made by the site from a text source and specified here;
  `v0.1.0-alpha.2` is cut after the third audit approves and before the first SDK.
  `DEC-65` (2026-12-17, `T-430.5`–`T-430.6`; `SQ-91`; the owner approved every
  recommendation of `engineering/research/distribution-survey.md` §7.3 — IcelatteDB
  obtained without a toolchain): the binaries live on GitHub Releases, with one
  `SHA256SUMS` per release beside the per-asset digest; while no stable release exists
  an alpha is published without the pre-release flag, so *latest* is the newest cut, and
  pre-releases are flagged from `1.0.0` on; the landing command names no version — the
  release's own `install.sh` carries it and `--version <v>` pins — which amends
  `DEC-64`'s convention that the command names its version, on the pages of `main`
  only; a release per tag and an `edge` image per push to `main`; GHCR
  (`ghcr.io/icelatte-io/icelatte`) is the source of truth of the image and Docker
  Hub (`icelattedb/icelatte`, from the Docker ID `icelattedb`) its mirror by digest;
  Alpine is the image's base, with a `-dev` variant and no Debian one; the platforms
  in order are AMD64 Linux, ARM64 Linux, then macOS and Windows when their decisions
  are taken; `v0.1.0-alpha.2` is cut before the third audit and `v0.1.0-alpha.3`
  after its fixes — which amends `DEC-64`'s date of the cut; the libc of the stable
  build stays open until a musl build is measured against a glibc one. `BL-07` and
  `BL-11` are narrowed accordingly.
  `DEC-66` (2026-12-17, the owner's decision at the cut of `v0.1.0-alpha.2`;
  amends `DEC-65`'s items 2 and 3): before `1.0.0` every release is published
  with the pre-release label and nothing is published under `latest` — the
  documentation's install command names the version (the release's own
  `install.sh`, which carries it), the image carries its version as its tag on
  both registries, and the Compose file for users requires the version;
  `latest` arrives with the first stable release. At a cut the README and the
  Installation page name the version being cut (`engineering/VERSIONING.md`
  §6 step 2). The release page carries a description written for customers;
   the changelog stays the complete record (`ED-113`).
   `DEC-67` (2026-12-19, the owner's decision; amends Q12, the brand assets of §1, and
   the names of `DEC-59` and `DEC-65`): the product is renamed **IcelatteDB**, and the
   former name is withdrawn wherever it was published. The reason: an earlier project
   of the same category holds the former name on GitHub, on PyPI and at its own
   domain, and a package of this product published under that name drew the other
   project's users. The owner removed the former GitHub organization — its repository,
   releases and packages — and the former Docker Hub repository; the two releases
   of the former name went with it. The first release under the new name is
   `0.1.0-alpha.2` again — the version the owner had cut, as a pre-release — cut
   from the renamed tree; `v0.1.0-alpha.1` is put back on the rewritten history as
   a tag, with no release page, so that the release law counts from it. The name is
   one word in prose, `IcelatteDB`: its letters are the former name's, in another
   order, and one more. The forms
   are the implementation's (AGENTS rule 14): the command `icelatte`, the tools
   `icelatte-cli` and `icelatte-admin`, the pooler `icelatte-pooler`; the crates
   `icelatte` and `icelatte-*`; the variables `ICELATTE_*`; the address scheme
   `icelatte://`; the system layout `/etc/icelatte`, `/var/lib/icelatte`, `/run/icelatte`
   and the service user `icelatte`; the documentation's fence tags `icelatte-schema`
   and `icelatte-script`; the archive `icelatte-<tag>-<target triple>.tar.gz`; the
   organization `icelatte-io` on GitHub — the bare login is another's — the repository
   `icelatte-io/icelatte`, the image `ghcr.io/icelatte-io/icelatte`; the site
   `icelatte.io`. The namespace of the mirror on Docker Hub is the owner's next
   step: a Docker ID takes letters and digits only, so neither `icelatte-io` (its
   hyphen) nor `icelatte` (another's since 2019) is one; `icelattedb` is free and
   is the owner's preference (the image `icelattedb/icelatte`: the repository
   `icelatte` under it, so the image's last name is `icelatte` on both registries).
   The IANA application of `DEC-59` names
   `icelatte` over `24042/tcp`. The codename
   `uvdb` and the organization are unchanged. The history was rewritten under
   the same rules, on the owner's word (2026-12-19): no commit message, no tag,
   no path and no file names the former name. The rename is `T-430.10` — before
   `M4.3` and before the third audit. Open, the owner's
   (`ED-133`, `ED-134`): a search of the trademark registers for the new name, and the
   former domain, which is not redirected to the new one.
   `DEC-68` (2026-12-20, the owner's direction; the third external audit's two reports —
   the end-user audit `AUDIT-REPORT.md`, F1–F7, and its human gate
   `HUMAN-GATE-REPORT-2026-12-20.md`, H1–H4 — read the day each was sealed, every finding
   verified against the tree): every finding is fixed in `0.1.0-alpha.3`, the next
   pre-release, before the SDK stage opens. The gate's questions are so answered: `schema
   plan` is width-aware before the SDK, through a designed presentation layer and not a
   patch of the width — researched first (`engineering/research/terminal-presentation-survey.md`)
   and designed (`engineering/TERMINAL-PRESENTATION.md`, proposed until the task that
   builds it is reviewed); the shell's history, its help and its refusals are fixed before
   the SDK, from the same design. Scheduled as `T-430.13`–`T-430.22`; the cut of
   `v0.1.0-alpha.3` follows them. Of the same day, before: `T-430.11` (the site's letters
   `07` and `08` answered; the ruling on the decision records) and `T-430.12` (the one
   refusal that wrote nothing, `ED-140`, journaled). Open, the owner's: `SQ-92` — whether
   `HISTORY` and `BLOCKERS` of a node that is not there are `NOT_FOUND`.
   Decided the same day as `DEC-69`.
   `DEC-69` (2026-12-20, the owner's decision on `SQ-92`; the entry is SPEC-02 §12.63):
   `HISTORY` and `BLOCKERS` of a node that does not exist answer `NOT_FOUND`, naming the
   node, as `NODE_READ` does — one rule for every read that names a node. A clarification
   of §8: no tag moves, no code is added. `T-430.16` implements it.
   `DEC-70` (2026-12-20, the owner's decisions on the proposal of node addressing —
   `BL-21`, `SQ-93`–`SQ-97`; analysed in `engineering/NODE-ADDRESSING.md`, researched in
   `engineering/research/node-identity-survey.md` and
   `engineering/research/command-grammar-survey.md`; before the SDK stage, so that no SDK
   is rewritten). (1) *The reference.* A node is identified by a 128-bit UUID in version
   4's layout — random, drawn by the kernel from the operating system's secure source
   through an option and suppliable by the caller in `CREATE_NODE`; 16 bytes on the wire
   and in the files, the text form of RFC 9562; the dense 32-bit slot stays inside the
   kernel and the files, carried by no frame; unique in the database by the contract and
   across every host in practice, so no allocator is designed before `M6` (`SQ-51`
   loses its dependence on the identifier); an entry on `SPEC-03` §1 D4 says that a
   reference — the caller's or the kernel's — is a journaled fact field. (2) *The
   name.* The key grammar of `SPEC-01` §2, unique among the children of one parent,
   renamable by `rename node`; a rename re-addresses the paths of the subtree and no
   stored value. (3) *The alias and the path — the address book.* An alias (at most one
   to a node, movable by `alias`) lives in a lookup table of references alone; an alias
   and a path are resolved to a reference at the boundary of every command and stored
   nowhere — a grant, a `node_ref` cell, an edge and a cursor's scope hold the reference;
   so `grant … on @alias` is accepted, and moving the alias afterwards moves no right.
   A path is derived from names, `/graph/root/…/name`. (4) *The session context* holds
   the base of relative paths — its key `root`, the database's root when unset — and the
   session's other values; `context` shows it, `context <key> <value>` sets one and
   `context <key>` shows one (`DEC-71`); the prompt shows it; nothing stored or
   checked depends on it; a script sets it by the same command, on a line of its own.
   (5) *The sentence.* The commands read as sentences: a verb and its noun; every slot
   introduced by a required word (`of type`, `under`, `in graph`, `with alias`, `set`);
   no optional words; a fixed order with `set` last; the comma the one separator; a value
   one token; an address by its first character — `@` an alias, `/` a path — or by its
   shape, a UUID (amended the same day: no sign before a reference). The hyphenated verbs and the flags retire; the DEC of `SPEC-02` §12.16 that
   pins today's verb set is superseded by the entry `T-430.23` writes. (6) *Vectors in
   the sentence*: `set <vector> for keys ( … ) values ( … )` at creation, and `append
   rows|cells to <address>` after it. (7) *Unique values*: `unique` on `AttributeDef` —
   `none | parent | graph` for a scalar, `none | node | shared_key` for a vector —
   enforced through derived views, refused `ALREADY_EXISTS` naming the holder; adding it
   to an attribute with duplicates is a tightening and refuses. (8) *Before `M4.3`*: all
   of it; scheduled as `M4.2.1`, `T-430.23`–`T-430.27`. (9) *A node that others
   reference* is not deleted — the contract's `HAS_DEPENDENTS` — and the refusal names
   the holders and the way out: `set node <address> <attr> none` clears a reference (`ED-41`
   brought forward in part); no dangling value; an explicit setting-to-none on the delete
   is left for later. (10) *`vector<node_ref>`* is not offered in v1; references between
   nodes are researched before the contract is amended (`T-430.23`). (11) *A reference in
   output*: its path and alias beside it on a terminal; alone in a pipe and in JSON
   Lines. **Amended later the same day (the owner):** the first SDK begins when at least 80 per
   cent of the features exist, and node addressing, the indices (`engineering/INDICES.md`)
   and the select (`engineering/QUERYING.md`) are of that 80 per cent — scheduled before
   `M4.3` on the owner's word; the cut after the third audit's fixes is `0.1.0-alpha.3`.
   **Written into the contract 2026-12-22 (`T-430.23`):** every point above is an entry —
   SPEC-01 §19 DEC-70, SPEC-02 §12.64–§12.68, SPEC-03 §9.17, SPEC-04 §9 (9) — with its
   test rows. The survey *References between nodes*
   (`engineering/research/node-references-survey.md`) closes (10)'s research; what it
   leaves open is `BL-26` (`SQ-102`–`SQ-104`). Three readings the contract now states and
   the owner is told of: the journal's records name a node by its reference, the slot
   staying in the dense structures alone; a creation that gives no name is named `n` and
   the reference's 32 hexadecimal digits; a request names a node by a handle — a reference
   or an address — and a reply by the reference, from protocol 2.0.
   `DEC-71` (2026-12-20, the owner's decisions on the questions put with `DEC-70`'s
   amendments): (1) *The context command* follows the rule of every setting of the
   session — `context` shows the whole, `context <key> <value>` sets one, `context <key>`
   shows one; the base of relative paths is the value `root`. (2) *The select sentence*
   is adopted as a first edition (`engineering/QUERYING.md` §1) — a scope, the conditions
   in their written order, order, limit, the fields shown, `explain`; with pagination:
   `offset <m>` and `with ties`, which needs `order by`. (3) *A checkpoint may carry a
   view* — an index that grows with the data is not rebuilt from the whole journal at
   every open (`ED-32` answered). (4) *Scheduled*: the indices of the first SDK — the
   value, the ordered, the name and the trigram — as `T-430.28`, and the select with its
   wire as `T-430.29`, after `T-430.27` (the unique values and `none`) and before
   `M4.3`. Open, for the owner's confirmation: the unit of work of the SDK
   (`QUERYING.md` §2.1 — fetch, change, commit; `@Transactional` as an integration) and
   the exact set of the first SDK's indices — **confirmed by `DEC-75`.**
   `DEC-72` (2026-12-20, the owner's decisions on the SDK, on text search, and on the
   site's letter `10`): (1) *The first SDK targets the Spring framework* — the owner's
   words: "this is actually the target framework to work with": a starter, `@Transactional`,
   a transaction manager over the wire's transaction, repositories per graph and subgraph;
   the unit of work of `engineering/QUERYING.md` §2.1 is adopted — fetch, change, commit —
   with the Spring integration first-class and not optional; the prototype of a query
   offered through Spring's repository abstractions; the core client stays usable without
   Spring. (2) *`on conflict`* — instructions for a commit that meets a conflict — is
   deferred to the next alpha (`BL-24`); the first edition reports the conflict. (3) *A
   ranked full-text index is of the 1.0.0 scope*: the non-goal "no ANN/BM25 in core v1" is
   amended (§4) — *v1* is the 1.0.0 scope; BM25 enters it through the index-module seam,
   after the first SDK and before the gate, in a slot the owner names (`BL-25`); ANN
   stays deferred until the owner says otherwise. (4) *The site's letter `10`*: the ruling
   is the site's second way — a bundle of `main` kept where a site can take it
   (`.local-research/site-architect/11-…md`, never tracked); the address is the owner's
   word (`SQ-101`): A, an orphan branch `docs-next` (needs `contents: write` for the
   documentation job) — recommended; B, the artifact of the run through the API by the
   receiver's read token. Scheduled as `T-430.12.1`, first of the queue.
   **Amended 2026-12-21 (the owner):** the address is A — the orphan branch `docs-next`;
   the documentation job writes the repository's contents for that alone. *Vector
   similarity (ANN) is of the 1.0.0 scope as well*: "V1.0.0 — real commercial usage and
   first LTS! Vector search is one of the important features! It might be on V0.9.0 or
   something similar! But exactly before V1.0.0!" — the non-goal of §4 is amended
   accordingly (`BL-25`); the slot is named when the search milestone opens.
    `DEC-73` (2026-12-21, the owner's direction on the queue): the audit is the last task
    before the SDK stage and its gate. `T-430.22` — the kit of the release with the
    evidence the third audit asked for next (F5), scheduled behind the audit's fixes — is
    moved behind every task scheduled before `M4.3`: it is `T-430.30`, the one task of
    `M4.2.2`, inserted between `M4.2.1` and `M4.3`, built from the release that carries
    `M4.2.1` and read by the auditor before `T-431` opens; what was built since the third
    audit takes its place in its sets. `T-430.23` follows `T-430.21` directly. The cut of
    `v0.1.0-alpha.3` stays the owner's word and holds nothing back.
   `DEC-74` (2026-12-24, the owner's decision on `SQ-105` — how a client reads a node's
   path and alias by reference): the name and the path are enough, and the name is part
   of the path. (1) *The path is `NODE_READ`'s*: its ACK carries the node's path, and the
   name is the path's last segment. (2) *The alias is read by a command of its own* —
   `ALIAS_OF {node}`, answered with the node's alias or none — and is stored nowhere
   but the address book. (3) *A terminal of the tool* reads the two for the nodes an
   answer shows, in either mode. The contract: `SPEC-02` §12 (entry 69);
   implementation `T-430.25.2`.
   `DEC-77` (2026-12-25, the owner's decision): a node's reference is the kernel's alone
   to draw. No surface takes a reference for a new node — the sentence has no `with
   reference`, `CREATE_NODE` carries no `0x01C1` and refuses it by name, the library's
   command has no reference field, and no test-only field stays behind; a draw that would
   repeat a held reference is drawn again; the generator is the tested thing (SGT-3.5).
   Supersedes `DEC-70` (1)'s "or supplied by the caller". Implementation `T-430.26.1`.
   `DEC-76` (2026-12-24, a minor decision of the implementation under `DEC-75`):
   `reconcile schema <spec> [with apply] [with explain] [in compact | verbose]` takes the
   two slots of a plan, as the flags it retires did; the frames do not change. Two
   questions on §12.67 stay for the owner — `SQ-106` (the published reserved list is not
   the table's introducers alone; the implementation reserves the table's) and `SQ-107`
   (`in state <state> {, <state>}` against a selector that carries one state).
   `DEC-75` (2026-12-24, the owner's directions on the open confirmations and the
   queue: "go ahead" — the minor decisions are the implementation's, the major are
   deferred to the end of the batch and reported). (1) *The unit of work of the first
   SDK* — fetch, change, commit; `@Transactional` as a first-class integration
   (`engineering/QUERYING.md` §2.1, adopted by `DEC-72` (1)) — is confirmed.
   (2) *The set of the first SDK's indices* is confirmed as `engineering/INDICES.md` §5:
   the contracted four, the value, the ordered, the name and the trigram index
   (`T-430.28`); the compound after the first SDK. (3) *The slot of search before
   1.0.0* (`BL-25`: the ranked full-text index and vector similarity) is named: the stage
   **`M5.1`**, after `T-504` (the index-module seam) and before `T-505` (the gate) — on
   the 0.9 line, exactly before 1.0.0; its tasks are numbered when the stage opens, and
   the cut of `v0.9.0` closes it. (4) *The cut of `v0.1.0-alpha.3`* is placed between
   `T-430.29` and `T-430.30`, on the owner's word of this day.

## 11. Glossary

- **U / V** — composition forest axis / dependency DAG axis (UVFlow heritage).
- **Host** — the running instance: listeners, auth policy, subject domain (PG cluster analogy).
- **Database** — isolated storage domain inside a Host: own catalog, journal, node-id space.
- **Catalog** — the meta-schema graph of a Database: types, models, transitions, rules.
- **Graph schema** — a named graph inside a Database; the namespace (Department).
- **Subject** — authenticated principal (user | agent | service) carrying a scope set.
- **Policy table** — host-level ordered auth rules: (listener, subject, source, tls-state)
  → method + scopes (the pg_hba pattern).
- **Command** — outer event; the only non-derivable input (Δstructure, Δattribute, εaction).
- **Derivation** — inner event computed by the engine; replayable, correctness-irrelevant.
- **Watch** — epoch-ordered, resumable egress stream from the journal append point.
- **Transition / action** — schema-defined state motion; with actor classes = invokable action.
- **Requirement rule** — named monotone predicate gating a transition.
- **Attribute lock** — state↔attribute-set writability mapping.
- **KeyType** — named axis definition (dense/sparse, ordinal/temporal) for vector attributes.
- **Part** — immutable columnar unit of attribute data; merged in background.
- **Epoch** — per-node change counter / global snapshot marker; **schema epoch** — schema
  version stamped by journaled schema transactions.
- **Absence semantics** — pre-change cells read added fields as absent; defaults at read.
- **Kernel / shell** — unbypassable in-core checks (scopes R11, evolution R13) vs volatile
  gateway policy.
- **Finalizing / endless** — state-model classes with / without terminal states.
- **Grand Index** — DB-as-index: forest axis + (node,k)-ordered columns + derived indices.
- **Sequencer** — the single journal total-order point above concurrent subtree writers.
