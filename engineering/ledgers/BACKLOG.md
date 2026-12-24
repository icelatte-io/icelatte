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

### BL-07 — A published container image and native packages (scheduled in M5 `T-504.3`; the Linux archive moved to `T-430.4`)
- **Date:** 2026-12-13 | **Origin:** `T-420`, Proposal A (Part 8B) | **Target:** M5 (`T-504.3`)
- **Summary:** `docker/up.sh` builds the server image from local release binaries and
  runs the Compose stack. Publishing the versioned container image
  (`ghcr.io/icelatte-io/icelatte`), release binary tarballs, and standalone
  `docker-compose.yml` per `v…` tag is scheduled in `M5` (`T-504.3`) prior to V1.0.0.
- **The archive the bootstrap reads (2026-12-15, `T-430`; revised 2026-12-16):**
  `install.sh` installs from `icelatte-<tag>-<target triple>.tar.gz` holding
  `icelatte`, `icelatte-cli` and `icelatte-pooler`, with `<archive>.sha256`
  beside it — the line `sha256sum` writes; an archive without a checksum, or
  that is not what it names, or that holds a file outside its tree, is
  refused. `--version <ver>` composes
  `<releases>/download/v<ver>/<that name>` (`ICELATTE_RELEASES` names
  another base); the triple is `x86_64-unknown-linux-musl` or
  `aarch64-unknown-linux-musl` on Linux, Apple's on macOS.
- **Decided 2026-12-16 (DEC-64):** the alpha's binary archive is `T-430.4`,
  before the tag `v0.1.0-alpha.2`: `icelatte-<tag>-<target triple>.tar.gz`
  and its `.sha256`, three binaries, built static on
  `x86_64-unknown-linux-musl` — one archive for every distribution. (The
  closing letter to the site named `-gnu`; musl was chosen after the glibc
  baseline of a CI image was weighed, and the site reads the real name from
  the   page of installation.) The published image, packages for other systems
  and macOS stay with `T-504.3`.
- **Narrowed 2026-12-17 (`DEC-65`, `SQ-91`):** the published image — GHCR as the
  source of truth, Docker Hub a mirror by digest, Alpine the base — is `T-430.6`.
  `T-504.3` keeps the system packages (`.deb`, `.rpm`, `apk`), a Homebrew formula,
  the platforms of macOS and Windows when decided, signatures and attestations, and
  the IANA port's verification.

### BL-08 — Standalone Interactive Shell Product (`icelatte-shell` / `lq`) and Full TUI (v1.x)
- **Date:** 2026-12-13 | **Origin:** Audit-2 `S11` P2, Proposal B
- **Summary:** V1 ships a complete TTY shell inside `icelatte-cli` (`T-427`: readline,
  persistent history, multi-line editing, catalog-aware tab completion, shared TTY
  renderer, async watch output). Splitting the shell into an independent deliverable
  (`icelatte-shell` / `lq`) with its own repository/CI, full TUI layout with a
  dedicated live watch pane, and interactive pickers is deferred to v1.x.
  **The owner's direction (2026-12-20):** the fully featured TUI is an *external*
  solution — its own project, connecting by the connection string, from a remote
  machine as well as on the Host. The native shell of `icelatte-cli` stays what it is
  for: the simple tool at the Host — basic reading and writing, a recovery tool — and
  takes no TUI features. See `BL-20` for the switch that could keep it on the Host.

### BL-20 — The native shell stays on the Host (unscheduled; with the external TUI)
- **Date:** 2026-12-20 | **Origin:** the owner's direction of 2026-12-20
- **Summary:** The native shell may be kept to the Host itself — opening a database
  directly, or through the layout's socket, and never by a connection string that names
  a remote host — while the external TUI is the way to reach a Host from elsewhere.
  Where such a switch can live: (a) in the tool — `icelatte-cli shell` refuses a
  connection string whose host is not the layout's socket or a loopback address unless
  a flag says otherwise: honest as product positioning, and no security boundary, for
  the protocol is the same for every client; (b) in the Host's policy table — a rule
  that admits sessions from remote sources only to subjects that hold a grant: the real
  boundary, and independent of which client connects. The two answer different
  questions, and (b) is already the policy table's to say. Decided when the TUI project
  opens; until then the shell connects either way, as it does.

### BL-09 — Kernel-Persisted Schema Spec Ledger and Outward Drift Tracking (v1.x)
- **Date:** 2026-12-13 | **Origin:** Audit-2 `S13` Stage 2
- **Summary:** V1 ships Stage 1 (`T-429`): a library-side declarative schema compiler
  reconciling desired specs against the live `Catalog` into minimal `SchemaOp`s with
  idempotent `in sync` apply. Stage 2 — persisting spec names, content hashes, applied
  epochs, multi-file ownership boundaries, and outward drift detection inside the
  database catalog and audit stream (amending `SPEC-01`/`02`/`03`) — is deferred to v1.x.

### BL-10 — Core DB-Managed Node Aliases (scheduled as a part of `T-430.25`; `DEC-70`)
- **Date:** 2026-12-13 | **Origin:** Audit-2 `S14`
- **Summary:** Database-managed human- and agent-friendly aliases for nodes across CLI,
  shell, SDKs, and MCP. **Binding architectural invariant:** an alias is **not** a field
  on a node and must not modify existing node, graph, or columnar `.lpart` storage
  models; it is an external, journaled, database-scoped atomic lookup map
  (`alias <-> NodeId`, `SPEC-01 §2` key grammar, 0..1 canonical alias per node,
  grant-checked under containment grants, time-travel consistent as of epoch) maintained
  alongside the database. Resolution is an atomic inline conversion `alias -> NodeId` at
  the command boundary; compiled scripts and internal structures always carry real
  `NodeId`s. **Brought forward (2026-12-20, `DEC-70`):** before the SDKs, as a part of
  `T-430.25`, with the reference of a node widened and the name and the path beside it;
  the alias lives in the address book alone and is stored nowhere else.

### BL-21 — How a node is named and found: the reference, the names, the sentence, unique values (decided as `DEC-70`; scheduled as `M4.2.1`, `T-430.23`–`T-430.29`; the contract written by `T-430.23`, 2026-12-22)
- **Date:** 2026-12-20 | **Origin:** the owner's proposal, after the human gate of the third
  audit | **Analysis:** `engineering/NODE-ADDRESSING.md`; the surveys
  `engineering/research/node-identity-survey.md` and
  `engineering/research/command-grammar-survey.md`
- **Summary:** (1) The identifier of a node becomes a *reference*: a 128-bit UUID,
  recommended random in version 4's layout, kernel-drawn through an option and suppliable
  by the caller; the dense slot stays inside the kernel and the files; unique in the
  database by the contract and across every host in practice, so no allocator is designed
  before `M6`. (2) A node gains a *name* — the key grammar, unique among the children of
  one parent —, an optional *alias* — one to a node, movable, never a grant's target —
  and a *path* derived from names; a relative path is read against the session's base in
  the shell and a base named on the line in a script. (3) The commands read as sentences
  — `create node task_42 of type task under /pm/projects/alpha set title 'Fix the tap'` —
  with every word required, a fixed order, the comma as the one separator and addresses
  by `/`, `@`, `#`; the hyphenated verbs and the flags retire (a DEC on SPEC-02 §12.16).
  (4) `unique` on `AttributeDef`: `parent | graph` for a scalar, `node | shared_key` for
  a vector — the second key of the proposal — enforced through derived views.
  **What it touches:** the four specifications, the records, the wire, the tool, every
  page and example that writes a command. **The order, if approved:** the reference, the
  names, the sentence, the unique values — all four before `M4.3`, or the first two
  before it. The eight questions are `NODE-ADDRESSING.md` §9 — all decided 2026-12-20 (`DEC-70`); the contract's are
  `SQ-93`–`SQ-97`. The order: the contract and the research on references, the reference,
  the names and the context, the sentence, the unique values and `none`.

### BL-11 — Native OS Packaging, Crates Publishing, and Socket Activation (v1.x)
- **Date:** 2026-12-13 | **Origin:** Audit-2 Proposal A (Part 8C) | **Revised:** 2026-12-17 (`DEC-65`)
- **Summary:** V1 ships systemd host-service management (`T-430`), a Docker-style
  `install.sh` bootstrap (`T-430`), and — since `DEC-65` moved them ahead of V1 —
  GitHub Release binary archives with their bootstrap (`T-430.4`, `T-430.5`) and the
  published Alpine-based container image (`T-430.6`). Native `.deb` and `.rpm` release
  packages, an `apk` package, Homebrew and `cargo binstall` support, public `crates.io`
  crate publishing, and systemd UDS socket activation are deferred to v1.x.

### BL-13 — Post-V1 Schema project: other spec formats and a prune
- **Date:** 2026-12-15 | **Origin:** `SQ-88` / `DEC-62` (`T-429`), owner's direction
- **Summary:** After V1 the owner plans a portfolio of independent feature projects, and
  schema is one of them. Its input from `DEC-62`: (a) other formats for a declarative spec —
  YAML, TOML, or an extended DSL — to be researched and discussed before any is chosen (V1 reads
  the schema file's grammar only, `DEC-62` (1)); (b) an opt-in prune that deprecates catalog
  objects a spec does not name (V1 leaves them, `DEC-62` (3)), kept in the same project.
- **Target:** post-V1, its own project.

### BL-12 — Client-Side Default TCP Port (`DEC-43` Amendment, v1.x)
- **Date:** 2026-12-13 | **Origin:** Audit-2 Proposal A.4, `DEC-59`
- **Summary:** `DEC-43` (`SPEC-02 §12.43`) currently requires an explicit port on TCP
  connection strings. Once IANA assigns the `icelatte` User Port (`DEC-59`, desired
  `24042/tcp`) and the server-side default stabilizes, evaluate amending `DEC-43` in
  v1.x so `icelatte://host/db` defaults to the IANA-assigned port.

---

### BL-16 — IcelatteDB in the public package sources (unscheduled; proposed for after the next `0.x` and the first SDK)
- **Date:** 2026-12-18 | **Origin:** the owner's direction | **Research:** `engineering/research/package-distribution-survey.md`
- **Summary:** An apt repository of one's own with `.deb` packages built from the
  release's archives; a Homebrew tap; `cargo-binstall` metadata; an AUR package if a
  maintainer wants it; `.rpm` when asked. With the SDKs of `M4.3`: Maven Central,
  npm, PyPI. At `1.0.0`: `homebrew-core`, a distribution's archive, Snap.
  `BL-11` is to be split when this is scheduled. Not begun: the owner schedules
  each item after the report.

### BL-17 — The installer and the image as a user meets them (unscheduled)
- **Date:** 2026-12-18 | **Origin:** the owner's questions of 2026-12-18
- **Summary:** (a) `install.sh` installs into `~/.local/bin` and tells a user to
  add it to the `PATH`; the reference installers (rustup, uv) change the shell's
  profile files by default and say so, with an opt-out. (b) The documented
  `docker run` names two volumes and a TCP port; the image declares both volumes,
  so the short form works as `postgres`' does, and the documentation can lead with
  it. (c) A TCP port in the image: none is defaulted before the IANA assignment
  (`DEC-59`) — the owner's decision whether the image names one. Each is a task
  when scheduled.

### BL-14 — The verifier holds a tutorial's output to what the engine answered
- **Date:** 2026-12-16 | **Origin:** the site's reply (`02-reply-from-the-site.md`, §6.5); DEC-64
- **Summary:** `examples/run.sh` holds its own expectations as regular expressions and reads no
  page. The site asks that each tutorial page's blocks of output be held to what the engine
  answered — whitespace and an elision apart — as an embedded file is held to its bytes, so that
  a page is a verified transcript and the replay shows what the engine said. Not for the alpha.

### BL-15 — Quotas inside the Host
- **Date:** 2026-12-16 | **Origin:** the site's `REC-09.2`; DEC-64
- **Summary:** Caps a Host could be given for a public sandbox or a managed tier — databases per
  Host, nodes per database, bytes of journal per database. New tunables and their enforcement are
  a feature of the kernel: a specification change and a task of its own. Until then a sandbox
  stands on the limits of its machine and on the quotas of its gateway, which sees every command.

### BL-18 — Reading the decision records of a journal (unscheduled)
- **Date:** 2026-12-20 | **Origin:** the ruling of `T-430.11` (the site's letter `07`, §3)
- **Summary:** Every decision on a command of a session is an `AUTHZ` record of the database's
  journal and stays through a checkpoint, and nothing reads the records back: `history` skips
  the kind (`crates/icelatte-tx/src/history.rs`, `is_history_kind`), the admin plane has no
  call for it, and the security log carries the authentications and the changes to subjects.
  An evaluator who asks *can a decision be audited?* is answered *it is recorded*, and then
  *not by a command of this version*: a reader — a command of the tool, or a call of the admin
  plane, chosen by subject, command and time as an audit export is chosen by its files — is
  a task when scheduled. `ED-140` — the refusal of the catalog, which wrote nothing — is
  closed by `T-430.12`: every decision is in the journal, and the reader is what is missing.
  The pages say so until then (`security-and-grants.md`, `when-to-use.md`).

### BL-19 — An `--uninstall` of the bootstrap (unscheduled)
- **Date:** 2026-12-20 | **Origin:** the third audit's F3 — the alternative the auditor named
- **Summary:** `install.sh` puts three files on the `PATH`; the fix scheduled for F3
  (`T-430.18`) documents their removal in one command. A flag that removes what a release's
  copy of the bootstrap installed — the three files it would install, and nothing else —
  is the next step if users ask for it; it meets the questions every uninstaller meets
  (what this copy installed and what it did not), and is a task when scheduled.

### BL-22 — The indices of the first SDK: the value, the ordered, the name and the trigram (scheduled as `T-430.28`; `DEC-71`)
- **Date:** 2026-12-20 | **Origin:** the owner's direction of 2026-12-20 — "a full inventory
  with existing and future indices, starting from the graph itself" | **Inventory:**
  `engineering/INDICES.md`
- **Summary:** The inventory names what stands — the containment tree (the natural index
  a path is resolved through), the dependency adjacency, the slot arrays, the cells, the
  catalog, the declared `IndexDef` views, the `shared_key` cursor — what node addressing
  adds (`DEC-70`: the reference, the path index per parent, the address book, the unique
  values, the holders), and what is proposed: the value index (equality), the ordered
  index (range and order), the name index (a file-name index), the trigram index
  (substring, `like`, `matches`), the compound index after; a word index only by a
  decision on the non-goal "no ANN/BM25 in core v1"; similarity, geospatial and
  graph-pattern indices named and excluded. Open with it: may a checkpoint carry a view
  (`SQ-99`) — decided: yes (`DEC-71`). Scheduled as `T-430.28`.

### BL-23 — The select sentence (decided as a first edition; scheduled as `T-430.29`; `DEC-71`)
- **Date:** 2026-12-20 | **Origin:** the owner's direction of 2026-12-20 |
  **Proposal:** `engineering/QUERYING.md`; the survey
  `engineering/research/query-surface-survey.md`
- **Summary:** `select nodes of type <type> [under <address>] [where <condition> …] [order
  by …] [limit …] [showing …] [explain]` — a scope, then the conditions in their written
  order, then order, limit and fields: what is written is what runs, for the paradigm has
  no planner; a condition is served by the index of its attribute or is a filter over the
  scope, and `explain` says which; `of ( select … )` on a reference attribute is the one
  composition, the inner select first; pagination — `offset`, `with ties` (needs
  `order by`). Decided as a first edition (`DEC-71`) and scheduled as `T-430.29`; the
  first SDK takes the object form and the unit of work of the same proposal (`SQ-100`).

### BL-24 — `on conflict` for a unit of work (the next alpha)
- **Date:** 2026-12-20 | **Origin:** the owner's question on `QUERYING.md` §2.1, rule 5
- **Summary:** When a commit meets a conflict — another session moved the database between
  the fetch and the commit (`ORDER_CONFLICT`, the conflict clock of `DEC-55`) — the first
  edition reports it and the application decides. An instruction on the commit is deferred
  to the next alpha: what to do — refetch and apply the working copy's changes again, so
  many times; keep the local value, or take the remote, per attribute; or overwrite — and
  what each may never do (move a node's state outside `fire`, rewrite a cell of the vector
  axis). Designed with the first SDK's unit of work, shipped after it.

### BL-25 — Search before 1.0.0: a ranked full-text index and vector similarity (decided as `DEC-72`; the slot is the owner's)
- **Date:** 2026-12-20 | **Origin:** the owner's correction of 2026-12-20 — *v1* is the
  1.0.0 scope, and "in the first v1.0.0 it should be" | **Inventory:** `engineering/INDICES.md` F1
- **Summary:** Two indices of the 0.9 line, before the gate: a word index over tokenized
  text with ranked retrieval (BM25), answering `select … where <text> matches '…'` with a
  rank and an order by it; and vector similarity (ANN) over the vector attributes — "one
  of the important features" (the owner, 2026-12-21). Both are built through the
  pluggable index-module seam (MANIFEST §5); the non-goal is amended (MANIFEST §4). Not
  before the first SDK — the trigram index (`T-430.28`) serves substring and pattern
  meanwhile. Tasks when the search milestone opens: the owner's words — "it might be on
  V0.9.0 or something similar, but exactly before V1.0.0".
- **The slot (2026-12-24, `DEC-75` (3)):** the stage `M5.1`, after `T-504` (the
  index-module seam) and before `T-505` (the gate) — on the 0.9 line, exactly before
  1.0.0; its tasks are numbered when the stage opens; the cut of `v0.9.0` closes it.

### BL-26 — References between nodes: a typed target, a list of references, setting-to-none on the delete (researched; undecided; the owner's)
- **Date:** 2026-12-22 | **Origin:** `DEC-70` (10) — "`vector<node_ref>` is not offered in
  v1; references between nodes are researched before the contract is amended" — the
  research `T-430.23` owed | **Survey:** `engineering/research/node-references-survey.md`
- **Summary:** What stands from `DEC-70`: a `node_ref` is a scalar cell — 16 bytes, the
  reference — that may name any node of the Database, its own holder included; checked at
  write, never dangling; its target's deletion refused with the holders and the way out;
  cleared by `none`. Three amendments are researched and left to the owner: (1) **a typed
  reference** — a `node_ref` constrained to one node type, as both object mappers take for
  granted (`SQ-102`); (2) **`vector<node_ref>`** — a list of references, whose cell in an
  append-only vector could not be cleared, so under the one rule its target could never be
  deleted: offered only with a rule of its own (`SQ-103`); (3) **an explicit
  setting-to-none on the delete** — a word on the command, never a schema default
  (`SQ-104`). The survey's recommendations: (1) before 1.0.0, if the first SDK asks for it;
  (2) refused until a clearing rule exists; (3) not before a user asks.

## 2. Active Open Specification Questions (`SQ-NN`)

| ID | Target | Summary | Status |
|---|---|---|---|
| **SQ-91** | owner (`T-430.5`–`T-430.6`, proposed; `T-504.3`) | **How a user without a toolchain obtains IcelatteDB.** The owner's direction (2026-12-17): prebuilt binaries per version, placed on the host by a script that downloads them; a prebuilt image, started the way PostgreSQL's is; the build from the source kept for developers. The mechanisms exist — the archive and the bootstrap of `T-430.4`, the image of `T-518` — and nothing is published: no release, no image, one platform, no default version, and the README's first path builds from the source. Ten decisions are put with their recommendations in `engineering/research/distribution-survey.md` §7.3: storage, the meaning of *latest* while every release is an alpha, the landing command (`DEC-64` amended on the pages of `main`), the channels, the registry, the image variants, the order of platforms, the first cut, the schedule, the libc of the stable build | **DECIDED** — `DEC-65` (`engineering/MANIFEST.md` §10), approved by the owner 2026-12-17, every recommendation of the survey §7.3: scheduled as `T-430.5` (the binaries, the bootstrap, the pages) and `T-430.6` (the published image) at the end of `M4.2`; items 2 and 3 amended by `DEC-66` (2026-12-17): pre-releases are labelled, nothing is `latest` before `1.0.0`, every command names the version |
| **SQ-88** | `M4.2` (`T-429`) | **Declarative schema reconciliation rules (S13 Stage 1).** Pin canonical definition equality (attribute/set/enum ordering), declarative spec file syntax, and non-destructive omission policy for catalog objects absent from a spec before implementing `T-429` | **DECIDED** — `DEC-62` (`SPEC-01 §19`), approved by the owner 2026-12-15: semantic equality on the declared fields; the schema file's grammar read as desired state; omission removes nothing. The follow-ups — other spec formats (YAML, TOML, an extended DSL) and a prune that deprecates the unnamed — are `BL-13`, post-V1 |
| **SQ-92** | owner (`T-430.16`; `DEC-69`, proposed) | **What does a read that names a node that is not there answer — `HISTORY`, `BLOCKERS`?** SPEC-02 §8 says `HISTORY {node, range}` answers a "journal-derived event list for the node" and says nothing of a node that does not exist; `NODE_READ` of one is `NOT_FOUND`, and the tool's `read-node 999` says so, where `history 999` prints nothing — was it an empty history or a mistyped id (the third audit's human gate, H4-d). Proposed: `NOT_FOUND`, as `NODE_READ`'s — one rule for every read that names a node; the error reference's row for `NOT_FOUND` already says "a node". Without it: the tool asks `NODE_READ` first and refuses in the same words, and over the wire an SDK's `history` answers an empty list. | **DECIDED** — `DEC-69` (SPEC-02 §12.63), approved by the owner 2026-12-20: `NOT_FOUND`, naming the node, as `NODE_READ`'s; a node that is there and has no row in the range answers an empty list. Implemented by `T-430.16` |
| **SQ-93** | owner (`BL-21`; the reference of a node) | **What is the reference of a node — its width, its form, who draws it, and where it must be unique?** Today `NodeId(u32)`, counted from 0, never reused, the index of the node's slot; on the wire `node_ref` is a `u32` (SPEC-01 §3). Proposed: a 128-bit UUID in version 4's layout, random, drawn by the kernel through an option and suppliable in `CREATE_NODE`; the slot stays inside the kernel and the files; unique in the database by the contract (no reference crosses a database, SPEC-01 §15) and across every host in practice — `SQ-51` loses its dependence on the identifier. With it an entry on SPEC-03 §1 D4, whose letter forbids a random value in a stored byte: a reference is a journaled fact field. The arithmetic and the prior art: `engineering/research/node-identity-survey.md`. | **DECIDED** — `DEC-70` (`engineering/MANIFEST.md` §10), the owner's decisions of 2026-12-20; the entries are written (2026-12-22, `T-430.23`): SPEC-01 §19 DEC-70 (1), SPEC-02 §12.64, SPEC-03 §9.17, SPEC-04 §9 (9) |
| **SQ-94** | owner (`BL-21`; the names of a node) | **How is a node named beside its reference — and what may a name change?** Proposed: a *name* in the key grammar of SPEC-01 §2, unique among the children of one parent, mutable by `rename node` (which re-addresses the paths of the subtree); an *alias*, 0 or 1 to a node (`BL-10`), unique in the database, movable by `alias <alias> <address>`; a *path* derived from names, `/graph/root/…/name`, relative to the *session context* — the base's key is `root`, the database's root when unset; `context` shows it, `context <key> <value>` sets one and `context <key>` shows one (`DEC-71`); a script sets it by the same command on a line of its own (a script has no variables, SPEC-02 §12.16); an address resolved at the boundary — `/` a path, `@` an alias, a reference by its UUID's shape — before any check — an address book and nothing else: a grant, a cell, an edge store the reference, so `grant … on @alias` is accepted and moving the alias moves no right; `NOT_FOUND` naming what does not resolve and `FORBIDDEN` by name for a node the subject may not read. At output a reference is shown with its path and alias on a terminal and alone in a pipe and in JSON. | **DECIDED** — `DEC-70` (`engineering/MANIFEST.md` §10), the owner's decisions of 2026-12-20; the entries are written (2026-12-22, `T-430.23`): SPEC-01 §19 DEC-70 (2)–(4), SPEC-02 §12.65–§12.66, SPEC-04 §9 (9), `engineering/ACCESS-CONTROL.md` §5.1, §5.4 o |
| **SQ-95** | owner (`BL-21`; the grammar of a command line) | **Do the commands read as sentences, and which words are the grammar's?** SPEC-02 §12.16's DEC "pins the verb set": `create-node`, `set-attr`, … with flags. Proposed: a verb and its noun (`create node`), every slot introduced by a required word (`of type`, `under`, `in graph`, `with alias`, `set`), no optional words, a fixed order with `set` last, the comma as the one separator, values as single tokens and addresses by their first character; the hyphenated verbs and the flags retire; the wire frames, JSON Lines and the compact table do not change; one parser with a golden test for the three readers. The prior art and the cost of an optional word: `engineering/research/command-grammar-survey.md`. A breaking change to every script of the alpha. | **DECIDED** — `DEC-70` (`engineering/MANIFEST.md` §10), the owner's decisions of 2026-12-20; the entries are written (2026-12-22, `T-430.23`): SPEC-02 §12.67 (the whole verb set, in place of §12.16's) |
| **SQ-96** | owner (`BL-21`; unique values) | **May an attribute's value be declared unique, and among which nodes?** Nothing in the contract says so: `IndexDef` kinds are `by_state`, `attr_presence`, `set_presence` (SPEC-01 §12). Proposed: `unique` on `AttributeDef` — `none | parent | graph` for a scalar, `none | node | shared_key` for a vector (the "second key": a value names one `(node, k)` among the vectors whose types declare the KeyType, SPEC-01 §6) — enforced through a derived view and refused `ALREADY_EXISTS` naming the holder; adding it to an attribute with duplicates is a tightening and refuses, counting them (AGENTS rule 12). A node's name is the first instance of `parent`. Open inside it: the vector's uniqueness at each `k`, or over the whole group. | **DECIDED** — `DEC-70` (`engineering/MANIFEST.md` §10), the owner's decisions of 2026-12-20; the entries are written (2026-12-22, `T-430.23`): SPEC-01 §19 DEC-70 (5), §7, §16; SPEC-02 §12.68; the question left open inside it — at each `k`, or over the group — is read as *at one `k`*, and the owner is told |
| **SQ-97** | owner (`BL-21`; a node that others reference) | **What happens when a node that others reference is deleted, and how is a reference removed?** The contract refuses the deletion: "deleting a referenced node MUST be rejected `HAS_DEPENDENTS`" (SPEC-01 §3; SGT-3.3) — and no command clears a cell (`ED-41`, deferred past V1), so "remove the references first" cannot be followed today. Proposed: the refusal kept as the one rule, naming how many nodes reference the node, the first few by path and reference, and the way out; `set node <address> <attr> none` brought forward for a `node_ref` attribute that is not required — a journaled fact that clears the cell, since the model already has an absent cell; no dangling value, which would let a reference name no node; an explicit setting-to-none on the delete left for later (PostgreSQL's `ON DELETE`: "RESTRICT or NO ACTION is more appropriate … an application that actually wants to delete both objects would then have to be explicit"). Open inside it: `vector<node_ref>` — not in v1, or a node referenced from an append-only vector not deletable until the vector's node is. | **DECIDED** — `DEC-70` (`engineering/MANIFEST.md` §10), the owner's decisions of 2026-12-20; the entries are written (2026-12-22, `T-430.23`): SPEC-01 §19 DEC-70 (6)–(8), §3; SPEC-02 §12.68; SPEC-03 §9.17 (d) |
| **SQ-98** | owner (`BL-23`; the select sentence) | **How is a read by condition expressed, and what may it do?** Today a read names its node (`read-node <id>`), a cursor takes a selector and a filter (SPEC-02 §8, §12.12), and the kernels are fixed: no planner. Proposed: `select nodes of type <type> [under <address>] [where <condition> …] [order by …] [limit …] [showing …] [explain]` — one sentence, one compile, the conditions run as written; the operators by the attribute's type (`=`, `in`, `above`, `below`, `between`, `contains`, `like`, `matches`, `is none`); `of ( select … )` on a reference attribute as the one composition, a semi-join inner first; `explain` names, per condition, the index or the scan; the cells of vectors through the `shared_key` cursor. No graph search by shape (the non-goal). `engineering/QUERYING.md` §1; the prior art in `engineering/research/query-surface-survey.md`. | **DECIDED** — `DEC-71`, the owner's decision of 2026-12-20: adopted as a first edition, with pagination — `limit <n> [offset <m>] [with ties]`, `with ties` needing `order by`; the entries on SPEC-02 §8 are `T-430.29`'s |
| **SQ-99** | owner (`BL-22`; the indices) | **Which indices exist, and may a checkpoint carry one?** The inventory is `engineering/INDICES.md`: what stands, what node addressing adds, what is proposed for the first SDK (the value, the ordered, the name and the trigram index; the compound after), what is named and excluded (a word index while "no ANN/BM25 in core v1" stands; similarity; geospatial; graph-pattern). Open inside it: every view is rebuilt from the journal at open (DEC-09) — for an index that grows with the data, may a checkpoint carry a view, as it carries the parts (`ED-32` reopened)? | **DECIDED** — `DEC-71` (a view carried by a checkpoint) and `DEC-75` (2026-12-24, the owner): the set of the first SDK's indices is `INDICES.md` §5 — the contracted four, the value, the ordered, the name and the trigram (`T-430.28`); the compound after; search (`BL-25`) in `M5.1` |
| **SQ-100** | owner (`T-431`; the first SDK's way with queries) | **How does the first SDK express a query?** The owner's design of 2026-12-20: a query as an object — a prototype of the node type, filled with the values wanted (a list for *in*, a range, a pattern), a reference attribute taking a node or another prototype, then searched with; beside queries bound to methods. Analysed in `engineering/research/query-surface-survey.md` §5 and proposed in `engineering/QUERYING.md` §2: `Task.query()` — a value, not a node; operator objects for everything but equality; `graph.search(prototype)` with `selecting(…)` for the fields; a reference condition as the one composition, inner first; an immutable snapshot and never a live object (P2, P3, the append-only axis); generated classes checked against the catalog's epoch; security in the kernel, never in the prototype. **On the owner's question of the same day** — take a fetched object, change an attribute, append to a vector, commit, with `@Transactional` — the unit of work of `QUERYING.md` §2.1 is proposed: a working copy; commit emits the commands in one transaction; the state moves only by `fire`; vectors take appends; a refused command ends the unit; a conflict is reported, not hidden; new nodes and references ordered at commit; `@Transactional` as an optional Spring integration over the wire's transaction. | **DECIDED** — `DEC-72`: the unit of work adopted (fetch, change, commit); the Spring integration first-class — the target framework; `on conflict` deferred to the next alpha (`BL-24`); the design input of `T-431` |
| **SQ-101** | owner (`T-430.12.1`; the site's letter `10`) | **Where is the bundle of `main` kept, so that a site takes `next` as a bundle?** The finding: a `next` taken from the repository archive is the tree and not the bundle — a source manifest declares no files, so the site serves none: the three diagrams of `next` are broken images (`404` at their addresses). The ruling is the site's second way (`DEC-72`): the documentation job keeps the bundle of `main` where a site can take it. The address: **A** — an orphan branch `docs-next` holding `icelatte-docs-next.tar.gz` and its `.sha256`, at `https://raw.githubusercontent.com/icelatte-io/icelatte/docs-next/icelatte-docs-next.tar.gz` — anonymous, stable, one request; needs `contents: write` for that job alone, the workflows running read-only by the owner's decision of 2026-12-13 — **recommended**; **B** — the artifact of the run, taken through the API by the receiver's read token: no new permission, not anonymous, three calls. A tag without an asset keeps the archive; the archive of a branch is a fallback and a degradation. | **DECIDED** — A (the owner, 2026-12-21): the orphan branch `docs-next`; the documentation job writes the repository's contents for that alone; implemented by `T-430.12.1` |
| **SQ-102** | owner (`BL-26`; a typed reference) | **May a `node_ref` be constrained to one node type?** From `DEC-70` (1) a reference names any node of the Database. Both object mappers type the target of an association (Jakarta Persistence's `targetEntity`; an EF Core navigation typed by the entity class), and a schema that wants "the owner of a task is a person" cannot say so. Proposed: `node_ref of type <key>` on the attribute — the target checked at write as R6 checks it, `SCHEMA` when it is of another type; the wire unchanged (a reference is a reference). The reasoning: `engineering/research/node-references-survey.md` §3, C7. | **OPEN** — researched 2026-12-22 (`T-430.23`); the owner's; recommended before 1.0.0 if the first SDK asks for it |
| **SQ-103** | owner (`BL-26`; `vector<node_ref>`) | **Is a list of references offered, and how is one of its cells cleared?** `DEC-70` (8) refuses the type in v1: a cell of an append-only vector cannot be cleared, so a node referenced from one could never be deleted under the one rule (`HAS_DEPENDENTS`). Proposed: offered only with a rule of its own — a vector of references is append-only like every vector, and a node it names is not deletable until the vector's node is. The reasoning: the survey §4–§5. | **OPEN** — researched 2026-12-22 (`T-430.23`); the owner's; recommended refused until a clearing rule exists |
| **SQ-104** | owner (`BL-26`; setting-to-none on the delete) | **May a delete set every reference to the node to `none` by an explicit word?** `DEC-70` (9) keeps `RESTRICT` as the one rule and leaves "an explicit setting-to-none on the delete" for later — a word on the command (`delete node <address> with cascade with clear`), never a schema default: an automatic action through a reference meets the cycles SQL Server refuses in cascades. The reasoning: the survey §5, C5. | **OPEN** — researched 2026-12-22 (`T-430.23`); the owner's; recommended not before a user asks |
| **SQ-105** | owner (`T-430.25`; the presentation of a node on a terminal) | **How does a client read a node's path and alias by its reference?** TERMINAL-PRESENTATION §9 asks a terminal to show `@alias /path <reference>` for a node; the wire carries a path only with the answers that make it — `CREATE_NODE`, `RENAME_NODE`, `MOVE_NODE` (SPEC-02 §12.65) — and nothing reads a node's path or alias by reference. The embedded mode asks the kernel. Until it is decided the client mode shows the path beside the reference of the node an answer just named, and the reference alone elsewhere. Proposed: `NODE_READ`'s reply carries the node's name, path and alias (`0x01C0 name`, `0x01C3 path`, `0x01C2 alias`), and a terminal presentation in the client mode reads a node before it names it; or a batched `LOOKUP {reference…}` frame for a table's nodes | **DECIDED** — `DEC-74` (2026-12-24, the owner): the name and the path are enough — `NODE_READ` carries the path, the name its last segment; an alias is read by a command of its own, `ALIAS_OF`, and stored nowhere but the address book; `T-430.25.2` |
| **SQ-106** | owner (`T-430.26`; the sentence) | **Is the published reserved list the table's introducers?** SPEC-02 §12.67 (8) publishes a hand-written list that is not its own table's introducers alone: it lacks `aux`, `bytes`, `guard`, `kinds`, `lag`, `predicate`, `since` and `snapshot`, and it names `compact` and `verbose`, which are the values of a choice and not introducers. Proposed: the list of the entry is replaced by a reference to the published one — `docs/reference/cli.md` (The reserved words) and `icelatte-script.introducer` of `docs/grammar.json`, both generated from the tool's table, which a test holds equal to the kernel's `RESERVED_WORDS`. Until decided, the implementation reserves the introducers the table holds. | **OPEN** — the rule ("the introducers alone") is applied; the entry's list is to be amended (2026-12-24) |
| **SQ-107** | owner (`T-430.26`; the cursor) | **May a column cursor read several states?** §12.67 writes `in state <state> {, <state>}`; the wire's `by_state` selector carries one state (§8), so a list cannot compile to the frames of today. Proposed: either the row reads `in state <state>` until a wire minor version carries a set, or the sentence opens one cursor a state — two answers, never one. Until decided, a cursor takes one state, and the sentence refuses a second. | **OPEN** — one state is taken (2026-12-24) |
| **SQ-90** | owner (`T-504.3`) | **Does the system's service need write access to `/etc/icelatte`?** The unit sketch of `engineering/INSTALLATION.md` §5.4 carries `ConfigurationDirectory=icelatte`, which grants the running service write access to the configuration directory. Nothing the Host does at run time writes there: `init` writes it — as the service user, through `runuser` — before the service starts, and the service only reads it. The unit of `T-430` follows the sketch, and the customer documentation says that the system's service writes `/etc/icelatte`. Dropping the line is a one-line hardening of the unit and a decision on §5.4. | **DECIDED** — `DEC-63` (`engineering/INSTALLATION.md` §5.4): dropped |
| **SQ-89** | `M5` (`T-500.1`) | **Adaptive tiered history index for 1M+ nodes (S15 Stage 2+).** Formal research (`engineering/research/history-index-survey.md`) evaluating frequency/recency-adaptive bounded memory caches (W-TinyLFU, ARC, generational hot/warm/cold promotion) paired with immutable per-segment on-disk inverted indices and Bloom/zone maps under strict consistency, lazy startup, P7 self-healing, and `audit_retain` (`T-503`); defines phased Stage 1 (M5 if needed) vs v1.x stages. **Input landed by `T-425` (DEC-58):** the derived-motion ledger (`EngineState::derived_motions`) grows with the derived motions of every applied unit and nothing retires it; `Kernel::history_stats()` (hits, misses, records skipped, prefix replays) measures the seam. Bounding the ledger per node at scale, and retiring it with `audit_retain`, are this research's work | **SCHEDULED** — `M5` research task `T-500.1` |
| **SQ-87** | `M4.2` review / `M5` | **Does a dependency deficit or an inhibition refuse an action?** Verified 2026-12-13 while writing the customer documentation: `blockers <node>` reports `dependency_deficit` for `and` / `or` / `kofn` / `weighted` edges and `inhibited` for an `inhibit` edge — and a human action fires the transition regardless (each kind probed on a live Host). `evaluate_incoming` is consulted by `blockers` alone. Open: whether SPEC-01 §10 makes satisfaction a gate of an invoked action, or a report and a gate of what the engine fires alone. `docs/concepts/dependencies-and-guards.md` states the behavior as it is and changes with the decision | **OPEN** — awaits a DEC |
| **SQ-43** | `M5` (`T-500`) | **Scale and performance targets refined.** Measure finished `M3`/`M4` implementation (including per-database multi-writer wire evaluation) to establish binding `M5` hardening gates | **SCHEDULED** — `M5` entry task `T-500` |
| **SQ-84** | `M5` (`T-503`) | **Journal cost of authorization denials (deferred from `SQ-83` / `DEC-55`).** Every denial currently writes and syncs a single-record `AUTHZ` journal unit (`SPEC-03 §9.12a`). Evaluate moving denials to a durable non-lossy security audit stream after `ED-82` is resolved | **OPEN** — deferred to `M5` with measurements |
| **SQ-44, SQ-45** | `M6` (`T-602`) | **Segment chains: ordering and append routing** (`engineering/SHARDING.md §7.2` R-1, R-2) | **RESEARCH (M6)** |
| **SQ-46, SQ-48, SQ-52** | `M6` (`T-605`, `T-606`) | **Cross-shard effects, vertical co-keyed reads, derived OLAP graphs** (`engineering/SHARDING.md §7.2` R-3, R-4; cuts on composition axis only) | **RESEARCH (M6)** |
| **SQ-47, SQ-49, SQ-50, SQ-51** | `M6` (`T-601`, `T-603`) | **LSN scope, replication protocol, placement metadata, shard-scoped ID allocation** (`engineering/SHARDING.md §7.2` R-5, R-6) | **RESEARCH (M6)** |

---

## 3. Active Engineering Defects & Deferred Work (`ED-NN`)

| ID | Target | Summary | Status |
|---|---|---|---|
| **ED-105** | `M5` (`T-500`) | **Twenty-five configuration keys are validated, carried by every profile and read by no component.** Found 2026-12-13 (T-420) by scanning the crates for each key's consumer: `engine.worklist_batch_depth`, `engine.stall_grace_ms`, `engine.propagation_queue_cap`; `storage.group_commit_window_ms`, `sync_method`, `crc_block_bytes`, `part_target_bytes`, `merge_max_parts`, `merge_staging_bytes`, `arena_structure_bytes`, `arena_parts_bytes`, `arena_sessions_bytes`; `resources.worker_threads`, `sequencer_queue_depth`, `merge_pool_threads`, `memory_budget_shares.*` (3), `allocator.*` (5); `observability.metrics_interval_ms`, `slow_cursor_trace_ms`. ED-36 and ED-70 name eleven of them; fourteen are new. The key reference (`icelatte::config::reference::RESERVED`) marks them `reserved` | **OPEN** — evaluate with measurements at M5 |
| **ED-106** | `M5` (`T-500`) | **`storage.sync_method` takes other words than the storage format names.** SPEC-03 §9.8 names `open_datasync` and `open_sync`; the file reader's enumeration is `opendatasync` and `opensync`. The key is unread (ED-105); the key reference prints the words the reader accepts | **OPEN** — decide the words before the key gets its reader |
| **ED-107** | `M5` | **An unknown enumeration word in a configuration file is refused naming its section and the word, not its key.** `storage.sync_method = "bogus"` answers `unknown variant … (in section `[storage]`)`; WPT-10.5 asks for the key and the section. Found 2026-12-13 by `config_reference` | **OPEN** — small fix; unscheduled |
| **ED-109** | `M4.2` (`T-423`, proposed) | **User-facing messages and generated files cite internal specification sections.** The headers `icelatte init` writes into `policies.toml` and `identity.toml` (`(SPEC-02 §4)`, `(SPEC-02 §12.29)`); the refusals `init` (`(SPEC-01 §2)`), the identity map and the secrets file (`not a key (SPEC-01 §2)`), a subject name on the wire (`icelatte-tx/src/state.rs`), and the schema file's two (`is not a schema op (SPEC-01 §16)`, `is not a whitelisted predicate form (SPEC-01 §13)`). The help texts were cleaned in T-512/T-523 and T-420; `secrets_file.rs:339` asserts one of the strings. Found 2026-12-13 (T-420) | **OPEN** — unscheduled; T-423 is the natural slot |
| **ED-110** | `M4.2` (`T-423`, proposed) | **`ORDER_CONFLICT` answers cases that are not a conflict.** An action on a transition the node's state does not match (`transition fires from `open`, node is in `running``) and an action inside a transition's lag (`lag 1000 ms not elapsed since state entry`) both answer `ORDER_CONFLICT` — the code of an explicit transaction that lost a race. The hints are right; the code misleads a client that branches on it. Found 2026-12-13 (T-420) | **OPEN** — unscheduled; a registry question (SPEC-02 §7) as much as a message fix |
| **ED-111** | `M4.2` (unscheduled) | **A `grant` or `revoke` line of a schema file never parses.** `grant --role r --subject s --target graph:g`, `--role=r` and positional forms all answer `this command needs --role` / `--target` from `schema plan`, though the op registry lists both as schema ops and the CLI reference's example file carried the line until 2026-12-13. The data command (`icelatte-cli grant …`) works. Found 2026-12-13 (T-420) while validating the reference's example | **OPEN** — unscheduled |
| **ED-113** | Unscheduled | **The changelog carries internal identifiers.** `CHANGELOG.md` travels in every documentation bundle as the release-notes page and names 204 task, defect and decision identifiers by the audit kit's count. Either the changelog's style drops them from *Unreleased* on, or the site renders the page through a filter | **DECIDED** — `DEC-66`: the release page carries a description written for customers; the changelog stays the complete record. Whether the site filters its page remains the site's |
| **ED-114** | Unscheduled | **Two narratives over the same examples.** The audit kit's guide (`tools/test-evidence/kit/README.md`) and `docs/getting-started/` describe the same files by hand. Generate the kit's guide from the pages, or accept two texts and say so | **DONE** (2026-12-19): the kit carries no narrative since `ED-132` — its guide points to the public documentation and holds the logs alone. |
| **ED-115** | Unscheduled | **The text log carries ANSI colour on a pipe, and one test set's cleared environment drops the recorder's `NO_COLOR`.** The product colours its text log unless `NO_COLOR` is set — on a pipe as on a terminal, so the server container of the Docker stack logs escapes into `docker compose logs` (the kit's transcript has them removed and says how many lines carried them). `icelatte-cli` `client_mode` launches with `env_clear()`: 95 coloured log files in a release report, where every other set's are plain. Found 2026-12-14 (T-426) | **OPEN** — small: colour only where stderr is a terminal (`NO_COLOR` honoured as now), and `NO_COLOR=1` named again after that set's `env_clear` |
| **ED-116** | `M4.2` (`T-430`, found by CI) | **Three wire tests let the keepalive reclaim their own sessions on a slow machine.** `mct_6_2` (a session idle through another's 500 round trips), `wpt_9_1` and `wpt_9_3` (watchers idle while the units are written) ran under the harness's default keepalive — closed after 500 ms × 3 without a read. On the development machine the first takes 1.2 s, a quarter of a second under the line; on a slower machine every one of them fails with `Broken pipe` (reproduced in Ubuntu 24.04 under a 6-CPU container: 3.8 s, 3 of 3 runs). | **FIXED** (2026-12-15): the three tests set `keepalive_ms: 60_000`, as `wpt_6_2` already did — they are not about the keepalive. Which test failed in CI runs #193 and #196 could not be read (the log needs an authenticated `gh`); the fix is of what reproduced; it was not the failure of CI runs #196–#198 (`ED-119`), and whether it was #193's is not known. |
| **ED-117** | `M4.2` (`T-430`, found by reproduction) | **The pooler's binary test assumed port 1 cannot be bound.** `started_right_it_listens_and_stops_cleanly` asserted `TcpListener::bind("127.0.0.1:1")` fails — true only where unprivileged users may not bind low ports; a container's network (`ip_unprivileged_port_start = 0`) lets them, and the suite fails there. | **FIXED** (2026-12-15): the upstream address is a port the operating system hands out, released again — an address nobody serves, on any machine. |
| **ED-118** | `M4.2` (observed under `T-430`) | **The pooler once ended a client's stream where a resume was expected.** `icelatte-pooler` `tests/pooler.rs` `a_client_with_one_keepalive_unanswered_is_still_resumed` failed once in six local runs of the suite (`taskset -c 0-3`, nine tests of the binary in parallel): `a reply: the server ended the stream` at the `client.ping()` that follows `drop_upstreams()` — within milliseconds, where the Host's keepalive (100 ms × 500) allows fifty seconds. | **OPEN** — seen once, not reproduced since (three runs on two cores, one on four, the Ubuntu 24.04 container: green). Not CI's failure: runs #196–#198 failed in the library tests of `icelatte` (`ED-119`). (An earlier note read the failing runs' four to five minutes as a place in the suite — wrong: that step's duration includes compiling the test binaries.) |
| **ED-119** | `M4.2` (`T-430`, found by CI #196–#198) | **A test of `T-430` asserted silence on a port it had released.** `service::tests::status_says_what_answers_on_each_listener` (and `the_listener_is_waited_for_within_a_bound`) asked the system for a free port, let it go, and expected nobody to answer on it — but the binary's 32 tests run in parallel, and on CI's kernel a neighbor's listener was handed that port: `tcp 127.0.0.1:46427 answering` where `silent` was asserted. Never on the development machine: its kernel gave a released port to nobody in 40 000 tries, under churn too. | **FIXED** (2026-12-16): the tests hold their port for their whole run — `ReservedTcp`, bound and not listening (refused, and untakeable by a specific or a wildcard listener) until the test makes it listen; its contract is its own test, `a_reserved_port_is_the_test_s_alone`. 65 runs of the binary on four cores, half under port churn: green. |
| **ED-120** | `M4.2` (`T-430`, found by CI #199–#200) | **A test helper guessed where the binaries are from the test executable's own path.** `icelatte_tests::launch::sibling_binary` took the directory above `target/<profile>/deps/` as the binaries'; on a hosted runner the `service` test's executable is under `target/debug/build/<package>/<hash>/out/`, and the lookup for `icelatte-cli` ended in `… is not there`. | **FIXED** (2026-12-16): cargo is asked — `cargo build -p <package> --message-format=json` — and the artifact that is the executable is read off its message. |
| **ED-121** | `M4.2` (`T-430`, found by reading CI's path) | **The real test's socket path sat on a Unix socket's limit.** The tree's name made the layout's socket 107 bytes on a hosted runner (`/home/runner/work/<name>/<name>/target/tmp/…`) — 108, refused, with a five-digit process id. | **FIXED** (2026-12-16): a short tree name (97–99 bytes there), and the test skips, saying the count, where its checkout is too deep. |
| **ED-122** | `M4.2` (`T-430`, found by CI #199–#202 under a real user manager) | **A user's unit removed capabilities from the bounding set, which a user manager cannot do.** `unit_text` gave both units `CapabilityBoundingSet=`, `AmbientCapabilities=` and four options that imply the same (`PrivateDevices=`: CAP_MKNOD, CAP_SYS_RAWIO; `ProtectKernelModules=`: CAP_SYS_MODULE; `ProtectKernelLogs=`: CAP_SYSLOG; `ProtectClock=`: CAP_SYS_TIME, CAP_WAKE_ALARM — `systemd.exec(5)`). In a per-user manager these rely on an implicitly enabled user namespace; where the kernel does not grant it, the manager cannot drop from the set and systemd 255 (Ubuntu 24.04 — a hosted runner) refuses the start: `Failed at step CAPABILITIES … Operation not permitted`, `status=218/CAPABILITIES`, restart after restart. On the development machine (systemd 259) the same unit starts, so no local run showed it, and `systemd-analyze verify` passes it: every `service install --user` on such a machine would have crash-looped. | **FIXED** (2026-12-16, in two steps — the explicit lines first, then the four implied options after the runner's journal said the same again): all six are the system's unit's alone; a user's service holds no capability to protect against. The real-manager test runs on CI, and its failure carries the manager's status and the Host's last journal lines. |
| **ED-125** | the third audit's kit | **The kit's Docker stage needs static binaries, and the kit is built from a release-profile build.** Since `T-430.6` the image is Alpine: a binary linked against glibc does not run in it. `verify-docker.sh` refuses such a binary with the way out; the kit's next build is to take the binaries of its Docker stage from the release's archive (`icelatte-<tag>-<target triple>.tar.gz`), or to run the stage from the published image — a change to `tools/test-evidence/audit-kit.py` and its kit. | **CLOSED** (2026-12-19) as moot: the kit carries no Docker stage since `ED-132`. |
| **ED-126** | `M4.2` (`T-430.6`, observed) | **Two third-party actions are not pinned to commits.** `dtolnay/rust-toolchain@stable` names a branch — its channel — and `Swatinem/rust-cache@v2` a tag; GitHub's guidance is a full-length commit SHA (the four actions of Docker are pinned since `T-430.6`). Pinning `dtolnay/rust-toolchain` takes `with: toolchain: stable` beside the SHA. | **OPEN** — small; unscheduled |
| **ED-127** | CI (run #221) | **`cargo test` failed once in the `clippy-test` job of run #221 (a ledgers-only push), and its log is not retrievable** (`gh run view --log` answers nothing). The four runs that followed, over the same tests, were green: a test that fails sometimes on a runner. Unnamed until a log or a local stress run shows it. | **OPEN** — the next red run is read before anything else |
| **ED-128** | CI (run #230) | **Two runs published `edge` at once, and one read a different image on each registry.** Runs #230 and #231 followed each other within minutes; #230's job compared the digests of `edge` while #231 was between its two pushes. The mutable tag was consistent again when #231 finished. | **FIXED** (2026-12-17): `release-image` runs under a concurrency group, one publisher at a time, never cancelled in flight; `ci_workflow` holds both words. |
| **ED-129** | the registries (2026-12-18, `DEC-66`) | **The images published before *nothing is `latest` before 1.0.0* carried `latest` and `latest-dev`.** GHCR: a one-off workflow (dispatched, then removed) deleted the two versions that carried them — on GHCR a version is one image with every tag that names it — and pushed the release's own four tags again from Docker Hub by digest. Docker Hub refused the same deletion with 403: the token's permission is Read & Write, and deleting needs Read, Write, Delete. | **FIXED** (2026-12-18): the owner deleted the two tags on Docker Hub's page; no tag named `latest` remains on either registry |
| **ED-130** | the release's job | **The Docker Hub overview is pushed by hand.** `docker/hub-overview.md` is the overview's source and names the version, as the README does (`ci_workflow` holds the two together); the owner pastes it into the repository's page. The job of a tag could update it through the Docker Hub API, which a token of permission Read & Write allows. | **DONE** (2026-12-19): the owner pasted `docker/hub-overview.md` into the repository's description under the new name, after the publishing of `0.1.0-alpha.2`. What stays an improvement, unscheduled: the job of a tag writing the overview through the Docker Hub API. |
| **ED-131** | `docs/reference/config-keys.md` (found by the owner, 2026-12-18) | **The section on the profiles reads as a contradiction.** One paragraph speaks of a profile, the next of a Host that has none, and the table's titles carry `(default)` again. The owner's reading is the right one — a profile is the initial configuration chosen at installation; after it the file is the configuration — and the section should say so in those words: one term (*installation profile*), one sentence under the table on what `(default)` means, one on changing the file at any time, and a mention of `icelatte config autodetect`, which exists. | **OPEN** — to schedule |
| **ED-132** | the third audit's kit (the owner's direction, 2026-12-18) | **The kit carries no binaries.** The auditor acts as a customer and installs from the public sources by the documentation alone: the release's assets and the image. The kit is the test logs and the link to the repository. `tools/test-evidence/audit-kit.py` packages binaries, Docker files and examples today; `ED-125` (its Docker stage) is then moot. | **DONE** (2026-12-19): `tools/test-evidence/audit-kit.py` packs the guide and the logs alone — no binary, no Docker file, no example; the guide says how a customer obtains the product and what to check first. The kit is `~/dev/isolated/icelatte-reports/001-2026-12-19-first-audit-kit/`, a new mailbox: the report of the release's own tree (`v0.1.0-alpha.2`: 1074 of 1074, the four gates green), 110 tests of the 14 client-facing sets, 991 launches each paired, 55 sessions with their transcripts, 2204 files under `SHA256SUMS`; read back as a stranger, its install command installs `0.1.0-alpha.2`. `ED-125` and `ED-114` closed with it. |
| **ED-133** | before the first publication under the new name (`DEC-67`) | **The trademark registers were not searched for IcelatteDB.** The name checks covered the code host, the package registries, the domains and the encyclopedia; no tool of this project reads a trademark register. | **OPEN** — the owner's, before the repository is made public |
| **ED-134** | the former name's assets (`DEC-67`) | **The former domain is still registered, and the former Docker ID still exists.** Neither carries anything since 2026-12-19. A redirect from the former domain would carry the other project's users to this one and is not to be set. | **OPEN** — the owner's: the domain lapses or is handed over; the Docker ID stays empty |
| **ED-135** | the organization and the repository on GitHub (found 2026-12-19, `DEC-67`) | **The settings of the organization and the repository have no tracked record.** Rebuilding them under the new name took the labels, the topics, the limits and the form of the allow-list from guesswork, the former organization being deleted: the record named the items and not their values. One page that names every switch and its value — the organization's, the repository's, and the rulesets — makes the next rebuild exact. | **OPEN** — the owner's: a tracked page, proposed as `engineering/REPOSITORY-OPERATIONS.md` |
| **ED-136** | CI (run #50489535987, on a ledgers-only push) | **A test of the keepalive budget failed once on a runner and was green on the next run over the same code.** `crates/icelatte/tests/serve.rs` `a_frame_that_never_completes_ends_the_connection_within_the_budget` — its assertion at `serve.rs:2087` (`the connection ends, and nothing came before the end`) did not hold within its five seconds; the budget it measures is 150 ms. The named instance of `ED-127`. | **OPEN** — to schedule: read `closes_within` and the server's first keepalive tick for the race, then bound or order it |
| **ED-137** | CI (run #50494505788, on the renamed tree) | **A test of the demand-driven clock failed once on a runner: a deadline overtook the lag it measures.** `crates/icelatte/tests/host_serve.rs` `t424_demand_driven_clock_preserves_deadlines_lags_written_us_and_epoch_gte` — `start lag_node` was refused `transition fires from `open`, node is in `expired`` (`host_serve.rs:2513`): on a loaded runner the node's deadline fired before the test invoked the lagged transition. Green in three whole runs on the development machine the same day. The second named instance of `ED-127` after `ED-136`. | **OPEN** — to schedule with `ED-136`: drive the test's clock by the engine's own `ADVANCE_TIME`, never by the runner's load |
| **ED-138** | the tests (report 007, 2026-12-19) | **Five helpers of the tests wrote a password to a child and failed the test on the broken pipe when a refused command ended first.** `crates/icelatte/tests/init_serve.rs` `init_refuses_by_name_and_writes_nothing_when_refused` failed once under the evidence recorder — `the binary spawns: BrokenPipe` — and was green in every whole run of the suite the same day. The same write stood in `cli/tests/audit_cli.rs`, `audit_findings.rs`, `layout.rs` and `user_cli.rs`. | **FIXED** (2026-12-19): the helpers take a closed pipe as the child's answer, as the product's own `service` already does. |
| **ED-139** | the evidence recorder (reports 007 and 008, 2026-12-19) | **A launch through a terminal leaves no pair in a report.** `icelatte-cli--planner` `a_plan_read_on_a_terminal_is_verbose_unless_a_script_says_otherwise` starts the tool twice on a pseudo-terminal, and nobody captures the product's log: two unpaired launches in every report since the terminal tests. None of the audit kit's sets launches through a terminal. | **OPEN** — to schedule: the recorder captures a terminal launch's streams as it does a piped one's. |
| **ED-140** | `M4.2` (`T-430.12`, proposed) | **The refusal of the catalog to a subject that holds no grant leaves no record in the journal.** `Kernel::authorize_schema_read` (`crates/icelatte-tx/src/kernel.rs`) answers a `SCHEMA_READ` of such a subject `FORBIDDEN` and commits nothing — it borrows the kernel immutably, where every other refusal (`require_readable`, `authorize_admin`, a command's deny) commits an `AUTHZ` record as a unit of its own, as SPEC-01 §14 (P9), SPEC-03 §9.12a and `engineering/ACCESS-CONTROL.md` §5.6 (D6) say. The tool reads the catalog before every command, so through the tool every command of such a subject ends there, without a record. Found 2026-12-20 (`T-430.11`) on a scratch Host: two subjects without a grant refused by name, `last_lsn` unchanged, the journal not naming either. The page says so until it is fixed. | **FIXED** (2026-12-20, `T-430.12`): the deny is committed as a refused read's is — one `AUTHZ {deny, SCHEMA_READ}`, a unit of its own; two tests of `kernel_authz.rs`, one of `schema_plane.rs`, the oracle's stranger asking for the catalog; 8 of 8 mutants. The page lost its clause the same day. |
| **ED-141** | the kernel (found 2026-12-20, `T-430.12`) | **The conflict clock is not carried by a checkpoint.** `write_seq` counts the units that change state as they are applied; a snapshot does not save it, and a reopen replays the journal from the checkpoint — so after a checkpoint and a reopen the clock counts the units since the checkpoint where the live run counted from the beginning (a test read 8 live and 1 reopened). It changes no outcome: `base_seq` is taken at `TXN_BEGIN` and compared at `TXN_COMMIT` within one life of the kernel, and a transaction does not survive a restart (`RESUME_EXPIRED`; SPEC-02 §5). The contract says nothing of the clock across a checkpoint — `DEC-55` says live and replay compute the same clock, which is true of a whole replay. | **RECORDED** — informational: a test comparing `write_seq` across a checkpoint compares the wrong thing |
| **ED-124** | `M4.2` (`T-430.5`, found by hand on the rehearsal's archive) | **On a release's copy of `install.sh`, `--archive` was overridden by the copy's version.** The address of the version was composed after the arguments were parsed, for every copy that carried one — named or not — and the test that meant to hold the line passed for the wrong reason: its release held the same version at hand. The rehearsal was green; the by-hand run on its real archive was not. | **FIXED** (2026-12-17): the address is composed only when no archive is named; the test tells the two apart by the content of what was installed; `I56` holds the line (30 of 30 killed). |
| **ED-123** | `M4.2` (found by CI run #210) | **The tests of the scratch directory forked beside an open descriptor.** `tests/tests/scratch.rs` runs its tests in parallel threads; one forks a child, and between the fork and the exec the child holds a copy of every descriptor the process holds — a sibling's open file, `ED-85` again — so `a_directory_is_never_taken_from_under_a_live_descriptor` was refused as held by a child (once on CI, once in a Docker reproduction; never locally otherwise). | **FIXED** (2026-12-16): the four tests that fork or hold a descriptor take the `alone()` guard, one at a time; the dispatch run #212 that followed was green in every job. |
| **ED-16** | `M5` (`T-503`) | **Journal horizon cannot advance past LSN 1.** Required for retiring sealed journal segments under `audit_retain` (`SFT-6.3` retention half) | **OPEN** — scheduled in `M5` `T-503` |
| **ED-36** | `M5` (`T-501`) | **Background assembler config keys inert until compaction worker lands.** `storage.part_target_bytes`, `merge.max_parts`, `merge.staging_bytes` are validated but consumed once background merges exist | **OPEN** — scheduled in `M5` `T-501` |
| **ED-45** | `M5` (`T-500`) | **Watch fan-out performance baseline.** Measured 1,000 units to 5 subscribers in 0.24–0.39 s (~50 µs/fan-out); revisit against `SQ-43` latency targets | **OPEN** — benchmarked in `M5` `T-500` |
| **ED-52** | `M5` / Admin reload | **Databases registered via embedded CLI while `icelatte serve` runs are not attached until restart.** Step 1 mitigations shipped (`T-527`: `served` field + honest `NOT_FOUND` + `host.database_unserved` log). Target design (option 1B): trigger live attach from atomic registry writes | **DEFERRED** — admin-plane reload task (DEC at implementation) |
| **ED-70** | `M5` (`T-500`) | **Allocator & arena metrics unwired.** `resources.allocator.*` and `storage.arena_*_bytes` are validated config keys without runtime wiring; omitted from Prometheus `/metrics` until wired | **OPEN** — evaluate in `M5` `T-500` |
| **ED-82** | `M5` (`T-503`) | **File log writer (`tracing_appender::non_blocking`) is lossy at capacity (128 lines).** Must evaluate backpressure (`lossy(false)`) and dropped-line metrics so `security` audit logs cannot lose records under burst | **OPEN** — scheduled in `M5` `T-503` |
| **ED-90** | `M5` (`T-503`) | **Product temporary directories (`verify`, `database import`, prefix check) use PID-based names.** Replace with collision-proof scratch naming and checked removal | **OPEN** — scheduled in `M5` `T-503` |
| **ED-31** | Post-V1 | **Log file retention, size-based rotation, and OpenTelemetry export** (`ARCHITECTURE.md §12.1`) | **DEFERRED** — post-V1 |
| **ED-41** | Post-V1 | **Attribute set member editing (`AlterAttributeSet`) and explicit cell-clearing data command** (`DEC-15`) | **DEFERRED** — post-V1; **in part brought forward (2026-12-20, `DEC-70`):** the clearing of a `node_ref` cell by `none` is `T-430.27`'s — the contract is written (SPEC-01 §19 DEC-70 (6), SPEC-02 §12.68, SPEC-03 §9.17 (d): `CLEAR_ATTR`); the member editing of a set and the clearing of any other cell stay post-V1 |
| **ED-55** | Informational | **TLS crypto provider is `ring`.** Fast builds with zero CMake dependency; FIPS builds switch to `aws-lc-rs` with `fips` feature if ever required | **RECORDED** — informational |
