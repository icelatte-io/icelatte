# Research Reports

Each report in this directory is a formal research report and the **single source of truth**
for its topic. Decisions cite a report; a report does not cite a conversation.

| Report | Topic | Used by |
|---|---|---|
| [`column-store-comparison.md`](column-store-comparison.md) | Column-store designs and their consequences for attribute storage | `engineering/MANIFEST.md` §2 (D-10.x), `engineering/specs/SPEC-03-storage-format.md` |
| [`schema-evolution-survey.md`](schema-evolution-survey.md) | Schema evolution in modern databases and the consequences for guarded evolution | `engineering/MANIFEST.md` §2 (D-4.x), `engineering/specs/SPEC-01-schema-graph.md §16` |
| [`identity-auth-survey.md`](identity-auth-survey.md) | Identity and authentication in enterprise databases, and the decision vector | `engineering/MANIFEST.md` §6, §9 (Q10), `engineering/specs/SPEC-02-wire-protocol.md §4` |
| [`sharding-survey.md`](sharding-survey.md) | Sharding taxonomy, hierarchical sharding prior art, and the consequences of the journal-first, bottom-up architecture | `engineering/SHARDING.md` (M6) |
| [`readme-and-docs-survey.md`](readme-and-docs-survey.md) | How open-source projects present themselves in `README.md`, where they keep customer and developer documentation, and what it means for the repository and the documentation site | `engineering/MANIFEST.md` §10 (repository presentation, 2026-12-13), `engineering/docs-delivery.md`, `TASKS.md` T-420 |
| [`package-distribution-survey.md`](package-distribution-survey.md) | Through which public installation sources IcelatteDB is to be published — apt, Homebrew, npm, PyPI, Maven Central and the others — who may publish where, what each costs, and in what order | The owner's scheduling of the package sources (`BL-16`; after the next `0.x` and the first SDK) |
| [`terminal-presentation-survey.md`](terminal-presentation-survey.md) | How established command-line tools learn a terminal's width, what they print when the content is wider than the terminal, of what parts a diagnostic or a plan item is made, and which rules make one tool's outputs a family — and what follows for `icelatte-cli` | The third audit's human gate (H1); `engineering/TERMINAL-PRESENTATION.md`; `TASKS.md` T-430.14–T-430.16 |
| [`node-identity-survey.md`](node-identity-survey.md) | How databases and distributed systems identify a record without coordination — UUID, ULID, MongoDB's Object ID, Snowflake, TiDB — how many random bits a key needs, and what uniqueness across every host costs | The owner's proposal of 2026-12-20 on the reference of a node (`BL-21`, `SQ-93`); `engineering/NODE-ADDRESSING.md` |
| [`command-grammar-survey.md`](command-grammar-survey.md) | How command lines that read well are built — SQL's keywords, GraphQL's named arguments, kubectl's verb and resource, KQL and Inform's sentences, HyperTalk's names and context — what an optional word costs, and how a thing is named in a line | The owner's proposal of 2026-12-20 on the sentence grammar (`BL-21`, `SQ-95`); `engineering/NODE-ADDRESSING.md` |
| [`query-surface-survey.md`](query-surface-survey.md) | How a select is expressed without a planner — SQL's clauses, KQL's pipeline, GraphQL's two decisions, Firestore's index for every query, an object mapper's filter as data — and what it means for a query built as an object | `engineering/QUERYING.md`; `BL-22`, `BL-23`, `SQ-98`–`SQ-100`; `TASKS.md` T-430.28–T-430.29, T-431 |
| [`distribution-survey.md`](distribution-survey.md) | How prebuilt binaries and container images are stored, built per platform, tracked and published — GitHub Releases, GHCR, Docker Hub — and how comparable databases and Rust projects distribute themselves | The owner's decisions on obtaining IcelatteDB without a toolchain (`SQ-91`, decided as `DEC-65`), `TASKS.md` T-430.5–T-430.6 and T-504.3, `BACKLOG.md` BL-07, BL-11 |
| [`node-references-survey.md`](node-references-survey.md) | How a reference between records is kept true and what happens when its target is deleted — a foreign key's five actions in PostgreSQL, a property graph's rule in Neo4j, an unconstrained reference in Cloud Firestore, and what Jakarta Persistence and EF Core make of a reference-valued property — and what follows for a `node_ref` cell, its deletion and the first SDK | `DEC-70` (9), (10) (the way out of a refused deletion; `vector<node_ref>`); the decision entry of `T-430.23` on `SPEC-01` §3; `BL-26`, `SQ-102`–`SQ-104` |

## How a report is produced

1. Working material — notes, collected dialogue, drafts — is kept outside the repository
   and is never committed.
2. On request, a report is written from that material in formal English: it cites public
   sources, states its conclusions, and states what follows for IcelatteDB.
3. The report is reviewed, then committed, and indexed in the table above.

A report is named `<topic>-survey.md`. Binary documents, transcripts, and non-English text
are not committed under `engineering/research/` (`AGENTS.md` rule 18).
