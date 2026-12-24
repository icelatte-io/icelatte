---
title: State machines and actions
description: State models, states and terminals; transitions with requirements, actors, timing and effects; why a node's state is never written directly.
slug: concepts/state-machines
category: concepts
features: state-machines derived-state
---

# State machines and actions

A node's state is the one thing about it that is never written directly. It moves by an **action** — a command that fires a **transition** of the node type's state model — or by the engine on the node's behalf: a deadline that elapses, a guard whose condition holds. Everything that reads a state — a parent's standing, an index, what a watcher is told — is derived from those motions and recomputed the same way on every replay.

There is no command that sets a state. That is the design: a state is always the consequence of recorded inputs.

<!-- feature: state-machines -->

## State models

A state model is declared with its states, its initial state and, for a model that finishes, which states are terminals of which class:

```text
model create task_flow finalizing --initial open open running done@success failed@failure
```

| Class | Rule |
|---|---|
| `finalizing` | At least one **success** terminal (`@success`) and one **failure** terminal (`@failure`). A node that reaches a terminal stays there (`TERMINAL` otherwise). Transitions move strictly forward: a transition that would close a cycle, or move to a state no further along, is refused at `schema plan`. |
| `endless` | No terminals. Cycles are legal — a node may go `up → down → up` — and motion is by transitions alone. |

The initial state is never a terminal, and every declared state must be reachable from it: a model with an unreachable state is refused.

## Transitions

A transition is the central object of the model. It names the state it fires from and the state it moves to, and carries four optional things:

```text
transition add complete --model task_flow --from running --to done --actor human
transition add approve --model review_flow --from review --to done --actor agent --payload decision --lag 1000
transition add kickoff --model task_flow --from open --to running --deadline 1500 --on-deadline overdue
transition add open_task --model board_flow --from open --to open --actor human --effect spawn:task
```

| Part | Flag | What it does |
|---|---|---|
| **Requirements** | `--require <rule>` (repeatable) | Named rules that must all hold for the transition to be enabled. |
| **Actors** | `--actor human\|agent` | Who may invoke it as an action; an actor the transition does not name is refused `FORBIDDEN`. Without an actor the transition is the engine's alone: it fires from a guard or a timer, and a person who invokes it is refused the same way. |
| **Payload** | `--payload <record type>` | A record the action carries, stored with the firing. |
| **Timing** | `--lag <ms>`, `--deadline <ms>` with `--on-deadline <transition>` | A lag is a cooling-off: the transition may not fire before it has elapsed since the node entered the `from` state. A deadline fires another transition when this one has not fired in time. |
| **Effects** | `--effect spawn:<type>`, `--effect select_branch`, `--effect cancel_siblings` | What the firing does beyond moving the state. |

### Requirements

A requirement is a **rule** declared once in the schema and named by its key. Rules are built from a fixed set of predicate forms over a node's own attributes, its children's standing and journal time:

```text
rule create has_title attr_present(title)
rule create amount_gte_10 attr_cmp(amount,gte,10)
rule create all_tasks_done children_state(success,all)
```

`attr_present`, `attr_cmp`, `cell_count_gte`, `cell_field_count_gte`, `latest_cmp`, `epoch_gte`, `children_state`, `set_member`, `str_eq` and `str_prefix` are the forms this version knows; a call of any other form is refused. A rule is never defined on a command line — the schema is its only home. A comparison such as `attr_cmp` reads a **monotone** attribute: the attribute must be declared with `--monotonicity increasing` or `decreasing`, or the rule is refused.

### Timing

A node **arms** a timed transition when it enters the transition's `from` state.

- `--lag <ms>` — the transition cannot fire before the lag has elapsed. `blockers` reports the time still to wait (`lag_pending`), and an action inside the lag is refused.
- `--deadline <ms>` with `--on-deadline <transition>` — if the transition has not fired when the deadline elapses, the engine fires the transition named by `--on-deadline`, by its own authority, and records the timer as the author. The node may have left the `from` state meanwhile; then nothing fires.

Time here is the database's own: see [Dependencies, guards and time](dependencies-and-guards.md).

### Effects

- `spawn:<type>` creates a child of the given node type under the acting node. The acting node's type must declare that type as its child type, and the reply lists the ids it created.
- `select_branch` records a decision on a node whose branches are `XOR` edges: the chosen branch proceeds and its siblings are cancelled.
- `cancel_siblings` cancels the siblings of the acting node.

## Actions

An action fires a transition the caller's actor class may invoke:

```sh
icelatte-cli fire complete on 00000000-0000-4000-8000-000000000002                 # a person
icelatte-cli fire approve on 00000000-0000-4000-8000-000000000001 as agent with '{ amount = 10, note = "ok" }'
```

The reply names the node by its reference, the state it left and the one it reached, and what its effects did:

```text
node       00000000-0000-4000-8000-000000000001
from       open
to         open
spawned    ["4e0d7b21-9c36-4f58-8a52-1d6b3e0c5a97"]
cancelled  0
```

An action that cannot fire is refused by name: `REQUIREMENTS_UNMET` lists the rules that fail, `TERMINAL` says the node has finished, `FORBIDDEN` says the actor may not invoke the transition — or that a state lock refuses what the action would write.

## What is recorded

Every firing appends one record to the journal: the node, the transition, who fired it, the state it left and the state it reached. `history of <address>` reads them back:

```text
lsn  kind        detail                           author
23   node_added  created as a root
24   attr_set    `title` = Str("Second project")
28   attr_set    `amount` = I64(10)
32   action      `start` open → running (Human)   admin
```

A deadline's firing is recorded the same way, with `timer` as the author:

```text
480  deadline_fired  `kickoff`'s deadline fired `overdue` open → overdue  timer
```

## Enabled and blocked

A transition is **enabled** on a node when its requirements hold, nothing inhibits it and its guards have fired. `blockers of <address>` says why a node is not moving — a requirement that does not hold, a guard waiting for its source, a lag still running, an inhibition — and prints nothing when nothing holds the node back. A watcher told about `enabled` events learns the moment a node's enabled set changes.

## Going back

In a model that finishes, nothing goes back. A process that needs to repeat is a new instance — a sibling, or a child a transition spawns — with a fresh state and a history of its own; the finished instance keeps its linear history. A state that genuinely cycles — a server that goes up and down — belongs in an `endless` model.

## Next

- [Dependencies, guards and time](dependencies-and-guards.md) — how other nodes and the clock fire transitions.
- [A workflow with guards and deadlines](../tutorials/workflow-pipeline.md) — all of it in one schema.
