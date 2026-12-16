---
title: Schema evolution
description: The schema as data inside the database; the dry run; what deprecation does; and the rule that a schema change never deletes data.
slug: concepts/schema-evolution
category: concepts
features: schema-evolution
---

# Schema evolution

The schema of a database is data in that database. Graphs, key types, attributes, state models, transitions, rules, roles and indices are entities of a *schema graph*, changed by schema transactions that are journaled like everything else. Nothing is defined in application code, and nothing is defined on a command line: a predicate, a type or a transition exists only because a schema operation created it.

## Schema transactions

A schema file is one operation per line. `schema plan <file>` is the dry run: every operation is checked, alone and against the live database, and nothing is written. `schema apply <file>` commits the file as **one transaction** — every operation applies, or none does.

```sh
icelatte-cli schema plan schema.txt
icelatte-cli schema apply schema.txt
```

A plan answers with one line per operation and its verdict; a rejection names the rule that refused it and, where live data is involved, the path to that data:

```text
op  accepted  error                                                                       r13
0   false     R13 guarded-evolution rejection (rule id and live-reference path attached)  R13_IN_USE: graph `pm` has 2 live nodes — deprecate, drain, then drop
```

Because the dry run runs the same checks as the commit, a plan that accepts everything is a commit that applies everything.

<!-- feature: schema-evolution -->

## What may change

| Change | How |
|---|---|
| Add a graph, a key type, an enum, a record, an attribute, a set, a model, a state, a transition, a node type, an index, a rule, a role | The corresponding `… create` operation |
| Add or remove a field of a record | `record add-field` and `record remove-field` |
| Change the timing of a transition | `transition alter-timing <key> [--lag <ms>] [--deadline <ms> --on-deadline <t>]` |
| Change the codec of an attribute | `attr alter-codec` |
| Add a set to a node type, or detach one | `node-type alter <type> --add-set <set>` and `--remove-set <set>` |
| Deprecate an attribute, a node type | `attr deprecate <key>`, `node-type deprecate <type>` |
| Remove an attribute, a graph, an index, a rule | `attr remove`, `graph drop`, `index drop`, `rule remove` — refused while live data depends on it |

Every state a model declares must be reachable from its initial state, so a new state arrives together with a transition that leads to it.

## A schema change never deletes data

This is the rule the whole mechanism turns on: **a schema transaction may add, deprecate, tighten, restructure and remove definitions; it never deletes a cell, a node or an edge.** Data dies only by an explicit data command — `delete-node`, `unlink`.

Removal is therefore a process of three steps:

1. **Deprecate.** `attr deprecate <key>` refuses every *new* use of the attribute and touches nothing that exists. A cell that holds it is still read; a write of a new one is refused:

   ```text
   icelatte-cli: SCHEMA: attributes of the type still in use: title — attribute `amount` is deprecated — no new cell may hold it; cells that hold it are untouched
   ```

2. **Drain.** What exists leaves in its own time — a node moves out of a deprecated state, a cell is superseded. Nothing new arrives.

3. **Remove.** `attr remove <key>` — refused with `R13_IN_USE` for as long as anything live still depends on the definition: a cell, a node, a rule, an index, an attribute set. A definition nothing holds is the only thing a schema operation removes.

```text
0   false     R13_DRAIN: attribute `title` must be deprecated before removal
0   false     R13_IN_USE: attribute `amount` referenced by set `task_meta`
```

The same guard covers a graph with live nodes, a state a node sits in, a type a node has, a rule another rule reads.

## Tightening

A rule that becomes stricter binds future writes only. History is never re-validated against a later rule: an action that was legal when it fired stays legal, and a cell written under an earlier rule stays as it is. What needs a different past is a new instance.

## Reading the schema

- `icelatte-cli schema dump` prints the catalog, section by section, with each attribute's type, whether it is required, its monotonicity and whether it is deprecated.
- `schema bundle list` names the schema bundles that ship with the product, and `schema bundle install <name>` installs one, idempotently: `process-mgmt`, `state-driver` and `analytics`.
- `schema_epoch`, shown by `status`, counts the schema transactions a database has committed.

## Next

- [The command line](../reference/cli.md) — every schema operation and the file grammar.
- [State machines and actions](state-machines.md) — the entities a model is built from.
