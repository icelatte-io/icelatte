---
title: A first database
description: The first ten minutes with a database — a schema, writes and actions, reads and time travel, transactions, the shell with a live watch, machine-readable output and more than one database.
slug: getting-started/first-database
category: getting-started
---

# A first database

This page continues the [Quickstart](quickstart.md): a Host is running, `ICELATTE_URL` names the database `demo`, and `schema.txt` and `tour.txt` from `examples/quickstart/` are in the working directory. Every command below works the same way in the client mode and in the embedded mode of `icelatte-cli` — the latter with `--dir <data> --profile dev --db demo` instead of the connection string.

## 1. Apply a schema

A schema file is one operation per line, with `#` for comments and no control flow:

<!-- include: examples/quickstart/schema.txt -->
```text
# The schema of the guide, section "2. A schema".
graph create pm "Project management"
key-type create ordinal dense ordinal
attr create title string
attr create amount i64 --monotonicity increasing
set create task_meta scalar title amount
model create task_flow finalizing --initial open open running done@success failed@failure
transition add start --model task_flow --from open --to running --actor human
transition add complete --model task_flow --from running --to done --actor human
transition add fail --model task_flow --from running --to failed --actor human
node-type create project "Project" --model task_flow --key-type ordinal --set task_meta
```

`schema plan` is the dry run — every operation is checked and nothing is written; `schema apply` commits the file as one transaction, or applies nothing:

```sh
icelatte-cli schema plan schema.txt
icelatte-cli schema apply schema.txt
```

A rejected operation is refused with its reason — an operation that would make a state unreachable, a reference to nothing, a transition that moves backwards — and a plan that rejects anything applies nothing.

## 2. Write, and act

Nodes are created under a graph and a node type, with their attributes; an attribute is written with `set-attr`; and a node's state moves only by an action on a transition. There is no command that writes a state.

```sh
icelatte-cli create-node --graph pm --type project title="First project"
icelatte-cli create-node --graph pm --type project title="Second project"
icelatte-cli set-attr 1 amount 10
icelatte-cli action 1 start
```

```text
node  0
node  1
node  1
set   true
node       1
from       open
to         running
spawned    []
cancelled  0
```

Node ids start at 0. The action's answer names the node, the state it left and the state it reached, and what its effects did.

## 3. Read, and read the past

```sh
icelatte-cli read-node 1        # the node: its state and its scalar attributes
icelatte-cli snapshot --graph pm     # every node, edge and cell of a graph, as of one epoch
icelatte-cli history 1          # what the journal holds for the node
icelatte-cli blockers 1         # what holds the node back
icelatte-cli cursor --attr title     # every cell of one attribute
```

```text
$ icelatte-cli history 1
lsn  kind        detail                           author
23   node_added  created as a root
24   attr_set    `title` = Str("Second project")
28   attr_set    `amount` = I64(10)
32   action      `start` open → running (Human)   admin

$ icelatte-cli blockers 1
```

`blockers` prints what holds a node back — a requirement that does not hold, a guard that waits for its source; for a node nothing holds back it prints nothing.

**Time travel.** `snapshot --at-epoch <lsn>` reads a graph as of the last committed transaction at or before that log sequence number. Read at an epoch before the action, the second project is still `open`:

```sh
icelatte-cli --format json snapshot --graph pm --at-epoch 30
```

```text
{"epoch":30,"kind":"snapshot"}
{"epoch":3,"graph":"pm","kind":"node","node":0,"parent":null,"state":"open","type":"project"}
{"epoch":4,"graph":"pm","kind":"node","node":1,"parent":null,"state":"open","type":"project"}
…
```

The **oldest readable epoch is the last checkpoint's**. A checkpoint is taken explicitly (`icelatte-cli checkpoint`) or when the journal has grown past `storage.checkpoint_journal_bytes` since the last one; an epoch before it is refused, and the message names the oldest readable epoch:

```text
$ icelatte-cli snapshot --graph pm --at-epoch 30
icelatte-cli: NOT_FOUND: oldest readable epoch is 13080 (the retained snapshot) — epoch 30 predates the retained snapshot
```

Without a checkpoint, every epoch of the journal is readable.

## 4. Transactions and streaming scripts

A script runs many commands in one session, one per line. `txn begin`, `txn commit` and `txn rollback` group commands into one transaction: either all of it commits, or nothing does. A script read from a file is checked whole before its first line runs; `script -` reads standard input *as lines arrive*, answering each line before the next is read — a producer sees replies before it closes its input:

```sh
printf 'txn begin\ncreate-node --graph pm --type project title="Streamed atomic"\ntxn commit\n' \
  | icelatte-cli --format json script -
```

```text
{"txn":"open"}
{"node":3}
{"first_lsn":71,"last_lsn":75,"txn":"committed"}
```

A line that fails stops the script, names the file and the line, and rolls back an open transaction; what committed before it stands, and its output has already been printed.

## 5. The shell

`icelatte-cli shell` holds one session open — over the connection, or on a data directory — until `.quit` or end of input. On a terminal it prompts; the dot-commands `.help`, `.format`, `.watches` and `.quit` belong to the shell, and every command of the tool works in it. Three things need the session a shell holds:

- **A live watch.** `watch sub` subscribes; events committed by any session, this one included, print as they happen while the shell is idle. `watch unsub <id>` stops it.
- **A transaction across lines.** `txn begin` on one line, commands on the next, `txn rollback` or `txn commit` later. A refused command returns to the prompt and does not end the session.
- **A cursor paged by hand.** `cursor open` prints an id; `cursor fetch <id> --rows n` returns a page at a time; `cursor close <id>` releases it.

A session on the database of the quickstart (its output, with prompts omitted):

```text
$ icelatte-cli shell
watch sub --kinds state
watch_id       1
current_epoch  46
subscribed     true
create-node --graph pm --type project title="Third project"
node  2
txn begin
txn  open
[watch 1] lsn=51 kind=state node=2
set-attr 2 title Renamed
node  2
set   true
txn rollback
txn  rolled_back
read-node 2
node    2
graph   pm
type    project
state   open
epoch   3
parent
scalars:
attr   value
title  "Third project"
cursor open --attr title
cursor  1
cursor fetch 1 --rows 2
node  k  lsn  value
0     0  19   "First project"
1     0  24   "Second project"
cursor fetch 1 --rows 2
node  k  lsn  value
2     0  49   "Third project"
cursor close 1
cursor  1
closed  true
watch unsub 1
watch_id      1
unsubscribed  true
.quit
```

The rolled-back transaction left the third project's title as it was.

## 6. Machine-readable output

`--format json` before the command prints one JSON object per record on standard output; diagnostics and logs stay on standard error. Text and JSON carry the same fields.

```sh
icelatte-cli --format json read-node 1
```

```text
{"epoch":5,"graph":"pm","node":1,"parent":null,"scalars":{"amount":10,"title":"Second project"},"state":"running","type":"project","vectors":[]}
```

## 7. More databases

A session that holds the `administer` right on its database manages the Host's databases over the same connection:

```sh
icelatte-cli database create analytics_db     # born owned by its creator, served at once
icelatte-cli database list
icelatte-cli database status analytics_db
icelatte-cli database drop analytics_db       # refused while a session is open on it
```

A connection string names its database (`/demo` in the URL, `dbname=` in the keyword form), so a second database is a second connection.

## 8. Local administration

Some commands work on the Host's files rather than over a connection, and need the embedded mode — a configuration or a data directory:

```sh
icelatte-cli --dir ./my-host user create alice              # a subject and its password verifier
icelatte-cli --dir ./my-host user list
icelatte-cli --dir ./my-host database export demo --to ./backup     # a consistent backup
icelatte-cli --dir ./my-host --db demo verify                        # replay identity: two fresh copies digest the same
```

The guides take each of them further: [Configuration](../guides/configuration.md), [Backup and restore](../guides/backup-and-restore.md), [Audit logging](../guides/audit-logging.md), and [The command line and the shell](../guides/cli-and-shell.md) for both modes and what the embedded one trusts.
