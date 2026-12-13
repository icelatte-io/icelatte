# AGENTS.md — IcelatteDB Engineering and Agent Policy

## Project

**IcelatteDB** (by Emergenta) — multi-graph, schema-typed, stateful graph database with
scalar and vector attributes and deterministic derived state. Internal codename: `uvdb`.

## Governing Contract (Frozen; Amend Only via Formal Decision Entries)

1. `engineering/MANIFEST.md` — v0.3 constitution: 16 pillars, non-goals, decision log.
2. `engineering/ARCHITECTURE.md` — components, crate layout, data flows, concurrency, security.
3. `engineering/specs/SPEC-01-schema-graph.md` — FROZEN v1.0.
4. `engineering/specs/SPEC-02-wire-protocol.md` — FROZEN v1.0.
5. `engineering/specs/SPEC-03-storage-format.md` — FROZEN v1.0.
6. `engineering/specs/SPEC-04-mcp-surface.md` — FROZEN v1.0.
7. `engineering/MODEL.md` — unified non-normative reading of the contract, every statement
   labelled **[S]** stated / **[D]** derived / **[O]** open. Required reading before
   starting any task. When a concept is misread or corrected, update BOTH the code and
   `engineering/MODEL.md` §11.

Post-freeze specification changes REQUIRE a formal Decision Entry (`DEC-NN` in the owning
spec or `engineering/MANIFEST.md` §10) approved through project governance. **No silent
spec drift.**

**Repository layout.** `docs/` holds the published product documentation — the single
source of truth per product version, written for customers. `engineering/` holds the
contract, the design documents, the research reports and the ledgers — `TASKS.md`,
`BACKLOG.md` and `STATE.md` under `engineering/ledgers/` — and is never published.
`DEVELOPMENT.md` at the root is the index of the engineering documentation;
`CONTRIBUTING.md` is the entry point for contributors.

## Roles

- **Governance / Maintainers:** approves specification/manifest amendments, formal
  `DEC-NN` entries, and architectural scope changes.
- **Implementation & QA:** implements scheduled tasks from `TASKS.md`, writes and runs
  all functional and mutation tests.
- **Independent Reviewer (Supervisor):** reviews completed tasks in isolated sessions
  against specification references and acceptance criteria; signs off or returns
  findings without sharing implementation session context.

## Working Rules

1. **Spec-locked development.** Take tasks exclusively from `TASKS.md`. Every task cites
   specification sections and acceptance test IDs. Do not implement unscheduled features —
   propose a `TASKS.md` or `BACKLOG.md` entry first.
2. **Testing law (strict).** Every test — unit included — must be a real functional test
   asserting data consistency, state mutation, error outcomes, or replay identity.
   "Process exited 0" is not a passing test. Spec Test Definition tables (purpose,
   principal target, expected outcome, level) are binding.
3. **Definition of Done:** spec refs cited → acceptance tests green → mutation & full
   workspace checks green → reviewer sign-off → `TASKS.md` updated → no unplanned features.
4. **Scope guard.** Deferred ideas go to `BACKLOG.md` (`BL-NN`) with rationale. V1 scope
   is bounded to `M1–M4` (`M4.1–M4.3`) plus `M5` hardening and full acceptance sign-off.
5. **Pillars are invariant.** `engineering/MANIFEST.md` P1–P16 apply to every change: no hardcoded
   tunables (`SPEC-02 §10`), no state-write APIs (P2), no inline schema definitions (P3),
   journal is the sole authority (P7), timer wheel is the sole clock (P8), compactness (P11).
6. **Determinism is mandatory.** Any change that can affect replay output MUST pass the
   determinism oracle (`SPEC-03 §1` D1–D4, `SFT-1.1`) before merge.
7. **Status ledger discipline.** Keep `TASKS.md` statuses current and terse. Keep
   `STATE.md` strictly to concise volatile current-session state; durable rules belong here.
8. **Language (strict, binding).** English only — in ALL outputs: replies, code,
   documentation, comments, commit messages, questions, summaries, and TODO lists.
   Non-English input is read and answered strictly in English. Before sending any reply,
   verify that every sentence is in English; rewrite completely if any non-English word
   appears.
   Commit style: concise imperative citing the task ID (e.g., `T-421: hot reload secrets.toml`).
9. **Tag discipline.** Every milestone completion receives an annotated tag `m<N>-<slug>`
   (e.g., `m0-bootstrap`, `m1-graph-core`, `m4.1-client-server`) pushed to `origin` as
   part of Definition of Done. Task checkpoints may use `t<NNN>-<slug>`. Tags define
   auditable review ranges (`git diff <prev-tag>..<tag>`) and are never retro-batched.
10. **Contract review before every task.** Before starting any task, re-read
    `engineering/MODEL.md` (relevant sections), `engineering/MANIFEST.md` §8,
`engineering/ARCHITECTURE.md` §13, and
    every specification section cited by the task. Verify dependency order, binding test
    level (unit vs. integration), exit criteria, and consistency of `TASKS.md`,
    `BACKLOG.md`, and `STATE.md`. Record discrepancies explicitly rather than absorbing
    them silently.
11. **A name is not a definition.** Understand the architecture; never infer semantics
    from an identifier name. Any concept not specified or marked **[O]** in
    `engineering/MODEL.md` is an open specification question (`BACKLOG.md` `SQ-NN`) to resolve
    before implementation, never an arbitrary guess.
12. **Schema updates never delete data.** A schema transaction may add, deprecate,
    tighten, restructure, and remove definitions; it never deletes cells, nodes, or edges.
    Removal is refused `R13_IN_USE` while live data depends on it (`SPEC-01 §19` DEC-15).
    Data is deleted only by explicit data commands. Every new schema op states and tests
    its live-data guard.
13. **Version discipline.** One product version lives in workspace `Cargo.toml`. Every
    user-visible change adds a Keep-a-Changelog entry under *Unreleased* in
    `CHANGELOG.md`. `main` is always releasable. Version cuts follow `engineering/VERSIONING.md`
    as annotated, pushed `v…` tags.
14. **Delegated implementation decisions and milestone boundaries.** Minor implementation
    options that do not alter a pillar, frozen spec body, crate layout, or milestone scope
    are analyzed, decided, documented (`DEC` or `BACKLOG` entry), and reported. Major
    architectural changes stop for explicit approval. Milestones are independent stages:
    later-milestone questions are researched and decided when their milestone opens.
15. **Observable long-running jobs.** Any test, stress, or mutation run taking minutes
    runs detached (`setsid nohup … &`) so an interrupted wait does not terminate it, and
    reports progress (completed count, elapsed time, estimated remaining time) polled in
    short slices. Mutation runs execute against an isolated tree copy via
    `tools/mutation/mutsync.sh`, `tools/mutation/mutate2.py`, `tools/mutation/stress.sh`,
    and `tools/mutation/wait_on.sh` (scratch artifacts stay under `/tmp`). Timeouts act
    solely as safety caps against hangs.
16. **Numbering is a strict 1-to-1 execution sequence.** Milestone numbers
    (`M0 → M1 → M2 → …`) and task numbers within each milestone (`T-421 → T-422 → …`)
    encode exact execution order — never opaque IDs. A higher-numbered milestone MUST
    NEVER execute before a lower-numbered one, and tasks inside a stage MUST execute in
    ascending numerical order. Insertions between existing items use dot sub-numbering
    (`M4.1`, `M4.2`, `M4.3`; `T-421.1`, `T-421.2`) at their exact execution slot.
    Unscheduled ideas stay unnumbered in `BACKLOG.md` (`BL-NN`) until scheduled.
    Historical task IDs already in git commits and tags are preserved without rewriting.
17. **Formal product documentation tone.** All repository documentation, specifications,
    changelogs, and source comments MUST use formal, timeless technical prose. Do not
    include conversational quotes, personal pronouns, informal slang, or local workstation
    incident narratives in tracked files.

18. **Research pipeline.** Informal research material — pasted dialogues, chat transcripts,
    raw notes, unreviewed drafts, non-English text, binary documents — lives ONLY in the
    gitignored `.local-research/` directory and is never committed, quoted, or copied into
    a tracked file. A tracked research report (`research/<topic>-survey.md`, indexed in
    `engineering/research/README.md`) is written from that material in formal English on explicit
    request, cites public sources, states its conclusions and their consequences for
    IcelatteDB, and is the single source of truth for its topic. `engineering/research/` holds formal
    reports and nothing else.
19. **Two documentation trees.** `docs/` is the published product documentation and
    `README.md` its landing page: written for customers, and gated — `python3
    tools/docs/docs.py check` refuses internal vocabulary, a link into `engineering/`, a
    first- or second-person pronoun, a non-Latin script, a page outside the manifest and
    an embedded example that differs from its file. `engineering/` is never published.
    Every user-visible change updates the page that describes the behavior in the same
    change. A tutorial's commands live as files under `examples/` (run by
    `examples/run.sh`) and are embedded with `<!-- include: … -->`, never retyped. The
    generated reference pages — `docs/reference/config-keys.md`, `error-codes.md`,
    `metrics.md` — are rewritten only by their generators (`ICELATTE_BLESS_REFERENCE=1
    cargo test -p icelatte --test config_reference`, `… -p icelatte-tx --test
    reference_pages`), never by hand. A user-facing text — help, a message, a generated
    file — names no internal identifier. The delivery contract with the documentation
    site is `engineering/docs-delivery.md`.

## Rust Rules

1. **Zero `unwrap()` / `expect()` outside tests.** Errors are values; every fallible
   operation returns `Result` with its module's typed error.
2. **Typed errors per trait and module.** Every trait declares an associated error type
   and every module exposes a dedicated error enum implementing `Display + std::error::Error`;
   composition uses `From`.
3. **Explicit error handling.** No silent fallbacks: errors are propagated (`?`), mapped
   with context, or asserted as documented invariants (`assert!`/`debug_assert!`) — never
   swallowed or defaulted silently.

## Non-Goals (V1)

No SQL, no query planner, no general OLAP engine, no JSON type, no document store, no
state-write API, no arbitrary user code, no wall-clock predicates, no ANN/BM25 in core
v1, no multi-master distribution, no manual state management. Full list: `MANIFEST.md §4`.
