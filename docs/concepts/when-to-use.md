---
title: When to use IcelatteDB
description: The work IcelatteDB is for, the five classes of system it is chosen beside and what each does better, and what is not in this version.
slug: concepts/when-to-use
category: concepts
---

# When to use IcelatteDB

IcelatteDB is for systems whose things have a lifecycle — a task, an order, a server, a document under review. Each thing has a state, the state moves only through transitions declared in a schema, and every motion is on record with its author. This page says when that is the right answer, which classes of system IcelatteDB is chosen beside, and what each of them does better. It names classes of system and no product.

## The alternative that is always in the shortlist

A team that needs what IcelatteDB does usually has it already, written by hand: a table for the things and a column for their status, the transitions in the service, a job at night that closes a project when its tasks are done, timers in a scheduler, and an audit table for the why. The first question is therefore why not keep that code.

| The question of a team weighing its own code | What the documentation answers | Where |
|---|---|---|
| Can anything set a state directly? | By no command: a state is always "the consequence of recorded inputs" | [State models](state-machines.md#state-models) |
| Who closes the parent when its children are done? | Nobody has to remember to: everything that follows from the records "is computed from the journal and never written" — a parent's standing, a guard's firing, an index, a metric | [State is derived](architecture.md#state-is-derived) |
| What moves a node, besides a person? | An action, "or by the engine on the node's behalf": a deadline that elapses, a guard whose condition holds | [State machines and actions](state-machines.md) |
| What if the service is down when a timer should fire? | "A deadline or a lag armed before a restart fires after it at the moment it would have fired without it" | [A kernel and a clock per database](architecture.md#a-kernel-and-a-clock-per-database) |
| Can the why of a state be asked? | "Every firing appends one record to the journal": the node, the transition, who fired it, the state it left and the state it reached; `history <node>` reads them back | [What is recorded](state-machines.md#what-is-recorded) |
| Can the why of a state that does not move be asked? | `blockers <node>` "says why a node is not moving": a requirement that does not hold, a guard waiting for its source, a lag still running, an inhibition | [Enabled and blocked](state-machines.md#enabled-and-blocked) |
| Can a defect, or an agent, skip a step? | An actor the transition does not name "is refused `FORBIDDEN`"; on a served Host "there is no path around it", and the tool is checked like any other client | [Transitions](state-machines.md#transitions), [The listeners, and security in the kernel](architecture.md#the-listeners-and-security-in-the-kernel) |
| Is a rule written in two places? | "A rule is never defined on a command line": the schema is its only home | [Requirements](state-machines.md#requirements) |

The application's own code is the right answer when one service and one team own the logic, when the rules change every week, when there is no second writer to guard against, and when nobody asks for the why of a state a year later. The cost is the one a hand-written version pays in silence: something has to remember to close the project.

## Five classes of system a buyer puts beside IcelatteDB

Each class is described by what its systems do, so that the difference is exact. Which product stands for a class is a dated question, and the answer belongs to a comparison with its sources and its day, not to this page.

### A relational database

Tables, a query language and a planner: the incumbent for typed, transactional state.

- **What it does that IcelatteDB does not.** Questions asked on the moment, across whatever columns, and a planner to run them — IcelatteDB is no SQL engine and has no query planner. Documents: IcelatteDB has no JSON type and no document store. Code inside the database, as functions and triggers: IcelatteDB runs no user code of its own.
- **What IcelatteDB does that it does not.** A state that no command can set; rules, lags and deadlines on a clock that survives a restart; an edge that would close a cycle, refused by name ([Two kinds of relation](data-model.md#two-kinds-of-relation)); and a schema that changes under live data without a migration that deletes — a schema transaction "never deletes a cell", a node or an edge ([A schema change never deletes data](schema-evolution.md#a-schema-change-never-deletes-data)).
- **The other is the right choice** when the work is reporting and joins that nobody can enumerate in advance, or when a long history of tooling must keep working.

### A document store

Records as documents, each with its own shape.

- **What it does that IcelatteDB does not.** A workload of documents, each unlike the last, is not what IcelatteDB holds: there is no JSON type and no document store.
- **What IcelatteDB holds instead.** Typed things: every attribute of a declared type, and a node of a declared type in a declared state model. The nearest thing to a document is a record, "a flat set of named fields" ([Attributes: scalar and vector](data-model.md#attributes-scalar-and-vector), [Node types](data-model.md#node-types)).
- **The other is the right choice** when the data has no schema to declare, or when each record is its own shape.

### A property graph database

Nodes and relationships with properties, traversed by a graph query language, with a schema optional.

- **Where the two agree.** Things, and named relations between them.
- **Where they differ: what the engine promises about the relations.** In IcelatteDB a node stands in two relations that "are never mixed": composition — inside one graph "the nodes form a forest", a node has at most one parent — and dependency, "a directed acyclic graph over the whole database", which "may cross graphs" ([Two kinds of relation](data-model.md#two-kinds-of-relation)). The schema is declared and typed, because the schema of a database is itself data in that database ([Schema transactions](schema-evolution.md#schema-transactions)). And an edge is one of eight kinds, each with a stated meaning, never only a named line ([The eight kinds](dependencies-and-guards.md#the-eight-kinds)).
- **What it does that IcelatteDB does not.** Traversals and pattern questions in a graph query language, and graph algorithms shipped with the product.
- **The other is the right choice** when the question is what is connected to what, over paths that nobody declared in advance.

### A workflow or durable-execution engine

The logic of state taken out of the application, into an engine in front of a store: the nearest neighbour, and the one an evaluator will know. The class has four forms: a program replayed from its history; a state machine declared as data and run by an engine; tasks in a graph, scheduled; and a library in the process.

- **Where IcelatteDB stands.** Nearest to the second form, and different from all four in where the state lives: the model is data in the database, what fires it is the kernel of that database, and there is no store behind it to keep in step ([A kernel and a clock per database](architecture.md#a-kernel-and-a-clock-per-database)).
- **What the class does that IcelatteDB does not.** It runs the code of a step. IcelatteDB runs no user code inside the database; a transition has three effects and no more — `spawn`, `select_branch`, `cancel_siblings` — and the work is done by a client, between transitions.
- **In this version**, also, an unmet dependency is reported by `blockers` and "does not by itself refuse" an action; a veto does hold the target back ([The eight kinds](dependencies-and-guards.md#the-eight-kinds)).
- **The other is the right choice** when the steps are long, call other systems, and must be retried and versioned as code.

### A time-series, columnar or vector store

Measurements and embeddings, beside an operational store.

- **What IcelatteDB offers here that the others do not.** The measurement on the thing measured: a node "carries attributes of two kinds", scalars and vectors, and the vectors of a node share its key axis and line up on it, so that a cursor reads one or several together ([Attributes: scalar and vector](data-model.md#attributes-scalar-and-vector), [The key axis](data-model.md#the-key-axis)). The kernels are `latest`, `top` and `agg` ([Folding a node's cells: the kernels](../tutorials/vector-telemetry.md#folding-a-nodes-cells-the-kernels)).
- **What the others do that IcelatteDB does not.** A query language over series, and analytical scans at scale. A similarity search over embeddings is not in this version.
- **The other is the right choice** when the data is measurements without a thing that has a state, or embeddings in search of their neighbours.

## When to choose IcelatteDB

1. The things the system keeps have a lifecycle, and rules — not a caller — must decide when one moves ([State machines and actions](state-machines.md)).
2. The why of every state must be on record, with who or what moved it ([What is recorded](state-machines.md#what-is-recorded)).
3. Time is part of the rule — a cooling-off, a deadline — and must survive a restart ([Timing](state-machines.md#timing), [At a restart](storage-and-durability.md#at-a-restart)).
4. The standing of one thing follows from others', a parent from its children, across graphs if it must, and it is recomputed, never remembered ([Two kinds of relation](data-model.md#two-kinds-of-relation), [State is derived](architecture.md#state-is-derived)).
5. The same things carry their own measurements, and a read needs both together ([Attributes: scalar and vector](data-model.md#attributes-scalar-and-vector)).
6. A schema must change under live data, with no migration that deletes ([A schema change never deletes data](schema-evolution.md#a-schema-change-never-deletes-data)).
7. The model itself must be data: versioned, dry-run before it applies, and journaled with the database ([Schema transactions](schema-evolution.md#schema-transactions)).

## When to choose another system

1. The work is questions that nobody declared in advance — joins, aggregations, reports. A relational database: IcelatteDB has no query planner.
2. The data is documents, each unlike the last. A document store: IcelatteDB has no document store.
3. The steps of a process are programs — long, calling other systems. A durable-execution engine or a workflow engine: IcelatteDB runs no user code inside the database.
4. The data is measurements without a thing that has a state, or embeddings in search of their neighbours. A time-series, columnar or vector store.
5. The question is what is connected to what, over paths of any length. A property graph database.
6. The writes must happen in several places at once. Not this version: IcelatteDB has no multi-master distribution, and nothing references across databases. A distributed SQL database is the answer to that question when it is the first one asked.

## What an evaluator asks

### Of the model

| The question | What the documentation says | Where |
|---|---|---|
| Can a state be written directly? | By no command: it moves by a declared transition only | [State models](state-machines.md#state-models) |
| Can a process go back a step? | "In a model that finishes, nothing goes back." A state that genuinely cycles — a server that goes up and down — belongs in an `endless` model | [Going back](state-machines.md#going-back) |
| What may a transition require? | Named rules, built from a fixed set of predicate forms over a node's own attributes, its children's standing and journal time | [Requirements](state-machines.md#requirements) |
| What happens at a time limit? | A lag: the transition "may not fire before it has elapsed". A deadline: the engine fires the transition named by `--on-deadline` "by its own authority", and records the timer as the author | [Timing](state-machines.md#timing) |
| What is a guard? | "level-triggered, not an event": evaluated when an input of its truth changes, with a cooling-off from the moment it arms and a predicate on the source | [Guards](dependencies-and-guards.md#guards) |
| What if a dependency is not met? | In this version, reported by `blockers`; it does not by itself refuse an action | [The eight kinds](dependencies-and-guards.md#the-eight-kinds) |
| Can a cycle be made? | An edge that would close one is refused `CYCLE` | [Two kinds of relation](data-model.md#two-kinds-of-relation) |
| Can the schema change under live data? | A dry run, `schema plan`; then one transaction; a schema change never deletes data; three steps: deprecate, drain, remove | [Schema evolution](schema-evolution.md) |
| Does a stricter rule rewrite the past? | A rule that becomes stricter "binds future writes only" | [Tightening](schema-evolution.md#tightening) |
| What types are there? | Scalars of fixed kinds, `vector<T>` of any of them, an enum, a record | [Attributes: scalar and vector](data-model.md#attributes-scalar-and-vector) |
| Can a measurement be corrected? | The axis is append-only: "A correction is a new cell", not a changed one | [The key axis](data-model.md#the-key-axis) |

### Of the engine

| The question | What the documentation says | Where |
|---|---|---|
| What is durable, and when? | Every committed unit is appended to the journal and "synced before it is answered" | [The journal is the only authority](architecture.md#the-journal-is-the-only-authority) |
| What becomes of a half-written record? | An unfinished record at the tail "is dropped"; a damaged record inside committed data is "never skipped" — the database refuses to start rather than guess | [The journal](storage-and-durability.md#the-journal) |
| Can the result of a replay be trusted? | `verify` replays a database twice, and both must produce the "same digest of state" | [Replay identity](storage-and-durability.md#replay-identity) |
| Can the past be read? | `snapshot --at-epoch <lsn>`; the oldest readable epoch is the "last checkpoint's" | [Time travel and its bound](storage-and-durability.md#time-travel-and-its-bound) |
| Is a checkpoint on a timer? | Never: explicit, or when the journal has grown by a set number of bytes; "the same workload checkpoints at the same points", whatever the machine's speed | [Checkpoints](storage-and-durability.md#checkpoints) |
| Do timers survive a restart? | Yes, at the moment each would have fired without it | [At a restart](storage-and-durability.md#at-a-restart) |
| What is a backup? | "a consistent copy of the files", with a list of checksums a restore verifies before it registers the database | [A backup](storage-and-durability.md#a-backup) |
| Can one be taken while the Host runs? | No: the export "is refused while a Host or another command holds the database" | [Export: take a backup](../guides/backup-and-restore.md#export-take-a-backup) |
| Is time the wall clock's? | No: the engine has one clock, its timer wheel, and no predicate can read any other time | [Time](dependencies-and-guards.md#time) |

### Of security

| The question | What the documentation says | Where |
|---|---|---|
| Who may authenticate, and how? | A policy table in which "the first rule that matches a connection wins"; a password exchange in which the password "never crosses the connection"; a client certificate; the kernel's credentials at a Unix socket | [The policy table](security-and-grants.md#the-policy-table), [Authentication methods](security-and-grants.md#authentication-methods) |
| What can a caller learn from a refusal? | "Every failure is the same answer" — `AUTH_FAILED`; repeated failures start a cooldown | [Authentication methods](security-and-grants.md#authentication-methods) |
| How fine is a right? | A role is a named set of scopes; a grant covers a node, a graph or the database and "everything below its target" | [Scopes](security-and-grants.md#scopes) |
| Is there a way around the checks? | On a served Host, no. In the embedded mode "there is no authentication and no grant check" | [The listeners, and security in the kernel](architecture.md#the-listeners-and-security-in-the-kernel), [The embedded mode](security-and-grants.md#the-embedded-mode) |
| Can a decision be audited? | Yes, for a session that holds a grant. "Every decision on a command, allowed or refused, is written to the database's journal; so is a refused read" — and "in this version no command of the tool lists them". The Host's security log "carries the authentications and the changes to subjects; it exports with a digest and verifies" | [A grant covers everything below its target](security-and-grants.md#a-grant-covers-everything-below-its-target), [The listeners, and security in the kernel](architecture.md#the-listeners-and-security-in-the-kernel) |
| Is the wire private? | TCP with STARTTLS; the admin plane over TLS at origin | [The listeners, and security in the kernel](architecture.md#the-listeners-and-security-in-the-kernel) |

### Of a system of agents

| The question | What the documentation says | Where |
|---|---|---|
| What may an agent do that a person may not, or the reverse? | A transition names its actors, `human` or `agent`; a transition with none is the engine's alone, and a person who invokes it is refused the same way | [Transitions](state-machines.md#transitions) |
| Can an agent write a state it did not earn? | No: no command sets a state | [State models](state-machines.md#state-models) |
| Is what an agent did on record? | Every firing is one record with its author, read back by `history <node>` | [What is recorded](state-machines.md#what-is-recorded) |
| What stops an agent from taking a step whose conditions are false? | `REQUIREMENTS_UNMET` "lists the rules that fail", and the state does not move | [Enabled and blocked](state-machines.md#enabled-and-blocked) |

### Of any database in its alpha

| The question | What the documentation says | Where |
|---|---|---|
| What does it run on? | Linux on x86-64 or ARM64; a release needs `curl` and a shell, or Docker; at run time "nothing else: a Host is one process with no external services" | [Installation](../getting-started/installation.md) |
| How is it run? | As a service of systemd — the unit "restarts the Host when it fails" — or by hand in a terminal | [Run as a service](../getting-started/installation.md#run-as-a-service) |
| How does a program talk to it? | Through `icelatte-cli`, over a connection or embedded in the tool, and through the Rust client library the tool is built on; over a Unix socket, or TCP with STARTTLS | [The clients](architecture.md#the-clients) |
| Can an old database be opened? | In alpha, a database written by one version "may not open in the next": export before an upgrade | [Upgrading](../getting-started/installation.md#upgrading) |
| How many sessions? | The four profiles are tuned to 64, 256, 2048 and 512 sessions on one Host; above 4096 the Host refuses to start | [Configuration keys](../reference/config-keys.md) |
| How is it watched? | Metrics on the admin plane; a log in text or as JSON lines, to a file or to stderr | [Metrics](../reference/metrics.md), [Configuration keys](../reference/config-keys.md) |
| Under what licence? | Apache-2.0 | [Security](https://github.com/icelatte-io/icelatte/blob/main/LICENSE) |

## What is not in this version

Some limits are of the design and will not change; six are of this version only.

- **Of the design.** No query language and no planner: reads are commands, scripts, cursors and watches. No code inside the database. No document store. No state written directly. No command that mixes the two relations of a node.
- **Of this version.**
  - **Replication and failover.** One Host, "one writer per database", no multi-master distribution. A backup is a consistent copy of the files.
  - **Interfaces for programs.** The tool and the Rust client library it is built on. No HTTP interface and no SDK for another language.
  - **Writes in several places.** Nothing is distributed, and nothing references across databases.
  - **A similarity search over vectors.** The kernels are `latest`, `top` and `agg`.
  - **A measured number.** None is published with this version, and none is claimed here.
  - **The decisions of a session, read back.** "Every decision on a command, allowed or refused, is written to the database's journal; so is a refused read" — and "in this version no command of the tool lists them". One refused read is not written, in this version: "the refusal of the schema to a subject that holds no grant at all leaves no record".

One sentence saves an evaluator a doubt. The promise of the design is that replaying a journal rebuilds the same state, every time — `verify` proves it of one replay. In alpha, the files a version writes may change in the next: that is a statement about versions, not about replay, and the [installation](../getting-started/installation.md#upgrading) page says what to do before an upgrade.

## Three things to try in ten minutes

- **The quickstart.** `state` moves "because the tour fired the action `start` — and nothing else could have moved it": [Quickstart](../getting-started/quickstart.md).
- **`blockers` on a node that waits.** It names what holds the node back: [Enabled and blocked](state-machines.md#enabled-and-blocked).
- **`history` on a node.** It names every motion and its author: [What is recorded](state-machines.md#what-is-recorded).

## Next

- [Architecture](architecture.md) — one Host, a kernel and a journal per database.
- [The data model](data-model.md) — the composition forest, the dependency graph, attributes and the key axis.
- [State machines and actions](state-machines.md) — why state is never written directly.
