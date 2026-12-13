# README and Documentation Structure — Research Survey

> **Status:** Research report (surveyed 2026-12-13). Formalized from working
> material that is not part of the repository. The decisions it informed are
> recorded in `engineering/MANIFEST.md` §10 ("Repository presentation and
> documentation delivery") and implemented by the task `T-420`; the delivery
> contract with the documentation site is `engineering/docs-delivery.md`.
>
> **Provenance and verification.** The survey was produced with the assistance
> of an AI research tool and reviewed by the project maintainers. Every
> statement about a surveyed repository was read from that repository's
> default branch on the day of the survey — its `README.md` and its root
> listing — or from the documentation of the platform, cited in §5.

## 1. Question

How do established open-source database and infrastructure projects present
themselves in the one file every visitor reads first — the `README.md` of the
code repository — and where do they keep the two kinds of documentation a
product needs: the documentation its **customers** read, and the documentation
its **developers** need to build and govern the product? And what follows for
IcelatteDB, whose repository is to become the product's first public
presentation while a separate site will publish the documentation?

## 2. Method

Twenty-two repositories were surveyed on 2026-12-13: for each, the outline of
`README.md` (every heading of level one to three) and the listing of the
repository's root, then the one directory its documentation lives in. The
platform's own documentation was read for the limits a documentation site
meets when it fetches content from GitHub. Raw material — the fetched files
and the extracted outlines — is not part of the repository.

| | Surveyed repositories |
|---|---|
| Databases, Rust | SurrealDB, Qdrant, RisingWave, Quickwit, Materialize, TiKV, GreptimeDB, Neon |
| Databases, other languages | ClickHouse, CockroachDB, Redis, DuckDB, rqlite, etcd, ArangoDB, Dgraph |
| Developer tools | Meilisearch, Loki, Prisma, Supabase, Svelte, Tokio, Polars, rust-analyzer |

## 3. Findings

### 3.1 The README is a landing page for users

Most of the twenty-two open the same way: a name, one sentence of what the
product is, a row of badges, and a path to a first result. The sections that
follow recur in one order:

| Order | Section | In what form |
|---|---|---|
| 1 | What it is | One to four sentences, in the domain's words |
| 2 | Quick start | The shortest path to a result — a container, one binary, three commands |
| 3 | Features | Five to ten bullets, each a capability, not a mechanism |
| 4 | Documentation | A link to the documentation site, and two to four entries into it |
| 5 | Community and support | Forum, chat, issues |
| 6 | Contributing | A link to `CONTRIBUTING.md`, three to six lines |
| 7 | License | One line |

Three shapes stand out:

- **The short README that delegates.** Svelte's is 38 lines; DuckDB's 61:
  what it is, a link to the documentation, how to build, where to get help.
- **The README with a complete first session.** rqlite's quick start is three
  commands with their output; ClickHouse's is one install line and a list of
  links; CockroachDB's is a numbered five-step path from installation to a
  first application.
- **The README with a developer section at the end.** Materialize closes with
  "For developers" — one paragraph pointing at `doc/developer` and
  `CONTRIBUTING.md`; rust-analyzer's "Documentation" section separates the two
  readers in two sentences: to contribute, `CONTRIBUTING.md`; to use, the
  manual.

What none of the twenty places in its README: the internal plan (milestones
and their statuses), the task and decision identifiers of the process, the
constitution of the project, or a table of every internal document. Where a
roadmap appears, it is a link — Svelte to `svelte.dev/roadmap` — or one line
on the project's status.

### 3.2 The developer README exists, and is the counter-example

Neon's README (323 lines) is a build and test guide: architecture, a local
development environment, tests, flamegraphs. It is an accurate, useful
document — for a contributor. A customer reading it finds no quick start and
no usage example. This was IcelatteDB's shape before the change: a status
line naming milestones, a table of the constitution and the specifications, a
roadmap of milestones, and a description of the development process.

### 3.3 Customer documentation: in the repository, or beside it

| Where the customer documentation lives | Repositories | Evidence |
|---|---|---|
| In the code repository | ClickHouse, Quickwit, Materialize, rust-analyzer, Svelte, Supabase | `docs/` with a site manifest and translated copies (ClickHouse); `docs/` with `get-started/`, `guides/`, `reference/` and `internals/` (Quickwit); `doc/user` and `doc/developer` (Materialize); a manual under `docs/book/src` with a `contributing/` section and a generated `configuration_generated.md` (rust-analyzer); `documentation/docs` and `documentation/internals` (Svelte); `apps/docs` beside `apps/www` (Supabase) |
| In a repository of its own | Redis, Meilisearch, Qdrant, SurrealDB, Prisma, GreptimeDB, DuckDB | `redis/docs` (Hugo); `meilisearch/documentation`; `qdrant/docs`; `surrealdb/docs.surrealdb.com`; `Prisma/docs`; `GreptimeTeam/docs` (Docusaurus, with `versioned_docs/` and `versions.json`); `duckdb-web/docs` with one directory per version (`0.10/` … `2.0/`, `current/`, `lts/`) |

Both models are mainstream. What separates them:

- **In the repository**, a page changes in the same commit as the behavior it
  describes, and a release tag carries the documentation of exactly that
  release. Quickwit keeps an `internals/` section beside the customer's
  sections; rust-analyzer commits a page generated from the code.
- **Beside it**, a web team deploys without a code release, and versions are
  copies: GreptimeDB's `versioned_docs/`, DuckDB's one directory per version.
  The documentation of a release drifts from the release unless someone
  copies it.

Loki's README names the two channels a documentation site offers: "Latest
release", and "Upcoming release, at the tip of the main branch".

### 3.4 Development documentation: tracked beside the code, behind one door

| Practice | Repositories | Evidence |
|---|---|---|
| `CONTRIBUTING.md` at the root, the single entry point | The twelve whose root was listed | Present in each of the twelve |
| Development documentation in a directory of the repository | CockroachDB, etcd, RisingWave, Quickwit, Materialize, rust-analyzer, Neon, rqlite, TiKV | `docs/` holding `RFCS/`, `design.md`, `tech-notes/` and `tla-plus/` (CockroachDB); `Documentation/contributor-guide/` with the roadmap, `dev-guide/`, `etcd-internals/`, `postmortems/` (etcd); `docs/dev/` and `develop/` (RisingWave); `doc/developer` (Materialize); the manual's `contributing/` section (rust-analyzer); `docs/` with a source-tree overview and a glossary (Neon); `DOC/` and `SPECS/` (rqlite); `doc/` (TiKV) |
| The design document reachable from the README | CockroachDB, Materialize | A "Design" section linking the architecture guide and the original design document; a "For developers" section |
| Governance as a file | etcd, TiKV, RisingWave | `GOVERNANCE.md`, `OWNERS`, `ADOPTERS.md`, `THREAT_MODEL.md` at the root (etcd); governance in an organization repository, `tikv/community` (TiKV); `CODEOWNERS` (RisingWave) |
| Community health files | The twelve whose root was listed | `LICENSE` and `CONTRIBUTING.md` in each; `SECURITY.md` in eight; `CODE_OF_CONDUCT.md` in seven; `AI_POLICY.md` in four |
| Policy for coding agents at the root | ClickHouse, RisingWave, Quickwit, etcd, GreptimeDB, TiKV, Materialize, rust-analyzer, DuckDB, rqlite — ten of the twelve | `AGENTS.md` at the root of each; one other carries a `CLAUDE.md` |

Two rules hold across the survey. A customer never needs to read a developer
document to reach a first result; and a developer finds every developer
document through one door — `CONTRIBUTING.md`, or the README's last section.

### 3.5 What the platform allows a site

Read from the platform's documentation on the day of the survey:

- The REST API answers 60 requests an hour without a token and 5 000 with
  one; a `304 Not Modified` to a conditional request is not counted.
- The contents endpoint serves a file up to 1 MB and a directory up to 1 000
  entries; the trees endpoint lists up to 100 000 entries and 7 MB.
- Every webhook delivery carries `X-Hub-Signature-256`, the HMAC-SHA256 of
  the payload under the webhook's secret.
- A release carries assets; a repository archive of any tag or branch is one
  download.
- A static site on the platform's own hosting is limited to 1 GB and a soft
  100 GB a month — a documentation site's size, but not a product's.

## 4. Consequences for IcelatteDB

1. **The README becomes the customer's landing page.** It states what the
   product is, gives one quick start with its output, shows one result of the
   model, links the documentation, states the status, and closes with three
   lines: contributing, security, license. The milestone plan, the pillars,
   the process and the table of internal documents leave it.
2. **Two documentation trees.** `docs/` is the published product
   documentation and the single source of truth for a version; `engineering/`
   holds the contract, the design documents, the ledgers and the research, and
   is never published. A gate in CI refuses a page of `docs/` that carries the
   process's vocabulary, a link into `engineering/`, or a pronoun.
3. **The documentation stays in this repository.** A page changes with the
   behavior it describes; a tag carries its documentation; nothing is copied
   per version. The site is a consumer with its own repository, as Loki's and
   ClickHouse's sites are.
4. **The documentation is tested like code.** The tutorials embed files that
   CI runs against the binaries; three reference pages are generated from the
   code and compared by a test; the gate checks every page.
5. **The site fetches a bundle, never a request.** A release carries a
   reproducible `tar.gz` of `docs/`; the site syncs from a webhook or a
   schedule, keys a version by its content, and caches immutably.
6. **One door for developers.** `CONTRIBUTING.md` at the root;
   `DEVELOPMENT.md` indexes the engineering documentation; `AGENTS.md` stays at
   the root, where ten of the twelve repositories whose root was listed keep theirs.

### 4.1 The repository before the change

Read on the day of the survey, before the change:

| Measure | Value |
|---|---|
| Internal identifiers in `README.md` | 13 by the audit kit's definition, 38 by a wider one (milestones, pillars, document names) |
| Internal identifiers in the files a customer would read as documentation | `docs/CLI.md` 55; `docs/INSTALLATION.md` 21; `docs/ACCESS-CONTROL.md` 31 |
| Pages a customer could follow to a first result in `README.md` | None: no installation, no command to run, no example |
| Repository metadata | No description, no homepage, no topics, no releases |
| Community health files | None but `LICENSE` |
| Path references a move of the documents would rewrite | `TASKS.md` in 71 files; `docs/INSTALLATION.md` in 17; `docs/MODEL.md` in 14 |

## 5. Sources

Repositories, read at their default branch:

- https://github.com/surrealdb/surrealdb · https://github.com/qdrant/qdrant ·
  https://github.com/risingwavelabs/risingwave · https://github.com/quickwit-oss/quickwit ·
  https://github.com/MaterializeInc/materialize · https://github.com/tikv/tikv ·
  https://github.com/GreptimeTeam/greptimedb · https://github.com/neondatabase/neon
- https://github.com/ClickHouse/ClickHouse · https://github.com/cockroachdb/cockroach ·
  https://github.com/redis/redis · https://github.com/duckdb/duckdb ·
  https://github.com/rqlite/rqlite · https://github.com/etcd-io/etcd ·
  https://github.com/arangodb/arangodb · https://github.com/dgraph-io/dgraph
- https://github.com/meilisearch/meilisearch · https://github.com/grafana/loki ·
  https://github.com/prisma/prisma · https://github.com/supabase/supabase ·
  https://github.com/sveltejs/svelte · https://github.com/tokio-rs/tokio ·
  https://github.com/pola-rs/polars · https://github.com/rust-analyzer/rust-analyzer
- Documentation repositories: https://github.com/redis/docs ·
  https://github.com/meilisearch/documentation · https://github.com/qdrant/docs ·
  https://github.com/surrealdb/docs.surrealdb.com · https://github.com/Prisma/docs ·
  https://github.com/GreptimeTeam/docs · https://github.com/duckdb/duckdb-web

Platform documentation:

- https://docs.github.com/en/rest/repos/contents
- https://docs.github.com/en/rest/git/trees
- https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api
- https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api
- https://docs.github.com/en/webhooks/using-webhooks/validating-webhook-deliveries
- https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits
- https://github.com/jsdelivr/jsdelivr (the content-delivery limits of its README)
