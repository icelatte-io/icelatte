# Selecting nodes, and the query as an object — a proposal

> **Status:** Proposal (2026-12-20), from the owner's direction: a select beside the
> commands that create, change and read by address; and the first SDK's way with queries
> — a query built as an object. It rests on `engineering/research/query-surface-survey.md`
> and on `engineering/INDICES.md`; it is recorded as `BL-22`, `BL-23` and `SQ-98`–`SQ-100`,
> and is scheduled as `T-430.28`–`T-430.29` on the owner's word. It changes no
> specification and no page of the product documentation.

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
       [ limit <n> ]
       [ showing <attr> {, <attr>} ]
       [ explain ]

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
7. **JSON Lines** carries a record per node with the fields shown; a **pipe** carries the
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

**What is not**, and why:

- **Not a live object mapper.** No dirty tracking, no session, no lazy loading by default:
  the pillars forbid writing state directly (P2) and inline schema (P3), and the vector
  axis is append-only (SPEC-01 §6). What comes back is an immutable snapshot; a write is
  an explicit command — `pm.create(…)`, `pm.set(task).attr(…).to(…)`,
  `pm.fire("complete").on(task)`.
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

## 5. For the owner to decide

1. **The select sentence** of §1 — the verb `select`, the conditions and their words,
   `explain` inside it.
2. **The object form** of §2 — `Task.query()`, the operator objects, `graph.search(p)`
   with `selecting(…)`, a snapshot and never a live object.
3. **The indices of the first SDK** — `INDICES.md` §5: the value, the ordered, the name and
   the trigram index; the compound index after; a word index only by a decision on the
   non-goal.
4. **A view carried by a checkpoint** — reopened for the indices that need it.
5. **The scheduling** of `T-430.28`–`T-430.29` after `T-430.27`, before `M4.3`.
