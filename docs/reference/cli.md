---
title: Command line
description: Every command of icelatte and icelatte-cli — addressing, the two modes, every command and flag, values, output, exit statuses and the schema file grammar.
slug: reference/cli
category: reference
---

# `icelatte-cli` — reference

> The reference of `icelatte-cli` — as a network client and in library mode — and of
> the `icelatte` commands a client meets. Every command, every flag, the values, the
> output and the exit statuses are here; the textual grammar itself is one module of
> the tool, checked by golden tests.

## Addressing

A Host has three roots: a **data
directory** — one database directory per key and its registry `databases.toml`,
the secrets file and the TLS files; a **configuration
directory** — `config.toml`, which names the data directory (`host.data_dir`),
the policy table and the identity map; and a **runtime directory** — the
socket and the pid file. In the system layout they are `/var/lib/icelatte`,
`/etc/icelatte` and `/run/icelatte`; in a user's, the XDG directories; in the
portable layout the configuration sits beside the data.

```text
/etc/icelatte/                  configuration — the administrator's
├── config.toml                  names its data: [host] data_dir = "/var/lib/icelatte"
├── policies.toml                the policy table
└── identity.toml                the identity map
/var/lib/icelatte/              data — the service user's, 0700
├── databases.toml              the registry: next_database_id, key → {database_id, path}
├── HOST.lock                   serializes registry mutations across processes
├── secrets.toml                the SCRAM verifiers, 0600
├── tls/                        the certificate and key, with TCP
└── pm/                         one database
/run/icelatte/                  runtime — gone at boot
├── icelatte.sock
└── icelatte.pid
```

The tool finds the configuration by the search order and, through it, the
data; `--dir <dir>` names the data directly (its older name: `--host`); a
command that acts on one database names it with `--db <key>`.

A database key matches `^[a-z][a-z0-9_]{0,63}$`. `database_id`
values come from a counter that never reissues: a dropped database's id stays
retired. A data directory with content and no registry is not a Host's — keep
scripts and schema files beside it, never inside it. (`config.toml` alone in a
directory — the portable layout before its registry — is no foreign content.)

## Invocation

```text
icelatte-cli [GLOBAL] <command> [flags] [args]        one command, one process
icelatte-cli [GLOBAL] script <file> | script -        many commands, one session
icelatte-cli [GLOBAL] shell                           interactive session
```

Global flags come **before** the command.

| Flag | Meaning |
|---|---|
| `--dir <dir>` | the Host's data directory, instead of the one the configuration names (`host.data_dir`); `--host` is its older name |
| `--db <key>` | the database to act on |
| `--profile <name>` | a shipped config profile: `dev`, `laptop`, `server`, `analytics` — the system layout's configuration, with its absolute paths |
| `--config <file.toml>` | a custom host configuration file (`--profile` or `--config`) |
| `--format text\|json` | `text` (default) or `json` — JSON Lines, one object per record |
| `--no-color` | plain output on a terminal too, as `NO_COLOR` in the environment asks |
| `--subject <name>` | the author named in `ACTION` records (default `host`) — a label, not a login (below); a subject's name is a key |
| `--secrets <file>` | the secrets file (default: the config's `auth.verifier_path`) |
| `--connect "<string>"` | the client mode: a connection string — `icelatte://[user@][host][:port][/database][?key=value…]` or `key=value` words; `ICELATTE_URL` when the flag is absent. **A password in the string is refused** (below) |
| `--password-file <file>` | file holding the client-mode SCRAM password (or `ICELATTE_PASSWORD_FILE`) |
| `--help` | the usage text |

Global flags come **before** the command.

**The search order.** With neither `--profile` nor `--config`, the
configuration is the first found of: `--config <file>`; `ICELATTE_CONFIG=<file>`;
`/etc/icelatte/config.toml`; `$XDG_CONFIG_HOME/icelatte/config.toml`
(`~/.config/icelatte/config.toml`). Nothing is merged; when nothing is
found, every place tried is named, with `icelatte init`. With `--dir <dir>`
alone, the configuration beside the data (`<dir>/config.toml`) is taken when
it is there — the portable layout. The tool's log says which configuration it
took and where the data is (`host.config`).

**One rule for relative paths.** A relative path in a configuration file is
relative to the directory of that file — for `icelatte serve` and for the
tool, from any working directory. The files of the data directory are named
absolutely, except in the portable layout, where the data is beside the file.

**Custom configuration files.** A `--config` file holds **every key** of the host
config, the `host` group with `data_dir` among them: nothing is
defaulted inside a file, and a missing or misspelled key is refused by name,
with the section it belongs to — a top-level table that is missing is said to
be so. To write one, print a profile as a file and change what is needed:

```text
icelatte config show dev > host.toml      # a profile as a file: dev | laptop | server | analytics
icelatte config validate host.toml        # the strict check, before use
icelatte-cli --config host.toml --db <key> status
```

`examples/audit-log.toml` ships as an annotated example: the system layout's
`dev` profile with its log written as JSON to a file — the form `audit export`
reads. The log file of a rotated destination is `<log_dest>.<date>`. Before
the tool ends it writes its log out (`icelatte::logging::flush`): a one-shot
command's last lines reach the file.

The host config is **explicit** — `icelatte serve` has no default profile: every
kernel tunable comes from the file it reads, and a default would be a silent one.
(`icelatte init` writes the `dev` profile as that file when no `--profile` is
named.)
Loading it also installs the log subscriber it fixes (`observability.log_*`): the kernel's and audit events go to the log's
destination — **stderr** by default (text or JSON lines per the config), data
to stdout.

## The client mode's door: `--connect`

```text
icelatte-cli --connect "icelatte://alice@/demo" …            # the layout's socket
icelatte-cli --connect "icelatte:///demo?host=/run/icelatte/icelatte.sock" …
icelatte-cli --connect "icelatte://db.example.com:5432/demo?tls=verify_full&tls_ca=/etc/ca.pem" …
icelatte-cli --connect "host=db.example.com port=5432 dbname=demo user=alice tls=verify_full" …
ICELATTE_URL="icelatte:///demo" icelatte-cli …               # the variable when the flag is absent
```

The string is read before any command. Its keys are `host`, `port`, `dbname`,
`user`, `tls`, `tls_ca`, `tls_cert`, `tls_key`, `connect_timeout_ms`.

- **A password is never on the command line.** A string that carries one —
  `password=…`, in either form — is refused with exit 2, and the password
  itself is not printed. A password goes to a prompt, to
  `ICELATTE_PASSWORD`, or to a password file.
- **A Unix socket is `host=<path>`**; a host with no `/` is TCP. A string that
  names no host means the layout's socket: `/run/icelatte/icelatte.sock`,
  else `$XDG_RUNTIME_DIR/icelatte/icelatte.sock`.
- **No port has a default:** name it, or leave the decision to the server.
- **`tls` is a choice:** `disable`, `require`, `verify_ca` or `verify_full` —
  there is no `prefer`, and no default: a TCP host must have its `tls` said,
  or the string is refused with the four states. A Unix socket carries no
  TLS. With `require` the client closes rather than fall back to plaintext
  when the server offers none; `disable` asks for plaintext.
- **A malformed string is refused by name** — the key, the value, the escape.

**Client mode.** With `--connect` or `ICELATTE_URL`, the tool
connects to a running `icelatte serve` through `icelatte-client` and runs
every data, schema, cursor, watch, operator and lifecycle verb over the wire
with the same text and JSON shapes (`database create` reports `served: "at
once"`, where embedded mode reports `"when the Host next starts"`).
Credentials resolve from `user` + `--password-file` /
`ICELATTE_PASSWORD_FILE` / `ICELATTE_PASSWORD` / a single tty prompt
(SCRAM-SHA-256 or SCRAM-SHA-256-PLUS under TLS), `tls_cert` + `tls_key`
(`client_cert`), or UDS peer credentials (`uds_peer` when no `user` is named
on a Unix socket). Embedded-only flags (`--dir`, `--host`, `--profile`,
`--config`, `--secrets`, `--subject`) and file-only verbs (`verify`,
`user *`, `audit *`, `database export|import|rebuild-from-snapshot`) are
refused with exit 2 naming the reason.

## Commands

### Databases

| Command | Does |
|---|---|
| `database create <key>` | creates `<host>/<key>/` and registers it with the next id |
| `database list` | the registry: `key`, `database_id`, `path`, `present` |
| `database status <key>` | the registry entry and the database's MANIFEST, without opening it |
| `database drop <key>` | unregisters, then removes the directory — a registered key whose directory is gone unregisters |
| `database export <key> --to <dir>` | the backup: one checkpoint, then the database's live file set — into a directory that must be empty or absent (below) |
| `database import <key> --from <dir>` | a restore from an export: verified, copied, opened, replayed twice, registered (below) |

Refused by name: an unknown key (the message lists what is registered), a
key outside the grammar (exit 2), an unregistered directory in the way,
`drop` of a database open in another writer, a directory with content and no
`databases.toml`.

**Over the wire.** The same four
verbs are frames of the operator block — `DATABASE_LIST`, `DATABASE_STATUS`,
`DATABASE_CREATE`, `DATABASE_DROP` — asked by a session that holds
`administer` at its database (`icelatte-client`: `Session::database_list`,
`database_status`, `database_create`, `database_drop`), and refused with
these verbs' own words, each under its code. Two things differ on purpose. A
database created **over the wire is born owned**: the Host grants the role
`owner` (every scope) to the creating session's subject, where the embedded
tool's create makes no grant — the tool is the trusted host itself and
grants explicitly. And a database the Host serves is **not dropped under a
session**: `IN_USE`, naming how many are open on it — a session cannot drop
the database it is connected to. The embedded tool has no session; it is
refused for an open writer, as before.

### Backup and restore

`database export <key> --to <dir>` is the backup. It takes one checkpoint —
so everything committed is in the snapshot and the parts — and then copies
the database's live file set into `<dir>`: the `MANIFEST`, the snapshot it
names and its machine-facts sidecar, every part the `MANIFEST` lists, and
every journal segment (those the checkpoints sealed among them — the whole
history is kept, nothing is retired in v1). Beside them it writes `EXPORT`,
the list of those files with their lengths and CRC32Cs. The record answers
`generation`, `snapshot_id`, `created_lsn` (what the checkpoint folded in),
`files`, `bytes`, `list_crc` and the path. The database is the export's one
writer: it is refused if a Host or another CLI holds it, and a destination
that holds anything is refused before the checkpoint — an export never
overwrites.

`database import <key> --from <dir>` is the restore. The export is verified
whole — `EXPORT`, every file's length and CRC32C, nothing it does not list —
then copied under `<key>`, opened once and found to
be what `EXPORT` says, and **only then registered**: a registered database
always opens. The CLI then opens two fresh copies of the restored database
and requires the same digest (what `verify` does), answering with that
`state` tag, `last_lsn` and `verified: true`. For a faithful export the tag
is the source database's own — compare it with the source's `verify`.

The restored database keeps the export's **own** `database_id` — it is the
database that id was issued to; a following `database create` takes the next
id. Refused by name, with nothing copied or registered: an export that does
not verify (the file and what differs is named), a key registered with
another database's id, an id another key holds, and a key whose directory is
there — **a restore never replaces a database**, not even by its own backup:
remove or rename the directory first (and keep it — it may be the only copy
of what was lost). A database lost after its registration restores under its
own key with its own id.

Nothing else leaves with an export: not `LOCK`, `MANIFEST.prev`, a
superseded snapshot or part, `journal/quarantine/`. A directory without a
whole `EXPORT` is not an export, whatever else it holds.

### The audit export

| Command | Does |
|---|---|
| `audit export --log <file>… --to <file>` | the `security` channel's events of the Host's JSON log as one export; `--log` is repeatable — a rotated log's files oldest first |
| `audit verify <file>` | an export read back: the count, the digest, the form of every line, the bounds — `verified: true`, or exit 1 naming what failed |

Neither needs a Host, a database or a config: an export is a file made from
files, and nothing it does is itself an audit event. The log is the Host's
file destination in the JSON format (`observability.log_dest`,
`log_format = "json"`); a line that is not a JSON object refuses the whole
export by file and line — nothing is skipped as unreadable — and the lines
of other channels are passed over and counted (`lines`, `skipped`).

An export is JSON Lines. The first line is its header — `channel`,
`digest`, `first`, `format`, `last`, `records`, `version` — and then one
line per event: the log line's `timestamp`, `level`, `event` and the event's
named fields, with their keys sorted and no whitespace (never `target`: the
header names the channel; never `message`: a consumer filters on `event`).
`digest` is `sha256:<hex>` over the record lines in order. `--to` must not
exist: an export never overwrites.

The no-secrets law holds structurally: an event with a field named as a
secret is refused — at the export and at the verify alike — by event and
field; it is never carried and never silently dropped.

### Ops

| Command | Does |
|---|---|
| `checkpoint` | the explicit checkpoint: generation, snapshot, parts, cells |
| `reindex` | rebuilds the secondary-index views on request |
| `advance-time <to_us>` | moves journal time: absolute µs, forward only — `NOT_MONOTONE` at or before now; the reply lists the deadlines that fired. The Host moves time on its own in `serve`; this verb moves it by hand |
| `status` | the open database's live facts: epochs, journal time (`logical_us`), last LSN, journal bytes since the checkpoint, automatic checkpoints, index hits |
| `verify` | replay identity: two fresh copies are opened and must digest the same |
| `grant` / `revoke` `--target` | `database`, `graph:<key>` or `node:<address>` — a grant covers its target and everything below it. The CLI runs as the trusted library-mode host: it is never checked itself; the grants it writes bind wire sessions |
| `rebuild-from-snapshot <key> --yes` | the operator's override when the journal is corrupt: recovers the last good snapshot and its parts, moves the journal segments from the checkpoint's rotation on intact to `journal/quarantine/`, and reports the LSNs lost — every txn committed after that snapshot. Refuses without `--yes`; refuses when the snapshot's own parts are damaged or the damage is before the snapshot |

`verify` opens copies under the system temp dir, never the live directory as
a writer. Its `state` tag is the same for any two databases that hold the same
state — the restart / replay identity check.

### Naming a node

A node is named by its *reference*: a UUID in the layout of version 4 (RFC 9562), written in the text form of five groups, `8-4-4-4-12` hexadecimal digits. The kernel draws one at every creation and the reply prints it; a creation may bring one of its own with `--reference <uuid>`, and one a node already holds is refused `ALREADY_EXISTS`, naming the holder. A reference never changes, and every command that names a node takes it; in a value a reference is written `node:<reference>`.

Every node also has a **name**: a key, unique among the children of one parent (for a root, among the roots of its graph). It is given at the creation with `--name <key>`; a creation that gives none is named `n` and the reference's 32 hexadecimal digits. `rename-node <address> <name>` changes it — and with it the path of every node below; no stored value changes. A **path** is derived from the names and stored nowhere: `/<graph>/<root>/…/<name>`. An **alias** is a key, unique in the database, that names exactly one node; a node has at most one. `alias <alias> <address>` sets it or moves it; `alias <alias> none` removes it. Both are read back by the reference: `read-node <address>` answers with the node's path — its name is the last segment of it — and `alias-of <address>` with its alias, or that it has none.

An *address* is what a command names a node by:

- a reference, by its shape;
- `@<alias>`;
- an absolute path, `/pm/projects/alpha`;
- a relative path, read against the session context's base (`root`; the database's root when none is set): `.` is the base, `..` its parent — above a root node it stays at that root —, a bare name a child of the base; under the database's root a relative path begins with a graph's key.

Every address is resolved before anything else. One that names no node is `NOT_FOUND`, naming the address as written; one that is not an address is a usage error.

The session context is read and changed by `context` alone — in a script and in the shell: `context` prints it, `context <key> <value>` sets one entry, `context <key>` reads one. `root` takes an address, resolved as it is set. The context belongs to the session: a reattached session keeps it, it is gone when the session ends, nothing journaled depends on it, and the shell's prompt shows the base it names.

### Writes

| Command | Shape |
|---|---|
| `create-node` | `--graph <g> --type <t> [--parent <address>] [--reference <uuid>] [--name <key>] [attr=value …]` — the reply names the node by the reference it drew, or the one given |
| `delete-node` | `<address> [--cascade]` |
| `rename-node` | `<address> <name>` — the node's name changes; the reply carries the path it has now |
| `move-node` | `<address> --parent <address>` — the node, with everything below it, under another parent; checked as a creation under that parent is |
| `alias` | `<alias> <address>` · `alias <alias> none` — an alias names one node; `none` removes it |
| `context` | in a script and in the shell: `context` · `context <key> <value>` · `context <key>` — the session's context, read whole, one entry, or set |
| `link` | `<src> <dst> --kind and\|or\|kofn\|guard\|inhibit\|xor\|mirror\|weighted [--aux <n>] [--guard <sigma>,<tau>[,lag=<ms>][,predicate=<key>]]` — a guard's source state first, its transition second; `lag` counts from the moment its condition holds (the source reaching that state, or the link when it already holds) and starts over if the condition stops holding; `predicate` is the **key of a rule** declared in the schema, a named rule evaluated on the source |
| `unlink` | `<edge id>` |
| `set-attr` | `<address> <attr> <value>` |
| `append-rows` | `<address> --set <table_set> --rows "<cells>[;<cells>…]"` — cells `,`-separated `attr=value`; a row may open with `skip=<n>` |
| `append-cells` | `<address> <attr> [k=]value …` — a bare value takes the next `k` |
| `action` | `<address> <transition> [--actor human\|agent] [--payload <record>]` |
| `grant` / `revoke` | `--role <r> --subject <s> --target graph:<key>\|node:<address>` |

A reply is a record: the created node's reference, the edge id, the first `k` and the
count of a row append, an action's `from`/`to`/spawned/cancelled.

A guard's predicate is **a rule's key, never a predicate call**. A predicate
is schema, never a call on a command line: it is declared once in a
schema file — `rule create amount_gte_5 attr_cmp(amount,gte,5)` — applied
with `schema apply`, and the link names its key:

```text
icelatte-cli … link 1 2 --kind guard --guard failed,auto_settle,predicate=amount_gte_5,lag=5000
```

`--guard` separates its parts with commas, so a call written there is cut by
them; the refusal names the call and the line that declares it.

### Reads and watches

| Command | Shape |
|---|---|
| `snapshot` | `[--graph <g>] [--subtree <address>] [--at-epoch <lsn>]` — nodes, edges and the cells at `k = 0` as of one epoch; a vector's row says how many cells it holds (below); `--at-epoch` reads back to the last checkpoint (below) |
| `read-node` | `<address>` — the node, by reference and by path; its scalars, a head/tail preview of every vector |
| `alias-of` | `<address>` — the node's alias, or `none` (`null` in JSON Lines) when it has none |
| `cursor` | `--attr <a>` (one column) or `--key-type <kt>` (key-aligned) — one-shot: opens, drains, closes. With `--attr`, `--kernel latest` (the cell with the greatest key per node), `--kernel top:<k>:<greatest\|least>` (the last / first `k` cells per node) or `--kernel agg:<sum\|avg\|min\|max\|count\|first\|latest>` (one value per node over its cells) folds each node's cells instead of listing them; `sum`/`avg` need a numeric attribute, `avg` never a decimal; a sum that does not fit is refused `LIMIT_EXCEEDED` |
| `blockers` | `<address>` — kind, transition, detail |
| `history` | `<address> [--from <lsn>] [--to <lsn>]` — lsn, kind, detail, author |
| `watch` | `[--since <lsn>] [--kinds state,attr,struct,action,enabled] [--subtree <address>]` |

A one-shot `cursor` takes `--max-rows <n>`, one selector (`--all` by default,
`--subtree`, `--graph`, `--type`, `--state <type>,<state>`,
`--attr-presence`, `--set`), a key range (`--k-min`, `--k-max`) and a value
range (`--v-min` and `--v-max` together, on a column cursor). The
key-aligned cursor takes `--attrs a,b`, `--scope all|node:<address>|subtree:<address>`
and any number of `--where <attr>=<min>..<max>`. Every cursor is ONE
ascending `(node_id, k)` sequence over every graph.

In a script, `cursor open <flags>` prints a cursor id, `cursor fetch <id>
[--rows n] [--bytes n]` pages it, `cursor close <id>` closes it.

`watch` in library mode drains the retained event buffer from an LSN; the
long-running subscription is the client mode's (`shell`, `watch sub`).

**A snapshot and a vector.** `snapshot` lists the cell at `k = 0` of every
attribute a node holds. A scalar's row is `kind: scalar`. A vector's row is
`kind: "vector"` and carries `count`, `first_k` and `last_k`: the cell shown
is the first of `count`, and a vector with no cell at `k = 0` (a row append
that opened with `skip=<n>`, explicit keys) is listed by its count alone —
`k`, `lsn` and `value` are null, and the text says `none at k = 0`. In text
the marker is in the value column:

```text
scalar  1     title  0  10   "T"
vector  1     log    0  13   10 (the first cell of a vector of 4, k 0…3)
vector  2     log         (a vector of 1 cell, k 2…2 — none at k = 0)
```

`read-node <address>` shows each vector's count and its first and last cells;
`cursor --attr <name>` lists every cell.

**Time travel's bound.** `--at-epoch <lsn>` answers the state as of the last
committed transaction at or before `lsn`. The **oldest readable epoch is the
retained snapshot's**: the LSN of the last checkpoint (`created_lsn`) — an
explicit `checkpoint`, or the automatic one `storage.checkpoint_journal_bytes`
triggers. An epoch before it is refused `NOT_FOUND`, and the message names
the oldest readable epoch; an epoch after the current one is `INVALID_KEY`.
Without a checkpoint, every epoch of the journal is readable.

### Schema

| Command | Does |
|---|---|
| `schema plan <file>` | the dry run: one verdict per planned op; exit 1 when any is rejected. On a terminal every op is worded — what it does, what it uses and where that is, the way out of every refusal, the net effect and the advisories — one card per op where the rows would not fit the terminal's width; through a pipe the compact table |
| `schema plan <file> --explain` | a sentence per op, from the same verdicts: `Op 3 creates the enum … Accepted.` |
| `schema plan <file> --format compact\|verbose` | one of the two outputs whatever the output is |
| `schema apply <file>` | ONE schema txn — atomic: a rejected op applies nothing |
| `schema advise` | the Schema Advisor over the live catalog: advisories with a stable id, a severity, the facts and the fix — a lint, never a gate |
| `schema reconcile <spec> [--apply]` | the spec read as desired state: what is absent is created, what differs is altered where an operation alters it, an edit no operation makes refuses the whole spec, and what the catalog holds beyond the spec is kept and said. `in sync` when there is nothing to compile. With `--apply` the compiled operations commit as one schema txn |
| `schema bundle install <name>` | a shipped bundle, idempotent |
| `schema bundle list` | the shipped bundles and which are installed |
| `schema dump` | the catalog, section by section |

**The way out of a refusal.** A worded plan names why the catalog refused an op and what resolves it: a set that names an undeclared attribute — *declare it on a line above: `attr create notes <type>`*; a rule that orders an attribute with no monotonicity — *declare the attribute with `--monotonicity increasing`*; something already there — *drop the line, or change it with an alter op*; something live still in use — *deprecate, drain, then remove*. A reference into the plan says where that is: `enum `prio` (op 3)`, `attribute `title` (live)`, or *declared by no line above*.

**A spec instead of operations.** `schema apply` runs a list of operations; `schema reconcile` reads the same file as a declaration of what the catalog should hold, and compiles the difference. Two definitions are the same when every field the spec names reads the same: sets compare as sets, a record's fields in their order, and a field the spec does not name keeps the catalog's value (`attr create title string` says nothing of `required`). What the catalog holds beyond the spec — an object the spec does not name, an enum value or a set the spec leaves out — is kept and listed. An edit no operation makes in place (an attribute's type, a set's kind, a node type's parent) refuses the whole spec and names the way out: deprecate, drain, then remove. A spec holds declarations only; `drop`, `remove` and `deprecate` lines are refused at their line and belong to `schema apply`.

```sh
./icelatte-cli schema reconcile examples/schema.txt            # the plan: what would change
./icelatte-cli schema reconcile examples/schema.txt --apply    # one txn — or in sync, nothing committed
```

**Advisories.** The advisor reads the catalog as the accepted ops would leave it, and answers in a fixed order; an advisory never blocks a plan or an apply. In JSON every one is a record with `id`, `severity`, `key`, `reason` and `fix`.

| Id | Severity | Means |
|---|---|---|
| `ADV-ATTR-ORPHAN` | warn | an attribute that no attribute set holds |
| `ADV-ENUM-UNUSED` | info | an enum that no attribute's type names |
| `ADV-SET-UNBOUND` | warn | an attribute set that no node type carries |
| `ADV-RULE-DEAD` | info | a named rule that no transition requires |
| `ADV-PATH-DUPLICATE` | info | two transitions from one state into one other — may be intended |
| `ADV-STATE-DEADEND` | warn | a state that is not final and that nothing leaves |
| `ADV-GUARD-NOT-ARMED` | warn | an engine-only transition with a lag, armed by no deadline: without a guard edge it never fires |

A schema file is **one op per line**, with no control flow. Types in a
file resolve against the catalog **as the file builds it**: a predicate may
name an attribute the line above declared. A file is read from `-` (stdin) or
a path.

The file is the CLI's own format: `schema plan` and `schema apply` compiles it locally
and shows a file's errors before anything is sent. The file itself never crosses a wire.

```text
graph create pm "Project management"
key-type create ordinal dense ordinal
enum create prio low high
record create evidence amount:i64 note:string
attr create title string --required
attr create amount i64 --monotonicity increasing
attr create budget decimal(10,2) --default 0
attr create priority enum:prio
attr create log vector<i64>
set create task_meta scalar title amount budget priority
set create task_table table log
model create task_flow finalizing --initial open open running done@success failed@failure
rule create has_title attr_present(title)
rule create amount_gte_10 attr_cmp(amount,gte,10)
transition add start --model task_flow --from open --to running --require has_title --actor human
transition add complete --model task_flow --from running --to done --actor human
transition add kickoff --model task_flow --from open --to running --deadline 86400000 --on-deadline overdue
transition add overdue --model task_flow --from open --to failed --actor human
node-type create project "Project" --model task_flow --key-type ordinal --set task_meta --set task_table
node-type create task "Task" --model task_flow --key-type ordinal --parent project --set task_meta
node-type create sealed "Sealed" --model task_flow --key-type ordinal --set task_table --lock running=task_table
index create tasks_open by-state --type task
role create writer invoke-action write-attribute
```

Types: `bool i64 f64 string bytes timestamp duration node_ref decimal(<p>,<s>)
enum:<key>`, and `vector<…>` for an attribute. Predicates, in call form: `attr_present(attr)`, `attr_cmp(attr,op,value)` with
`op` one of `eq ne gt gte lt lte`, `cell_count_gte(attr,k)`,
`cell_field_count_gte(attr,field,value,min)`, `latest_cmp(attr,op,value)`,
`epoch_gte(attr,age_us)`, `children_state(success|failure,all|any)`,
`set_member(attr,v…)`, `str_eq(attr,text)`, `str_prefix(attr,text)`.
Effects: `spawn:<type>`, `select_branch`, `cancel_siblings`.


| Operation | Line |
|---|---|
| Graph | `graph create <key> "<title>"` · `graph drop <key>` |
| Key type | `key-type create <key> dense\|sparse ordinal\|temporal` |
| Enum | `enum create <key> <value> …` |
| Record | `record create <key> <field>:<type> …` · `record add-field <record> <field>:<type>` · `record remove-field <record> <field>` |
| Attribute | `attr create <key> <type> [--required] [--default <value>] [--monotonicity increasing\|decreasing]` · `attr deprecate <key>` · `attr remove <key>` · `attr alter-codec <key> <codec>` |
| Set of attributes | `set create <key> scalar <attr> …` · `set create <key> table <attr> …` |
| State model | `model create <key> finalizing\|endless --initial <state> <state> … [<end>@success\|failure …]` |
| State | `state add <model> <state> "<name>"` |
| Transition | `transition add <key> --model <m> --from <state> --to <state> [--require <rule>] … [--actor human\|agent] [--payload <record>] [--lag <ms>] [--deadline <ms> --on-deadline <transition>] [--effect <effect>] …` · `transition alter-timing <transition> [--lag <ms>] [--deadline <ms> --on-deadline <transition>]` |
| Node type | `node-type create <key> "<title>" --model <m> --key-type <k> [--parent <type>] [--set <set>] … [--lock <state>=<set>…]` · `node-type alter <type> --add-set <set>\|--remove-set <set>` · `node-type deprecate <type>` |
| Rule | `rule create <key> <predicate>` · `rule remove <key>` |
| Role | `role create <key> <scope> …` |
| Index | `index create <key> by-state --type <type>` · `index create <key> attr-presence --attr <attr>` · `index create <key> set-presence --set <set>` · `index drop <key>` |

A state lock names the sets that stay **writable** while a node is in the state:
`--lock running=task_table` leaves only `task_table` writable in `running`; a write to
any other set is refused `FORBIDDEN` until the node leaves the state.

Timing and actor rules on a transition:

- `--lag <ms>` is a cooling-off gate: the transition cannot fire until `ms` of journal
  time have elapsed since the node entered `--from`. A bare `--lag` never auto-fires by
  itself.
- `--deadline <ms> --on-deadline <transition>` arms a deadline timer: if the node is
  still in `--from` when `ms` elapse, the engine fires `<transition>` automatically with
  author `timer`.
- Omitting `--actor` declares an engine-only transition, triggered only by a
  `--kind guard` edge or by `--on-deadline`; invoking it directly is refused
  `FORBIDDEN`.

The scopes a
role takes are `read-subtree`, `write-structure`, `write-attribute`, `invoke-action`
and `administer`. Grants are given by the `grant` and `revoke` commands, not by a
schema line.

The plan numbers ITS steps — a `set create` is two (the set, then its
members) — and the commit names the same indices.

### Subjects

| Command | Does |
|---|---|
| `user create <name>` | a new subject; the password is asked for twice |
| `user passwd <name>` | a new verifier — a fresh salt, the same subject |
| `user drop <name> --db <key>` | removes the subject; refused while the named database holds a grant for it |
| `user list` | the subjects |

The password is read from the tty (echo off), or from stdin with
`--password-stdin` (scripts, tests). It is never an argument. `user drop`
needs `--db <key>`: the database whose grants are checked — REVOKE first.
When `auth.verifier_path` comes from configuration, the secrets file must
already exist; a missing file is refused by name on every `user` verb (and
on `icelatte serve`) rather than creating a second file beside a relocated
configuration. Only `icelatte init` or `user create --secrets <file>`
creates a new secrets file.

**A subject's name is a key**: lowercase letters, digits
and `_`, starting with a letter, up to 64 characters — the grammar of every
key in a schema, applied to one more kind of name. It holds
for every subject: the `user` verbs, the author `--subject` names, the
`--subject` of a grant, and the subject an identity map's entry resolves
to. Another name is a usage error (exit 2) before any file is touched; a
secrets file or an identity map that holds one is refused by name; a grant
to one is refused `INVALID_KEY`.

The secrets file is TOML, mode 0600, replaced atomically:

```toml
[subjects.alice]
scram_sha_256 = "SCRAM-SHA-256$4096:<salt>$<StoredKey>:<ServerKey>"
```

— the verifier string PostgreSQL and libpq exchange. A file readable by group
or other is refused. Every change is one audit event
(`security.subject_created`, `security.subject_password_changed`,
`security.subject_dropped`) naming the subject and the file — never a
verifier.

### Scripts

`script <file>` opens the database ONCE and runs one command per line — the
single-session batch form, in both embedded and client modes. `#` starts a
comment. No control flow: no variables, loops or conditionals. A file is
tokenized whole before line 1 runs, so a syntax error anywhere refuses the file
without partial writes. `script -` reads from standard input **as lines
arrive**: each line executes and flushes its output before the next line is
read, so a piped producer sees replies before closing stdin and a failing line
stops immediately without waiting for EOF. A line that fails stops the script,
names the file and the line, rolls back any open explicit transaction, and the
exit status is the command's; what committed before it stands and its output
has already been printed.

Script-only commands: `txn begin | txn commit | txn rollback` (one process is one session; a failing command inside the txn aborts it,
nothing applied) and `cursor open | fetch | close`.

### Interactive shell

`icelatte-cli [GLOBAL] shell` opens ONE session — over `--connect` /
`ICELATTE_URL` (client mode) or `--dir` / `--db` (embedded mode) — and holds
it open until `.quit`, `.exit`, or EOF (Ctrl-D). On a terminal the line is
edited — the arrows, Home and End, Backspace and Delete, Ctrl-W / Ctrl-U /
Ctrl-K, Ctrl-A / Ctrl-E, Ctrl-L, Ctrl-C, Ctrl-D — with a history kept across
sessions in `$XDG_STATE_HOME/icelatte/shell_history` (`~/.local/state/icelatte/shell_history`
by default) and Tab completion for the verbs, the dot-commands and the keys of
the live catalog; a line ending in a backslash continues on the next line under
`…> `. The prompt goes to stderr: `icelatte(<db>)> `, `icelatte(<db>) (txn)> `
while an explicit transaction is open, `icelatte(<db>) (aborted)> ` while a
failed one waits for `txn rollback` or `txn commit`. A watch event pushed
while a line is being typed prints above the line. No external line-editing
dependency is taken. When stdin is piped, nothing of this is written: no
prompts, no editing, and stdout carries pure text or JSON Lines.

- **Presentation:** on a terminal a table names its columns in bold over a
  rule; `--no-color` or `NO_COLOR` keeps the output plain there too.
- **Dot-commands:** `.help` lists every shell command and session verb;
  `.format [text|json]` shows or switches output format live;
  `.timing on|off` shows `Time: …` after each command (on a terminal);
  `.headers on|off` shows or hides the column names of the tables;
  `.theme [plain|color]` shows or switches the terminal theme, and answers
  by name when colour is off (`NO_COLOR`, `--no-color`, or stdout not a
  terminal); `.watches` lists
  active live watch subscriptions; `.quit` / `.exit` closes the session cleanly.
- **Live watches (`watch sub | unsub | list`):** `watch sub [--since <lsn>]
  [--kinds state,attr,struct,action,enabled,timer] [--subtree <address>]` subscribes
  and stays open. In client mode, the shell polls the socket while idle,
  printing server-pushed `EVENT` frames as they arrive (`[watch <id>] lsn=...`
  in text, `{"event":"watch",...}` in JSON), auto-renewing flow-control credit
  on `WATCH_PAUSED` notices, and answering server keepalive `PING`s. In
  embedded mode, live subscriptions emit events produced by the shell's own
  writes immediately after each command. `watch unsub <id>` stops delivery.
- **Transactions and cursors:** `txn begin | commit | rollback` span arbitrary
  lines, and `cursor open | fetch | close` pages results page by page (printing
  `(end of cursor)` in text mode when a cursor is exhausted).
- **Error resilience:** syntax errors, usage errors, and server/kernel refusals
  print on stderr and return to the prompt without ending the session. A lost
  server connection prints the error on stderr and exits 3.

## Values

A value is parsed against the attribute's **declared type**, so `42` is an
i64, a decimal or a timestamp only once the attribute is known:

| Type | Literal |
|---|---|
| bool | `true` · `false` |
| i64 | decimal |
| f64 | float syntax |
| decimal(p, s) | `12.34` — at most `s` fractional digits |
| string | the word as written; `"…"` when it has spaces (the five escapes `\"` `\\` `\n` `\t` `\r`) |
| bytes | `0x` + hex |
| timestamp | RFC 3339 (`2026-12-24T00:00:00Z`, `…+01:00`) → microseconds |
| duration | `1h30m` · `300ms` · `5s`; a bare integer is µs |
| node_ref | `node:<reference>` |
| enum | the VALUE key, through the attribute's `EnumType` |
| record | `{ f0 = 1, f1 = "x" }` — a TOML inline table; omitted fields are absent; quote the whole word when it has spaces |

## Output

Aligned text for humans; `--format json` for machines. Both carry the same
fields; JSON keys are sorted. Data goes to stdout, diagnostics to stderr.

```sh
icelatte-cli --dir /data/icelatte database list
```

```text
key  database_id  path  present
ops  2            ops   true
pm   1            pm    true
```

```sh
icelatte-cli --dir /data/icelatte --format json database list
```

```text
{"database_id":2,"key":"ops","path":"ops","present":true}
{"database_id":1,"key":"pm","path":"pm","present":true}
```

A snapshot is three sections (`nodes:`, `edges:`, `scalars:`) with a `kind`
per line in JSON — `node`, `edge`, and for a cell `scalar` or `vector` (the
row of a vector's first cell, or of a vector with none at `k = 0`; above).
A key-aligned row carries each present cell as
`value@lsn` (text) or `{"lsn","value"}` (JSON); an absent cell is empty
(text) or `null` (JSON). A cell's text is the literal that parses back to it.

## Exit status

| Code | Meaning |
|---|---|
| 0 | ok |
| 1 | refused — `CODE: hint — detail` on stderr, a name of the error registry, named once; a plan with rejections; a failed `verify` |
| 2 | usage — the command line, a key, a value, or the host config does not parse |
| 3 | I/O or internal |

## The textual grammar

One grammar for a command line and for a script line: words separated by
whitespace; `"…"` with the escapes `\"` `\\` `\n` `\t` `\r`; `'…'` literal;
`#` starts a comment where a word would start; `--` ends the flags.

Flags: `--name value`, `--name=value`, a switch `--name`. A flag the command
does not define is an error that names it and lists what the command takes;
nothing is silently ignored. A flag's value never starts with `--`. A
repeatable flag (`--require`, `--actor`, `--effect`, `--set`, `--lock`,
`--where`) may be given many times.

## The embedded mode trusts the operating-system user

The tool works on the database's files directly, with the rights of the user
running it — as any program does that opens a file this user owns. **It asks
for no password and checks no grant**: what the operating system lets that
user do to the directory, the tool does.

- `--subject <name>` only names the author recorded in `ACTION` records — a
  label on the record, not a login. A write `--subject bob` needs no
  credentials; nothing is authenticated, and nothing is authorized.
- `user create`, `user passwd`, `user drop` define **subjects of the server**,
  and `grant` / `revoke` the **rights of a network session**:
  both act on the sessions of `icelatte serve`, where every connection is
  authenticated by the policy table and every command is checked against the
  subject's grants. Here they are bookkeeping: the tool runs
  as the trusted library-mode host and is never checked
  itself; the grants it writes bind wire sessions.
- Access to the data is the directory's: give the directory to the users who
  may read or change the database, and to nobody else.

## One process, one writer

Every CLI command opens the database as its writer. A database served by a
Host process, or held open by another CLI, is refused by name — never read
through, never written twice.

## Starting a Host: `icelatte init`

```text
icelatte init [--system | --user | --dir <dir>] [--profile <name>] [--database <key>] [--subject <name>] [--tcp <ip:port>] [--password-stdin]
```

One command writes everything a Host needs to start,
in the layout it is installed in:

| Form | Configuration | Data | The socket |
|---|---|---|---|
| `icelatte init` (the system layout) | `/etc/icelatte/` | `/var/lib/icelatte/` | `/run/icelatte/icelatte.sock` |
| `icelatte init --user` | `~/.config/icelatte/` | `~/.local/share/icelatte/` | `$XDG_RUNTIME_DIR/icelatte/icelatte.sock` |
| `icelatte init --dir <dir>` (portable) | `<dir>/` | `<dir>/` | the user's runtime directory, named after `<dir>` |

Each directory `init` writes into is absent or **empty** — anything else there
is refused by name and touched by nothing. The system layout is not run as
root: an administrator makes its directories and gives the data one to the
service user, which runs `init` (as `initdb` is run as `postgres`); when a
directory cannot be made, or is another user's, `init` says so with the
commands:

```text
sudo useradd --system --home-dir /var/lib/icelatte --shell /usr/sbin/nologin icelatte
sudo mkdir -p /etc/icelatte /var/lib/icelatte /run/icelatte
sudo chown icelatte:icelatte /etc/icelatte /var/lib/icelatte /run/icelatte
sudo -u icelatte icelatte init
```

What it writes, and what it is:

| What | Where | Says |
|---|---|---|
| the host config | the configuration directory: `config.toml` | the `--profile` (default `dev`) as a file: every key; `[host] data_dir` names the data directory (`.` in the portable layout) |
| the policy table, the identity map | beside `config.toml` | named relatively in the configuration |
| the registry, the first database | the data directory: `databases.toml`, `<key>/` | `--database`, default `demo` |
| the first grant | in that database | the role `owner` — every scope — granted to `--subject` (default `admin`) |
| the secrets file | the data directory: `secrets.toml`, 0600 | the first subject's SCRAM verifier |
| a certificate, with `--tcp` | the data directory: `tls/` | self-signed, for development |

The data directory is created at 0700 and owned by the user that runs `init`;
the configuration directory at 0755 — it holds no secret. Each directory `init`
writes into must be absent or empty: keep examples, schema files, and scripts
outside the Host data directory (for example under
`~/.local/share/doc/icelatte/examples/`). The password is one
line of stdin with `--password-stdin`, or typed twice on the tty (`password:`,
`again:`); it is never an argument and never empty. The output lists what was
written and says how to start and how to connect — the run of this build:

```sh
sudo -u icelatte icelatte init --password-stdin < password-file
```

```text
config        /etc/icelatte/config.toml
profile       dev   as config.toml, every key in the file
data          /var/lib/icelatte
database      demo   id 1
subject       admin   the role `owner`: every scope, on `demo`
socket        /run/icelatte/icelatte.sock
```

```text
to start:   icelatte serve
to connect: database `demo` as `admin`, by scram_sha_256 with its password, on the socket above
a second subject: icelatte-cli user create <name>
starter schemas:  icelatte-cli --db demo schema bundle list
```

For a portable Host the last four lines name `--dir <dir>`:

```text
to start:   icelatte serve --dir /work/scratch
to connect: database `demo` as `admin`, by scram_sha_256 with its password, on the socket above
a second subject: icelatte-cli --dir /work/scratch user create <name>
starter schemas:  icelatte-cli --dir /work/scratch --db demo schema bundle list
```

- `--config-dir <dir>`, `--data-dir <dir>` and `--socket <path>` move a root
  of the system or user layout (the data on another volume, the socket
  elsewhere); they are refused with `--dir`. `--tcp <ip:port>` asks for a TCP
  listener with STARTTLS: **no port is invented**, and the address is one to
  listen on — `0.0.0.0` and `::` are refused, as multicast and broadcast are.
  The certificate is self-signed, for development: a client trusts the file or
  asks for `tls = require`; a Host on a network brings its own certificate
  (`auth.tls_cert_file`, `auth.tls_key_file`). Without `XDG_RUNTIME_DIR` the
  socket of a user's or portable Host goes to a replacement directory private
  to the user, and the output says so.
- The first subject owns the first database: a session of that subject may
  change the schema and grant roles there. Every later subject starts with no
  right at all (`grant` gives them).
- Nothing is written — no directory is even made — before everything is
  checked (the names by their grammar, the profile, the address, the password,
  then the directories); a failure after that removes what was written, from
  both directories, and nothing else.
- The admin listener (below) is never generated: its subjects and its
  certificate are the operator's.

## The Host process: `icelatte serve`

```text
icelatte serve [--dir <dir>] [--profile <name> | --config <file.toml>] [--database <key>]…
```

The Host binary (not the CLI) serves a Host over the wire: it takes a configuration by the search order (a
flag, `ICELATTE_CONFIG`, `/etc/icelatte/config.toml`, the user's
`config.toml`; with `--dir <dir>`, the one beside the data when it is there),
finds the data directory through it (`host.data_dir`; `--dir` overrides it and
the log says so), opens every registered database that is present on its own
kernel thread, and serves them on the config's UDS socket — and TCP address,
when `network.listen_tcp` is set. One clock loop per database advances journal
time on `engine.timer_wheel_tick_ms`; SIGINT or SIGTERM stops
it cleanly: every kernel closed, the socket and the pid file removed. The CLI
refuses a database a served Host holds (above). **It does not run as root.**

- The log's `host.config` line names the configuration's source, the data
  directory and whether it came from `host.data_dir` or `--dir`.
- A database created **over the wire** while the Host runs is served at
  once, on a kernel thread and a clock loop of its own. A database created
  or imported with the embedded `database create` / `database import`
  reports `served: "when the Host next starts"` (in text and JSON); if a
  client connects to a registered database the running Host does not serve,
  the Host answers `NOT_FOUND` naming it (`registered, not served; restart
  the Host to serve it` — or `its directory is missing` when absent) and
  logs `host.database_unserved`.
- The data directory must already be a Host's — `icelatte init`, or
  `icelatte-cli --dir <dir> database create <key>`: a directory with files and
  no registry is refused, never adopted. The auth files are
  `auth.policy_table_path`, `auth.verifier_path`, `auth.identity_map_path`,
  by the one rule for relative paths: relative to the
  directory of the configuration file.
- The socket (`network.listen_uds`) and the pid file beside it are runtime
  files: the socket's directory is created when missing, and the socket is
  refused inside the data directory or directly in `/tmp` or `/var/tmp`.
- The admin plane: `network.listen_admin` is the admin
  listener's `ip:port` — empty (every profile) means none. It is TLS at origin
  with a client certificate **mandatory**, over the data plane's own
  `auth.tls_*` files (all three are required: a missing one names its key),
  and admits a subject only by a policy rule on listener `admin`
  (`database = "any"`, `method = "client_cert"`, its `scope` bound), on
  `resources.admin_threads` runtime threads. It serves gRPC — `Health`,
  `Metrics`, `SchemaAdmin` (`PlanSchemaTxn`, `ReloadPolicyTable`,
  `ListSubjects`), `Storage` (`TriggerCompaction`) — and `GET /metrics` for
  a scraper, under the same mTLS. A dry run needs the catalog's grant of
  `administer` too (make it with the CLI, as for any subject); the two
  control actions need it in the admin rule's bound. A wire client on it, or HTTP/2 on a data-plane
  listener, is refused `WRONG_PLANE`.
- TLS at origin: `auth.tls_cert_file` and `auth.tls_key_file`
  name the listener's certificate and key, PEM, together; `auth.tls_ca_file`
  the CAs whose client certificates are verified (a policy rule under
  `verify_ca` or `verify_full` requires it, or the Host does not start).
  Relative paths resolve under the Host directory; empty means no TLS. The
  TCP listener then grants `STARTTLS` after PARAMS.
- `network.proxy_protocol = true` when a PROXY v2 sender sits in front of
  the TCP listener: the header is the connection's first bytes and the
  address it names is the connection's source.
- `network.cursor_window_rows` / `network.cursor_window_bytes` bound a
  cursor's page; a `CURSOR_OPEN` may name a smaller window, and a fetch's
  budget is never above it. `network.max_frame_bytes`
  bounds a snapshot: a larger one is `LIMIT_EXCEEDED`, named with the way
  out (scope it by graph or subtree).
- A profile whose `network.session_target` is above the threads ceiling
  (4 096) is refused at start by name: it needs a session
  runtime this build does not have.
- `--database <key>` serves that database only (repeatable).

## The Host as a service: `icelatte service`

```text
icelatte service — the Host as a systemd service, one per layout

  icelatte service install (--user | --system) [--tcp <addr>] [--database <key>]
                             [--subject <name>] [--profile <name>] [--password-stdin] [--dry-run]
      what a Host needs (when the layout holds none yet), the unit, enabled and started,
      then the connection string. The password of the first subject is typed twice on the
      terminal, or is one line of stdin with --password-stdin (as `icelatte init` takes it).
  icelatte service status (--user | --system)
      the unit, the Host, the listener
  icelatte service print-connection (--user | --system)
      the connection string, as a URL and as an export
  icelatte service uninstall (--user | --system)
      stop and remove the unit; the configuration and the data stay

  --user    a service of this user: systemctl --user, the XDG layout
  --system  the system's: the service user `icelatte`, /etc/icelatte, /var/lib/icelatte,
            /run/icelatte — run as root; init and serve still never run as root
  --tcp     also listen on TCP + STARTTLS at this address (a development certificate is
            generated; bring your own with auth.tls_cert_file). No port is defaulted
```

The Host binary (not the CLI) installs a Host's layout as a systemd service
— a user's own, under `systemctl --user`, or the system's, run as the
service user `icelatte` — and then answers for it. One service per layout:
`--user` and `--system` are alternatives, named once.

- `install` makes what `icelatte init` makes when the layout holds no Host
  yet (`--tcp`, `--database`, `--subject` and `--profile` mean what they mean
  at `init`), writes the unit, enables and starts it, waits for the listener
  and prints the connection string with the commands that keep the service.
  A layout that holds a Host already is served as it is. The password of the
  first subject is taken as `init` takes it: typed twice on the terminal, or
  one line of standard input with `--password-stdin` — never an argument,
  never generated, never printed. `--dry-run` prints every step, what it
  would print, and the unit; it writes nothing, asks for no password and
  needs no service manager.
- The unit runs `icelatte serve` with the layout's configuration named by
  `ICELATTE_CONFIG`, restarts the Host when it fails, logs to the journal,
  and is hardened (`NoNewPrivileges`, `ProtectSystem=strict`, a private
  `/tmp`); it writes its data directory and the directory of its socket,
  and nothing else — the configuration is read to it, never written by it.
- `--system` is root's, to install and to take back: any other user is
  refused by its uid. Root never runs the Host: the service user is created
  when the system lacks it, the three directories are made that user's, and
  `init` runs as that user.
- `status` names the unit and whether the service manager enabled and
  started it, then the Host — its data directory, its databases, whether the
  socket and the TCP listener answer, the connection string. A data
  directory the running user cannot read (the system layout's is the service
  user's alone) is said to be so, not taken for empty.
- `print-connection` prints the connection string of the layout's Host — as
  a URL, and as `export ICELATTE_URL=…` when the Host listens on TCP. The
  URL names the first database and the first subject by name; over TCP with
  the certificate `init` wrote, it asks for `tls=verify_full` against that
  file.
- `uninstall` stops the service and removes the unit. The configuration and
  the data stay, and their paths are said: removing them is removing them by
  hand.
- Refused, before anything is written, each with what to do instead: no verb
  or no mode; both modes; a flag where it does not belong; an installed unit
  in the layout already; a Host answering on the layout's socket (served by
  hand — stop it first); `--user` where no systemd user manager answers;
  `--system` by any user but root.
- The report goes to stdout, a refusal to stderr with `service: ` before it
  and the usage after a malformed command line. `--help` ends 0; every
  refusal and every failure ends 1.
