# Sharding and Replication — Research Survey

> **Status:** Research report (surveyed 2026-11-28, formalized 2026-12-12). This report is
> the point of truth for the sharding research; the design plan, the M6 phases and the
> research tasks derived from it are `engineering/SHARDING.md`. Sharding and replication are
> excluded from V1 scope (`MANIFEST.md §4`) and are planned for M6.
>
> **Provenance and verification.** The survey was produced with the assistance of an AI
> research tool and reviewed by the project maintainers; the working material is not part
> of the repository. Statements about third-party systems reflect their published designs
> as surveyed and are to be re-verified against primary documentation before M6 opens.

## 1. Scope and method

**Question.** How should a multi-graph database whose composition forest is a set of trees,
whose nodes carry state machines, and whose dependency edges form a database-wide DAG
distribute its data over several servers and replicate it?

**Inputs.**

1. Five proposals: (1) graph or subgraph distribution; (2) automatic splitting of long
   vectors; (3) horizontal sharding; (4) vertical sharding; (5) domain sharding.
2. A survey of how established databases shard (§2, §5).
3. An analysis of the consequences for the IcelatteDB architecture: a journal-first design
   (§6) and bottom-up, order-insensitive state derivation (§7).

## 2. Taxonomy of sharding approaches

| Approach | Definition | Consequence |
|---|---|---|
| Horizontal (by rows or keys) | each shard holds a subset of rows of one structure | balance by a shard key (a range or a hash) |
| Vertical (by columns or field groups) | each shard holds all rows of a group of columns | suited to workloads that use some columns far more than others |
| Domain | data is split by business area (users, orders, payments) | membership is inferred from the data's meaning |
| Dynamic | partitions move as load or volume changes | requires online migration |
| Virtual | logical shards exceed physical nodes; adding a node moves few of them | bounds the cost of elasticity |
| Consistent hashing | a key's shard follows from a hash ring | minimizes movement when membership changes |

In distributed systems and blockchains three further kinds appear: **network sharding**
(how nodes are grouped, to make intra-shard communication cheaper), **transaction
sharding** (the rule that routes a transaction to a shard, for example by sender account)
and **state sharding** (each shard stores one part of the state; a transaction touching
accounts of several shards updates state in each and needs message exchange between them).

Actor systems solve the same placement problem for stateful entities with location
transparency: an entity is addressed by a logical identifier, and its physical location may
change (Akka Cluster Sharding).

**Selection criteria.** Scalability — how easily shards are added; query complexity — how
sharding affects joins; fault tolerance — how data is replicated inside a shard; security —
how shard keys are distributed and placement metadata is protected.

## 3. General design pattern for a sharded graph database

### 3.1 Logical shards and physical placement

Logical shards (partition units) are decoupled from physical hosts. A fixed number of
logical shards, as in Redis Cluster's hash slots, makes rebalancing a transfer of shard
ownership rather than a recomputation of every node's placement. Consistent hashing by
node identifier is equally valid for flat key spaces but works against subtree-level splits,
where placement must follow ancestry.

### 3.2 Replication

Each logical shard is an independent replication group: a leader that serves writes and
linearizable reads, followers that serve bounded-stale reads and take over by election.
Replicas of one shard are placed in separate failure domains. Every write passes through
the leader's log and is replayed by the followers. The placement directory — which host
leads and replicates which shard, and which graph a shard covers — is held in a strongly
consistent store and cached by clients under a lease or epoch.

### 3.3 Strategies for cutting trees

| Strategy | Advantage | Disadvantage |
|---|---|---|
| Subtree cut (an edge cut at a root) | traversals stay local; the split is recursive | unbalanced when subtree sizes differ; cut nodes become hot |
| Vertex cut of high-degree nodes | balances star-shaped or skewed trees | updates of one node across shards need coordination |
| Hash on node identifier | perfectly balanced | destroys traversal locality: every hop is remote |

For tree-shaped data the subtree cut maps onto the domain and splits recursively.

### 3.4 Placement record and routing

A placement record names the shard, its graph, its coverage (a subtree root, or a
whole-graph marker), its state (active, splitting, migrating), its leader and its
replicas. A node is routed to the shard of the nearest shard root on its path to the graph
root; a graph owned by a single shard needs no walk. Clients cache the node-to-shard map
and invalidate it by epoch.

### 3.5 Cross-shard traversal

Any subtree split makes queries cross shard boundaries. Three mitigations apply: border
nodes keep pointers into the adjacent shards; scatter-gather queries are bounded by a
per-query hop budget, a deadline and result-size caps; and cut nodes are mirrored read-only
into adjacent shards, with invalidation carried on the owning shard's log.

### 3.6 Resharding and failover

A split or move marks the shard, streams a snapshot to the new replicas, duplicates writes
or changes the replication group's membership, then switches an epoch after which the old
leader rejects stale writes; stale borders are removed afterwards. Failover is per shard:
the blast radius is one shard and recovery is parallel.

### 3.7 Guidance by scale

Whole-graph placement comes first; subtree splitting is added later as an explicit
per-graph policy. Read-heavy analytical workloads gain from asynchronous read replicas.
A transaction across shards requires a coordinator and sets the latency ceiling. The
principal operational risk is stale routing during a split, answered by epochs on every
placement record and server-side rejection of stale epochs.

## 4. Findings on the five proposals

### 4.1 Graph and subgraph shards: one cut model

A graph differs from a subgraph only in that the graph root has no parent, so one
partition model serves both. A shard is the set of nodes below a **cut**; a whole graph is
the cut above its root, and a subtree shard is a cut on an edge deeper in the tree. Every
node belongs to exactly one shard, determined by ancestry.

This gives four things without separate mechanisms:

- **Recursive splitting** — `split(shard, edge)` is the same operation at every level.
- **Merging** — a merge removes the cut and returns the subtree to its parent's shard:
  the inverse of a split, which prevents the accumulation of small shards.
- **One replication machinery** — every shard is a replication group whatever it covers.
- **One metadata schema** — coverage is always a subtree root.

What stays distinct: the graph root is the entry point of every traversal and tends to be
a hotspot; when to cut is a policy (placement at graph creation against expected size,
splitting on measured size or heat) over one mechanism; a write that crosses a cut needs
coordination in both cases; and non-tree edges require cuts to be chosen on the tree, with
the non-tree edges handled as cross-shard references.

### 4.2 Long vectors: sibling segments

A node has one key axis by contract, so a vector is never split inside a node. The split
is a **sibling node of the same type** holding the next part of the vector: one logical
sequence becomes a chain of segments that share a KeyType. The key-aligned cursor is
already the read primitive for such a chain.

### 4.3 Horizontal sharding

Sibling segments on one shard behave like pages; on several shards they are horizontal
sharding, with the segment as the unit. The key stays per node, so rebalancing moves whole
segments and never re-hashes.

### 4.4 Vertical sharding

An attribute's cells are stored apart from every other attribute inside one shard already,
so vertical sharding means placing attribute groups on other shards. Two shapes exist:
node types that share a KeyType and hold one attribute group each, and the attribute sets
of a node type. The analysis of `engineering/SHARDING.md §3.4` recommends attribute sets as the
unit.

### 4.5 Domain sharding

An OLTP graph with scalar attributes and an OLAP graph that holds the same attributes as
long vectors is a derived graph — a materialized view whose shape is a graph. A Database
whose graphs live on different shard groups becomes a logical name over several journals;
`engineering/SHARDING.md §3.5` records it as the largest structural change of the plan.

## 5. Prior art on hierarchical sharding

Fully recursive sharding — a shard tree kept in metadata, split and merged along the
hierarchy — is rare. Most systems split recursively as a process but flatten the
hierarchy in their directory.

| System | Recursive split | Merge | Hierarchy in metadata |
|---|---|---|---|
| Google Spanner | yes — directories split into fragments | no automatic merge-back | yes — directories may contain directories |
| CockroachDB | yes — ranges split by size | adjacent ranges | routing metadata only (meta ranges above data ranges) |
| HBase, Bigtable, TiDB, YugabyteDB, FoundationDB, YDB | yes — tablets or ranges split by size | adjacent ranges | no — a flat mapping |
| MySQL subpartitioning | no | no | static, two levels fixed at definition time |
| Neo4j Fabric, NebulaGraph, TigerGraph | no dynamic recursive sharding | — | user-managed composition, or hash partitioning on vertex identifier |

Two conclusions follow. Merge by ancestry is largely unexplored: existing systems merge
adjacent key ranges, which is meaningless for coverage defined by a subtree; without a
hierarchy, load that shrinks permanently fragments a cluster into small shards. And
Spanner's directory and fragment model is the closest precedent for a split under live
traffic.

## 6. Consequences of a journal-first architecture

### 6.1 What the log provides

- **Replication, sharding and recovery become one mechanism.** A shard is a deterministic
  state machine over its log; the replication group's log is the write-ahead log; a
  replica recovers by replaying from a checkpoint. Lossless reconstruction of any subtree
  with its states is the consistency guarantee of that design.
- **Split and merge become log events.** A subtree's log starts at a **cut epoch**: the
  log position where the split is recorded. A new shard is reconstructed from a snapshot
  at the cut epoch and a replay of the subtree's operations onward; a merge is the
  inverse. Replaying both shards' logs must reproduce the pre-split state exactly, which
  is a testable invariant.
- **Determinism is the correctness argument.** State is a pure function of the log, so
  replicas and reconstructions are byte-identical and shards can be verified by replay —
  also a testing strategy of FoundationDB and CockroachDB.

### 6.2 What the log requires

- **Deterministic transitions.** No wall-clock read, no unjournaled randomness and no
  external side effect inside the state machine; timestamps, identifiers and external
  effects are recorded in the log entry before it is applied.
- **One log or many.** A single global log gives a total order but serializes all writes
  and reinstates a root hotspot; a log per shard needs a separate mechanism for cross-shard
  ordering. Tree-structured data makes most updates single-shard, so only boundary
  crossings need coordination.
- **A retention policy.** A non-destructive log grows without bound: hot segments on
  local disks, cold segments on cheaper storage, and an explicit decision on truncation —
  safe for correctness, at the price of time-travel depth.
- **Snapshot granularity.** Reconstruction replays from the nearest snapshot; a subtree
  split needs a snapshot of the subtree at the cut epoch, so snapshots are taken per
  subtree rather than per shard.

### 6.3 Stateful nodes

Nodes that carry state machines make the shard-level machine a composition of node-local
ones, so a split can be verified per node: every node's transition history must survive
the cut. The question this raises — whether a node's state changes only through
operations on that node, or whether a transition on one node mutates others — is answered
by the architecture: state flows bottom-up and sideways (§7), never top-down.

## 7. Bottom-up state flow across shards

### 7.1 Two dependency regimes

**Forest edges** carry state upward: a parent's state is a function of its children's
states. **Dependency edges** carry state sideways between nodes, possibly in different
trees. The union of the two is acyclic by contract (rule R3 of `SPEC-01 §16`), which
gives a global topological order — the property that allows version-based invalidation
instead of convergence protocols, and the single most consequential invariant of the
design.

### 7.2 Aggregation under a cut

A cut edge is where a remote dependency is born: the parent shard stops folding the child
subtree locally and consumes its contribution as a remote partial aggregate. Each shard
computes a partial fold and publishes deltas upward, tagged with a version. A leaf update
then costs up to one cross-shard delta message per level of ancestry, which delta batching
per epoch keeps affordable; the root hotspot becomes a fan-in of aggregate updates at the
ancestors of hot subtrees. The nearest prior art is partial-state dataflow (Noria) and
differential dataflow, and the incremental view maintenance literature.

### 7.3 Dependency edges across shards

- **Cut selection** weighs subtree size and the weight of severed dependency edges alike:
  every severed edge turns a local read into an asynchronous invalidation.
- **Invalidation by version.** When a node's shard commits a transition it publishes the
  node's new version to its dependents' shards, which recompute lazily or eagerly;
  acyclicity guarantees convergence without livelock — the model of build systems.
- **Read consistency.** A read returns the versions it was computed from; callers that
  need a node consistent with another at a given version check a watermark.

### 7.4 Two invariants to settle explicitly

1. **Acyclicity** of forest and dependency edges together. IcelatteDB enforces it at
   insert time (R3).
2. **Order-insensitive folds.** When a parent's state is a commutative, associative fold,
   partials commute, asynchronous updates are safe, and an ancestor's state can be rebuilt
   from its children's snapshots — which makes a split or merge nearly free. IcelatteDB's
   propagation is confluent (pillar P15).

### 7.5 The cut epoch and snapshots

The cut epoch is the point where a parent switches from a local fold over a subtree to a
remote dependency on its shard. A snapshot at a cut epoch therefore includes the subtree's
partial fold value, not only its node states; a merge is the reverse. Whether each level
materializes its state or derives it lazily is a choice per level.

## 8. Conclusions

1. One cut model serves graph-level and subtree-level sharding; merging by ancestry is
   its justification beyond symmetry.
2. The architecture already provides what a sharded deployment needs: a deterministic
   journal-first state machine, self-describing records, confluent propagation, acyclic
   dependencies and one sequencer per journal.
3. V1 stays single-shard; the accepted scale targets, the cuts-on-the-composition-axis
   rule and the six research tasks due before M6 are `engineering/SHARDING.md §7`.

## 9. Sources

- Wikipedia, *Shard (database architecture)* — definitions and cautions (§2).
- Akka documentation, *Cluster Sharding* — location transparency of stateful entities (§2).
- Corbett et al., *Spanner: Google's Globally-Distributed Database*, OSDI 2012 —
  directories, fragments and their placement (§5).
- Gjengset et al., *Noria: dynamic, partially-falling stateful dataflows for the
  "serving" web*, OSDI 2018 — partial-state dataflow (§7.2).
- McSherry et al., *Differential Dataflow*, CIDR 2013 — incremental, order-insensitive
  computation (§7.2).
- Product documentation as surveyed, to be re-verified before M6: CockroachDB, HBase,
  Bigtable, TiDB, YugabyteDB, FoundationDB, YDB, MongoDB, Vitess, Neo4j Fabric,
  NebulaGraph, TigerGraph, Redis Cluster, Apache Kafka, TimescaleDB, MySQL, Datomic.
