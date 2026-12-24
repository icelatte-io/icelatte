---
title: A workflow with guards and deadlines
description: A project whose state is derived from its tasks — a guard on every task, a rule on the project — and a task that goes overdue by itself.
slug: tutorials/workflow-pipeline
category: tutorials
---

# A workflow with guards and deadlines

This tutorial builds a small project tracker in which nothing has to be told to update the project: each task carries a guard edge to its project, and the project closes itself the moment its last task is done. A second database shows the other way state moves without a command — a deadline.

It continues the [Quickstart](../getting-started/quickstart.md): a Host is running and `ICELATTE_URL` names a database. Every file it uses is under `examples/workflow/` in the repository, and `examples/run.sh` runs the whole tutorial against a Host and checks its answers.

## The schema

`examples/workflow/schema.txt`:

<!-- include: examples/workflow/schema.txt -->
```icelatte-schema
graph create pm "Project management"
key-type create ordinal dense ordinal
attr create title string
set create item_meta scalar title

model create project_flow finalizing --initial open open active closed@success archived@failure
transition add activate --model project_flow --from open --to active --actor human
transition add abandon --model project_flow --from active --to archived --actor human
transition add settle --model project_flow --from active --to closed --require all_tasks_done
node-type create project "Project" --model project_flow --key-type ordinal --set item_meta

model create task_flow finalizing --initial open open running done@success failed@failure
transition add start --model task_flow --from open --to running --actor human
transition add complete --model task_flow --from running --to done --actor human
transition add fail --model task_flow --from running --to failed --actor human
node-type create task "Task" --model task_flow --key-type ordinal --parent project --set item_meta

rule create all_tasks_done children_state(success,all)
```

Three things in it do the work:

- **`settle` has no actor.** `activate` and `abandon` are fired by people; `settle` is the engine's to fire — from a guard. It requires `all_tasks_done`.
- **`all_tasks_done` reads the project's children.** `children_state(success,all)` holds when every child of the node has reached a success terminal — and it is re-read whenever a child moves.
- **A task is created under a project.** `--parent project` makes the type a child type of `Project`, so a task cannot be created as a root.

Apply it to a fresh database:

```sh
icelatte-cli database create workflow
icelatte-cli --connect "icelatte://admin@127.0.0.1:7432/workflow?tls=verify_full&tls_ca=./my-host/tls/server-cert.pem" \
    schema apply examples/workflow/schema.txt
```

Below, `icelatte-cli` stands for the connection to `workflow`.

## A project and its tasks

`examples/workflow/tasks.txt` is the whole first part as one script — create a project and two tasks under it, activate the project, link a guard from every task, and read what holds the project back. A node is named by its *reference* — a UUID in the layout of version 4, drawn at the creation or given with `--reference`; the script gives each of its nodes one, so that its lines can name it:

<!-- include: examples/workflow/tasks.txt -->
```icelatte-script
# A node is named by its reference — a UUID in version 4's layout — and the
# lines below name the nodes they made: the release `00000000-0000-4000-8000-000000000001`, its tasks
# `00000000-0000-4000-8000-000000000002` and `00000000-0000-4000-8000-000000000003`. A creation that is given no reference draws one.
create-node --reference 00000000-0000-4000-8000-000000000001 --graph pm --type project title="Release 1.0"
create-node --reference 00000000-0000-4000-8000-000000000002 --graph pm --type task --parent 00000000-0000-4000-8000-000000000001 title="Write the docs"
create-node --reference 00000000-0000-4000-8000-000000000003 --graph pm --type task --parent 00000000-0000-4000-8000-000000000001 title="Cut the release"
action 00000000-0000-4000-8000-000000000001 activate
link 00000000-0000-4000-8000-000000000002 00000000-0000-4000-8000-000000000001 --kind guard --guard done,settle
link 00000000-0000-4000-8000-000000000003 00000000-0000-4000-8000-000000000001 --kind guard --guard done,settle
blockers 00000000-0000-4000-8000-000000000001
action 00000000-0000-4000-8000-000000000002 start
action 00000000-0000-4000-8000-000000000002 complete
blockers 00000000-0000-4000-8000-000000000001
action 00000000-0000-4000-8000-000000000003 start
action 00000000-0000-4000-8000-000000000003 complete
read-node 00000000-0000-4000-8000-000000000001
history 00000000-0000-4000-8000-000000000001
```

```sh
icelatte-cli schema apply examples/workflow/schema.txt   # once, as above
icelatte-cli script examples/workflow/tasks.txt
```

The guards are the lines that matter. `link 00000000-0000-4000-8000-000000000002 00000000-0000-4000-8000-000000000001 --kind guard --guard done,settle` says: *when the first task — the node 00000000-0000-4000-8000-000000000002 — is in `done`, fire `settle` on the project, the node 00000000-0000-4000-8000-000000000001.* The same goes for the second task. Both guards are evaluated as soon as they are asserted, and this is what they find:

```sh
icelatte-cli blockers 00000000-0000-4000-8000-000000000001
```

```text
kind           transition  detail
unmet_rule     settle      requirement `all_tasks_done` unmet for transition `settle`
pending_guard  settle      guard pending for `settle`: source 00000000-0000-4000-8000-000000000002 must reach `done`
pending_guard  settle      guard pending for `settle`: source 00000000-0000-4000-8000-000000000003 must reach `done`
```

Nothing is wrong: the project is simply not done. One line for the rule that does not hold yet, and one for every guard still waiting for its source.

## The tasks complete, and the project closes

The first task runs and completes. Now one guard has fired — its source is `done` — but the rule still does not hold:

```sh
icelatte-cli blockers 00000000-0000-4000-8000-000000000001
```

```text
kind           transition  detail
unmet_rule     settle      requirement `all_tasks_done` unmet for transition `settle`
pending_guard  settle      guard pending for `settle`: source 00000000-0000-4000-8000-000000000003 must reach `done`
```

The second task completes. Both guards have fired, the last child has reached `done`, `all_tasks_done` turns true — and `settle` fires, by the engine's authority:

```sh
icelatte-cli read-node 00000000-0000-4000-8000-000000000001
```

```text
node    00000000-0000-4000-8000-000000000001
graph   pm
type    project
state   closed
epoch   9
parent
scalars:
attr   value
title  "Release 1.0"
```

No command told the project to close. Its state is a consequence of what was recorded for its tasks, and a replay of the journal closes it again at the same point. `history 00000000-0000-4000-8000-000000000001` records the derived guard firing alongside the project's journaled events:

```sh
icelatte-cli history 00000000-0000-4000-8000-000000000001
```

```text
…
…   guard_fired  guard fired `settle` active → closed  guard
```

A person who tries to close it by hand is refused — `settle` is not theirs to fire:

```sh
icelatte-cli action 00000000-0000-4000-8000-000000000001 settle
```

```text
icelatte-cli: FORBIDDEN: engine-only transition: fired by a guard edge or a deadline timer, never by a direct action — transition `settle` is not invokable by actor Human
```

## A deadline

Deadlines are the other way the engine moves a state. `examples/workflow/deadline-schema.txt` declares a task that must be started within 1.5 seconds of its creation, or goes `overdue`:

<!-- include: examples/workflow/deadline-schema.txt -->
```icelatte-schema
graph create pm "Project management"
key-type create ordinal dense ordinal
attr create title string
set create item_meta scalar title
model create task_flow finalizing --initial open open running done@success overdue@failure
transition add start --model task_flow --from open --to running --actor human
transition add complete --model task_flow --from running --to done --actor human
transition add kickoff --model task_flow --from open --to running --deadline 1500 --on-deadline overdue
transition add overdue --model task_flow --from open --to overdue --actor human
node-type create task "Task" --model task_flow --key-type ordinal --set item_meta
```

`kickoff` is `start`'s timed twin: it is armed when the node enters `open`, and when its deadline elapses without a firing the engine fires `overdue` instead. (The clock under a served Host advances in ticks of `engine.timer_wheel_tick_ms`, and a Host in production would carry a deadline of minutes or days, not seconds.)

On a second database, create a task nobody starts:

<!-- include: examples/workflow/deadline-create.txt -->
```icelatte-script
create-node --reference 00000000-0000-4000-8000-000000000001 --graph pm --type task title="A task nobody starts"
read-node 00000000-0000-4000-8000-000000000001
```

```sh
icelatte-cli database create deadline
icelatte-cli --connect "icelatte://admin@127.0.0.1:7432/deadline?tls=verify_full&tls_ca=./my-host/tls/server-cert.pem" \
    schema apply examples/workflow/deadline-schema.txt
```

```sh
icelatte-cli script examples/workflow/deadline-create.txt
```

```text
node  00000000-0000-4000-8000-000000000001
node    00000000-0000-4000-8000-000000000001
graph   pm
type    task
state   open
…
```

Wait two seconds, then read again:

<!-- include: examples/workflow/deadline-read.txt -->
```icelatte-script
read-node 00000000-0000-4000-8000-000000000001
history 00000000-0000-4000-8000-000000000001
```

```sh
icelatte-cli script examples/workflow/deadline-read.txt
```

```text
node    00000000-0000-4000-8000-000000000001
graph   pm
type    task
state   overdue
…
lsn  kind        detail                                               author
63   node_added  created as a root
64   attr_set    `title` = Str("A task nobody starts")
480  deadline_fired  `kickoff`'s deadline fired `overdue` open → overdue  timer
```

The last line is the deadline's own record, with `timer` as its author.

## Going further

- **A cooling-off.** `--lag <ms>` on a transition — or `,lag=<ms>` on a guard edge — makes it wait after arming; `blockers` reports the time still to run.
- **A condition on the source.** `,predicate=<key>` on a guard names a rule evaluated on the source, so a guard fires only when the source is in the state *and* the rule holds.
- **A spawn.** `--effect spawn:<type>` on a transition creates a child of that type under the acting node when the transition fires.
- **A different kind of dependency.** `and`, `or`, `kofn`, `inhibit`, `xor`, `mirror` and `weighted` edges say other things about source and target: [Dependencies, guards and time](../concepts/dependencies-and-guards.md).

## Run it

`examples/run.sh` starts a Host from the binaries at hand and runs this tutorial and the others, failing on the first answer that differs from these pages:

```sh
cargo build --release -p icelatte -p icelatte-cli
examples/run.sh
```
