# Decision and Defect Register

> **Scope:** One line per resolved specification question (`SQ-*`) and engineering defect
> (`ED-*`) raised during `M0–M4.1`. Each entry names where its resolution is recorded — a
> decision entry (`DEC-*`), a specification section, or the task that implemented it. Open
> items live in [`BACKLOG.md`](../ledgers/BACKLOG.md) and are not repeated here. The narrative
> history of an entry is the Git history of this repository.

## Specification questions (`SQ-*`)

| ID | Question | Status | Date | Recorded in |
|---|---|---|---|---|
| SQ-01 | No `RemoveAttribute` / `DeprecateAttribute` op | Decided | — | DEC-07, T-317 |
| SQ-02 | No `AlterNodeType` op (attaching a set to a live type) | Decided | — | DEC-08, T-317 |
| SQ-03 | Data-plane listener has no task (M3 mapping gap) | Decided | 2026-11-28 | MANIFEST §10, T-319, T-320 |
| SQ-04 | Control-frame wire contract unpinned | Decided | 2026-12-01 | SPEC-02 §12.19 |
| SQ-05 | PROXY v2 length read little-endian | Fixed | 2026-12-01 | SPEC-02 §12.20 |
| SQ-06 | Pooler implementation language | Decided | 2026-12-01 | ARCHITECTURE §3, T-405 |
| SQ-07 | Host → Database (P6) has no task | Decided | 2026-11-29 | T-322, ARCHITECTURE §4 |
| SQ-08 | Kernel never assembled: no Database facade, no full CLI | Decided | 2026-11-28 | MANIFEST §10, ARCHITECTURE §13, T-313, T-314, T-316 |
| SQ-09 | No journal record for logical time; the timer path has no task | Decided | 2026-11-28 | SPEC-03 §9.12, T-317, T-319 |
| SQ-10 | No code for a state-locked write | Decided | 2026-11-30 | SPEC-02 §12.17 |
| SQ-11 | `CURSOR_EXPIRED` has no code | Decided | — | SPEC-02 §12.11 |
| SQ-12 | The engine holds every cell in memory | Decided | — | SQ-43, T-500 |
| SQ-13 | `shared_key` cursor parameters | Decided | — | SPEC-02 §12.12 |
| SQ-14 | First `k` of a vector axis | Decided | — | DEC-03 |
| SQ-15 | Point append at `k == current_max` | Decided | — | DEC-04 |
| SQ-16 | Unit of the global epoch marker | Decided | — | SPEC-02 §12.10 |
| SQ-17 | Record field position taken from the key's digits, not declaration order | Fixed | — | DEC-02 |
| SQ-18 | `required` / `default` undefined | Decided | — | DEC-06, T-317 |
| SQ-19 | `write_scope` vocabulary | Decided | — | DEC-06, T-318 |
| SQ-20 | `payload_type` not enforced | Decided | — | DEC-06, T-317 |
| SQ-21 | The logging facility and the allow/deny journal record | Decided | 2026-12-01 | T-318, ARCHITECTURE §12.1, SPEC-03 §9.12a |
| SQ-22 | Who creates subjects and verifiers | Decided | 2026-11-29 | SPEC-02 §12.15, T-316 |
| SQ-23 | Journal frame cap only on recovery → large records become unreadable | Fixed | — | SPEC-03 §9.10 |
| SQ-24 | `DropGraph` ignores live nodes | Fixed | — | DEC-05 |
| SQ-25 | Zstd ON in spec, OFF in build | Decided | 2026-11-29 | SPEC-03 §9.14, T-316 |
| SQ-26 | When checkpoints and merges run | Decided | 2026-11-29 | SPEC-03 §9.13, T-316 |
| SQ-27 | No journal record for time; timer path has no task | Decided | — | SPEC-03 §9.12, T-317, T-319 |
| SQ-28 | Cascade delete vs outside edges and refs | Decided | — | SPEC-02 §12.10 |
| SQ-29 | One explicit txn per database, optimistic commit | Decided | — | SPEC-02 §12.10 |
| SQ-30 | Watch buffer drops oldest vs "never drops" | Decided | 2026-12-01 | SPEC-02 §12.21 |
| SQ-31 | CLI command set and output | Decided | 2026-11-29 | SPEC-02 §12.16 |
| SQ-32 | Tag and record registries only in code | Decided | 2026-12-01 | SPEC-02 §12.22 |
| SQ-33 | Arrow schemas, `order`, `window` undefined | Decided | — | SPEC-02 §12.13 |
| SQ-34 | TLS design | Decided | 2026-12-01 | SPEC-02 §12.25 |
| SQ-35 | The admin gRPC plane has no proto | Decided | 2026-12-01 | DEC-41 (SPEC-02 §12.41) |
| SQ-36 | `schema_read` has no source | Decided | 2026-12-01 | SPEC-02 §12.27, T-406 |
| SQ-37 | REST/WS and SPA shapes | Decided | 2026-12-01 | T-433 (alias T-408), T-434 (alias T-403) |
| SQ-38 | Pooler v1 scope and wire details | Decided | 2026-12-01 | SPEC-02 §12.28, BL-04, T-405 |
| SQ-39 | Backup and audit export formats | Decided | 2026-12-01 | SPEC-02 §12.28, SFT-6.3, DEC-42, SPEC-02 §12.42, T-407 |
| SQ-40 | Kotlin SDK surface | Decided | 2026-12-01 | T-431 (alias T-311), BL-05 |
| SQ-41 | Index-module seam undefined | Decided | 2026-12-01 | T-504 |
| SQ-42 | Lineage of codes / ids not in the specs | Decided | — | SPEC-03 §9.11 |
| SQ-53 | SGT-12.2 corrupts "index bytes" — SPEC-03 has no index artifact | Decided | 2026-11-29 | DEC-09, BL-03, T-315 |
| SQ-54 | The kernels `aggregate`, `latest-per-node`, `top-k` have no task and no request surface | Decided | 2026-11-30 | SPEC-02 §12.14, T-321 |
| SQ-55 | The CLI's textual grammar (value literals, rows, schema-op lines) has no definition | Decided | 2026-11-29 | SPEC-02 §12.16 |
| SQ-56 | `schema plan` numbers planned steps — a set is two — not file lines | Decided | 2026-11-30 | `docs/reference/cli.md` |
| SQ-57 | The grant model over the containment tree — graph, subtree, node — and its edge cases are not written down | Decided | 2026-12-01 | T-318, `engineering/ACCESS-CONTROL.md`, DEC-16, SPEC-02 §12.18, SPEC-03 §9.12a |
| SQ-58 | No op edits a set's members, and no command deletes a cell — so an attribute that ever joined a set can never be removed | Decided | 2026-11-30 | SPEC-01 §19, DEC-15 |
| SQ-59 | SGT-13.1 names a code the §7 registry does not have (`NON_MONOTONE_PREDICATE`) | Decided | 2026-11-30 | SPEC-01 §19, DEC-14, SGT-13.1 |
| SQ-60 | Engine-fired transitions execute no effects — state motion only | Decided | 2026-11-30 | SPEC-01 §19, DEC-11, T-324 |
| SQ-61 | A GUARD edge's `lag_ms` / `deadline_ms` / `predicate` have no kernel surface | Decided | 2026-11-30 | SPEC-01 §19, DEC-13, T-325 |
| SQ-62 | Where the SDKs live — one repository, or one each | Decided | 2026-11-30 | ARCHITECTURE §3 |
| SQ-63 | Damage in the journal BEFORE the last snapshot — the rebuild-from-snapshot cannot restore the prefix | Decided | 2026-12-01 | SPEC-03 §9.12b, T-506, T-507 |
| SQ-64 | The control TLV tags §12.19 does not pin, RESUME's place in the handshake, and a code the registry lacks | Decided | 2026-12-01 | T-319, SPEC-02 §12.23 |
| SQ-65 | The session-task model: threads now, async per ARCHITECTURE §8 | Decided | 2026-12-01 | T-319, SPEC-02 §12.24 |
| SQ-66 | The listener's addresses had no configuration home | Decided | 2026-12-01 | T-319 |
| SQ-67 | The identity map file had no written form | Decided | 2026-12-01 | T-319 |
| SQ-68 | STARTTLS's place was drawn two ways | Decided | 2026-12-02 | T-402 |
| SQ-69 | What T-406 had to read into the read plane | Decided | 2026-12-02 | T-406 |
| SQ-70 | Is the schema-file DSL a wire format? | Decided | 2026-12-02 | T-409 |
| SQ-71 | What `deadline_fired.transition` names | Closed | 2026-12-02 | T-410, DEC-34, SPEC-03 §9.15, SPEC-02 §12.37 |
| SQ-72 | How the pooler authenticates the fresh upstream connection | Decided | 2026-12-02 | T-405, BL-04, M4 |
| SQ-73 | Where the TLS stream lives | Decided | 2026-12-02 | T-405 |
| SQ-74 | M4's exit criteria name identity translation; BL-04 defers it to v1.x | Closed | 2026-12-02 | BL-04, T-405, M4, SPEC-02 §12.38 |
| SQ-75 | A policy rule admits one method; a pooler's connection class needs two | Decided | 2026-12-02 | T-405, SPEC-02 §12.40, DEC-40, T-405b |
| SQ-76 | `protoc` is nowhere: the admin plane's code generation | Decided | 2026-12-02 | T-401 |
| SQ-77 | The default manifest generator — the command that writes what a Host needs | Closed | 2026-12-08 | T-517, SPEC-02 §12.46, DEC-46, SPEC-03 §2 |
| SQ-78 | A subject name's grammar | Decided | 2026-12-08 | SPEC-01 §2, SPEC-02 §12.48, DEC-48, DEC-46 |
| SQ-79 | The file system layout of an IcelatteDB installation — the lifecycle | Decided | 2026-12-08 | SPEC-02 §12.49, DEC-49, T-517, T-518 |
| SQ-80 | How does a client learn that the host offers `scram_plus`? | Decided | 2026-12-09 | SPEC-02 §4, DEC-52, T-514, T-516 |
| SQ-81 | A write behind a failed command inside an explicit txn: one rule at every reach distance | Decided | 2026-12-10 | SPEC-02 §12.53, DEC-53, T-526 |
| SQ-82 | Does the Host's clock count as another writer to an open explicit txn | Decided | 2026-12-11 | SPEC-02 §12.58, DEC-56, T-529 |
| SQ-83 | A refusal inside an explicit transaction and the conflict clock | Decided | 2026-12-11 | SPEC-02 §12.57, DEC-55, T-528, SQ-84 |
| SQ-85 | Demand-driven journal clock (`ADVANCE_TIME` on demand; 0 idle churn) | Decided | 2026-12-13 | SPEC-03 §9.16, DEC-57, T-424 |
| SQ-86 | Derived guard/mirror transitions in `HISTORY` + `HistoryIndex` seam + `advance-time` guard reporting | Closed | 2026-12-14 | SPEC-02 §12.59, DEC-58, T-425, SQ-89 |

## Engineering defects (`ED-*`)

| ID | Defect | Status | Date | Recorded in |
|---|---|---|---|---|
| ED-01 | Autodetect disk-class probing is stubbed (`Hdd` conservative) | Recorded | — | T-001 (deployment packaging) |
| ED-02 | WPT-10.3 / WPT-10.6 wire-level variants deferred | Closed | 2026-12-01 | T-001, T-320 |
| ED-03 | Compiler recompiles from scratch per epoch | Recorded | — | T-103 (M5 performance gate) |
| ED-04 | CSR mutations are O(n) vector inserts/removes | Recorded | — | T-101 (M5 compaction gate) |
| ED-05 | Deleted nodes keep their array slots (tombstones, never reclaimed) | Recorded | — | T-101 (M5) |
| ED-06 | Enum-deprecation registries are catalog-level maps | Recorded | — | T-104 |
| ED-07 | Schema-txn validation clones the full schema state per op | Recorded | — | T-104 (M5 performance gate) |
| ED-08 | R13 checks are catalog-level; live-cell counts belong to the tx engine | Closed | 2026-11-30 | T-104, T-207, T-317 |
| ED-09 | zstd frame codec behind a cargo feature, default off in M1 | Closed | 2026-11-30 | SPEC-03 §9.14, T-108, T-316 |
| ED-10 | Compiled-mask blob is not persisted in snapshots; open always recompiles | Recorded | — | T-106 (M5 open-speed gate) |
| ED-11 | Actor-class model research: `MachineOnlyActorSet` restriction | Deferred | 2026-11-27 | SPEC-01 §9 (post-V1 discussion) |
| ED-12 | SPEC-02 integration-level WPTs accepted in codec/unit form | Closed | 2026-12-01 | T-301–T-309, T-320, T-402, T-406 |
| ED-13 | WPT-5.2 expected outcome not asserted by the test carrying its ID | Closed | 2026-12-01 | T-304, T-313, T-320 |
| ED-14 | Node-type codes were not lineage-stable | Fixed | 2026-11-28 | SPEC-03 §9.11, T-313 |
| ED-15 | Machine-local state is outside the snapshot format | Closed | 2026-12-01 | SPEC-03 §9.12b, T-317, T-325, T-507 |
| ED-17 | Spawn effect skips containment (R2) | Fixed | 2026-11-30 | T-313, T-317, T-324 |
| ED-18 | Wire command layer is placeholder-grade | Closed | 2026-12-01 | T-313, T-319, T-406, T-409 |
| ED-19 | State codes are declaration-order indices | Fixed | 2026-11-30 | T-313, T-317 |
| ED-20 | Wire-layer error codes collide with the closed registry | Fixed | 2026-12-01 | T-313, T-314, T-319, SPEC-02 §12.22 |
| ED-21 | Core value codec mis-decoded five types | Fixed | 2026-11-28 | T-313 |
| ED-22 | Part builder could not build default chains | Fixed | 2026-11-28 | T-313 |
| ED-23 | Empty op-log replay committed a phantom schema txn | Fixed | 2026-11-28 | T-313 |
| ED-24 | Lock table read a poisoned mutex as "nothing held" | Fixed | 2026-11-28 | T-313 |
| ED-25 | Explicit-txn concurrency is deliberately simple in v1 | Recorded | 2026-11-28 | T-313, T-319, T-320 |
| ED-26 | Kernel reads are serialized with writes, not lock-free | Recorded | 2026-11-28 | T-314 (M5 performance gate) |
| ED-27 | Cursor v1 limits: no `order`, one column, no snapshot across fetches | Recorded | 2026-11-28 | T-314, SPEC-02 §12.13 |
| ED-28 | Parts are read into a cache, not mmap'd | Recorded | 2026-11-28 | T-314 (M5) |
| ED-29 | Row append advanced one counter per table set instead of per node | Fixed | 2026-11-28 | T-313, SPEC-01 §6 |
| ED-30 | Wire cursor kinds were guessed from names | Closed | 2026-12-02 | T-308, T-315, T-406 |
| ED-32 | `IndexDef` views are not persisted; open rebuilds them | Recorded | 2026-11-29 | T-315, DEC-09, BL-03 |
| ED-33 | Column cursor read staged cells of every graph, once per graph; per-node reader rebuild | Fixed | 2026-11-29 | T-314, T-315, SPEC-02 §12.13 |
| ED-34 | A GUARD edge linked while its source already sits in σ did not fire | Fixed | 2026-11-29 | T-315, SPEC-01 §19, DEC-10 |
| ED-35 | Every schema txn rebuilt every `IndexDef` view, including grants | Fixed | 2026-11-29 | T-315 (per-op optimization deferred to M5) |
| ED-37 | A database directory has no single-writer lock — two opens corrupt the journal | Fixed | 2026-11-29 | T-322 |
| ED-38 | Three defects on the engine's timer path, hidden while journal time never moved | Fixed | 2026-11-30 | T-317 |
| ED-39 | A guard on a transition with a lag poisoned the kernel, and a lag elapsing was no evaluation point | Fixed | 2026-11-30 | T-317, SPEC-01 §19, DEC-12 |
| ED-40 | Two GUARD edges with the same σ between one source and target — only the first fired | Fixed | 2026-11-30 | T-325, DEC-13 |
| ED-42 | `children_state` was evaluated and never re-evaluated; a parent's `Enabled` flips were never announced; a child was accepted in a foreign graph | Fixed | 2026-11-30 | T-318 |
| ED-43 | The column reader merged a node's staged cells with a linear search per cell — quadratic in a node's cells | Fixed | 2026-11-30 | T-321, MCT-4.3 |
| ED-44 | The SCRAM cooldown never ended | Fixed | 2026-12-01 | T-303, T-320, WPT-4.2 |
| ED-46 | `EVENT` carries no `delta` | Closed | 2026-12-02 | T-319, T-406, T-410, SPEC-04 §9, SPEC-02 §12.34 |
| ED-47 | `LINK`'s `aux` param had conflicting code-owned readings | Fixed | 2026-12-01 | T-319, SPEC-02 §12.22 |
| ED-48 | The CI workflow was never parsed by anything local | Fixed | 2026-12-01 | `crates/icelatte/tests/ci_workflow.rs` |
| ED-49 | The reader-grace GC truncated a file's age to whole seconds | Fixed | 2026-12-01 | SPEC-03 §9.12c, T-507 |
| ED-50 | A frame that paused inside itself desynced the stream | Fixed | 2026-12-01 | T-319 |
| ED-51 | SPEC-02 §6 `WATCH_PAUSED` notice was not carried | Fixed | 2026-12-02 | T-320, T-406, WPT-6.2 |
| ED-53 | A rule's `tls_state` matched exactly | Fixed | 2026-12-02 | T-402 |
| ED-54 | The PROXY v2 unexpected-header guard was codec-level only | Fixed | 2026-12-02 | T-402 |
| ED-56 | Three faults in the listener's TLS stream | Fixed | 2026-12-02 | T-402 |
| ED-57 | `LINK`'s GUARD parameters do not cross the wire | Closed | 2026-12-02 | T-406, WPT-8.4, T-409, SPEC-02 §12.33 |
| ED-58 | `LINK`'s `aux` read as a `u64` | Fixed | 2026-12-02 | T-406 |
| ED-59 | `WATCH_SUB`'s ACK carried no `request_id` | Fixed | 2026-12-02 | T-406 |
| ED-60 | A watch on an uncovered subtree was registered | Fixed | 2026-12-02 | T-406 |
| ED-61 | Cursors outlived their session | Fixed | 2026-12-02 | T-406 |
| ED-62 | A fetch read one page ahead, and a CANCEL dropped it | Fixed | 2026-12-02 | T-406, WPT-5.5 |
| ED-63 | Nothing carries the schema plane over the wire | Closed | 2026-12-02 | T-406, T-409, SPEC-02 §12.33, DEC-33, SPEC-01 §16 |
| ED-64 | A dry run missed the kernel's own refusals | Fixed | 2026-12-02 | T-409, WPT-8.5 |
| ED-65 | Three mutations were false kills | Fixed | 2026-12-02 | T-409 |
| ED-66 | A test's idle window was unguarded | Fixed | 2026-12-02 | `crates/icelatte/tests/serve.rs` |
| ED-67 | A spawned node had no `node_added` | Fixed | 2026-12-02 | T-410 |
| ED-68 | The listener answered a client's PONG with an ERROR | Fixed | 2026-12-02 | T-319, WPT-5.6 |
| ED-69 | Nagle was left on every TCP connection | Fixed | 2026-12-02 | T-319, T-402 |
| ED-71 | The mutation runner scripts lived only under the temp directory | Closed | 2026-12-08 | `tools/mutation/` |
| ED-72 | A dead duplicate of a test file at the package root | Closed | 2026-12-08 | T-509 |
| ED-73 | A text `snapshot` printed only the cell at `k = 0` of a vector attribute, with no count (first external audit, finding F1) | Fixed | 2026-12-08 | T-521, SPEC-02 §12.47 |
| ED-74 | `--config` requires every key; nothing printed a profile as TOML, no example shipped, and a missing parent table was reported in its child's section (first external audit, finding F2) | Fixed | 2026-12-08 | T-521, SPEC-02 §12.47 |
| ED-75 | `link --guard …,predicate=attr_cmp(amount,gte,5)` exits 2: the grammar splits on commas, and `--help` did not say a predicate is a rule's key (first external audit, finding F3) | Fixed | 2026-12-08 | T-521, SPEC-02 §12.47 |
| ED-76 | In embedded mode a write `--subject bob` succeeds with no credentials, and the trust model was stated nowhere (first external audit, finding F4) | Closed | 2026-12-08 | T-521, SPEC-02 §4, DEC-18 |
| ED-77 | `script` read its whole input before executing, and there was no long-lived session (first external audit, finding F5) | Closed | 2026-12-11 | T-520, T-519 |
| ED-78 | Time travel's bound — the oldest readable epoch is the retained one — was documented nowhere a client reads (first external audit, finding F6) | Closed | 2026-12-08 | T-521 |
| ED-79 | A refusal printed its code twice, `NOT_MONOTONE: NOT_MONOTONE: …` (first external audit, finding F7) | Fixed | 2026-12-08 | T-521, SPEC-02 §12.47 |
| ED-80 | The shipped evidence exercised `--profile dev` and the debug binary only (first external audit, finding F8) | Closed | 2026-12-11 | T-522 |
| ED-81 | A one-shot command's last log lines were lost when the log is a file | Fixed | 2026-12-08 | T-521, `icelatte::logging::flush` |
| ED-84 | `icelatte-cli` resolved a configuration's relative paths against the working directory; `icelatte serve` against the Host directory | Closed | 2026-12-08 | DEC-49, T-517 |
| ED-85 | A writer lock outlives its owner in a process that forks | Fixed | 2026-12-09 | SPEC-03 §8, DEC-50, T-514, T-513 |
| ED-86 | A protocol-error close can reset the peer before it reads the ERROR frame | Fixed | 2026-12-09 | T-524, SPEC-02 §4, DEC-51, T-514, T-513 |
| ED-87 | The mutation runner leaked what a hung test had started | Fixed | 2026-12-09 | T-525 |
| ED-88 | The ACK of a transaction frame echoed no `request_id` | Fixed | 2026-12-09 | T-514, WPT-5.2, SPEC-02 §2 |
| ED-89 | `tools/test-evidence/gaps.toml` did not parse | Fixed | 2026-12-09 | T-514, SPEC-02 §1 |
| ED-91 | The Host's clock loop stopped on any error from a tick | Fixed | 2026-12-10 | T-515, DEC-44 |
| ED-92 | The embedded tool printed a node's graph as an internal id | Fixed | 2026-12-10 | T-515, SPEC-02 §12.55, SPEC-02 §12.32 |
| ED-93 | A snapshot was refused over the wire when a vector attribute had no cell at `k = 0` on any node | Fixed | 2026-12-10 | T-515, DEC-45 |
| ED-94 | `database drop` of a registered database with no directory was an I/O error | Fixed | 2026-12-11 | T-515 |
| ED-95 | Another session's refused command silently drops the open explicit transaction | Fixed | 2026-12-11 | T-528, DEC-55, DEC-53, WPT-5.2 |
| ED-96 | `CREATE_NODE` with a nonexistent or out-of-range parent panicked the kernel | Fixed | 2026-12-11 | T-529 |
| ED-97 | `Session::poll(within)` could drop a partial frame and desynchronize the stream (client half of ED-50) | Fixed | 2026-12-11 | T-519 |
| ED-104 | A test could reach the real installation of whoever runs the suite | Fixed | 2026-12-12 | tests/src/evidence.rs, crates/icelatte/src/locate.rs |
| ED-83 | No standalone user-facing reference of the host configuration's keys | Closed | 2026-12-13 | T-420, `docs/reference/config-keys.md` (generated from `icelatte::config::reference`) |
| ED-112 | `icelatte serve --help` and `icelatte release --help` answered a usage error before the help | Fixed | 2026-12-13 | T-420, `crates/icelatte/tests/public_help.rs` |
| ED-98 | A running Host read the secrets file and the identity map once, at start — a subject created or changed while it served was refused until a restart | Fixed | 2026-12-13 | T-421, SPEC-02 §12.61, DEC-60 |
| ED-99 | Missing `secrets.toml` silently loaded as empty (`SecretsFile::load` on `NotFound`), permitting silent empty server startup and split-brain credential creation on copied configs | Fixed | 2026-12-14 | T-422, SPEC-02 §12.62, DEC-61 |
| ED-100 | Data-plane `AUTH_FAILED` refusals emitted an empty hint (`AUTH_FAILED: `) | Fixed | 2026-12-14 | T-422, SPEC-02 §12.62, DEC-61, WPT-4.5 |
| ED-101 | Documentation conflated `--lag` with `--deadline --on-deadline` and engine-only actor refusal hint was empty | Fixed | 2026-12-14 | T-423, SPEC-01 §9 (SGT-9.3, SGT-9.4) |
| ED-102 | Idle journal-clock churn (~275 records/s, ~32 MB/h in `dev`) inflated backups, cold-start replay, and `history` scans | Fixed | 2026-12-14 | T-424, SPEC-03 §9.16, DEC-57 |
| ED-103 | Guard-fired and mirror-copied transitions left no `HISTORY` row, `advance-time` omitted guard firings from `fired`, and `HISTORY` decoded every journal record from LSN 1 | Fixed | 2026-12-14 | T-425, SPEC-02 §12.59, DEC-58 |
