---
title: Documentation
description: The product documentation of IcelatteDB: getting started, the concepts behind the model, guides, tutorials and the reference of every command and key.
slug: index
category: index
---

# IcelatteDB documentation

IcelatteDB is a multi-graph, schema-typed, stateful graph database with scalar and vector attributes and deterministic derived state. Nodes carry state machines; actions move them; everything else — a parent's standing, a guard's firing, an index — is derived from the journal and recomputed the same way on every replay.

## Getting started

- [Quickstart](getting-started/quickstart.md) — build, start a Host, connect and run a first schema in a few minutes.
- [Installation](getting-started/installation.md) — what a Host needs, the three layouts it lives in, and the Docker image.
- [A first database](getting-started/first-database.md) — the first ten minutes: schema, writes, actions, reads, scripts and the shell.

## Concepts

- [When to use IcelatteDB](concepts/when-to-use.md) — the work it is for, the classes of system it is chosen beside and what each does better, and what is not in this version.
- [Architecture](concepts/architecture.md) — one Host, a kernel and a journal per database, the listeners behind one policy, derived state, the clients.
- [The data model](concepts/data-model.md) — Hosts, databases, graphs, the composition forest and the dependency DAG; node types, attributes and the key axis.
- [State machines and actions](concepts/state-machines.md) — state models, transitions, requirements, actors, effects — and why state is never written directly.
- [Dependencies, guards and time](concepts/dependencies-and-guards.md) — the eight edge kinds, guards with lags and predicates, deadlines, and the engine's own clock.
- [Schema evolution](concepts/schema-evolution.md) — the schema as data, dry runs, deprecation, and the rule that a schema change never deletes data.
- [Security and grants](concepts/security-and-grants.md) — authentication methods, the policy table, roles, scopes and grants over the containment tree.
- [Storage and durability](concepts/storage-and-durability.md) — the journal, checkpoints, columnar parts, time travel and replay identity.

## Guides

- [Configuration](guides/configuration.md) — profiles, configuration files, the search order and relative paths.
- [The command line and the shell](guides/cli-and-shell.md) — the two modes of `icelatte-cli`, scripts, transactions, cursors and live watches.
- [Backup and restore](guides/backup-and-restore.md) — export, import, verification and the rebuild from a snapshot.
- [Audit logging](guides/audit-logging.md) — the log destinations, the security channel, and an auditable export.
- [The pooler](guides/pooler.md) — `icelatte-pooler`, the sidecar that absorbs connection churn.

## Tutorials

- [A workflow with guards and deadlines](tutorials/workflow-pipeline.md) — a project whose state is derived from its tasks.
- [Vector telemetry](tutorials/vector-telemetry.md) — samples as vectors, key-aligned cursors and the cursor kernels.

## Reference

- [Command line](reference/cli.md) — every command of `icelatte` and `icelatte-cli`, values, output and exit statuses.
- [Connection string](reference/connection-string.md) — the URL and keyword forms and every refusal.
- [Configuration keys](reference/config-keys.md) — every key, its range, how a change is applied and what the four profiles set.
- [Error codes](reference/error-codes.md) — every code a refusal carries and what it means.
- [The admin plane](reference/admin-grpc.md) — the gRPC services behind mutual TLS.
- [Metrics](reference/metrics.md) — every metric the admin plane exposes.
- [Changelog](/CHANGELOG.md) — what changed in every version.

## Versions

These pages document one version of IcelatteDB, the version named in the manifest of this documentation. A version's documentation is the documentation at the git tag of that version: nothing in it describes a later or an earlier binary.
