---
title: Quickstart
description: Build IcelatteDB, start a Host, connect the command-line client and run a first schema with data, an action and a read.
slug: getting-started/quickstart
category: getting-started
features: installation
---

# Quickstart

This page goes from a source checkout to a running database in four steps: build, initialize and start, connect, then apply a schema and work with data. It needs Linux on x86-64 or ARM64 and a Rust toolchain — `rustup` with the stable channel; the repository names the channel it builds with. Docker is an alternative for the server, described at the end. A release needs no toolchain: one command installs the binaries, as the [Installation](installation.md) page begins, and the steps are the same from `2.`.

## 1. Build

```sh
git clone https://github.com/icelatte-io/icelatte.git
cd icelatte
cargo build --release -p icelatte -p icelatte-cli
```

The build leaves two binaries in `target/release/`:

| Binary | What it is |
|---|---|
| `icelatte` | The server — a *Host* that serves databases over a Unix socket and over TCP, and the commands that initialize and configure one |
| `icelatte-cli` | The command-line client: it connects to a running Host over the network, or works on a data directory directly |

```sh
export PATH="$PWD/target/release:$PATH"
icelatte-cli --version
```

```text
icelatte-cli 0.1.0-alpha.3
```

## 2. Initialize and start a Host

`icelatte init` writes everything a Host needs to start — the configuration, the policy table, the identity map, the registry, a first database named `demo`, a first subject named `admin`, and with `--tcp` a self-signed development certificate — into a directory. The password of the first subject is read from standard input; it is never a command-line argument.

```sh
export ICELATTE_PASSWORD="change-me"
printf '%s\n' "$ICELATTE_PASSWORD" | icelatte init \
    --dir ./my-host \
    --profile dev \
    --tcp 127.0.0.1:7432 \
    --password-stdin
```

```text
config        /home/alex/my-host/config.toml
profile       dev   as config.toml, every key in the file
data          /home/alex/my-host
database      demo   id 1
subject       admin   the role `owner`: every scope, on `demo`
socket        /run/user/1000/icelatte-3e49bed17863c64c.sock
tcp           127.0.0.1:7432   STARTTLS at origin
certificate   /home/alex/my-host/tls/server-cert.pem   SELF-SIGNED, for development only — a Host on a network brings its own (auth.tls_cert_file, auth.tls_key_file)

to start:   icelatte serve --dir /home/alex/my-host
to connect: database `demo` as `admin`, by scram_sha_256 with its password, on the socket above, or on 127.0.0.1:7432 after STARTTLS (trust the certificate above, or ask a client for tls = require)
a second subject: icelatte-cli --dir /home/alex/my-host create user <name>
starter schemas: icelatte-cli --dir /home/alex/my-host --db demo list bundles
```

A second terminal starts the Host:

```sh
icelatte serve --dir ./my-host
```

```text
icelatte 0.1.0-alpha.3 serving demo on /run/user/1000/icelatte-3e49bed17863c64c.sock (SIGINT or SIGTERM stops it)
```

## 3. Connect

The client takes a connection string — a URL, or `key=value` words — through `--connect` or the variable `ICELATTE_URL`. A TCP connection names its TLS mode explicitly; `verify_full` checks the server's certificate against the file `init` wrote.

```sh
export ICELATTE_URL="icelatte://admin@127.0.0.1:7432/demo?tls=verify_full&tls_ca=./my-host/tls/server-cert.pem"
icelatte-cli status
```

```text
key                             demo
version                         0.1.0-alpha.3
database_id                     1
generation                      1
…
```

`status` answers with the database's live facts; `icelatte-cli --help` lists every command.

## 4. A schema, data, an action and a read

A schema file is one operation per line. The one below declares a graph, a key type, two attributes and the set that groups them, a state model with three states and three transitions, and a node type that puts all of it together:

<!-- include: examples/quickstart/schema.txt -->
```icelatte-schema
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

`plan schema` is the dry run — one verdict per operation, nothing written; `apply schema` commits the whole file as one transaction:

```sh
icelatte-cli plan schema schema.txt
icelatte-cli apply schema schema.txt
```

```text
op  accepted  error  r13
0   true
…
9   true
ops           10
schema_epoch  3
```

A node is named by its *reference*: a UUID in the layout of version 4, drawn by the kernel when the node is created, or given to it `with reference`. Every command that names a node takes an address — the reference, a path such as `/pm/second`, or an alias — and every answer names the node by its reference.

A *script* runs many commands in one session, one per line. This one creates two projects, named and given references of their own, stores an attribute, fires the transition `start` on the second project, and reads it back by its path:

<!-- include: examples/quickstart/tour.txt -->
```icelatte-script
# A first database in one session. After `apply schema schema.txt`:
#   icelatte-cli --connect "<url>" script tour.txt
# The projects are named — `first` and `second` — and a node is named again
# by its path, `/<graph>/<name>` for a root of a graph. A creation may give
# its reference too — a UUID in version 4's layout.
create node first of type project in graph pm with reference 00000000-0000-4000-8000-000000000001 set title 'First project'
create node second of type project in graph pm with reference 00000000-0000-4000-8000-000000000002 set title 'Second project'
set node /pm/second amount 10
fire start on /pm/second
read node /pm/second
history of /pm/second
```

```sh
icelatte-cli script tour.txt
```

```text
node  00000000-0000-4000-8000-000000000001
node  00000000-0000-4000-8000-000000000002
node  00000000-0000-4000-8000-000000000002
set   true
node       00000000-0000-4000-8000-000000000002
from       open
to         running
spawned    []
cancelled  0
node    00000000-0000-4000-8000-000000000002
graph   pm
type    project
state   running
…
lsn  kind        detail                           author
23   node_added  created as a root
24   attr_set    `title` = Str("Second project")
31   attr_set    `amount` = I64(10)
38   action      `start` open → running (Human)   admin
```

The first two lines are the references the two creations were answered with — the references the script gave. The action moved the second project from `open` to `running`, and `history` shows what the journal holds for it — each line with the log sequence number that committed it.

`read node` shows a node's state and its scalar attributes; `snapshot` shows a whole graph as of one epoch; `cursor of column` lists every cell of one attribute:

```sh
icelatte-cli read node 00000000-0000-4000-8000-000000000002
icelatte-cli snapshot in graph pm
icelatte-cli cursor of column title
```

```text
node    00000000-0000-4000-8000-000000000002
graph   pm
type    project
state   running
epoch   5
parent
scalars:
attr    value
amount  10
title   "Second project"

kind   snapshot
epoch  40
nodes:
kind  node                                  graph  type     state    epoch  parent
node  00000000-0000-4000-8000-000000000001  pm     project  open     3
node  00000000-0000-4000-8000-000000000002  pm     project  running  5
scalars:
kind    node                                  attr    k  lsn  value
scalar  00000000-0000-4000-8000-000000000001  title   0  16   "First project"
scalar  00000000-0000-4000-8000-000000000002  amount  0  31   10
scalar  00000000-0000-4000-8000-000000000002  title   0  24   "Second project"

node                                  k  lsn  value
00000000-0000-4000-8000-000000000001  0  16   "First project"
00000000-0000-4000-8000-000000000002  0  24   "Second project"
```

## 5. Stop

`Ctrl-C` in the server's terminal — or `SIGTERM` to the process — stops the Host cleanly: every database is closed and the socket and the pid file are removed. The next `icelatte serve --dir ./my-host` reopens the data and answers with the same state.

## With Docker

The repository carries the image definition and a Compose stack: a `icelatte` service that initializes an empty volume and serves, and a separate `client` service that connects to it over TCP with STARTTLS. `docker/up.sh` builds the image from the release binaries and runs `docker compose` on it:

```sh
cargo build --release -p icelatte -p icelatte-cli
export ICELATTE_INIT_PASSWORD=change-me
docker/up.sh up -d --wait

docker/up.sh run --rm client status
docker/up.sh run --rm client apply schema /work/schema.txt
docker/up.sh run --rm client script /work/tour.txt
docker/up.sh run --rm client read node 00000000-0000-4000-8000-000000000002
```

Data persists in the named volumes across `docker compose down`; `docker/up.sh down -v` deletes it. An interactive session opens with `docker/up.sh run --rm client shell`.

## As a service

On a machine with systemd, one command installs the binaries of the checkout and runs a Host as a service of the current user — no terminal to keep open, started again at every login:

```sh
sh install.sh --service --user
```

[Installation](installation.md#run-as-a-service) has the system's service and every command that keeps one.

## Where to go next

- [A first database](first-database.md) — transactions, cursors, the shell and live watches.
- [The data model](../concepts/data-model.md) and [state machines and actions](../concepts/state-machines.md) — what the schema above declares.
- [A workflow with guards and deadlines](../tutorials/workflow-pipeline.md) — state derived from other nodes.
