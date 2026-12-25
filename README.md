# IcelatteDB

[![CI](https://github.com/icelatte-io/icelatte/actions/workflows/ci.yml/badge.svg)](https://github.com/icelatte-io/icelatte/actions/workflows/ci.yml)
[![Stage](https://img.shields.io/badge/stage-alpha-orange)](CHANGELOG.md)
[![License](https://img.shields.io/badge/license-Apache--2.0-green)](LICENSE)

**A multi-graph, schema-typed, stateful graph database with scalar and vector
attributes and deterministic derived state — by [Emergenta](https://emergenta.dev).**

IcelatteDB keeps things that have a *state* — a task, an order, a server, a
document under review — in typed graphs, and moves that state only through
declared transitions. Everything else is derived: a parent's standing, a
guard's firing, an index, a metric. A database is one journal; replaying it
rebuilds the same state, byte for byte, every time.

## Why IcelatteDB

- **State is derived, never written.** Actions on typed state machines move a
  node's state; there is no command that sets it. A project closes because its
  tasks are done, not because something remembered to close it.
- **The schema is data, and it is safe to change.** Types, state machines,
  rules and roles live in the database as a typed graph. Every change is a
  dry-runnable transaction, and a schema change never deletes data.
- **Scalars and vectors on one node.** A node carries single values and whole
  series along its key axis — time series, logs, measurements — read through
  cursors and kernels, in text or as Apache Arrow batches.
- **A fixed dependency algebra.** Eight kinds of edge — `and`, `or`, `kofn`,
  `weighted`, `guard`, `inhibit`, `xor`, `mirror` — with guards that carry
  lags and predicates, and deadlines on the engine's own clock.
- **Verifiable by construction.** The journal is the only authority; `verify`
  proves that two replays of a database agree, and a backup is a consistent
  copy of the files with a checksum list.
- **Security in the kernel.** Authenticated sessions, grants over the
  containment tree, TLS at origin, a journaled decision for every command,
  and a security audit that exports and verifies.

## Quickstart

**Install.** Linux on x86-64 or ARM64, with `curl` and a shell and nothing
else — no toolchain. One command downloads a release, checks it against
its checksum and puts `icelatte`, `icelatte-cli` and `icelatte-pooler` on
the `PATH`. The command names its version: before the first stable release
every release is a pre-release, and nothing moves under a `latest`. The
newest one is on the [releases page](https://github.com/icelatte-io/icelatte/releases).

```sh
curl -fsSL https://github.com/icelatte-io/icelatte/releases/download/v0.1.0-alpha.2/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"   # only when the script says that directory is not on the PATH
icelatte --version
```

**Build from source**, for development — a checkout and a Rust toolchain:

```sh
git clone https://github.com/icelatte-io/icelatte.git
cd icelatte
cargo build --release -p icelatte -p icelatte-cli
export PATH="$PWD/target/release:$PATH"
```

Initialize a Host and start it — `init` writes everything a Host needs, and
takes the first subject's password from standard input:

```sh
export ICELATTE_PASSWORD="change-me"
printf '%s\n' "$ICELATTE_PASSWORD" | icelatte init --dir ./my-host --profile dev --tcp 127.0.0.1:7432 --password-stdin
icelatte serve --dir ./my-host          # in a second terminal
```

Connect and apply a first schema — a graph, a state model, and a node type.
The two files are in a checkout, under `examples/quickstart/`; the
[Quickstart](docs/getting-started/quickstart.md) shows them in full:

```sh
export ICELATTE_URL="icelatte://admin@127.0.0.1:7432/demo?tls=verify_full&tls_ca=./my-host/tls/server-cert.pem"
icelatte-cli apply schema examples/quickstart/schema.txt
```

Create two projects, start one, and read it back:

```sh
icelatte-cli script examples/quickstart/tour.txt
icelatte-cli read node /pm/second
```

A node is named by its reference — the UUID the kernel draws at the creation and the creation answers with — or reached again by its path, as here; the reference below is one run's.

```text
node    c81b6a90-3f47-4e2d-9a58-1d4c7b0e6f38
graph   pm
type    project
state   running
epoch   5
parent
scalars:
attr    value
amount  10
title   "Second project"
```

`state` moved from `open` to `running` because the tour fired the action
`start` — and nothing else could have moved it. The full walkthrough, with
every command explained, is the [Quickstart](docs/getting-started/quickstart.md).
**In Docker**, with nothing built: one command starts the image of a
release, naming its version, and the tool runs inside the container:

```sh
docker run -d --name icelatte -e ICELATTE_INIT_PASSWORD=change-me -v icelatte-data:/var/lib/icelatte -v icelatte-config:/etc/icelatte icelattedb/icelatte:0.1.0-alpha.2
docker exec -e ICELATTE_PASSWORD=change-me -e ICELATTE_URL="icelatte://admin@/demo?host=/run/icelatte/icelatte.sock" icelatte icelatte-cli status
```

Or as a service: the install command with `--service --user` installs the
binaries and runs a Host under systemd, no root needed. A Compose file, a
connection over TCP and the service are on the
[Installation](docs/getting-started/installation.md) page.

## Documentation

The documentation lives in this repository, under [`docs/`](docs/README.md),
and documents the version it ships with.

| | |
|---|---|
| **Getting started** | [Quickstart](docs/getting-started/quickstart.md) · [Installation](docs/getting-started/installation.md) · [A first database](docs/getting-started/first-database.md) |
| **Concepts** | [When to use IcelatteDB](docs/concepts/when-to-use.md) · [The data model](docs/concepts/data-model.md) · [State machines and actions](docs/concepts/state-machines.md) · [Dependencies, guards and time](docs/concepts/dependencies-and-guards.md) · [Schema evolution](docs/concepts/schema-evolution.md) · [Security and grants](docs/concepts/security-and-grants.md) · [Storage and durability](docs/concepts/storage-and-durability.md) |
| **Guides** | [Configuration](docs/guides/configuration.md) · [The command line and the shell](docs/guides/cli-and-shell.md) · [Backup and restore](docs/guides/backup-and-restore.md) · [Audit logging](docs/guides/audit-logging.md) · [The pooler](docs/guides/pooler.md) |
| **Tutorials** | [A workflow with guards and deadlines](docs/tutorials/workflow-pipeline.md) · [Vector telemetry](docs/tutorials/vector-telemetry.md) |
| **Reference** | [Command line](docs/reference/cli.md) · [Connection string](docs/reference/connection-string.md) · [Configuration keys](docs/reference/config-keys.md) · [Error codes](docs/reference/error-codes.md) · [The admin plane](docs/reference/admin-grpc.md) · [Metrics](docs/reference/metrics.md) |

## What ships

| Component | What it is |
|---|---|
| `icelatte` | The server — a *Host* that serves many databases over a Unix socket and TCP with STARTTLS |
| `icelatte-cli` | The command-line client and embedded tool: one-shot commands, scripts, and an interactive shell with live watches |
| `icelatte-client` | The Rust client library the tool is built on |
| `icelatte-pooler` | The sidecar that absorbs connection churn between clients and a Host |
| The admin plane | gRPC over mutual TLS: health, metrics, schema dry runs, the checkpoint trigger |
| `docker/` | The server image and the client/server Compose stack |

## Status

IcelatteDB is in its **alpha** stage: the client/server product above is
complete and tested against release binaries; the Java/Kotlin SDK, the MCP
gateway for AI agents, the REST/WebSocket gateway and further SDKs are next.
In alpha, a database written by one version may not open in the next — see
the `BREAKING` lines of the [changelog](CHANGELOG.md) before upgrading.

IcelatteDB is a graph database with a closed set of vectorized kernels, not a
SQL engine: there is no query planner, no JSON type and no document store, no
way to write a state directly, no arbitrary user code inside the database,
and no multi-master distribution.

## Contributing

Issues and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md)
is the entry point — building, testing, and how a change is proposed and
reviewed — and [GOVERNANCE.md](GOVERNANCE.md) documents decision authority
and contribution rules. The engineering documentation — the architecture,
the normative specifications of the model, the wire protocol, the storage
format and the tool surface, and the ledgers — is indexed in
[DEVELOPMENT.md](DEVELOPMENT.md).

## Security

A vulnerability is reported privately; see [SECURITY.md](SECURITY.md).

## License

Apache-2.0 — see [LICENSE](LICENSE). Copyright 2026 Emergenta.
