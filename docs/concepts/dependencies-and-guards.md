---
title: Dependencies, guards and time
description: The eight kinds of dependency edge, what each says about source and target; guards with their lags and predicates; and the database's own clock.
slug: concepts/dependencies-and-guards
category: concepts
features: derived-state
---

# Dependencies, guards and time

A dependency edge says how one node — the *target* — depends on another, the *source*. Edges form a directed acyclic graph over the whole database, may cross graphs, and are one of eight fixed kinds:

```sh
icelatte-cli link <source> <target> --kind <kind> [--aux <n>] [--guard <sigma>,<tau>[,lag=<ms>][,predicate=<key>]]
icelatte-cli unlink <edge id>
```

`link` answers with the edge's id; `snapshot` lists every edge.

## The eight kinds

| Kind | Parameters | What it says |
|---|---|---|
| `and` | — | The target's dependencies are met when **every** `and` source has succeeded |
| `or` | — | … when **at least one** `or` source has succeeded |
| `kofn` | `--aux <k>` | … when **at least k** of the `kofn` sources have succeeded |
| `weighted` | a weight per edge | … when the succeeded sources carry the whole weight; the `weighted` edges into one target share a weight of exactly one |
| `guard` | `--guard <sigma>,<tau>` | When the source is in state `<sigma>` — and the edge's predicate holds on it — the transition `<tau>` fires on the target |
| `inhibit` | — | A veto: the target is held back while its source has not succeeded |
| `xor` | — | The branches of a decision: exactly one proceeds |
| `mirror` | — | The target takes every state its source reaches |

A source has *succeeded* when it has reached a success terminal of its state model. Only nodes of `finalizing` models take part in `and`, `or`, `kofn` and `weighted` edges, as source and as target; `guard`, `mirror` and `weighted` edges also accept nodes of `endless` models. The groups combine: where a target has edges of several requirement kinds, each group must be met.

**What a deficit does.** `blockers of <address>` names what holds the node back — `dependency_deficit` for the four requirement kinds, `inhibited` for a veto — with a count such as `1/3 sources satisfied`. In this version a deficit is reported and does not by itself refuse an action: a person who fires a transition by hand is answered; the engine's own firings — guards — are gated by the rules of the transition they fire.

```sh
icelatte-cli blockers of 00000000-0000-4000-8000-000000000004
```

```text
kind                transition  detail
dependency_deficit  publish     KOFN dependency deficit for `publish`: 1/3 sources satisfied
dependency_deficit  reject      KOFN dependency deficit for `reject`: 1/3 sources satisfied
```

![The eight kinds of edge, one figure for each](../assets/eight-kinds-of-edge.svg)

<!-- feature: derived-state -->

## Guards

A guard is the edge that lets one node's state move another's. It names a state of the source and a transition of the target:

```sh
icelatte-cli link 00000000-0000-4000-8000-000000000002 to 00000000-0000-4000-8000-000000000001 as guard with guard done , settle
```

*A guard is evaluated whenever an input of its truth changes:* when the edge is asserted, when the source moves, and when a cell is written that the edge's predicate — or the requirements of the transition it fires — reads. So a guard is level-triggered, not an event:

- An edge asserted while its condition already holds is evaluated at once.
- A guard whose transition is blocked — by a rule that does not hold — fires the moment the block clears.
- The state decides, not the moment the edge was asserted.

### The lag

`,lag=<ms>` on the edge is a cooling-off. It counts from the moment the guard arms — the first evaluation that finds the condition holding — and the transition cannot fire before it has elapsed. If the condition stops holding, the guard disarms and forgets the time; when it holds again, the lag starts over. `blockers` reports the time still to wait:

```text
kind         transition  detail
lag_pending  escalate    guard lag for `escalate`: source 0 is in `active`, 667ms remaining
```

### The predicate

`,predicate=<key>` names a **rule** declared once in the schema, evaluated on the *source*. A predicate is schema, never a call on a command line: `--guard` separates its parts with commas, and a call written there is cut by them.

```text
rule create amount_gte_5 attr_cmp(amount,gte,5)
```

```sh
icelatte-cli link 00000000-0000-4000-8000-000000000002 to 00000000-0000-4000-8000-000000000003 as guard with guard failed , auto_settle with lag 5000 with predicate amount_gte_5
```

### What a guard respects

The transition a guard fires must be one the engine arms — a transition declared without actors. A guard that names any other transition is refused when it is asserted, naming the ones the target's model has:

```text
icelatte-cli: SCHEMA: sigma must be a state of `project_flow` (active, archived, closed, open); tau must be an engine-armed transition of `task_flow` () — GUARD reference `tau=fail` unresolved
```

The guard waits for that transition's requirements to hold, and the transition's own `--lag`, if it has one, applies beside the edge's. A person who invokes such a transition is refused (`FORBIDDEN`).

The tutorial [A workflow with guards and deadlines](../tutorials/workflow-pipeline.md) builds a project that closes itself when its tasks are done.

## Time

The database keeps its own time. It is not the wall clock:

- **The engine has one clock**, its timer wheel. Lags and deadlines are counted on it, and no predicate can read any other time.
- **A served Host advances journal time** on a fixed interval — `engine.timer_wheel_tick_ms` in the configuration. A client that holds `administer` moves it by hand with `advance time to <to_us>`, forward only.
- **Journal time is journaled.** A deadline's firing is a record like any other; a replay meets it at the same moment, and two databases fed the same journal finish with the same state and the same timers.
- **A predicate reads time as an age.** `epoch_gte(attr, age_us)` asks how much journal time has passed since an attribute was last written.

| Flag | Where | Counts from | Elapsing |
|---|---|---|---|
| `--lag <ms>` | a transition | the node entering the transition's `from` state | the transition *may* fire |
| `--lag <ms>` | a guard edge | the guard arming | the guard *may* fire |
| `--deadline <ms>` and `--on-deadline <t>` | a transition | the node entering the transition's `from` state | the engine fires `t` |

A transition may carry both a lag and a deadline. A deadline whose node has left the `from` state fires nothing.
