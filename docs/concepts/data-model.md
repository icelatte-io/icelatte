---
title: The data model
description: Hosts, databases and graphs; nodes in a composition forest and dependency edges in a DAG; node types, attribute sets, scalar and vector attributes.
slug: concepts/data-model
category: concepts
features: derived-state vector-series
---

# The data model

## The hierarchy

```text
Host → database → graph → node
```

| Level | What it is |
|---|---|
| **Host** | One server process and one data directory. It serves many databases. |
| **Database** | An isolated storage domain: its own schema, its own journal and its own node references. Nothing references across databases. |
| **Graph** | A namespace inside a database — a *graph schema* — with node types, state models, rules and indices of its own. |
| **Node** | One thing tracked by the database: a project, a task, a server, an order. A node belongs to exactly one graph. |

A Host is started with `icelatte serve`; a database is created with `icelatte-cli create database <key>` and named in the connection string.

## Two kinds of relation

A node stands in two different relations to other nodes, and they are never mixed:

- **Composition** — parent and children. Inside one graph the nodes form a forest: a node has at most one parent, and a child has the node type its parent's type declares for children. A project *contains* its tasks; an order *contains* its lines.
- **Dependency** — a directed edge from one node to another that says how the target depends on the source. Dependency edges form a directed acyclic graph over the whole database and may cross graphs. An edge that would close a cycle is refused (`CYCLE`).

A node with children, or with a live dependency edge, cannot be deleted (`HAS_DEPENDENTS`); `delete node <address> with cascade` removes a subtree together.

![The composition forest beside the dependency graph](../assets/composition-and-dependency.svg)

## Node types

A node type puts the model together. It declares:

- a **key type**, which indexes the type's vector attributes;
- a **state model**, whose states a node of the type moves through;
- the **attribute sets** a node of the type holds;
- optionally the **parent type** — a type that names one is refused as a root (`CONTAINMENT`) — and **state locks** (`--lock <state>=<set>…`): the attribute sets that stay writable while a node is in that state; a write to any other set is refused `FORBIDDEN` until the node moves on.

```text
node-type create task "Task" --model task_flow --key-type ordinal --parent project --set task_meta --set task_table
```

Every key in a schema — a graph, a type, an attribute, a state, a transition — matches `^[a-z][a-z0-9_]{0,63}$`: a lowercase letter, then lowercase letters, digits and underscores, up to 64 characters.

<!-- feature: vector-series -->

## Attributes: scalar and vector

A node carries attributes of two kinds, each with a declared type:

| Kind | Types | What it holds |
|---|---|---|
| **Scalar** | `bool`, `i64`, `f64`, `string`, `bytes`, `timestamp`, `duration`, `node_ref`, `decimal(p,s)`, an `enum` type, a `record` type | One value |
| **Vector** | `vector<T>` for any of them | A sequence of cells along the node's key axis |

An **enum** is a named set of values; a **record** is a flat set of named fields. An attribute declared `--required` must have a value before a node of its type may leave its initial state — an action is refused `REQUIREMENTS_UNMET` until it has one. A `--default` is what an absent attribute reads as: it is evaluated when read, never written into the database. An attribute may be **monotone**: `--monotonicity increasing` refuses a value below the one already stored (`NOT_MONOTONE`); an equal value is accepted.

```text
enum create prio low high
record create evidence amount:i64 note:string
attr create title string --required
attr create amount i64 --monotonicity increasing
attr create budget decimal(10,2) --default 0
attr create log vector<i64>
```

## The key axis

Every node type declares exactly one key type, and every vector attribute of its nodes is indexed by that one axis: all the vectors of a node share it and line up on it.

- A key type is **dense** or **sparse**, and its axis **ordinal** (a sequence number) or **temporal** (a point in time).
- A dense axis numbers cells from 0 as rows are appended. A sparse axis takes explicit keys; an append must be above the vector's last key (`NOT_APPENDABLE`).
- The axis is append-only. A correction is a new cell, not a changed one; what needs to start over is a new node.

A **row** is the set of cells that several of a node's vectors hold *at the same key*; where a vector has no cell at that key, the place is absent, not null.

## Attribute sets

Attributes are grouped into sets, and a node type holds sets, not single attributes:

- a `scalar` set groups scalar attributes — the node's metadata;
- a `table` set groups vector attributes — the target of a row append. `append rows` writes one row to every member of the set, skipping the attributes a row leaves out.

```text
set create host_meta scalar hostname
set create samples table cpu mem_mib
append rows to 0 in samples rows "(" "(" cpu 0.12 , mem_mib 40 ")" , "(" cpu 0.30 , mem_mib 44 ")" ")"
```

A row may open with `skip=<n>`, which leaves `n` keys empty before it.

## Identifiers and counters

| Name | Scope | Meaning |
|---|---|---|
| `node` | database | A node's id: assigned in order of creation, never reused. |
| `k` | node | A cell's key on the node's axis. |
| `epoch` | node | The node's change counter. |
| `lsn` | database | The log sequence number: the journal's total order of everything committed. |
| `schema_epoch` | database | How many schema transactions the database has committed. |

## Next

- [State machines and actions](state-machines.md) — how a node's state moves.
- [Dependencies, guards and time](dependencies-and-guards.md) — what a dependency edge says.
- [Vector telemetry](../tutorials/vector-telemetry.md) — vectors, aligned cursors and kernels in practice.
