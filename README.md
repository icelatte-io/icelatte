# IcelatteDB

> **A multi-graph, schema-typed, stateful graph database with scalar and vector
> attributes, deterministic derived state, and kernel-enforced schema evolution —
> the database itself is the index.**
>
> By [Emergenta](https://emergenta.dev)

[![CI](https://github.com/icelatte-io/icelatte/actions/workflows/ci.yml/badge.svg)](https://github.com/icelatte-io/icelatte/actions/workflows/ci.yml)
[![Version](https://img.shields.io/badge/version-0.1.0--alpha.2-blue)](CHANGELOG.md)
[![Stage](https://img.shields.io/badge/stage-alpha-orange)](engineering/VERSIONING.md)
[![Spec](https://img.shields.io/badge/spec-v1.0%20frozen-blueviolet)](MANIFEST.md)
[![License](https://img.shields.io/badge/license-Apache--2.0-green)](LICENSE)

**Status: `0.1.0-alpha.2` — alpha; M0–M3 and M4.1 (client/server product + second external audit kit) delivered; M4.2 (audit-2 fixes) and M4.3 (SDKs & gateways) next, followed by M5 (hardening & Supervisor V1 gate).** The constitution
(`MANIFEST.md` v0.3), architecture, and all four specs are frozen (v1.0); changes go
through decision entries. The standalone server (`icelatte init` / `serve`), network
client library (`icelatte-client`), dual-mode CLI + interactive shell (`icelatte-cli`),
TLS/STARTTLS, pooler, admin gRPC plane, and Docker Compose stack are working and
verified against release binaries. "Alpha" means storage formats may still change
between cuts — see [`engineering/VERSIONING.md`](engineering/VERSIONING.md) for what each stage
promises. Progress is tracked in [`TASKS.md`](TASKS.md); what changed is in
[`CHANGELOG.md`](CHANGELOG.md).

## What it is

IcelatteDB is a compact, standalone, general-purpose graph database built around a
**Grand-Index architecture**: a composition forest, a dependency DAG, columnar
attribute parts, and derived secondary indices. Reads go through cursors composing
a closed kernel set — there is no query planner.

Its defining property: **state is always derived, never written.** The write domain
has exactly three classes — Δstructure · Δattributes · εactions — and everything
else (node states, aggregates, indices, compiled masks) is a deterministic
projection of an immutable snapshot plus a replay journal.

### Key ideas

- **State is derived, never written** (P2) — actions are the only state-moving
  input; per-node state machines are schema data.
- **Schema is a graph, compiled** (P3) — types, transitions, rules and policies
  live as kernel-validated graph data; a compiler turns them into dispatch masks
  checked at runtime; schema changes are dry-runnable journaled transactions.
- **The journal is the only authority** (P7) — recovery replays to bit-identical
  state; every other structure is a rebuildable, self-healing projection.
- **Scalar + vector attributes** (P5) — per-node key axis turns a node into a
  columnar table; enums and flat records; no JSON type (string + decompose pattern).
- **Fixed edge algebra** (P4) — AND, OR, k-of-n, GUARD, INHIBIT, XOR, MIRROR,
  WEIGHTED; monotone predicates; confluent propagation over concurrent
  subtree-locked writers (P15).
- **One time source** (P8) — the engine's timer wheel; wall-clock predicates are
  structurally impossible.
- **Unbypassable kernel, volatile shell** (P9) — scopes and guarded evolution
  enforced in-core; gateways stay thin protocol clients (P12).
- **Surfaces from day one** — native wire protocol (UDS/TCP), Kotlin SDK,
  first-party pooler, MCP tools for AI agents, REST/WS for humans.

### Non-goals (v1)

No SQL, no query planner, no general OLAP engine, no JSON type, no document
store, no state-write API, no arbitrary user code, no wall-clock predicates,
no ANN/BM25 in core, no multi-master distribution. Full list: `MANIFEST.md` §4.

## Documentation

| Document | Content |
|---|---|
| [`MANIFEST.md`](MANIFEST.md) | Constitution: identity, pillars P1–P16, data model, decision log, glossary |
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | Components, crate layout, data flows, concurrency, security, milestones |
| [`engineering/specs/SPEC-01-schema-graph.md`](engineering/specs/SPEC-01-schema-graph.md) | Schema graph: entities, FSMs, transitions, evolution (frozen v1.0) |
| [`engineering/specs/SPEC-02-wire-protocol.md`](engineering/specs/SPEC-02-wire-protocol.md) | Native wire protocol: framing, handshake, sessions, cursors, watches (frozen v1.0) |
| [`engineering/specs/SPEC-03-storage-format.md`](engineering/specs/SPEC-03-storage-format.md) | Storage: snapshot, journal, parts, codecs, determinism oracle (frozen v1.0) |
| [`engineering/specs/SPEC-04-mcp-surface.md`](engineering/specs/SPEC-04-mcp-surface.md) | MCP tool surface for AI agents (frozen v1.0) |
| [`engineering/SHARDING.md`](engineering/SHARDING.md) | Sharding and replication (M6, planned): proposals, prior art, phases, readiness seams |
| [`engineering/MODEL.md`](engineering/MODEL.md) | The one reading of the contract — every statement labelled stated / derived / open; required reading before any task |
| [`docs/reference/cli.md`](docs/reference/cli.md) | `icelatte-cli`: addressing, every command, the host config and a file of one's own, values, output, exit statuses, the textual grammar |
| [`engineering/INSTALLATION.md`](engineering/INSTALLATION.md) | Where IcelatteDB lives on a file system — install, configure, run (FHS, XDG, portable and container layouts — decided in DEC-49) |
| [`examples/audit-log.toml`](examples/audit-log.toml) | An annotated host configuration: the `dev` profile with its log as JSON in a file — the start of a `--config` file |
| [`engineering/VERSIONING.md`](engineering/VERSIONING.md) | Versioning and releases: stages (alpha → beta → rc → 1.0), what each version axis promises, the 1.0 gates |
| [`CHANGELOG.md`](CHANGELOG.md) | What changed, per release |
| [`engineering/research/`](research/) | Research reports — the source of truth per topic: column stores, schema evolution, identity/auth, sharding (see `engineering/research/README.md`) |
| [`TASKS.md`](TASKS.md) | The task ledger — the only source of implementable work |
| [`BACKLOG.md`](BACKLOG.md) | Ideas parked outside V1 scope |

## Roadmap

| Milestone | Scope | Status | Release stage |
|---|---|---|---|
| **M0** | Bootstrap: repo skeleton, CI, config subsystem | delivered | pre-alpha |
| **M1** | Graph core + storage + schema graph; CLI smoke test | delivered | pre-alpha |
| **M2** | Semantics engine: full algebra, FSMs, timer wheel, R1–R13, determinism fuzz | delivered | pre-alpha |
| **M3** | Working database core: kernel assembly, library-mode API, full CLI, native wire listeners (UDS/TCP), concurrent writers | delivered (in Supervisor review) | **alpha** (`0.1.0-alpha.N`) |
| **M4.1** | Client/server product: `icelatte-client`, `icelatte init`, network CLI, streaming scripts, interactive shell, Docker stack, gRPC admin, TLS/STARTTLS, PROXY v2, pooler, Arrow reads, release evidence & second audit kit | delivered (second audit complete) | **alpha** |
| **M4.2** | Second-audit operational fixes (`T-421`–`T-426`): hot `secrets.toml` reload, missing-secrets guard, `--lag`/`--deadline` docs & tests, uniform `AUTH_FAILED` hint, demand-driven journal clock, derived `HISTORY`, shell transcripts | next | **beta** |
| **M4.3** | SDKs & gateways (`T-431`–`T-439`): Java/Kotlin SDK, MCP gateway, REST/WS gateway, SPA read views, Rust/Python/Node/C++ SDKs | pending | **beta** |
| **M5** | Hardening & Supervisor gate (`T-500`–`T-505`): scale targets, compaction under load, audit retention, index seam, full acceptance sign-off | pending | **rc** |
| — | First stable release: the four gates of `engineering/VERSIONING.md` §7 | — | **1.0.0** |
| **M6** | Sharding and replication (planned, post-V1): [`engineering/SHARDING.md`](engineering/SHARDING.md) | planned | after 1.0 |

## Repository layout

Rust workspace per `ARCHITECTURE.md` §3: `crates/icelatte-core` (pure in-memory
kernel, zero I/O), `icelatte-schema`, `icelatte-storage`, `icelatte-engine`,
`icelatte-validate`, `icelatte-tx`, `icelatte-wire`, `icelatte-admin`,
`icelatte-client`, `icelatte-pooler`, and the `icelatte` Host binary; `cli/`,
`fuzz/`, `tests/`, and `examples/` (an annotated host configuration to start a
`--config` file from). Non-Rust SDKs and gateways live in separate repos,
speaking the wire protocol only.

## Development process

Development is spec-locked: every task comes from `TASKS.md` with cited spec
sections and acceptance test IDs; every test is a real functional test; changes
that could affect replay determinism must pass the determinism oracle
(`SPEC-03` §1) before merge. Spec changes require a decision entry — no silent
drift. See `AGENTS.md` for the working rules.

## License

Apache-2.0 — see [LICENSE](LICENSE). Copyright 2026 Emergenta.

## Links

- Site: [icelatte.io](https://icelatte.io)
- Company: [emergenta.dev](https://emergenta.dev)
