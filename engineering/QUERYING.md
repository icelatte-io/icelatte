# Selecting nodes, and the query as an object — a proposal

> **Status:** Proposal (2026-12-20), from the owner's direction: a select beside the
> commands that create, change and read by address; and the first SDK's way with queries
> — a query built as an object. It rests on `engineering/research/query-surface-survey.md`
> and on `engineering/INDICES.md`; it is recorded as `BL-22`, `BL-23` and `SQ-98`–`SQ-100`.
> Decided the same day (`DEC-71`): the sentence as a first edition with pagination, a
> checkpoint may carry a view, and the two tasks are scheduled — `T-430.28` (the
> indices) and `T-430.29` (the select) after `T-430.27` (the unique values and `none`),
> before `M4.3`. Decided since (`DEC-72`): the unit of work of §2.1 is adopted, Spring is the target
> framework, `on conflict` is deferred to the next alpha (`BL-24`), and a ranked
> full-text index is of the 1.0.0 scope (`BL-25`). It changes no specification and no
> page of the product documentation.

## 1. The select sentence

A read by address says *which node* (`read node /pm/projects/alpha`); a select says
*which nodes* — by a condition. The verb is its own, so that the two never meet:

```text
select — find the nodes that meet conditions

USAGE
  select nodes of type <type>
         [ under <address> ]
       [ where <condition> { and <condition>} ]
       [ order by <attr> [descending] ]
       [ limit <n> [offset <m>] [with ties] ]
       [ showing <attr> {, <attr>} ]
       [ explain ]

PAGE
  limit <n>                                 the first n nodes
  offset <m>                                skip m nodes of the order first
  with ties                                 also every node that ties with the last one on
                                            the order — needs order by

CONDITION
  <attr> = <value>                          equal to
  <attr> in ( <value> {, <value>} )         one of
  <attr> above <value>                      ordered: an index of kind attr_order
  <attr> below <value>
  <attr> between ( <value>, <value> )
  <attr> contains '<text>'                  text: a trigram index, then the exact check
  <attr> like '<pattern>'                   % and _ as in SQL's LIKE
  <attr> matches '<regular expression>'
  <attr> is none                            a reference attribute that is not set
  <attr> of ( select … )                    a reference attribute naming a node of the inner select

EXAMPLES
  select nodes of type task where state = 'open'
  select nodes of type task under /pm/projects where state = 'open' and amount above 5
  select nodes of type task where title contains 'tap' order by amount descending limit 10
  select nodes of type task where name matches '^task_[0-9]+$'
  select nodes of type task where owner in (@bob, @carol)
  select nodes of type task where owner of (select nodes of type person where name = 'bob') showing title, owner
  select nodes of type task where amount above 5 explain
  select nodes of type task order by amount descending limit 10 offset 20
  select nodes of type task order by amount limit 10 with ties
```

The rules, each a conclusion of the survey:

1. **A scope, then conditions in their written order, then order, limit and fields.**
   One sentence, one compile; nothing is reordered.
2. **What is written is what runs.** A condition is one kernel; a scope comes from an
   index — a type, a subtree, the holders of a value.
3. **A condition is served by the index of its attribute or is a filter over the scope,
   and `explain` says which**, condition by condition, with the count of the scope.
4. **Operators follow the attribute's type**: `above`, `below`, `between` for the ordered
   (`INDICES.md` E2); `contains`, `like`, `matches` for text (E4); `of` for a reference
   attribute.
5. **`of ( select … )` is the one composition**: the inner select runs first and the outer
   is filtered to the nodes whose reference attribute names one of its results. Not a path
   query, not traversal by shape.
6. **The cells of vectors are the `shared_key` cursor's**; a select of series is a scope
   plus that cursor, designed with `T-430.29`.
7. **Pagination** is of the first edition (the owner, 2026-12-20): `offset <m>` skips
   `m` nodes of the order; `with ties` returns also the nodes that tie with the last one
   on the order — as SQL's `FETCH FIRST … WITH TIES`, which "is used to return any
   additional rows that tie for the last place in the result set according to the ORDER
   BY clause; ORDER BY is mandatory in this case" (PostgreSQL, `SELECT`, *LIMIT Clause*)
   — so `with ties` without `order by` is refused, naming the rule. On the wire a select
   is a cursor, as every read is: a page is fetched with its budget, and `offset` is the
   order's rank to continue from.
8. **JSON Lines** carries a record per node with the fields shown; a **pipe** carries the
   compact table, one line per node; a **terminal** lays it out by the presentation design.

## 2. The query as an object — the first SDK

The owner's design, kept where it holds and changed where the survey's criticism says
(`query-surface-survey.md` §5). Java and Kotlin from one model:

```java
Graph pm = client.graph("pm");                       // a repository per graph; a root per subgraph

List<Task> open = pm.search(Task.query()            // a prototype: a value, not a node
        .state("open")                               // a scalar — equality
        .name("task_1", "task_2")                    // several — one of
        .amount(Between.of(1, 10))                   // an operator object — a range
        .title(Contains.text("tap"))                 //                 — a substring
        .owner(bob)                                  // a node — by its reference
        .owner(Person.query().name("bob"))           // a prototype — the inner select first
        .orderBy(Task::amount, Descending)
        .limit(10)
        .selecting(Task::title, Task::amount));      // the fields wanted — the shape

Explanation plan = pm.explain(theSamePrototype);      // which condition is indexed, which is a scan
```

```kotlin
val open = pm.search(Task.query { state = "open"; amount = 1..10; owner = bob })
```

| The owner's form | Kept | Changed | Why |
|---|---|---|---|
| `new Task().queryPrototype()` | a prototype per node type, typed | `Task.query()` — not a node | creation and query are two acts; a prototype is a value |
| `p.name = List.of(…)`, `p.setSomeKey(…)` | the filled attributes are the conditions; a list means *in*; chains return the prototype | ranges, substrings, patterns and negations are operator objects | equality is the small part; the prototype must read the same in two languages and in a log |
| `p.results()` | — | `graph.search(p)`, `graph.explain(p)` | the value is the query; the graph runs it |
| `setOwner(bob)` | a node instance → its reference | — | a reference is stored and compared, never an object |
| `setOwner(otherProto)` | a prototype as a reference condition | inner first; the one composition | no planner: a semi-join by construction |
| beside `@Query` methods | both | — | a bound method for the fixed query; the prototype for the rest |

### 2.1 A unit of work — fetch, change, commit

The owner's question on the first draft (2026-12-20): why not take a `Task` from the
list, change an attribute, append to a vector, and commit — with `@Transactional` for
the transaction. The answer is that this is right, and the first draft was wrong to
forbid it: what the pillars forbid is not editing a fetched object but **writing
around the commands** — a node's state set directly (P2), structure declared inline
(P3), a cell of the vector axis rewritten (SPEC-01 §6). A unit of work keeps every rule,
because at commit it emits the commands and the kernel judges them:

```java
try (Work w = pm.work()) {                              // TXN_BEGIN
    Task t = w.find(taskRef);                           // a working copy of the node
    t.setTitle("Fixed");                                // → set node … title 'Fixed'
    t.measurements().append(20.4);                      // → append cells to …
    t.fire("complete");                                 // → fire complete on …  (the state moves only so)
    w.create(Task.of("task_9").under(t).title("Nine")); // a new node; its reference is assigned at commit
    w.remove(old);                                      // → delete node …
    w.commit();                                         // TXN_COMMIT: the commands, in order, one unit
}
```

The rules:

1. **A fetched object is a working copy**; nothing reaches the database until `commit`.
   No implicit flush, no lazy loading by default — a reference is a reference until
   `load()` or `with(Task::owner)` asks for it.
2. **The state of a node moves only by `fire`**; a generated class has no setter for it.
   An attribute locked in the current state is refused by the kernel at commit, and the
   refusal names the state and the set.
3. **Vectors take appends**, never an edit of a cell that exists — the append-only axis
   is the kernel's rule before it is the SDK's.
4. **Commit is one unit.** A refused command ends the transaction and nothing is written
   — the kernel's rule (SPEC-02 §5; WPT-5.2: "TXN of 3 commands, middle invalid → none of
   the 3 applied"). The SDK surfaces the refusal; it does not retry or half-apply.
5. **A conflict is reported, not hidden.** If another session moved the database between
   the fetch and the commit, the commit is `ORDER_CONFLICT` (the conflict clock of
   `DEC-55`): the working copy is stale, and the application decides. An `on conflict`
   instruction on the commit — refetch and apply again, keep the local or take the remote
   per attribute, overwrite — is deferred to the next alpha (`BL-24`, `DEC-72`).
6. **New nodes and references are ordered at commit**: a parent before its child, a
   referenced node before the node that references it; a reference to a node created in
   the same unit takes the reference the kernel assigns.
7. **Spring is the target framework** (`DEC-72`, the owner: "this is actually the target
   framework to work with"): the transaction of the wire is one session's (`TXN_BEGIN`,
   `TXN_COMMIT`, `TXN_ROLLBACK`), and the SDK supplies Spring's `PlatformTransactionManager`
   over it as a first-class part — a starter, a method annotated `@Transactional` running
   inside one unit of work, repositories per graph and subgraph. The core client stays
   usable without Spring: `pm.work()` or `client.transaction(w -> { … })` — begin, commit,
   roll back on an exception.

**What is not**, and why:

- **Not a mapper that hides the commands.** Every write above is a command the kernel
  judges; the object form is convenience before it and an answer after it.
- **Not secure by itself.** The kernel checks every select against the subject's grants;
  what may not be read is filtered or refused, whatever the prototype asks.
- **Not typed beyond its epoch.** The classes are generated from the catalog; at connect
  the client compares the catalog's epoch with the one it was generated from and refuses
  or warns by name; an attribute outside the generated model is reached by name.

## 3. What the wire needs

Most of it exists: `CURSOR_OPEN` with a selector, a filter and a kernel; batches in Arrow;
`SHARED_CURSOR_OPEN` for the series. The select adds:

- selector kinds backed by the new indices — a value, a range, a trigram candidate set —
  beside `by_state`, `attr_presence`, `set_presence` and `type_scan` (SPEC-02 §8);
- the reference condition — *the nodes whose attribute names one of these references* —
  over the holders' view (`INDICES.md` D6);
- order and limit as parameters of the cursor, and a list of fields to carry;
- the explanation as a reply, as `schema plan` is the plan's.

## 4. If approved — the order

| Task | What |
|---|---|
| `T-430.28` | The indices of the necessary set (`INDICES.md` §5): the value index, the ordered index, the name index, the trigram index — declared as `IndexDef` kinds, built as derived views, rebuilt from the journal; the decision on carrying a view by a checkpoint |
| `T-430.29` | The select sentence and its wire: the parser, the kernels' composition in the written order, `explain`, the reference condition, the fields shown; the three readers; the pages and the examples |

Both before `M4.3`: `T-431`, the first SDK, takes the object form of §2 as its design.

## 5. Decided and open — 2026-12-20 (`DEC-71`)

| # | The question | The state |
|---|---|---|
| 1 | The select sentence | **Decided**, as the first edition: the verb `select`, the conditions and their words, `explain` inside it — and pagination: `limit <n> [offset <m>] [with ties]` |
| 2 | The object form | `Task.query()`, the operator objects, `graph.search(p)` with `selecting(…)` — **and the unit of work** of §2.1 (fetch, change, commit; `@Transactional` as an integration): **confirmed** — adopted by `DEC-72` (1), the owner's confirmation of 2026-12-24 (`DEC-75` (1)) |
| 3 | The indices of the first SDK | `INDICES.md` §5 — the value, the ordered, the name and the trigram index; the compound after; a word index only by a decision on the non-goal — **confirmed** (`DEC-75` (2), 2026-12-24) |
| 4 | A view carried by a checkpoint | **Decided**: yes — a checkpoint may carry an index (`ED-32` reopened and answered) |
| 5 | The scheduling | **Decided**: the indices (`T-430.28`) and the select (`T-430.29`) after the unique values and `none` (`T-430.27`), before the SDK milestone |
