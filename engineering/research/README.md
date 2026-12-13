# Research Reports

Each report in this directory is a formal research report and the **single source of truth**
for its topic. Decisions cite a report; a report does not cite a conversation.

| Report | Topic | Used by |
|---|---|---|
| [`column-store-comparison.md`](column-store-comparison.md) | Column-store designs and their consequences for attribute storage | `MANIFEST.md §2` (D-10.x), `engineering/specs/SPEC-03-storage-format.md` |
| [`schema-evolution-survey.md`](schema-evolution-survey.md) | Schema evolution in modern databases and the consequences for guarded evolution | `MANIFEST.md §2` (D-4.x), `engineering/specs/SPEC-01-schema-graph.md §16` |
| [`identity-auth-survey.md`](identity-auth-survey.md) | Identity and authentication in enterprise databases, and the decision vector | `MANIFEST.md §6`, `§9` (Q10), `engineering/specs/SPEC-02-wire-protocol.md §4` |
| [`sharding-survey.md`](sharding-survey.md) | Sharding taxonomy, hierarchical sharding prior art, and the consequences of the journal-first, bottom-up architecture | `engineering/SHARDING.md` (M6) |

## How a report is produced

1. Working material — notes, collected dialogue, drafts — is kept outside the repository
   and is never committed.
2. On request, a report is written from that material in formal English: it cites public
   sources, states its conclusions, and states what follows for IcelatteDB.
3. The report is reviewed, then committed, and indexed in the table above.

A report is named `<topic>-survey.md`. Binary documents, transcripts, and non-English text
are not committed under `engineering/research/` (`AGENTS.md` rule 18).
