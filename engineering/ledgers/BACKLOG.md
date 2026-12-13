# BACKLOG — Active Open Decisions, Defects, and Post-V1 Proposals

> **Scope:** Active unresolved items only. Resolved historical items from `M0–M4.1` are
> indexed in [`engineering/archive/DECISION-AND-DEFECT-REGISTER.md`](../archive/DECISION-AND-DEFECT-REGISTER.md).
> Anything parked under `BL-NN` MUST NOT enter V1 scope without a formal Decision Entry
> (`DEC-NN` in the owning specification and `MANIFEST.md §10`).

---

## 1. Parked Post-V1 Architecture Items (`BL-NN`)

### BL-01 — Replication Seam (Post-V1 / M6)
- **Date:** 2026-11-27 | **Target:** M6 (`engineering/SHARDING.md`)
- **Summary:** V1 excludes distributed multi-master replication (`MANIFEST.md §4`), while
  preserving the replication seam by construction: replicas act as deterministic journal
  followers (LSN = replication offset; failover = promote latest durable LSN), watches
  serve as the CDC feed (P16), and D1–D4 determinism invariants prevent hidden
  process-local state from entering kernel crates.

### BL-02 — Sharding and Replication (M6, Planned)
- **Date:** 2026-11-28 | **Target:** M6 (`T-601`–`T-606`, `engineering/SHARDING.md`)
- **Summary:** Shards are cuts in the composition forest; long vectors split into sibling
  nodes of the same type (never a second key axis); horizontal sharding = sibling segments,
  vertical = co-keyed attribute groups, domain = graph-to-shard placement; derived OLAP
  graphs become legal in M6 scope once V1 closes. Opens only when `SQ-43` scale targets
  demand it.

### BL-03 — Persisted Image of `IndexDef` Views
- **Date:** 2026-11-29 | **Origin:** `SQ-53` → `DEC-09`
- **Summary:** In V1, declared `IndexDef` views are derived state rebuilt in full at open
  and after every schema transaction (`DEC-09`). Revisit only when database open stops
  being `O(cells)` or measured startup benchmarks at `SQ-43` scale show view rebuild
  dominating startup latency.

### BL-04 — Cross-Client Connection Pooling in `icelatte-pooler` (v1.x)
- **Date:** 2026-12-01 (updated 2026-12-02) | **Origin:** `SQ-38`, `DEC-38`
- **Summary:** `pooler_token` authentication landed in V1 (`T-405`, `SPEC-02 §12.38`),
  delivering upstream churn absorption with one upstream connection per client.
  Cross-client connection multiplexing/pooling remains deferred to v1.x pending workload
  measurements.

### BL-05 — Kotlin Builder DSL for the SDK (v1.x)
- **Date:** 2026-12-01 | **Origin:** `SQ-40`
- **Summary:** The Java/Kotlin SDK (`M4.3`, `T-431`) ships typed commands, suspend APIs,
  and `Flow` over Arrow IPC. A fluent Kotlin builder DSL is deferred to v1.x once initial
  SDK ergonomics are validated.

### BL-06 — Declarative SQL-Like Query Surface (Post-V1 Grand Stage)
- **Date:** 2026-12-08 | **Target:** Post-V1 (separate research stage)
- **Summary:** V1 maintains `MANIFEST.md §4` (*no SQL, no query planner*); cursor
  selection, filters, and closed vectorized kernels (`SPEC-02 §12.13–§12.14`) are the V1
  query surface. A declarative query surface over graphs, nodes, and cells requires a
  dedicated architecture research phase after V1.

---

## 2. Active Open Specification Questions (`SQ-NN`)

| ID | Target | Summary | Status |
|---|---|---|---|
| **SQ-85** | `M4.2` (`T-424`) | **Demand-driven journal clock (SPEC-03 §9.12 amendment for `ED-102`).** Commit `ADVANCE_TIME` only when (a) a timer on the wheel is due (`next_due_us <= now_us`), or (b) lazily right before a command/write requiring `written_us`, `lag_ok`, or `EpochGte` — achieving 0 bytes/s idle while keeping D1–D4 replay bit-identical | **OPEN** — awaits formal DEC approval before `T-424` |
| **SQ-86** | `M4.2` (`T-425`) | **Derived guard/mirror transitions in `HISTORY` and `advance-time` reporting (`ED-103`).** Options: (a) derive on demand during `HISTORY` via replay/derivation trace, or (b) maintain an in-memory rebuildable derived-history projection per node; also report guard firings beside deadline firings on `advance-time` | **OPEN** — awaits formal DEC approval before `T-425` |
| **SQ-43** | `M5` (`T-500`) | **Scale and performance targets refined.** Measure finished `M3`/`M4` implementation (including per-database multi-writer wire evaluation) to establish binding `M5` hardening gates | **SCHEDULED** — `M5` entry task `T-500` |
| **SQ-84** | `M5` (`T-503`) | **Journal cost of authorization denials (deferred from `SQ-83` / `DEC-55`).** Every denial currently writes and syncs a single-record `AUTHZ` journal unit (`SPEC-03 §9.12a`). Evaluate moving denials to a durable non-lossy security audit stream after `ED-82` is resolved | **OPEN** — deferred to `M5` with measurements |
| **SQ-44, SQ-45** | `M6` (`T-602`) | **Segment chains: ordering and append routing** (`engineering/SHARDING.md §7.2` R-1, R-2) | **RESEARCH (M6)** |
| **SQ-46, SQ-48, SQ-52** | `M6` (`T-605`, `T-606`) | **Cross-shard effects, vertical co-keyed reads, derived OLAP graphs** (`engineering/SHARDING.md §7.2` R-3, R-4; cuts on composition axis only) | **RESEARCH (M6)** |
| **SQ-47, SQ-49, SQ-50, SQ-51** | `M6` (`T-601`, `T-603`) | **LSN scope, replication protocol, placement metadata, shard-scoped ID allocation** (`engineering/SHARDING.md §7.2` R-5, R-6) | **RESEARCH (M6)** |

---

## 3. Active Engineering Defects & Deferred Work (`ED-NN`)

| ID | Target | Summary | Status |
|---|---|---|---|
| **ED-98** | `M4.2` (`T-421`) | **Running server does not reload `secrets.toml` (+ `identity.toml`).** `host_serve.rs` loads verifiers once at startup; subject additions/password changes require restart until hot reload is wired on mtime/inode change and admin `ReloadPolicyTable` | **OPEN** — scheduled in `M4.2` `T-421` |
| **ED-99** | `M4.2` (`T-422`) | **Missing `secrets.toml` silently loads as empty (`SecretsFile::load` on `NotFound`).** Keeping `DEC-49 D4`'s relative-path rule intact, `serve` and `user list\|passwd\|drop` must fail loudly when the configured verifier file is absent instead of returning an empty subject set or creating a split-brain file | **OPEN** — scheduled in `M4.2` `T-422` |
| **ED-100** | `M4.2` (`T-422`) | **`AUTH_FAILED: ` emits an empty hint.** Preserving `WPT-4.5` (no user-existence oracle), emit one uniform constant hint (`"authentication failed"`) on every `AUTH_FAILED` refusal | **OPEN** — scheduled in `M4.2` `T-422` |
| **ED-101** | `M4.2` (`T-423`) | **Documentation conflated `--lag` with `--deadline --on-deadline` and engine-only actor refusal hint is empty.** Preserve `SPEC-01 §9` semantics (`lag_ms` = cooling-off gate; `deadline_ms + on_deadline` = auto-fire), fix `docs/reference/cli.md` and `kit/README.md` examples, improve refusal hint, and add CLI deadline + lag e2e test | **OPEN** — scheduled in `M4.2` `T-423` |
| **ED-102** | `M4.2` (`T-424`) | **Idle journal-clock churn.** `host_serve.rs` `clock_loop` commits `ADVANCE_TIME` every `timer_wheel_tick_ms` (`10 ms` dev = 300 LSNs/s; `1 ms` server = 3,000 LSNs/s) even with zero armed timers and zero writes, inflating backups and cold-start replay | **OPEN** — scheduled in `M4.2` `T-424` (gated on `SQ-85`) |
| **ED-103** | `M4.2` (`T-425`) | **Guard-fired and mirror-copied transitions leave no `HISTORY` row and are omitted from `advance-time` `fired` count.** `history_events` scans raw journal records only, leaving derived epoch jumps unexplained in `HISTORY` | **OPEN** — scheduled in `M4.2` `T-425` (gated on `SQ-86`) |
| **ED-16** | `M5` (`T-503`) | **Journal horizon cannot advance past LSN 1.** Required for retiring sealed journal segments under `audit_retain` (`SFT-6.3` retention half) | **OPEN** — scheduled in `M5` `T-503` |
| **ED-36** | `M5` (`T-501`) | **Background assembler config keys inert until compaction worker lands.** `storage.part_target_bytes`, `merge.max_parts`, `merge.staging_bytes` are validated but consumed once background merges exist | **OPEN** — scheduled in `M5` `T-501` |
| **ED-45** | `M5` (`T-500`) | **Watch fan-out performance baseline.** Measured 1,000 units to 5 subscribers in 0.24–0.39 s (~50 µs/fan-out); revisit against `SQ-43` latency targets | **OPEN** — benchmarked in `M5` `T-500` |
| **ED-52** | `M5` / Admin reload | **Databases registered via embedded CLI while `icelatte serve` runs are not attached until restart.** Step 1 mitigations shipped (`T-527`: `served` field + honest `NOT_FOUND` + `host.database_unserved` log). Target design (option 1B): trigger live attach from atomic registry writes | **DEFERRED** — admin-plane reload task (DEC at implementation) |
| **ED-70** | `M5` (`T-500`) | **Allocator & arena metrics unwired.** `resources.allocator.*` and `storage.arena_*_bytes` are validated config keys without runtime wiring; omitted from Prometheus `/metrics` until wired | **OPEN** — evaluate in `M5` `T-500` |
| **ED-82** | `M5` (`T-503`) | **File log writer (`tracing_appender::non_blocking`) is lossy at capacity (128 lines).** Must evaluate backpressure (`lossy(false)`) and dropped-line metrics so `security` audit logs cannot lose records under burst | **OPEN** — scheduled in `M5` `T-503` |
| **ED-83** | Unscheduled | **Per-key configuration reference document.** All 65 host config keys have clamps/units in code and `config_wpt10`, but no standalone user-facing key reference table | **OPEN** — docs improvement |
| **ED-90** | `M5` (`T-503`) | **Product temporary directories (`verify`, `database import`, prefix check) use PID-based names.** Replace with collision-proof scratch naming and checked removal | **OPEN** — scheduled in `M5` `T-503` |
| **ED-31** | Post-V1 | **Log file retention, size-based rotation, and OpenTelemetry export** (`ARCHITECTURE.md §12.1`) | **DEFERRED** — post-V1 |
| **ED-41** | Post-V1 | **Attribute set member editing (`AlterAttributeSet`) and explicit cell-clearing data command** (`DEC-15`) | **DEFERRED** — post-V1 |
| **ED-55** | Informational | **TLS crypto provider is `ring`.** Fast builds with zero CMake dependency; FIPS builds switch to `aws-lc-rs` with `fips` feature if ever required | **RECORDED** — informational |
