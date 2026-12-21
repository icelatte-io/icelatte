# Selecting Nodes, and the Query as an Object — Research Survey

> **Status:** Research report (surveyed 2026-12-20). Formalized from working material that
> is not part of the repository. It answers two questions of the owner's of 2026-12-20:
> how a *select* is expressed within the IcelatteDB paradigm — "no SQL, no query planner,
> no OLAP engine" (MANIFEST §4) — beside the commands that create, change and read by
> address; and what to think of the owner's design for the first SDK, in which a query is
> built as an object: a prototype of the node type, filled with the values wanted, then
> searched with — with compositions through node references. It informs
> `engineering/QUERYING.md` and `SQ-98`–`SQ-100`.
>
> **Provenance and verification.** Every statement about another system was read on the day
> of the survey from that system's own documentation and is cited by its page in §6. The
> analysis of the owner's design (§5) is this report's, asked for "from a criticism point of
> view". The report was produced with the assistance of an AI research tool and is submitted
> for the maintainers' review.

## 1. The question

Two surfaces of one operation. On a command line: which nodes, of a type, under a root,
meet conditions — and in which order, how many, showing what. In an SDK: the same, built
as a value in the host language. Both must compile to what the paradigm has: cursors over
fixed, vectorized kernels — "filter, aggregate (sum/avg/min/max/count/first/latest),
merge-join-on-key, latest-per-node, top-k — fixed vectorized operators over batches. **No
planner; cursors compose kernels.**" (`MODEL.md` §5).

## 2. What other systems do

**SQL** states a select as key words in a fixed order — `[ FROM from_item [, ...] ] [
WHERE condition ] … [ ORDER BY expression [ ASC | DESC … ] ] [ LIMIT { count | ALL } ]`
[1] — and leaves the choice of index to a planner.

**KQL** makes the order of the operators the plan: "The request is stated in plain text,
using a data-flow model that is easy to read, author, and automate"; "Operators are
sequenced by a | (pipe). Data flows, or is piped, from one operator to the next." [2]
What is written is what runs.

**GraphQL** separates *which fields* from *which objects*: a selection set is an ordered
list of named fields — "Object values should be serialized as ordered maps, where the
selected field names (or aliases) are the keys and the result of evaluating the field is
the value, ordered by the order in which they appear in the selection set" [3] — and
arguments decide which objects: "Arguments can be required. An argument is required if
the argument type is non-null and does not have a default value. Otherwise, the argument
is optional." [3]

**Cloud Firestore** ties every select to an index: it "ensures query performance by
requiring an index for every query"; "The indexes required for the most basic queries are
automatically" created, and composite ones are declared by hand [4]. A query without an
index is not planned around; it is refused.

**An object mapper's filter** is a value with named conditions — Prisma's "filter
conditions (e.g. `equals`, `contains`, `not`)" [5] — a `where` object passed to a
generated, typed client. It is the object form of a `WHERE`: the condition is data, not a
string.

## 3. Conclusions for the sentence

**Q1. A select is a sentence with a fixed order**: a scope, conditions joined by one word,
the order, the limit, the fields shown. SQL's clauses [1] in the grammar of
`NODE-ADDRESSING.md` §5: every slot introduced by a required word, nothing optional. [1, 2]

**Q2. What is written is what runs.** As in KQL [2], the conditions run in their written
order and each is one kernel; there is no planner to choose an order or an index. This is
the paradigm's own rule, not a limitation added.

**Q3. A scope comes from an index** — a node type, a subtree, the holders of a value —
and a condition is served by the index of its attribute or is a filter over the scope.
Between SQL's planner [1] and Firestore's refusal [4], the honest middle: the scan is
allowed and is *said* — `explain` names, per condition, the index or the scan.

**Q4. Operators follow the attribute's type**: equality and membership for every type;
`above`, `below`, `between` for the ordered; `contains`, `like`, `matches` for text, each
a condition of `INDICES.md` E1, E2 and E4.

**Q5. The cells of vectors are the `shared_key` cursor's** (SPEC-02 §12.12): a select of
series is a scope plus that cursor, not a second grammar.

**Q6. One composition, by reference**: a condition on a reference attribute may name
another select — *the nodes whose `owner` is one of these* — evaluated inner first. It is
a semi-join by construction, and the only join: a graph searched by shape is a planner's
work (MANIFEST §4).

## 4. Conclusions for the object

**O1. A query as a value has strong precedent** [3, 5]: conditions as data, typed by the
node type, checked before anything is sent.

**O2. Equality is the small part of it.** A list of values means *in*; a range, a
substring and a pattern each need an operator object, or the prototype becomes a set of
conventions the reader must know [5].

**O3. Which objects and which fields are two decisions** [3]: the prototype chooses the
nodes; a selection of fields chooses the shape of what comes back.

**O4. A condition without an index is a scan** [4]: the object form must be able to say
which, before it runs.

## 5. The owner's design, read critically

The design: beside a query bound to a method (`@Query("…") int myQuery(@Param("key") int
key)` on a repository of one graph), a full object workflow — `QueryProto<Task> p = new
Task().queryPrototype(); p.name = List.of("name1", "name2"); p.someKey =
IntStream.range(1, 10).boxed().toList();` chains `p.setName(…).setSomeKey(…)`, then
`p.results()` or `db.searchWithProto(p)`; a reference attribute takes a node instance
(`p.setOwner(bob)`) or another prototype (`p.setOwner(otherProto)`).

What holds, and what to change:

1. **The prototype must not be a node.** `new Task().queryPrototype()` makes a node in
   order to ask about nodes: creation and query become one act, and a prototype cannot be
   told from a node to be written. A prototype is a pure value — built without a
   connection, kept, reused, logged.
2. **`results()` on the prototype hides the database; `search(proto)` names it.** The
   second form is right: the value is the query, the graph or the client runs it.
3. **Operator objects for everything but equality.** Lists mean *in* — well; ranges,
   substrings, patterns and negations are objects of the SDK (`Between.of(1, 10)`,
   `Contains.text("tap")`, `Matches.regex(…)`, `Not.of(…)`), so that the prototype reads
   the same in Java and Kotlin and prints the same in a log.
4. **The schema lives; generated classes do not.** Attributes are added and deprecated at
   run time by schema transactions (SPEC-01 §16). Typed classes are generated from the
   catalog and checked against its epoch at connect; an attribute outside the generated
   model is reached by name.
5. **Not a live object mapper.** The pillars forbid writing state directly (P2), inline
   schema (P3), and the vector axis is append-only (SPEC-01 §6): so what comes back is an
   immutable snapshot, and a write is an explicit command — never a dirty-tracking
   update. No identity map, no lazy loading by default; a reference field is a reference
   until it is asked for.
6. **Composition through references is the semi-join of Q6**, inner first — and no more:
   not a path query, not traversal by pattern.
7. **Projection is the half the design does not name**: returning whole nodes hides the
   cost; a GraphQL-like selection of fields [3] is the second parameter of a search.
8. **Security is never the prototype's.** Every select is checked in the kernel against
   the subject's grants; what the subject may not read is filtered or refused, whatever
   the prototype asks for.

## 6. Sources

All read on 2026-12-20.

| # | Source |
|---|---|
| 1 | PostgreSQL documentation, `SELECT` — <https://www.postgresql.org/docs/current/sql-select.html> |
| 2 | Microsoft Learn, *Kusto Query Language overview* — <https://learn.microsoft.com/en-us/kusto/query/> |
| 3 | GraphQL specification, October 2021 — <https://spec.graphql.org/October2021/>: *Selection Sets*, *Field Arguments* |
| 4 | Firebase documentation, *Index types in Cloud Firestore* — <https://firebase.google.com/docs/firestore/query-data/indexing> |
| 5 | Prisma Client reference — <https://www.prisma.io/docs/orm/reference/prisma-client-reference>: *Filter conditions* |
