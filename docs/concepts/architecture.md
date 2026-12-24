---
title: Architecture
description: The parts of IcelatteDB and how they fit — one Host, a kernel and a journal per database, the listeners behind one policy, derived state, and the clients.
slug: concepts/architecture
category: concepts
features: derived-state
---

# Architecture

IcelatteDB is one server process, the **Host**, and the clients that reach it: the command-line tool, directly or through the pooler. This page is the map of the parts that the other pages describe one at a time.

## One Host, many databases

```text
Host → database → graph → node
```

| Level | What it is |
|---|---|
| **Host** | One server process and one data directory. It serves many databases. |
| **Database** | An isolated storage domain: its own schema, its own journal and its own node references. Nothing references across databases. |
| **Graph** | A namespace inside a database — a *graph schema* — with node types, state models, rules and indices of its own. |
| **Node** | One thing tracked by the database: a project, a task, a server, an order. |

A database is created while the Host runs, over the wire (`create database`), and is served from that moment; nothing in the Host is restarted for it.

## A kernel and a clock per database

Every registered database that is present opens on **its own kernel thread** when the Host starts. The kernel is where every command lands: it checks the session's grant, applies the schema, moves a node's state through a declared transition, and appends the result to the journal.

Time inside a database is the engine's own. A **timer wheel** advances on the kernel's thread, by `engine.timer_wheel_tick_ms`; the wall clock is never read to decide what is due. A deadline or a lag armed before a restart fires after it at the moment it would have fired without it, for a checkpoint writes the database's machine facts beside its snapshot: journal time, every armed guard and its arming moment, the wheel's entries.

There is **one writer per database**. A database is opened by one process at a time — a running Host, or a command working on the directory — and a second open is refused by name.

## The journal is the only authority

Every committed unit — a command, a transaction, a timer's firing, a schema change — is appended to the journal and synced before it is answered. Nothing else is authoritative:

- a **checkpoint** folds what the journal holds into derived files — a snapshot of the structure, columnar parts for the attributes, a new generation of the manifest that names them;
- at a **restart** the last snapshot is read and the journal replayed from the checkpoint that wrote it, and the same records give the same state — which `verify` proves by replaying a database twice and comparing;
- a **backup** is a consistent copy of the files with a checksum list, and a damaged file is rebuilt from the journal or refused, never guessed around.

## State is derived

A node's state moves only through a declared transition — fired by an action, by a guard edge, or by a deadline timer. Everything that follows from the records is computed from the journal and never written: a parent's standing, a guard's firing, an index, a metric. The [data model](data-model.md) names the two relations a node stands in, [state machines](state-machines.md) the transitions, and [dependencies, guards and time](dependencies-and-guards.md) the algebra that derives.

## The listeners, and security in the kernel

The Host listens on a Unix socket and, when asked, on TCP with STARTTLS. For each listener the **policy table** decides which subjects may authenticate and how: by a password (SCRAM-SHA-256), by a client certificate, by the pooler's token, or by the credentials the kernel gives a local socket's peer. Every command of a session is then checked in the kernel against the subject's **grants** over the containment tree — there is no path around it, for the tool is checked like any other client. Every decision on a command, allowed or refused, is written to the database's journal. The Host's **security log** carries the authentications and the changes to subjects; it exports with a digest and verifies.

Beside the data plane there is an **admin plane**, over TLS at origin with a client certificate: health, metrics and schema administration for operators. Its subjects and its certificate are the operator's to create.

## The clients

- **`icelatte-cli`** is a network client (`--connect`, or the variable `ICELATTE_URL`) and an embedded tool (`--dir`): the same commands, the same output, the second mode opening the database as its own writer.
- **`icelatte-pooler`** is a sidecar in front of a Host that absorbs connection churn: clients come and go, and their sessions with the Host stay.

## Under systemd, or in a terminal

`icelatte service install` runs the Host as a systemd service — a user's own, or the system's — kept running across failures; `icelatte serve` runs it in a terminal, the developer's way. Both read the same files: the [installation](../getting-started/installation.md) page describes the three layouts.

## Next

- [Storage and durability](storage-and-durability.md) — the journal, the checkpoints and the parts, in depth.
- [Security and grants](security-and-grants.md) — the policy table, the scopes, a grant's reach.
- [The pooler](../guides/pooler.md) — what it does to the wire and what a client can count on.
