# How a node is named and found — a proposal analysed

> **Status:** Proposal, analysed (2026-12-20). The proposal is the owner's; the analysis,
> the surveys it rests on and the recommendations are this document's. Recorded as `BL-21`
> with the specification questions `SQ-93`–`SQ-96`; nothing is scheduled until the owner
> decides. The surveys: `engineering/research/node-identity-survey.md`,
> `engineering/research/command-grammar-survey.md`. Amended the same day on the owner's
> clarification: an alias and a path are an address book, resolved to a reference at the
> boundary and stored nowhere (§4.1). It changes no specification and no page of the
> product documentation: those change with the tasks that implement it.

## 1. The proposal, as received

1. **The reference.** The identifier of a node — today a 32-bit number counted from 0 —
   becomes a GUID, called a *reference*; its length from how many nodes a database could
   ever serve; and the question whether it must be unique across every host, for the
   sharding and the replication to come.
2. **Names, and a sentence to create by.** A node has a *name*, unique among the children
   of one parent, as files are in a folder; an optional *alias*, a readable name of the
   database; and a *path* built of names from a root. Relative paths are read against a
   context — "like a current cursor pointed to some node". The command that creates a
   node reads as a sentence: `create node my_node with alias my_first_node of type
   my_node_type with parent my_root/my_root_child/my_parent/ in graph my_graph set title
   'my_node_title' and description 'my_node_description' and my_number_attribute 12 …`,
   the optional words making it a natural composition.
3. **Unique values.** A qualifier `unique` on an attribute — the value of any node in the
   graph is unlike every other's — and the same for a vector attribute, unique among the
   vectors that share a key: a second key beside `k`.

## 2. What stands today

| Concept | Today | The proposal |
|---|---|---|
| Identity | `NodeId(u32)`: "allocated monotonically and never reused" (`crates/icelatte-core/src/ids.rs`); the index of the node's slot in the arrays | a GUID, the *reference* |
| On the wire | `node_ref` is a `u32` (SPEC-01 §3); every frame that names a node carries it | the reference |
| A readable name | none: `title` is an ordinary attribute | the *name* (per parent), the *alias* (per database), the *path* |
| Aliases | deferred: `BL-10` — "an alias is not a field on a node … an external, journaled, database-scoped atomic lookup map" | brought forward |
| Uniqueness of a value | none in the contract: `IndexDef` kinds are `by_state`, `attr_presence`, `set_presence` (SPEC-01 §12) | a qualifier on `AttributeDef` |
| The command line | verbs with a hyphen and flags: `create-node --graph pm --type project --parent 4 title="P"`; "this DEC pins the verb set" (SPEC-02 §12.16) | sentences with prepositions |
| The sharding seam | "Node ids stay unique per Database; a future shard allocator hands out disjoint ranges" (`SHARDING.md` §6, `SQ-51`) | a reference that needs no allocator |

## 3. The reference — recommendation

**A 128-bit UUID — the layout of version 4, 122 random bits — drawn by the kernel from
the operating system's secure source, suppliable by the caller.**

- **Why 128 and random.** A random 64-bit reference meets a one-in-a-billion chance of a
collision after about two hundred thousand nodes; at 122 bits the same chance waits for a
hundred trillion. Below that width a reference is a key only with a check at insertion —
safe inside one database, and in no other. (Survey §3.)
- **Why not a counter with an owner.** 64 bits suffice when every generator holds a number
nobody else does; that is an allocator, which `SHARDING.md` defers to `SQ-51` — and the
time prefix of that family writes the wall clock into a record. (Survey §5.)
- **Why not time-ordered.** The gain of UUIDv7 is index locality for an index keyed by the
identifier; the reference is resolved here through a map from reference to slot, and no
index is keyed by it. (Survey §5.)
- **The scope.** The contract needs uniqueness inside one database: no reference crosses a
database (SPEC-01 §15), and a replica holds its primary's references. A 128-bit random
reference is unique across every host as well, without coordination — so references stay
valid through any later split or merge, and `SQ-51` no longer depends on the identifier.
- **The slot stays.** The arrays, the columnar parts, the snapshots and the journal keep
the dense 32-bit slot, which no frame carries; the reference is a journaled fact of the
node, written once at its creation, and resolved through a map that is derived state,
rebuilt from the journal as an IndexDef view is (SPEC-01 §12; MANIFEST P7). One limit
remains and is stated: a database may create at most 2^32 nodes ever, as today — until
slots are reused, which a reference independent of the slot makes possible.
- **The source is an option.** The determinism oracle feeds the clock through an option
and compares two fresh databases byte for byte; it feeds the source of references the
same way, and a command may carry its own.
- **A decision entry on D4.** `SPEC-03` §1 D4: "no wall-clock, hostname, PID, or random
values may enter any stored byte (timestamps enter only as journal fact fields written by
the engine's clock discipline)". A reference is a random value in a stored byte, in the
letter of the clause; in its purpose — replay needs no source but the journal — a
reference recorded at creation satisfies it. The entry says so: a reference, the caller's
or the kernel's, is a journaled fact field; no engine-derived byte depends on randomness
or the clock.

## 4. The names of a node — recommendation

| The name | What it is | Unique in | May change |
|---|---|---|---|
| **The reference** | the identity: 16 bytes; printed as the UUID of RFC 9562 | the world, in practice | never |
| **The name** | a key — the grammar of SPEC-01 §2, `^[a-z][a-z0-9_]{0,63}$` | the children of one parent | by `rename node`, an explicit command |
| **The alias** | a handle, 0 or 1 to a node (`BL-10`) | the database | by `alias <alias> <address>`, which may move it |
| **The path** | derived, never stored: `/<graph>/<root>/…/<name>` | — | as its names and parents change |

- **The name uses the key grammar.** No space, no slash, nothing to quote: a path is read
  without ambiguity, and a name is told from a number. A free-text title stays what it is
  today — an attribute.
- **A rename re-addresses the subtree.** Every path below the node changes with its name;
  a reference does not. The rule for what to write where: **a reference for what must
  last** (a `node_ref` cell, a grant's target, an edge), a path for reading, an alias for
  a handle that is looked up by name.
- **An alias is one-to-one and may move.** Its value over a path is that it can be
  pointed at another node — `latest`, `current_sprint` — so moving it is the operation,
  not an exception. To set or move an alias the subject must be allowed to write the
  node's structure.
- **A relative path has a base the reader can see.** In the shell the base is the
  session's — set by a command of the session, shown at the prompt, `..` and `.`
  resolved as everywhere (`path_resolution(7)`). In a script and in a one-shot command
  the base is named on the line, so that a line means the same thing wherever it is
  replayed; a script has no variables (SPEC-02 §12.16), and a hidden base would be one.
  Walking above a root stays at the root.
- **The indexes are derived views.** From parent and name to node, from alias to node,
  from reference to node: rebuilt from the journal, never persisted, as every view is.

### 4.1 Two processes: resolving an address, presenting a reference

**Resolving an address — at input.** An alias and a path are an address book: they exist
to find a reference and for nothing else. `/…` a path, `@…` an alias, `#…` a reference, a
bare UUID a reference — one function, at the boundary of every command, and the kernel
sees references alone. Nothing stored holds an alias or a path: a grant, a `node_ref`
cell, an edge and a cursor's scope are stored and checked by reference. So `grant reader
to alice on @backlog` is accepted and stores the reference; moving the alias afterwards
moves no right. What cannot be resolved is `NOT_FOUND`, naming the address; what
resolves to a node the subject may not read is `FORBIDDEN`, by name — never an empty
answer (the rule of SPEC-02 §12.18).

**Presenting a reference — at output.** The inverse: a reference is shown with what it
names. On a terminal a `node_ref` value is printed as the path and the alias, where they
exist, beside the reference — `@bob /staff/bob #0195…f9e`. In JSON Lines and in a pipe
the reference alone is printed, stable through every rename; the path and the alias are a
separate read for a program that wants them. The path is computed when it is shown — a
walk of parents and names, kept for the one answer — and nothing is cached across
commands. **No event is needed when a node is renamed or moved**, for no stored byte
holds a path or an alias: the reference in every cell, edge and grant stays as it was,
and the next answer computes the new path.

**Deleting a node that others reference.** The contract refuses it today: "deleting a
referenced node MUST be rejected `HAS_DEPENDENTS`" (SPEC-01 §3; SGT-3.3). The
recommendation keeps that as the one rule and makes the refusal say the way out:

- it names how many nodes hold a reference, the first few by path and reference, and
  the command that removes one;
- that command does not exist today (`ED-41`, "explicit cell-clearing data command",
  deferred past V1) and is brought forward with this work: `set node <address> <attr>
  none` on a `node_ref` attribute that is not required — a journaled fact that clears
  the cell; the model already has "no value": an absent cell;
- a special *dangling* value is recommended against: it would let a reference name no
  node, and break the rule every read, every guard and every presentation leans on;
- an explicit setting-to-none of every reference on the delete is a possible later
  option — a word on the command, never a schema default. PostgreSQL's reasoning is the
  precedent: "If the two tables represent independent objects, then RESTRICT or NO
  ACTION is more appropriate; an application that actually wants to delete both objects
  would then have to be explicit about this and run two delete commands"
  (`ddl-constraints`, *Foreign Keys*).

**Vectors.** A reference inside an append-only vector cannot be cleared. Either
`vector<node_ref>` is not offered in v1, or a node referenced from a vector cannot be
deleted until that vector's node is — a question for the owner (§9).

## 5. The command grammar — recommendation

**The line reads as a sentence because every slot is introduced by a required word.**
The optional words of the proposal become required; nothing else is optional.

### 5.1 The rules

1. **A verb and its noun, two words**: `create node`, `delete node`, `append rows`. The
   hyphen retires with the flags.
2. **Every slot has a required introducer** — a preposition or a key word — so that no
   slot is known by where it stands, and a slot added later breaks nothing.
3. **No optional words.** A slot that may be absent is omitted whole; there is one way
   to write a line.
4. **The order is fixed**, as the order of a sentence is; `set` comes last.
5. **One separator**: the comma, between the items of a list. No `and`.
6. **A value is one token**: a number or a boolean bare, a string in single quotes, a
   node by its address — `/` a path, `@` an alias, `#` a reference.
7. **The attribute list is pairs to the end of the line**, so an attribute key meets no
   reserved word. The reserved set is the introducers alone, it is published, and only
   names and aliases — new today — must stand outside it.

### 5.2 The sentence

```text
create node <name>
       of type <type-key>
     [ under <address> ]              a root when absent
     [ in graph <graph-key> ]         the parent's graph when absent
     [ with alias <alias> ]
     [ set <attr> <value> {, <attr> <value>} ]
     [ set <vector-attr> for keys ( <k> {, <k>} ) values ( <value> {, <value>} ) ]
```

```text
create node task_42 of type task under /pm/projects/alpha set title 'Fix the tap', amount 12, done false, owner @bob
create node projects of type project in graph pm with alias backlog set title 'Projects'
create node sensor_7 of type sensor in graph plant set temperature for keys (0, 1, 2) values (20.1, 20.2, 20.9)
```

The same words with the flags of today: `create-node --graph pm --type task --parent 4
title="Fix the tap",amount=12,done=false`. The sentence is longer by its prepositions and
shorter by what it does not need the reader to remember.

### 5.3 The rest of the verb set — a sketch, to be settled by the task

| Today | The sentence |
|---|---|
| `read-node <id>` | `read node <address>` |
| `blockers <id>`, `history <id>` | `blockers of <address>`, `history of <address>` |
| `set-attr <id> <attr> <value>` | `set node <address> <attr> <value> {, …}` |
| `append-rows`, `append-cells` | `append rows to <address> …`, `append cells to <address> …` |
| `action <id> <transition>` | `fire <transition> on <address>` |
| `grant --role r --subject s --target node:42` | `grant <role> to <subject> on #<reference>` |
| `advance-time <to_us>` | `advance time to <µs>` |
| — | `rename node <address> to <name>`, `move node <address> under <address>`, `alias <alias> <address>` |

What does not change: the wire frames (a line compiles to the frames of today), the JSON
Lines, the compact table, the rule that a script has no control flow, and one parser
module with a golden test for the three readers (SPEC-02 §12.16).

### 5.4 What it costs

Every script written against the alpha breaks; in `0.x` that is a `BREAKING` line, and
before the SDKs exist there are none but the examples. The pages, the tutorials, the
examples under `examples/` and the kit are rewritten once.

## 6. Unique values — recommendation

**A qualifier on `AttributeDef` (SPEC-01 §7), enforced through a derived view.**

| On | The qualifier | Unique among | A duplicate is |
|---|---|---|---|
| A scalar attribute | `unique: none \| parent \| graph` | the nodes of one parent, or of one graph, that hold the attribute | `ALREADY_EXISTS`, naming the node that holds the value |
| A vector attribute | `unique: none \| node \| shared_key` | the cells of one node's vector, or of every vector whose nodes' types declare the KeyType (the `shared_key` group: SPEC-01 §6) — the second key: a value names one `(node, k)` | as above |

- The view maps a value to its holder; it is derived state, rebuilt from the journal, and
  the write that would add a second holder is refused before anything is journaled.
- An absent cell holds nothing: nodes without the attribute do not meet the rule.
- To add the qualifier to an attribute whose data already holds a duplicate is to
  *tighten* (AGENTS rule 12): the schema transaction refuses, naming how many duplicates
  stand and where to see them; nothing is deleted.
- **The name is the first instance**: a node's name is a value unique among the children
  of its parent.
- The vector qualifier is the "second key" of the proposal: at one `k`, or across them, a
  value finds its node without a scan. Which of the two is meant — unique at each `k`, or
  over the whole group — is the question `SQ-96` asks.

## 7. What the whole of it touches

| Where | What changes |
|---|---|
| SPEC-01 | `node_ref` widens to 128 bits (§3); `AttributeDef` gains `unique` (§7); the name of a node and its rule; the alias; the address and its resolution |
| SPEC-02 | every frame, reply, error detail and cursor column that names a node; `CREATE_NODE` gains an optional reference; §12.16's verb set and grammar (a DEC) |
| SPEC-03 | the creation record carries the reference; `node_ref` cells; the reference-to-slot, name and alias views as derived state; D4 clarified |
| SPEC-04 | the tool surface of the agent gateway: node arguments and results by reference |
| The tool | the parser module; the three readers; the help; `docs/reference/cli.md`, the guides, the tutorials, `examples/` |
| `M6` | `SQ-51` loses its dependence on the identifier |

## 8. If approved — the order

Unnumbered until scheduled (`BACKLOG.md`, `BL-21`).

1. **The reference.** The contract entries first (DEC on each spec), then the kernel, the
   wire, the files, the tool — one task, the largest: everything that names a node.
2. **The names.** The name, the alias, the path and the address; their views; `rename`,
   `move`, `alias`.
3. **The sentence.** The parser and its golden test; the verb set; the three readers; the
   pages and the examples.
4. **Unique values.** The qualifier, its views, its refusals.

All four before `M4.3`, because the shape of an SDK — what names a node, and how a value
is written — follows from them. To split them: the first two must precede the SDKs; the
sentence and the unique values may follow the first SDK if the wire is settled, at the
price of documentation written twice.

## 9. For the owner to decide

1. **The reference**: 128-bit UUID, version 4's layout, random, kernel-drawn through an
   option, suppliable by the caller — and the entry on D4.
2. **The name**: the key grammar; mutable by `rename node`, which re-addresses the
   subtree.
3. **The alias**: one to a node, movable, never a grant's target.
4. **Relative paths**: a base of the session in the shell, shown at the prompt; a base
   named on the line in a script.
5. **The sentence**: required words, a fixed order, `set` last, the comma alone, the
   addresses by `/`, `@`, `#` — replacing every hyphenated verb and flag.
6. **Vectors in the sentence**: `set <attr> for keys ( … ) values ( … )` at creation, and
   `append rows|cells to <address> …` after it.
7. **Unique values**: `parent | graph` for scalars, `node | shared_key` for vectors; and
   whether the vector's uniqueness holds at each `k` or over the whole group.
8. **Where it is scheduled**: all four before `M4.3`, as one segment; or the first two
   before it and the rest after the first SDK.
9. **A node that others reference**: the deletion refused, naming the holders and the way
   out; `set node <address> <attr> none` clears a reference (`ED-41` brought forward);
   no dangling value; an explicit setting-to-none on the delete left for later.
10. **`node_ref` in vectors**: not in v1, or a node referenced from a vector not
    deletable until the vector's node is.
11. **A reference in output**: path and alias beside the reference on a terminal; the
    reference alone in a pipe and in JSON Lines; the path and the alias as a separate
    read.
