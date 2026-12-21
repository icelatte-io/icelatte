# Development

IcelatteDB is developed against a written contract. This page indexes the contract, the design documents, the research reports, the process and the ledgers, and lists the commands an engineering session runs. The product documentation is [`docs/`](docs/README.md); a first contribution starts at [CONTRIBUTING.md](CONTRIBUTING.md). The complete working policy — for engineers and for coding agents alike — is [AGENTS.md](AGENTS.md).

## The contract

| Document | What it is |
|---|---|
| [`engineering/MANIFEST.md`](engineering/MANIFEST.md) | The constitution: identity, the sixteen pillars, the non-goals, the data model, the decision log, the glossary |
| [`engineering/ARCHITECTURE.md`](engineering/ARCHITECTURE.md) | Components, the crate layout, data flows, concurrency, security, the milestone mapping |
| [`engineering/specs/SPEC-01-schema-graph.md`](engineering/specs/SPEC-01-schema-graph.md) | The schema graph: entities, state machines, transitions, the edge algebra, guarded evolution — frozen v1.0, with its decision log |
| [`engineering/specs/SPEC-02-wire-protocol.md`](engineering/specs/SPEC-02-wire-protocol.md) | The native wire protocol: framing, handshake, sessions, every frame and its tags, cursors, watches — frozen v1.0 |
| [`engineering/specs/SPEC-03-storage-format.md`](engineering/specs/SPEC-03-storage-format.md) | Storage: snapshot, journal, parts, codecs, the determinism oracle — frozen v1.0 |
| [`engineering/specs/SPEC-04-mcp-surface.md`](engineering/specs/SPEC-04-mcp-surface.md) | The tool surface for AI agents — frozen v1.0 |
| [`engineering/MODEL.md`](engineering/MODEL.md) | The unified non-normative reading of the contract: every statement labelled stated, derived or open; required reading before any task |

The four specifications are frozen. A change to one is a formal decision entry (`DEC-NN` in the owning specification, or the decision log of the manifest) approved through [governance](GOVERNANCE.md); nothing drifts silently.

### For SDK and gateway authors

A client of IcelatteDB is written against three of these documents: the wire protocol (every frame, every tag, every error code — the registries are pinned there and checked by a golden test), the schema graph (what the data means), and the tool surface for an agent gateway. The repository's own client, the Rust crate `icelatte-client`, is the reference implementation of the client half; the non-Rust SDKs and the gateways live in their own repositories and share this contract. The admin plane's protocol is [`crates/icelatte-admin/proto/admin.proto`](crates/icelatte-admin/proto/admin.proto).

## Design documents

| Document | Subject |
|---|---|
| [`engineering/ACCESS-CONTROL.md`](engineering/ACCESS-CONTROL.md) | The grant model over the containment tree: the options considered, the selected model, the case table, the prior art |
| [`engineering/INSTALLATION.md`](engineering/INSTALLATION.md) | Where IcelatteDB lives on a file system — the survey of how established databases install, and the layout decided from it |
| [`engineering/SHARDING.md`](engineering/SHARDING.md) | Sharding and replication: the analysis, the prior art, the phases, the readiness seams |
| [`engineering/VERSIONING.md`](engineering/VERSIONING.md) | Versioning and releases: stages, what each version axis promises, the release procedure, the 1.0 gates |
| [`engineering/NODE-ADDRESSING.md`](engineering/NODE-ADDRESSING.md) | How a node is named and found, decided 2026-12-20 (`DEC-70`): the reference as a 128-bit UUID, the name, the alias and the path as an address book, the session context, the sentence grammar of the commands, unique values — what each touches and in which order |
| [`engineering/INDICES.md`](engineering/INDICES.md) | Every index of the database, existing and proposed: the primary structures, the declared views, what node addressing adds, the indices of the first SDK, what is excluded |
| [`engineering/QUERYING.md`](engineering/QUERYING.md) | The select sentence — decided 2026-12-20 as a first edition (`DEC-71`): a scope, conditions in their written order, pagination, `explain` — and the first SDK's query as an object and as a unit of work (proposed) |
| [`engineering/TERMINAL-PRESENTATION.md`](engineering/TERMINAL-PRESENTATION.md) | The design the tool's terminal output follows: the width, the three layouts of a record list, the card, the rules that make one family of every answer |
| [`engineering/TEST-EVIDENCE.md`](engineering/TEST-EVIDENCE.md) | Test evidence: how every test is run, how a launch of the product is paired with its own log, how a report is produced |
| [`engineering/docs-delivery.md`](engineering/docs-delivery.md) | How the product documentation reaches the documentation site: the bundle, the channels, the fetch-and-cache contract |
| [`engineering/IANA-PORT-REGISTRATION.md`](engineering/IANA-PORT-REGISTRATION.md) | IANA service-name and User Port (`icelatte` / `24042/tcp`) registration guide, RFC 6335/7605 compliance, and post-approval checklist |

## Research

[`engineering/research/README.md`](engineering/research/README.md) indexes the formal research reports — each the single source of truth for its topic and cited by the decisions it informed: column stores, schema evolution, identity and authentication, sharding, the repository presentation and documentation delivery, the distribution of prebuilt binaries and container images.

## The process

- **Spec-locked work.** A task is taken from the task ledger and cites the sections of the contract it implements and the acceptance tests that prove it. Unscheduled ideas are proposed as ledger entries first.
- **The testing law.** Every test is a functional test of data, state, an error outcome or replay identity. A change that can affect replay passes the determinism oracle.
- **The definition of done.** Contract cited, acceptance green, the mutation and workspace checks green, reviewed, ledger updated — and nothing unplanned delivered.
- **Numbering is sequence.** Milestones and tasks execute in ascending order; an insertion takes a dot sub-number at its exact slot.
- **Version discipline.** One version in the workspace manifest; every user-visible change is a line of the changelog; `main` is always releasable; a milestone closes with an annotated, pushed tag.

## The ledgers

| Ledger | What it holds |
|---|---|
| [`engineering/ledgers/TASKS.md`](engineering/ledgers/TASKS.md) | The tasks — the only source of implementable work: every one with its contract references, its acceptance and its status |
| [`engineering/ledgers/BACKLOG.md`](engineering/ledgers/BACKLOG.md) | The open: specification questions, defects, deferred work, and the ideas parked beyond V1 |
| [`engineering/ledgers/STATE.md`](engineering/ledgers/STATE.md) | The current session's handoff — volatile, terse |
| [`engineering/archive/DECISION-AND-DEFECT-REGISTER.md`](engineering/archive/DECISION-AND-DEFECT-REGISTER.md) | One line per resolved specification question and defect, naming where its resolution is recorded |
| [`CHANGELOG.md`](CHANGELOG.md) | What changed, per version |

## Repository layout

```text
README.md · CONTRIBUTING.md · GOVERNANCE.md · DEVELOPMENT.md · SECURITY.md · CODE_OF_CONDUCT.md · AGENTS.md · CHANGELOG.md · LICENSE
docs/                 the published product documentation — the single source of truth per version
examples/             the quickstart and the tutorial files, run by examples/run.sh
docker/               the server image and the Compose stack
install.sh            the bootstrap: the binaries onto the PATH — a checkout or an archive — and the service when asked
crates/               the workspace: icelatte-core, -schema, -storage, -engine, -validate, -tx, -wire, -admin, -client, -pooler, and the icelatte Host
cli/                  icelatte-cli
tests/                the shared test crate: scratch directories, process isolation, evidence records
fuzz/                 the seeded oracles
tools/docs/           the documentation gate, the release bundle, the reference sync for the site
tools/test-evidence/  the evidence reports, the audit kit, the Docker acceptance
tools/mutation/       the mutation runner
engineering/          the contract, the design documents, the research, the ledgers — never published
```

## Commands

| Purpose | Command |
|---|---|
| Build | `cargo build --release -p icelatte -p icelatte-cli` |
| Format, lint, test | `cargo fmt --all -- --check` · `cargo clippy --workspace --all-targets -- -D warnings` · `cargo test --workspace` |
| The documentation gate | `python3 tools/docs/docs.py check` |
| Embed the example files into the pages | `python3 tools/docs/docs.py embed` |
| Regenerate the reference pages | `ICELATTE_BLESS_REFERENCE=1 cargo test -p icelatte --test config_reference` and `… -p icelatte-tx --test reference_pages` |
| Regenerate the grammar's keywords | `ICELATTE_BLESS_REFERENCE=1 cargo test -p icelatte-cli --bin icelatte-cli committed_lists` |
| Run the examples against a Host | `examples/run.sh` |
| The bootstrap from a checkout | `sh install.sh --prefix <dir> --dry-run`, then without `--dry-run` (a release build) |
| The documentation bundle | `python3 tools/docs/docs.py bundle --out icelatte-docs-<version>.tar.gz` |
| The reference sync's own tests | `python3 tools/docs/sync.py --selftest` |
| A test evidence report | `python3 tools/test-evidence/run.py --release` |
| The audit kit | `python3 tools/test-evidence/audit-kit.py` |
| The Docker acceptance | `tools/test-evidence/verify-docker.sh` |
| Mutation testing | `tools/mutation/README.md` |
| The release check | `cargo run --release -p icelatte -- release --verify-tag <v…>` |
| The release's assets, rehearsed | `tools/release/assets.sh dist` (builds the bundle and the binaries of the tree; `gh workflow run ci.yml -f tag=main` keeps them as artifacts) |
