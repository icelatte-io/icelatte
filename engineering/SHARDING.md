# Sharding and Replication — Design Study and Plan

> **Status:** Research & Design Plan (2026-11-28). Excluded from v1 scope (MANIFEST §4:
> single-shard, no distributed multi-master). Target milestone: **M6** (post-V1, triggered
> by scale requirements in `SQ-43`). Supporting material: the research survey
> `engineering/research/sharding-survey.md` and `engineering/MODEL.md`.
>
> **Note on references:** General sharding definitions (§2a) reference standard distributed
> database literature and Wikipedia ("Shard (database architecture)"). Per-system matrix
> entries (§2) reflect published designs of those systems and should be re-verified against
> current upstream documentation before M6 implementation begins.

## 1. The proposals, restated

1. **Graph / subgraph distribution.** A graph, or a subgraph, lives on its own replica
   set (shard).
2. **Automatic splitting of long vectors.** A node whose vectors grow too long gets a
   **sibling node of the same type** holding the next part of the vectors.
3. **Horizontal sharding** = many sibling nodes (each a graph with one element) placed on
   one shard (they act like pages) or on several (classic horizontal sharding).
4. **Vertical sharding** = several node types sharing the primary key, placed on several
   shards; each node is a group of fields.
5. **Domain sharding** = different graphs of one forest on different shards: an OLTP
   graph with scalar attributes, and an OLAP graph holding the same attributes as long
   vectors — one database, split by domain.

## 2. How modern databases shard

| System | Unit of sharding | Split | Merge | Routing | Cross-shard | Relevance to IcelatteDB |
|---|---|---|---|---|---|---|
| Google Spanner | *directories*; split into *fragments* by size; "movedir" moves fragments between groups | automatic | no | hierarchical: directories may be children (interleaved tables) | 2PC + TrueTime | The closest prior art for "subtree shard": hierarchy in metadata, co-location by ancestry |
| Bigtable / HBase | tablets = key ranges | automatic by size | adjacent ranges | META table, 2 levels | client-driven | Recursive splitting, flat metadata |
| CockroachDB | ranges = key ranges, one Raft group each | automatic | adjacent | meta1 → meta2 → data | distributed txn | Merge only by key adjacency — meaningless for ancestry |
| MongoDB | chunks (ranges of the shard key) per collection | automatic (balancer) | yes | config servers | no multi-doc txn across shards originally | Hash or range key; **zone sharding** = placement by domain / data residency |
| Vitess (to be re-verified against its documentation) | keyspaces ⊃ shards ⊃ vtables (a table corresponds to a node type) | resharding workflow | yes | VSchema + vindexes | **vertical sharding** = moving tables to another keyspace/shard | The one common system that uses "vertical sharding" for **whole tables**, not columns |
| PostgreSQL Citus | shards = hash buckets per distributed table; reference tables replicated everywhere | manual / rebalancer | — | router + workers | 2PC | Co-located vs reference tables; **columnar** for OLAP |
| TimescaleDB | chunks = **time ranges of a hypertable** (a chunk is a plain table) | automatic policy | yes | constraint exclusion | none | A "chunk" corresponds to a sibling segment: one logical series, many physical pieces |
| Apache Kafka | partitions per topic; replicas per partition | only by adding partitions (changes key mapping) | — | metadata (KRaft) | — | A partition is a log; a topic is a logical sequence. Append goes to the partition, not the topic |
| YugabyteDB / TiDB | tablets / regions | automatic | adjacent | hierarchical meta | distributed txn | Placement rules by table / region (domain placement) |
| Neo4j Fabric | **graphs** assigned to shards / DBs, each with its own replica set | no | no | user-managed composition | none (client-side federation) | Direct prior art for "graph-level shard": domain sharding only, no subtree splitting |
| FoundationDB | shards of a sorted key range, moved continuously | automatic | adjacent | a resolver chain | txn | Determinism as the correctness argument; shards verified by replay |

### 2a. Definitions and cautions (Wikipedia)

- A **shard is a horizontal partition** of data, held on a separate server instance.
  Horizontal partitioning keeps rows apart *within one instance*; sharding spreads the
  partitions *across instances* — a shared-nothing architecture whose goal is to minimize
  cross-shard access.
- **Some data is present in every shard** (supporting data such as dimension tables);
  other data lives in exactly one shard, which is the single source for its subset. How
  the replicated data stays synchronized is called "a complex architectural choice",
  from read-only and batched to dynamically replicated.
- Sharding "by some real-world segmentation of the data" lets shard membership be inferred
  easily — the article's own example is domain-based.
- In practice sharding is complex; the stated desire is to support it **automatically**,
  including identifying what should be sharded.
- Listed costs: harder schema changes in a sharded environment, coordinated backups,
  fail-over servers holding copies, and one shard's failure affecting the whole dataset.
- Research on cross-shard atomicity (Cerberus, VLDB 2021) braids consensus across shards so
  a transaction can touch several partitions without a global lock.
- Further implementations listed there: ClickHouse, Couchbase, Elasticsearch, Oracle
  Sharding (12c Release 2), MySQL Cluster and Fabric, ScyllaDB (per-core sharding inside a
  server as well as across nodes), ShardingSphere, Spanner "across multiple Paxos state
  machines".

**Architectural alignment.** The catalog and grants are the article's "data present in
every shard": they are database-wide records that every shard group journals (§5.3 rule 3).
Its "real-world segmentation" corresponds to domain sharding. Its call for automatic sharding
corresponds to sibling segments. And its first listed cost — schema changes — is why a schema
transaction must reach every shard group as one unit.

### 2b. Summary of the prior art

Everyone splits a *sorted key range* recursively and merges
*adjacent* ranges. Hierarchy is used for co-location (Spanner) or routing (CockroachDB),
not for merge. Graph databases place whole graphs and stop there. Nobody merges by
ancestry. And "vertical sharding" in the literature means moving a *table* — which in the
IcelatteDB model is a node type — not splitting columns.

## 3. Analysis, proposal by proposal

### 3.1 Graph / subgraph shards — agreed, with one model

A shard should be **a cut in the composition forest**: the set of nodes below a cut node.
A whole graph is the cut above its root. One mechanism, two policies (placement at graph
creation vs measured heat). The unification is the research survey's
(`engineering/research/sharding-survey.md` §4.1), and it fits the model: composition is a forest
(`engineering/MODEL.md` §2) and every node has exactly one parent.

**The rule that makes it safe (phase 1):** cut only where no dependency edge crosses.
A shard is then *self-contained*: every action, derivation and watch of its nodes is
computed inside it. Cuts that sever dependency edges are a later phase (§5.3).

### 3.2 Long vectors → sibling segments — agreed

The contract forbids a second key axis ("composition of data = a new node type, never a
second axis", SPEC-01 §18.1), so a vector can never be split inside a node. A sibling
node of the same type **is** the split: a logical sequence becomes a chain of segment
nodes sharing one KeyType. TimescaleDB chunks and Kafka partitions are the same shape.
And the `shared_key` cursor (MODEL §5) is already the read primitive for it: nodes that
share a key, aligned on `k`.

What must still be decided (SQ-44, SQ-45): how a chain names its order (an explicit
sequence attribute, not creation order — re-run instances would break that), where an
append goes (the chain's tail), who creates the next segment (the kernel, as an
engine-authored vertex — the spawn-effect pattern already exists and is journaled), and
the size policy (a config value, never a literal).

### 3.3 Horizontal sharding — agreed

Sibling segments on one shard behave like pages: smaller parts, cheaper merges,
independent checkpoints. On several shards they are horizontal sharding: the unit is
the segment node, the shard key is the node's placement. The key stays *per node*, so no
re-hashing is ever needed — rebalancing moves whole segments.

### 3.4 Vertical sharding — agreed, with a correction of scale

In the IcelatteDB model an attribute's cells are already stored apart from every other attribute
(one part per attribute, MODEL §4), so "columns" are physically separate inside one
shard already. Vertical *sharding* therefore means placing attribute groups on other
shards. Two shapes:

- **Across node types** (the original proposal): node types that share a KeyType, each holding
  one attribute group, placed on different shards. Their vectors align on the shared key
  — the second use of `merge-join-on-key`.
- **Across attribute sets**: a type's `scalar_set` / `table_set` groups are the natural
  "group of fields" and they are already first-class schema entities (SPEC-01 §7).

Recommendation: build on attribute sets — they exist, they are validated homogeneous,
and Vitess's "move a table" maps to "move an attribute set". Treat co-keyed node types
as the user-facing way to declare the split.

### 3.5 Domain sharding (OLTP graph ↔ OLAP graph) — agreed as direction; two contract points

An OLAP graph that records another graph's attributes as long vectors is a **derived
graph**: a materialized view whose shape is a graph. It is M6 scope:
the v1 non-goal on materialized rollups ends with M5 and does not apply. The architecture already provides the
pipe: the journal is the only authority, watches are the change feed, and BL-01 defines
replicas as journal followers. One contract point, needing a DEC when M6 opens:

- "No cross-Database references" (P6). One database whose graphs live on different shards
  means the **Database becomes a logical name over several shard groups**, each with its
  own journal and sequencer. Today a Database has exactly one of each. This is the
  largest structural change in the whole plan and it must be settled with SQ-07.

## 4. Existing architectural foundations

- **Determinism.** State is a pure function of the journal and replays bit-identically
  (SPEC-03 §1 D2). A shard is a deterministic state machine over its own journal;
  replicas are the same machine — the correctness argument of Raft without a new one.
- **Self-describing records.** Every journal record names its nodes by id and its types
  and attributes by key (T-313). A shard's log can be derived by filtering the database
  journal by node membership; nothing has to be rewritten to move a shard.
- **Confluent propagation.** Parent state is derived from children by rules evaluated on
  current states rather than event arrival order (P15). Aggregation folds are
  order-insensitive, allowing cross-shard deltas to commute cleanly in M6.
- **Acyclic dependencies.** R3 rejects any edge that closes a cycle in the dependency
  DAG database-wide, preserving the global acyclicity invariant required for safe
  cross-shard propagation.
- **One sequencer per database** (P15). It becomes one sequencer per shard group; the
  code is already shaped that way (`Kernel` owns one journal).

## 5. Plan

### 5.1 Milestone

**M6 — sharding and replication**, after M5. Do not start it before SQ-43 (scale and
performance targets) says it is needed: below those targets a single shard with more
replicas is the cheaper answer.

### 5.2 Phases

| Phase | Delivers | Depends on |
|---|---|---|
| M6.0 Replication | replica sets: journal followers per shard group, failover, read replicas | BL-01, SQ-49 |
| M6.1 Segment chains | sibling segments for long vectors inside one shard; `shared_key` reads across a chain | SQ-13, SQ-44, SQ-45 |
| M6.2 Shard groups | a Database spans several shard groups; graph → group placement (domain and graph shards); placement metadata | SQ-07, SQ-47, SQ-50, SQ-51 |
| M6.3 Horizontal sharding | segment chains spread over groups; append routing to the tail; migration of whole segments | M6.1, M6.2 |
| M6.4 Vertical sharding | attribute groups (and co-keyed node types) on different groups; aligned cross-group reads | M6.2 |
| M6.5 Subtree cuts | cuts that sever dependency edges: ingress facts, remote effects (spawn, cancel-siblings, guards), partial aggregates | SQ-46 |

### 5.3 Rules to keep a shard deterministic

1. Every fact a shard derives from must be **in that shard's journal**, in an order the
   shard's own sequencer decided: a remote node's state change enters as an ingress fact
   with a version. Nothing is read remotely during replay.
2. A cut is a journal record with a cut epoch. A split shard's history = the database
   journal filtered to its nodes, up to the cut, then its own journal.
3. Schema and grant records are database-wide: every shard group journals them.
4. Snapshots are taken per subtree, not per shard, so a split never needs a full replay.

## 6. Relevance before M6: readiness seams only

No sharding feature goes into M1–M5. What is worth doing now costs little and would be
expensive to retrofit later:

| Seam | Status | Where |
|---|---|---|
| Records name nodes, types and attributes by id / key, never by position | done (T-313) | `icelatte_tx::records` |
| Rebuildable identifier lineage (codes per node in snapshots, attr ids in parts) | done (ED-14, SPEC-03 §9.11) | — |
| The `shared_key` cursor must accept **several nodes** sharing a KeyType, not one | done (T-315): `Read::SharedCursorOpen {key_type, attrs, scope: KeyType \| Subtree \| Node, filter}` over every node whose type declares the KeyType, several vector attributes at once, one `(node_id, k)` sequence across graphs | SQ-13 (SPEC-02 §12.12) |
| Keep every record filterable by node: a record that cannot be attributed to nodes must be database-wide by design | rule for new record kinds | SPEC-03 §6 |
| Node ids stay unique per Database; a future shard allocator hands out disjoint ranges | superseded for the identifier (2026-12-20, `DEC-70`): a node is identified by a 128-bit UUID, unique across every host in practice, so the reference needs no allocator; the slot stays inside one Database and one journal. `SQ-51`'s other halves stand | SPEC-01 §19 DEC-70 (1), SPEC-03 §9.17 |
| The LSN is per journal: never store an LSN as a database-wide identity in stored bytes | rule; time travel and history are per shard group later | SQ-16, SQ-47 |
| Shard thresholds and policies will be config values | the no-hardcoded law already covers it | SPEC-02 §10 |
| SQ-07 (Host → Database) decided with shard groups in mind | decided (T-322, `ARCHITECTURE.md` §4) | — |
| The determinism oracle must be runnable per shard group later | keep the oracle driven by a journal directory (it is) | T-208 |

## 7. Decisions and research tasks

### 7.0 The derived OLAP graph and the V1 non-goal — no conflict

"No materialized rollups / continuous aggregates in v1" (`MANIFEST.md` §4) is a **V1**
non-goal, and V1 ends with M5. Sharding — the derived OLAP graph included — is M6 and
later, so nothing in V1 conflicts with it and nothing is lifted: it becomes M6 scope when
that milestone is planned. An earlier version of this section called it a blocker, which
conflated V1 scope with M6 scope.

### 7.1 Accepted decisions (2026-11-28)

- **Scale targets (SQ-43).** The proposed numbers stand and are **database configuration
  with defaults, nothing hardcoded** (SPEC-02 §10): 10 M nodes and 10⁹ cells per database;
  10⁶ cells in one vector before a segment split matters; p99 under 10 ms for node reads
  and single-command writes (laptop profile); at least 10 k committed commands per second
  on one sequencer.
- **Cuts live on the composition axis only (SQ-46).** The dependency DAG is never cut:
  sharding must implement that restriction, not assume it. Phase 1 therefore cuts only
  where no dependency edge crosses; making a dependency edge cross shards is a later,
  explicit feature.

### 7.2 Research tasks — options and a first-pass recommendation each, due before M6 opens

| # | Question | First-pass recommendation | To compare against |
|---|---|---|---|
| R-1 | How a split sequence records its order (SQ-44) | an explicit sequence key on the segment type — a sequence id plus an index, never creation order (a re-run instance breaks creation order) | Kafka partition numbering; TimescaleDB chunk ranges |
| R-2 | Automatic vs manual segmentation (SQ-45) | both, as two policies over one mechanism: automatic by a configured size threshold; manual placement by the database maintainer ("this graph belongs to shard X"). Manual decisions are journaled exactly like automatic ones | MongoDB zone sharding; Vitess VSchema; YugabyteDB placement rules |
| R-3 | Vertical sharding on attribute sets + one shared key (SQ-13 follow-up) | yes — the placement unit is the **attribute set**, not the node instance: a node is the set of attribute sets sharing its KeyType; vertical sharding places different attribute sets of one KeyType on different shard groups, aligned by `shared_key` | Bigtable/Cassandra column families; Vitess vtables; column-group partitioning |
| R-4 | The derived OLAP graph (SQ-48) | a journal-following replica that *projects*: the same change feed (watches, BL-01) feeds a graph whose nodes hold long vectors — without touching the V1 model; M6 scope (§7.0), decided by a DEC when M6 opens | ClickHouse replicating from PostgreSQL; Citus columnar; TimescaleDB continuous aggregates |
| R-5 | Replication protocol (SQ-49) | start with journal shipping on the BL-01 seam (leader epoch for failover), and evaluate a Raft library per shard group for M6 | PostgreSQL synchronous replication; FoundationDB; CockroachDB ranges |
| R-6 | Placement metadata (SQ-50) | an internal meta group inside the cluster (no external dependency such as etcd), bootstrapped from the host config | CockroachDB meta1/meta2; MongoDB config servers; Spanner placement |

Each task ends in a short options paper in this document (§8) and a recommendation for the
project maintainers to accept or change. Nothing in M6 starts before all six are closed.

## 8. Options papers

### R-3 — Vertical sharding on attribute sets + one shared key (2026-11-28)

**Question.** Is the unit of vertical sharding the **attribute set** (per KeyType) rather
than the node instance?

**Options.**

| | Unit | What it gives | What it costs |
|---|---|---|---|
| A | the node instance | simplest; every node whole on one shard | vertical sharding impossible; only graph / horizontal sharding |
| B | the attribute set (per KeyType) | a node is the join of its attribute sets on the node's key; structure + scalar sets stay on the node's *home shard*, table sets can be placed on other shard groups, aligned by `shared_key` | reads that need vectors from several shards become cross-shard joins |
| C | the single attribute | finest control | most joins; loses the validated homogeneity of sets |

**Recommendation: B.** The attribute set is already a first-class, validated,
homogeneous schema entity (SPEC-01 §7), and "move an attribute set" is what Vitess does
with a table. Order of introduction: vector sets first (they carry the volume), scalar
sets never split in the first phase (a split scalar set turns every `NODE_READ` into a
cross-shard join).

**Prior art to compare against:** Bigtable / Cassandra column families (the family is
the placement unit), Vitess vtables (the table is the unit), column-group partitioning
in Oracle and SQL Server.

**Consequence for T-315.** The key-aligned cursor must take **several nodes that share a
KeyType and several vector attributes at once**, and return, per node and `k`, the cells
of all of them with absent places:

    Read::SharedCursor { key_type, attrs: Option<Vec<Key>>   // None = every vector attribute of those nodes
                       , scope: KeyType | Subtree(NodeId) | Node(NodeId), filter }
    -> rows { node, k, cells: [ (attribute, Some(cell) | absent) ] } in (node_id, k) order

The single-attribute cursor of T-314 is its one-column case.

**Delivered (T-315, `icelatte_tx::Read::SharedCursorOpen`, tests `shared_key_cursor.rs`).**
One reader per (attribute, graph), merged per node on `k`; the shape above, with the
readings labelled [D] in `engineering/MODEL.md` §5. The segment-chain read (`shared_key` across
a chain of sibling segments) is this cursor with `key_type` over the chain's nodes —
nothing in it assumes one node.

