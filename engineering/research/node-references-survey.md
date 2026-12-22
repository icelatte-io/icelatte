# References between Nodes — Research Survey

> **Status:** Research report (surveyed 2026-12-22). Formalized from working material that
> is not part of the repository. It answers the question recorded with the decision on how
> a node is named (`DEC-70`, point 10): what a reference between nodes may name, how its
> integrity is kept, what happens at deletion, how it is presented, and what an SDK sees —
> beside the composition and the dependency edges, which are structure and not values. It
> informs the decision entry `T-430.23` writes on `SPEC-01` §3 and the backlog entry
> recorded with it (`BL-26`).
>
> **Provenance and verification.** Every statement about another system was read on the day
> of the survey from that system's own documentation or source and is cited by its page in
> §8. The report was produced with the assistance of an AI research tool and is submitted
> for the maintainers' review.

## 1. The question

IcelatteDB names one node from another in three ways today, and they are not the same
thing:

| How | What it is | What the contract says of it |
|---|---|---|
| **Composition** — a node's parent | structure: the containment forest of one graph | follows the type forest (SPEC-01 §11); one parent; never crosses a graph (§15) |
| **A dependency edge** — AND, OR, KOFN, GUARD, INHIBIT, XOR, MIRROR, WEIGHTED | structure with an identity of its own: `{src, dst, kind, aux}` | a DAG per Database, may cross graphs (§15, R3); eight fixed kinds (§10) |
| **A `node_ref` cell** | a value: the scalar type whose value is a node | "MUST reference an existing node in the same Database at write time (R6); deleting a referenced node MUST be rejected `HAS_DEPENDENTS`" (§3) |

The decision on how a node is named widened the third: a `node_ref` is now the 128-bit
reference of a node (`DEC-70`). It left four questions to research before the contract is
amended further, and this report answers what can be answered from the public record:

1. **What may a reference name** — any node of the Database, or one type; may it name its
   own holder, an ancestor, a descendant?
2. **Integrity** — where is the target's existence checked, and what does it cost?
3. **Deletion** — what happens to the references when the referenced node is to be deleted?
4. **Presentation and the SDK** — how is a reference shown, and what does a client
   library make of it?

## 2. What other systems do

| System | The reference | Integrity | At deletion of the target |
|---|---|---|---|
| PostgreSQL, a foreign key [1] | a column constrained to "match the values appearing in some row of another table" | "maintains the referential integrity between two related tables"; the target "must reference columns that either are a primary key or form a unique constraint" | five actions: `NO ACTION` (the default), `RESTRICT`, `CASCADE`, `SET NULL`, `SET DEFAULT` |
| Neo4j, a relationship [2] | a first-class object joining two nodes; deleted "by either explicitly deleting specific relationships, or by using the DETACH DELETE clause" | "It is not possible to delete nodes with relationships connected to them without also deleting the relationships." | the node refuses to go while a relationship remains; `DETACH DELETE` removes the relationships first |
| Cloud Firestore, a reference [3] | "a lightweight object that just points to a location in your database"; "You can create a reference whether or not data exists there" | none: the reference is a path and nothing checks it | nothing: "Deleting a document does not delete its subcollections!" — a document may be gone while what pointed at it remains |
| Jakarta Persistence, `@ManyToOne` [4] | an association typed by `targetEntity` | the target entity is found by its primary key when the association is used; one obtained by `getReference` and then accessed when the row is gone throws `EntityNotFoundException` [5] | the mapping decides: "The operations that must be cascaded to the target of the association. By default no operations are cascaded." |
| Entity Framework Core, a navigation [6] | a relationship configured "per relationship using the OnDelete method" | the foreign key; "Required relationships are configured to use cascade deletes by default" | a `DeleteBehavior`: `Cascade`, `ClientCascade`, `SetNull`, `ClientSetNull`, `Restrict`, `NoAction`, `ClientNoAction` |

Three families again. **The constrained value** (the foreign key): the reference is data,
and a rule keeps it true. **The first-class relationship** (the property graph): the
reference is structure with its own identity, and structure is deleted by an explicit
act. **The unconstrained pointer** (the document store): the reference is a name, and
nothing keeps it true. The two object mappers sit above a constrained value and add a
policy for what the client does when the relationship is severed.

IcelatteDB's `node_ref` is of the first family, and its edges are of the second; the
third is the one to refuse.

## 3. What a reference may name

**The scope is the Database.** "Composition edges MUST stay inside their graph; dependency
edges MAY cross graphs within the Database … No cross-Database references exist"
(SPEC-01 §15), and §3 says the same of a `node_ref`: "an existing node in the same
Database". A reference names no node of another Database, in any system that has one
place to keep it: a foreign key names a row of one database ("another table" [1]);
a Firestore reference is a path "within the database" [3].

**A reference may name its own holder.** PostgreSQL calls this "a self-referential foreign
key": "Sometimes it is useful for the 'other table' of a foreign key constraint to be the
same table" [1]. Nothing in the contract forbids a `node_ref` whose value is the node that
holds it, and a manager who reports to himself is a value, not an error. The holder then
appears among the holders its own deletion must clear — the rule is one rule.

**A reference is a value, so the rules of structure do not read it.** R2 (containment)
and R3 (acyclic dependency) are rules about edges; a `node_ref` is not an edge and creates
no path. A reference may therefore name an ancestor, a descendant or a sibling without
forming a cycle in anything: there is no traversal through a `node_ref`, only a lookup of
its target. The two facts that make this safe are stated in the contract already — the
target is checked at write (R6) and never dangles (§3) — and a read of the target is a
lookup by reference, not a walk.

**A reference names a node of any type today.** `node_ref` carries no target type in the
contract's fixed set of scalar types (SPEC-01 §3). Both object mappers take a typed target
for granted — `targetEntity` in Jakarta Persistence [4], a navigation property typed by
the entity class in EF Core [6] — and a schema that wants "the owner of a task is a
person" cannot say so: it can say only that `owner` is a node. That is a real gap, and it
is not this decision's to close: §7 names it as the first amendment to decide.

## 4. Integrity: checked where

PostgreSQL checks at both ends. A row that would carry a reference to nothing is refused
at insert or update ("it is impossible to create orders with non-NULL product_no entries
that do not appear in the products table" [1]); a row that is referenced cannot be
deleted, by the action the constraint names. Firestore checks at neither: a reference can
be created "whether or not data exists there", and the documentation's warning is the
consequence in one line — a deleted document's subcollections remain [3].

The cost of the check at write is one lookup, and IcelatteDB already pays it: R6 resolves
the target at write time today. The cost at deletion is different: to know that a node is
referenced, the engine needs the reverse direction — from the target to every holder. No
index gives that for free; PostgreSQL says so of the referencing column: "the declaration
of a foreign key constraint does not automatically create an index on the referencing
columns" [1]. So a reverse view — from a reference to the nodes whose cells hold it — is
a thing to build and keep, and it is derived state like every view (SPEC-01 §12, DEC-09):
rebuilt from the journal, never journaled itself. The refusal that names the holders reads
it, and so does any later "who references this node".

**A dangling value is refused, not represented.** The contract keeps "a `node_ref` names
a node that exists" as an invariant every read can lean on, which is why `none` is an
absent cell and never a stored null-reference. Jakarta Persistence shows what the
alternative costs a client: a lazy reference obtained without a read "is accessed but the
entity does not exist" and throws [5]. In IcelatteDB that exception has no case: a
reference the client holds names a node, because the node could not be deleted while the
reference held it.

## 5. Deletion: the five answers, and which fits

PostgreSQL gives the complete list [1], and EF Core gives the same list as an enum with a
client-side half [6]:

| Action | On deleting the referenced row | In IcelatteDB |
|---|---|---|
| `NO ACTION` (the default) | the deletion "is allowed to proceed", the check "usually" fails; the check "can also be deferred to later in the transaction" | refusal without deferral is the same as `RESTRICT` here: units are atomic and nothing is deferred |
| `RESTRICT` | "prevents deletion of a referenced row"; "does not allow the check to be deferred" | **the one rule** (`HAS_DEPENDENTS`, SPEC-01 §3), kept by `DEC-70` (9) |
| `CASCADE` | "row(s) referencing it should be automatically deleted as well" | belongs to composition, where it exists as the subtree cascade; never to a reference — "products and orders are different things" [1] |
| `SET NULL` | "the referencing column(s) … set to nulls" when the target goes | the automatic form of `none`; an explicit word on the delete, never a schema default — left for a decision (§7) |
| `SET DEFAULT` | the referencing columns set to their defaults | no default of a `node_ref` is stored (DEC-06: a default is returned by reads and never stored) |

PostgreSQL's guidance is the test to apply: "When the referencing table represents
something that is a component of what is represented by the referenced table and cannot
exist independently, then CASCADE could be appropriate. If the two tables represent
independent objects, then RESTRICT or NO ACTION is more appropriate; an application that
actually wants to delete both objects would then have to be explicit about this and run two
delete commands" [1].

A `node_ref` holder is by construction not a component of its target: components are
children, and a child dies with its parent by the composition cascade. So the reference
gets `RESTRICT`, and the application is explicit. Neo4j reaches the same place from the
property-graph side: a node with relationships "is not possible to delete … without also
deleting the relationships", and removing them is a clause of its own [2].

**What the object mappers add: the default is a policy, and theirs differs.** EF Core
cascades by convention when the relationship is required — "Required relationships are
configured to use cascade deletes by default" — and stops when it is optional: "An
optional relationship allows the post to exist without a blog, which means cascade delete
will no longer be configured by default" [6]. Jakarta Persistence cascades nothing "by
default" [4]. The difference is which side the mapper stands on: EF Core's dependent is a
child row that has no life of its own; a Jakarta association is between two entities that
each have one. IcelatteDB's `required` is of the second kind — "has a value before the
node leaves its initial state" (DEC-06) — and a required reference is still a reference
between two nodes, not a component. The contract keeps one rule for both: refused, the way
out named.

**The refusal must say the way out.** A rule that cannot be followed is not a rule: with
`RESTRICT` and no command that clears a cell, "remove the references first" could not be
done (BACKLOG `ED-41`). From `DEC-70` (9) the refusal names how many nodes hold a
reference, the first few by path and reference, and the command that removes one — and
the command exists.

**Cycles are a reason to refuse automatic actions.** SQL Server refuses to create
cascades that form a cycle — "may cause cycles or multiple cascade paths. Specify ON
DELETE NO ACTION" — and EF Core's remedy is to stop cascading [6]. A reference may name
its holder's ancestor and a holder may be its target's descendant (§3), so a cascade or
an automatic nulling through `node_ref` would run into exactly the case SQL Server
refuses. One more reason for the explicit path.

## 6. Presentation, and what an SDK sees

**Shown.** The decision is taken (`DEC-70` (11)): on a terminal the path and the alias
beside the reference; alone in a pipe and in JSON Lines. Every system in the table keeps
its identifier opaque and prints it as it is — the row's key, the element id, the path —
and none prints a reference as an integer that means something only inside the store.
A client that wants the readable form asks for it: "the path and the alias are a separate
read for a program that wants them" (`engineering/NODE-ADDRESSING.md` §4.1).

**The identity of an entity.** For an SDK the reference is what makes "the same node"
mean one thing across a unit of work: fetched twice, it is one object; written back, it is
found again. This is the identity map every object mapper keeps, keyed in Jakarta
Persistence and EF Core by the entity's id — and the 128-bit UUID is an id every language
has a type for, where a 32-bit slot was not (`engineering/research/node-identity-survey.md`,
C6).

**A reference-valued property.** The mapper's shape is an association typed by its
target, loaded on demand: Jakarta's `fetch = LAZY` — "a hint to the persistence provider" —
with a reference obtainable without a read (`getReference`), whose only failure is the
target being gone [4, 5]. For the first SDK the consequences are three:

1. a `node_ref` is modelled as a reference value and resolved **on demand by reference** —
   a fetch through the unit of work (`engineering/QUERYING.md` §2.1), never a join and
   never a second copy of the target inside the holder;
2. `required` on the attribute is `optional = false` — "a non-null relationship must
   always exist" [4] — and the SDK refuses to commit a holder whose required reference it
   cleared;
3. no operation cascades through a reference: no cascade annotation on it, and no
   client-side nulling. The target is deleted when nothing references it, and the SDK
   reports the refusal as it comes — with the holders and the way out.

## 7. Conclusions, and what follows for IcelatteDB

**C1. A `node_ref` is a constrained value, and an edge is structure.** The three families
of §2 are all present already: composition and the eight dependency kinds are structure
with rules of their own; a `node_ref` is the foreign key, and must keep the foreign key's
guarantees. The unconstrained pointer of the document store is the one thing to refuse.
[1, 2, 3]

**C2. Integrity is checked at write and kept at delete.** R6 at write (one lookup the
engine already makes); at delete the node is refused while any cell holds a reference to
it. The reverse direction — reference to holders — is a derived view the engine builds
and keeps, since no index gives it for free. [1]

**C3. `RESTRICT` is the rule, and the refusal names the way out.** The holder of a
reference is not a component of its target, so the composition cascade does not reach it
and the application is explicit: clear the reference by `none`, then delete. [1, 2]

**C4. A reference may name any node of the same Database — its own holder, an ancestor,
a descendant, a node of any type and of any graph.** It is a value, not an edge: R2 and
R3 do not read it, and a read of its target is a lookup by reference, never a walk. [1]

**C5. No automatic action through a reference.** `SET NULL` and `SET DEFAULT` on the
delete, and any cascade through a `node_ref`, are refused by the same reasoning SQL
Server applies to cyclic cascades; an explicit setting-to-none on the delete is a word on
the command, if it ever exists — never a schema default. [1, 6]

**C6. A reference never dangles, so the SDK never meets a dangling one.** `none` is an
absent cell. The exception an object mapper needs for a vanished target has no case
here. [5]

**C7. A typed target is the gap, and the next amendment.** `node_ref` names a node of any
type; a schema cannot say "of type person". Both mappers type the target. A typed
reference and a list of references are to be decided together, before 1.0.0 — recorded as
`BL-26`.

**What follows:**

1. The decision entry on `SPEC-01` §3 says, of a reference: it names any node of the same
   Database, its own holder included; it is checked at write (R6) and never dangles; its
   holder's deletion is refused with the holders and the way out (`DEC-70` (9)).
2. The reverse view — from a reference to its holders — is derived state, built with the
   unique values' views (`T-430.27`).
3. A typed reference (`node_ref` of one node type), `vector<node_ref>`, and an explicit
   setting-to-none on the delete are backlog entries with the shape recommended here,
   undecided until the owner decides them (`BL-26`, `SQ-102`–`SQ-104`).
4. The first SDK models a `node_ref` as a reference value resolved on demand, maps
   `required` to a non-optional association, and cascades nothing through a reference
   (`T-431` reads this report).

## 8. Sources

All read on 2026-12-22.

| # | Source |
|---|---|
| 1 | PostgreSQL 19 documentation, *5.5. Constraints* — <https://www.postgresql.org/docs/current/ddl-constraints.html>: §5.5.3 Unique Constraints, §5.5.4 Primary Keys, §5.5.5 Foreign Keys (the actions of `ON DELETE`, the self-referential key, the index note) |
| 2 | Neo4j Cypher Manual, *DELETE* — <https://neo4j.com/docs/cypher-manual/current/clauses/delete/> |
| 3 | Firebase documentation, *Understand Cloud Firestore data model* — <https://firebase.google.com/docs/firestore/data-model>: Collections, References, Hierarchical Data |
| 4 | Jakarta Persistence, `ManyToOne` — <https://github.com/jakartaee/persistence/blob/master/api/src/main/java/jakarta/persistence/ManyToOne.java> (`targetEntity`, `cascade`, `fetch`, `optional`) |
| 5 | Jakarta Persistence, `EntityNotFoundException` — <https://github.com/jakartaee/persistence/blob/master/api/src/main/java/jakarta/persistence/EntityNotFoundException.java> |
| 6 | Microsoft Learn, *Cascade Delete — EF Core* — <https://learn.microsoft.com/en-us/ef/core/saving/cascade-delete>: when cascading behaviors happen, database cascade limitations, `DeleteBehavior` |
