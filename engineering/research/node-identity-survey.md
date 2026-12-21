# The Reference of a Node — Research Survey

> **Status:** Research report (surveyed 2026-12-20). Formalized from working material that
> is not part of the repository. It answers the owner's proposal of 2026-12-20: that the
> identifier of a node — today a 32-bit number allocated from 0, monotonically and never
> reused — become a GUID, called a *reference*, with its length chosen from how many nodes
> a database could ever serve, and with the question whether it must be unique across
> every host once sharding and replication arrive. It informs
> `engineering/NODE-ADDRESSING.md` and the specification questions recorded with it.
>
> **Provenance and verification.** Every statement about another system was read on the day
> of the survey from that system's own documentation or source and is cited by its page in
> §6; the arithmetic of §3 is the birthday approximation, stated where it is used. The one
> encyclopedia source is marked as such. The report was produced with the assistance of an
> AI research tool and is submitted for the maintainers' review.

## 1. The question

Three questions, in the order a decision needs them:

1. **Capacity.** How many references can a format yield before two are alike — and what
   does "ever" mean for a database whose references are never reused?
2. **Scope.** Must a reference be unique inside one database, or across every host and
   every shard? What does the answer cost?
3. **Form.** Random or structured; 64 or 128 bits; sorted by time or not; what is stored
   and what is printed.

What stands today, from the tree (`crates/icelatte-core/src/ids.rs`, `arrays.rs`): the
identifier is a `u32`, "allocated monotonically and never reused"; it is the index of the
node's slot in the structural arrays, and a deleted node leaves a tombstone in that slot.
The wire's `node_ref` is a `u32` (SPEC-01 §3), and `engineering/SHARDING.md` §6 keeps one
seam open: "Node ids stay unique per Database; a future shard allocator hands out disjoint
ranges — decide at SQ-07 / SQ-51."

## 2. What other systems use

| System | Width | Composition | Unique across |
|---|---|---|---|
| UUID, RFC 9562 [1] | 128 bits | version 4: random; version 7: "48-bit big-endian unsigned number of the Unix Epoch timestamp in milliseconds", then 12 and 62 random bits | "A UUID is 128 bits long and requires no central registration process." |
| PostgreSQL `uuid` [2] | 128 bits | stores any UUID; generates version 4 and "a version 7 (time-ordered) UUID" | as the UUID |
| MongoDB `ObjectId` [3] | 96 bits | "a 4-byte value representing the seconds since the Unix epoch", "a 5-byte random number unique to a machine and process", "a 3-byte counter, starting with a random value" | every machine and process, by the random field |
| Twitter's Snowflake (2010) [4] | 64 bits | from its source: a millisecond timestamp shifted by 22 bits (41 bits), 5 bits of data center, 5 bits of worker, 12 bits of sequence | every worker, once each data center and worker has a number |
| TiDB `AUTO_RANDOM` [5] | 64 bits | "S is the number of shard bits … The default value is 5", the rest an auto-increment | every node of the cluster, by `auto_increment_increment` and offset |
| ULID [6] | 128 bits | "Timestamp 48bits — UNIX-time in milliseconds", "Randomness 80 bits" | as a UUID |

Three families: **random and wide** (UUIDv4, ULID's random part, MongoDB's process
value), **time and random** (UUIDv7, ULID, `ObjectId`), and **counter with an owner**
(Snowflake, `AUTO_RANDOM`: a counter inside a numbered owner, so that counters on
different owners never meet).

## 3. Capacity: when two random values are alike

For `n` values drawn at random from `N`, the probability that two are alike is about
`1 − e^(−n²/2N)`. The count at which it reaches a given probability:

| Random bits | one in a billion | one in a million | one in a thousand | one in two |
|---|---|---|---|---|
| 32 | 3 | 93 | 2,900 | 77,000 |
| 64 | 1.9 × 10^5 | 6.1 × 10^6 | 1.9 × 10^8 | 5.1 × 10^9 |
| 74 (UUIDv7's random part, per millisecond) | 6.2 × 10^6 | 1.9 × 10^8 | 6.2 × 10^9 | 1.6 × 10^11 |
| 80 (ULID, per millisecond) | 4.9 × 10^7 | 1.6 × 10^9 | 4.9 × 10^10 | 1.3 × 10^12 |
| 122 (UUIDv4) | 1.0 × 10^14 | 3.3 × 10^15 | 1.0 × 10^17 | 2.7 × 10^18 |

Read as: a database that draws 32-bit references at random meets its first likely
collision before its hundredth node; one that draws 64-bit references has, after about
two hundred thousand nodes, one chance in a billion of two nodes with one reference —
and after five billion, one in two. At 122 bits the billionth chance waits for a hundred
trillion.

RFC 9562 separates the cases by consequence [1]: "Low Impact: A UUID collision generated
a duplicate log entry … Implementations that are not negatively affected by collisions
may continue"; "High Impact: A duplicate key causes an airplane to receive the wrong
course … Collisions must be avoided: failure is unacceptable." A node reference is a key
that grants and edges hang on: the case is the second.

## 4. Scope: one database, or every host

RFC 9562 §6.8 [1]: "UUIDs created by this specification MAY be used to provide local
uniqueness guarantees. For example, ensuring UUIDs created within a local application
context are unique within a database MAY be sufficient … Although true global uniqueness
is impossible to guarantee without a shared knowledge scheme, a shared knowledge scheme
is not required by a UUID to provide uniqueness for practical implementation purposes."

What the contract needs, read today:

- A node is referenced from inside its database only: "Composition edges MUST stay inside
  their graph; dependency edges MAY cross graphs within the Database … No
  cross-Database references exist" (SPEC-01 §15).
- Replication copies a database whole, references included: a replica holds the same
  references as its primary.
- Sharding is deferred to `M6`, and its seams say that a future allocator hands out
  disjoint *ranges* — the counter-with-an-owner family.

So the contract needs uniqueness **inside one database**. A reference unique across
every host buys two things the contract does not yet ask for and cannot cheaply add
later: references that stay valid if a database is ever split or merged, and no
allocator to design before `M6`. The price of that insurance is width, and only width.

## 5. Form: what follows from the sources

**Time-ordered or not.** RFC 9562 §6.11 [1]: "UUIDv6 and UUIDv7 are designed so that
implementations that require sorting (e.g., database indexes) sort as opaque raw bytes
without the need for parsing"; "Time-ordered monotonic UUIDs benefit from greater
database-index locality because the new values are near each other in the index … The
real-world differences in this approach of index locality versus random data inserts can
be one order of magnitude or more." That gain is for an index keyed by the identifier.
IcelatteDB keeps its nodes in arrays by slot and its columnar parts "sorted by node and
key" (SPEC-03); a reference would be resolved through a map from reference to slot, not
through an ordered index keyed by reference — so the gain would not be collected. A time
prefix also puts the wall clock into a stored byte, which `SPEC-03` §1 D4 forbids: "no
wall-clock, hostname, PID, or random values may enter any stored byte (timestamps enter
only as journal fact fields written by the engine's clock discipline)". The same clause
touches a random reference, in its letter; its purpose is that replay need no source but
the journal — which a reference recorded in the journal satisfies. The clause needs a
decision entry either way (§7).

**Opaque.** RFC 9562 §6.12 [1]: "avoiding parsing UUID values unnecessarily is
recommended; instead, treat UUIDs as opaquely as possible."

**Binary, not text.** RFC 9562 §6.13 [1]: "storing UUIDs as text is unnecessarily
verbose, requiring 288 bits to represent 128-bit UUID values. Thus, where feasible,
UUIDs SHOULD be stored within database applications as the underlying 128-bit binary
value."

**Randomness.** RFC 9562 §6.9 [1] asks for a cryptographically secure source where
unguessability matters. A reference need not be secret — the right to see a node is a
grant — but the secure source of the operating system is the one to use, since it is
there and costs nothing that matters here.

**Who draws it.** Snowflake and `AUTO_RANDOM` draw on the server; PostgreSQL draws in
either place ("UUID values can be generated outside of the database using any algorithm"
[2]). A reference the caller may supply is what makes a seeded oracle possible: the
determinism oracle feeds the same log to two fresh databases and compares bytes; it feeds
the clock through an option today, and would feed the source of references the same way.

## 6. Conclusions, and what follows for IcelatteDB

**C1. Random 64-bit references are not a key.** Two hundred thousand nodes for one chance
in a billion (§3); with a check at insertion they are safe inside one database and in no
other. [1, §3]

**C2. 128 random bits are a key without coordination.** One chance in a billion after a
hundred trillion references, in one database or on every host alike; no allocator, no
registration, no dependence on the sharding design. [1, 2, 6]

**C3. A counter with an owner is a key only with an owner registry.** 64 bits suffice
when every generator holds a number nobody else does (Snowflake's data center and
worker, TiDB's increment and offset) — which is the allocator `SHARDING.md` defers to
`SQ-51`; and Snowflake's time prefix is the wall clock again. [4, 5]

**C4. Time order buys nothing here, and costs the clock.** No index is keyed by the
reference; a time prefix writes the wall clock into a record. [1; SPEC-03 §1 D4]

**C5. The reference and the slot can be two things.** The arrays keep a dense slot — the
node's position — and the reference is a journaled fact of the node, resolved through a
map that is derived state, rebuilt from the journal as an IndexDef view is (SPEC-01 §12;
MANIFEST P7). Records may then name nodes by slot, as they do today, and the reference
appears once per node, at its creation. The cap that comes with it: a database may create
at most 2^32 nodes ever, as today — unless slots are one day reused, which a reference
independent of the slot makes possible and today's identifier forbids.

**C6. The reference is binary on the wire and in the files, and a UUID in every
language.** 16 bytes; the text form is the hyphenated hexadecimal of RFC 9562, which
every SDK language has a type for. [1, §6.13]

**What follows:**

1. A node's reference is a 128-bit UUID (the layout of version 4), drawn by the kernel
   from the operating system's secure source through an option, as the clock is an
   option — and suppliable by the caller in `CREATE_NODE`.
2. The dense 32-bit slot stays inside the kernel, the files and the journal; no frame
   carries it. Every frame, reply, record field, cell and cursor column that names a
   node carries the reference.
3. The uniqueness scope is the database by the contract and the world in practice; no
   allocator is designed before `M6`, and `SQ-51` loses its dependence on the identifier.
4. A decision entry amends `SPEC-03` §1 D4: a reference — the caller's or the kernel's —
   is a journaled fact field; no engine-derived byte depends on randomness or the clock.
5. `node_ref` cells widen from 4 to 16 bytes (SPEC-01 §3, SPEC-03): a format change,
   which the alpha permits and the first stable release would not.

## 7. Sources

All read on 2026-12-20.

| # | Source |
|---|---|
| 1 | RFC 9562, *Universally Unique IDentifiers (UUIDs)* — <https://www.rfc-editor.org/rfc/rfc9562.txt>: §1, §5.7 (version 7), §6.7 Collision Resistance, §6.8 Global and Local Uniqueness, §6.9 Unguessability, §6.11 Sorting, §6.12 Opacity, §6.13 DBMS and Database Considerations |
| 2 | PostgreSQL documentation — <https://www.postgresql.org/docs/current/datatype-uuid.html>; <https://www.postgresql.org/docs/current/functions-uuid.html> (`uuidv7`) |
| 3 | MongoDB Specifications, *Object ID* — <https://github.com/mongodb/specifications/blob/master/source/bson-objectid/objectid.md> |
| 4 | twitter-archive/snowflake, `IdWorker.scala` at tag `snowflake-2010` — <https://github.com/twitter-archive/snowflake/blob/snowflake-2010/src/main/scala/com/twitter/service/snowflake/IdWorker.scala> (the bit counts follow from its constants: 5 + 5 bits of data center and worker, 12 of sequence, the timestamp shifted by 22) |
| 5 | TiDB documentation, `AUTO_RANDOM` — <https://docs.pingcap.com/tidb/stable/auto-random/> |
| 6 | ULID specification — <https://github.com/ulid/spec> |
