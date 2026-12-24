---
title: The command line and the shell
description: The two modes of icelatte-cli — a network client and an embedded tool — and its three ways to run a command: one, a script, a shell.
slug: guides/cli-and-shell
category: guides
---

# The command line and the shell

`icelatte-cli` is one tool with two modes and three ways to run a command. Every data command answers the same text — or the same JSON — in both modes and in all three.

## Two modes

| Mode | How it is asked | What it does |
|---|---|---|
| **Client** | `--connect "<string>"`, or the variable `ICELATTE_URL` | Connects to a running `icelatte serve` and runs every command over the network. Authenticated, and checked against the subject's grants. |
| **Embedded** | `--dir <data>` (or `--host`), or a profile or a configuration file, with `--db <key>` | Works on a database's files directly. No password, no grant check: it does what the operating-system user may do to the directory. |

Global flags come **before** the command.

| Flag | Meaning |
|---|---|
| `--connect "<string>"` or `ICELATTE_URL` | The client mode. The string's form is in [Connection string](../reference/connection-string.md). |
| `--password-file <file>` or `ICELATTE_PASSWORD_FILE` | The client mode's password. `ICELATTE_PASSWORD` also serves; otherwise the tool asks. |
| `--dir <dir>` · `--profile <name>` · `--config <file>` | The embedded mode's data directory, profile or configuration file. |
| `--db <key>` | The database an embedded command acts on. |
| `--subject <name>` | The author recorded with an action — a label, not a login. |
| `--format text\|json` | Aligned text for people, or JSON Lines for programs. |

A password is never taken from the command line: a connection string that carries one is refused with exit status 2.

**What each mode may do.** Reading, writing, transitions, cursors, watches, schema files and the operator verbs work in both. The database lifecycle (`create database`, `list databases`, `status of database`, `drop database`) works over a connection too. A few sentences are the embedded mode's alone, because they act on the Host's files rather than on a session: `verify`, `create user`, `set password for user`, `drop user`, `list users`, `export audit`, `verify audit`, and `export database`, `import database`, `rebuild database`.

**One process, one writer.** Every embedded command opens the database as its writer. A database that a Host serves, or that another command holds, is refused by name — never read through, never written twice.

## A command is a sentence

A command is a verb and its slots:

```sh
icelatte-cli create node first of type project in graph pm set title 'First project'
```

Every slot is introduced by a word — `of type`, `in graph`, `under`, `with alias`, `set` — so that none is known by where it stands, and a slot added later breaks nothing. A slot that may be absent is omitted whole: there is one way to write a line. The order is fixed, as the order of a sentence is, and `set` comes last.

- **A value is one token.** A number or a boolean is bare; a string is written in single quotes — `'Fix the tap'`, with `''` a quote inside; an enum or a record is written by the literal grammar of its type, a record in single quotes — `'{ score = 5 }'`; a node is written by its address, or `none`.
- **The comma is the one separator** between the items of a list, inside parentheses where a list is nested: `showing cpu, mem_mib`, `for keys ( 0, 1, 2 ) values ( 20.1, 20.2, 20.9 )`.
- **An attribute list is pairs to the end of the line** — `set title 'Fix the tap', amount 12` — so an attribute's key may be any word the grammar also uses to introduce a slot: `set set 1` sets the attribute `set` to `1`.
- **The introducers are reserved for the grammar**, and [the list is published](../reference/cli.md#the-reserved-words). A node's name and an alias may be none of them; every other key may.

A line that misses a value, carries an unknown word or repeats a slot is a usage error (exit status 2) that names the slot:

```text
icelatte-cli: `of type <type>` needs a value — the sentence is: create node <name> of type <type> [under <address>] [in graph <graph>] [with alias <alias>] [with reference <uuid>] [set <assignment> {, <assignment>}]
```

**A node's address.** A node is named by its *reference* — a UUID in the layout of version 4, drawn by the kernel at the creation and printed by it, or given to it `with reference` — or reached again by `@<alias>`, by an absolute path (`/pm/projects/alpha`), or by a relative one read against the session context's base: `.` is the base, `..` its parent, a bare name a child of the base. In a script and in the shell `context` reads and sets the base; a one-shot command begins with the context empty, and under the database's root a relative path begins with a graph's key.

**Help and completion come from the grammar.** `help <command>` — and `<command> --help` — prints the sentence with its slots, an address, a value and one example. In the shell, Tab completes a verb, then its introducers, then a value by its slot: a graph's, a node type's, an attribute's, a set's, a state's, a role's, a transition's or a key type's key out of the catalog.

## One command, one process

```sh
icelatte-cli create node first of type project in graph pm set title 'First project'
icelatte-cli --format json read node /pm/first
```

Each invocation is one process that connects, runs, prints and exits. Its exit status is the command's: `0` when it answered, `1` when it was refused, `2` for a usage error, `3` when the connection or the kernel failed.

## Scripts

A script runs many commands in one session, one command per line, with `#` for comments and no control flow — no variables, loops or conditionals.

```sh
icelatte-cli script tour.txt
```

A file is read whole before its first line runs: a syntax error anywhere refuses the file, and nothing partial is written. A line that fails stops the script at that line, rolls back an open transaction, and leaves the exit status of the failed command; what committed before it stands, and its output has already been printed.

**Streaming.** `script -` reads standard input *as lines arrive*: each line runs and its output is flushed before the next line is read. A producer — another program, a log tailer — sees every reply before it closes its input:

```sh
printf 'begin txn\ncreate node atomic of type project in graph pm set title "Atomic"\ncommit txn\n' \
  | icelatte-cli --format json script -
```

**Transactions.** `begin txn`, `commit txn` and `rollback txn` are script and shell sentences. The commands between a `begin txn` and its `commit txn` are one transaction: either all of them commit, or none does. A command that fails inside a transaction ends it, and nothing further runs until a `rollback txn` — or a `commit txn`, which answers that nothing was committed.

## The shell

`icelatte-cli shell` holds one session open until `exit` or the end of input. On a terminal it prints a prompt, `icelatte(<db>)> `, and names the transaction in it: `icelatte(<db>) (txn)> ` while one is open, `icelatte(<db>) (aborted)> ` while a failed one waits for `rollback txn` or `commit txn`. The commands of the session are words:

| Command | Does |
|---|---|
| `help` | Lists the commands of the session; `help <command>` prints one sentence of the grammar — its slots, an address, a value and an example — the same lines `<command> --help` prints, in the shell, in a script and at the Host's prompt |
| `exit`, `quit` | Closes the session |
| `format [text\|json]` | Shows, or switches, the output format |
| `timing on\|off` | Shows `Time: …` after each command, on a terminal |
| `headers on\|off` | Shows, or hides, the column names of the tables |
| `theme [plain\|color]` | Shows, or switches, how a terminal presents a table: the column names in bold over a rule |
| `watches` | Lists the active live watches |

The same commands are spelled with a leading dot — `.help`, `.format`, `.timing`, `.headers`, `.theme`, `.watches`, `.quit`, `.exit` — for a hand used to other database shells. Every refusal inside the session names the way out in the session's own words: an unknown command names the nearest one, a word that begins with a dash is said to be a flag of the one-shot tool, and a command that works on the Host's files says where to run it.

| Dot-command | Does |
|---|---|
**On a terminal the line is edited.** The arrows, Home and End move; Backspace and Delete edit; Ctrl-W deletes the word before the cursor, Ctrl-U the line before it, Ctrl-K the rest of it; Ctrl-A and Ctrl-E go to the start and the end; Ctrl-L clears the screen; Ctrl-C drops the line and starts one; Ctrl-D on an empty line leaves. Up and Down (Ctrl-P and Ctrl-N) walk the history, which is kept from one session to the next in `$XDG_STATE_HOME/icelatte/shell_history` (`~/.local/state/icelatte/shell_history` by default) — one line per command, a command that repeats the one before it not kept twice. Tab completes a verb, the dot-commands, then the introducers a sentence may take and, by the slot being written, the keys of the database's catalog — graphs, node types, attributes, sets, states, roles, transitions, key types — and the kinds of a `watch`; where several match, the part they share is completed and the matches are listed above the line. A line that ends in a backslash (outside a quote) continues on the next line, under `…> `. A watch event that arrives while a line is being typed prints above the line, and the line is still there to finish.

Through a pipe nothing of this is written: no prompt, no editing, and stdout carries the text or the JSON Lines alone, as before. On a terminal a table names its columns in bold over a rule; `--no-color`, or `NO_COLOR` in the environment, keeps every output plain there too, and `.theme color` then answers that colour is off.

Three things need the session a shell holds:

**A live watch.** `watch [since <lsn>] [kinds <kind> {, …}] [under <address>]` subscribes to events. While the shell is idle it keeps reading the connection, so events committed by *other* sessions print as they happen; `end watch <watch_id>` stops it, `list watches` shows the subscriptions. The kinds are `state`, `attr`, `struct`, `action`, `enabled` and `timer`.

**A transaction across lines.** `begin txn` on one line, commands on the next lines, `rollback txn` or `commit txn` when ready. A refused command prints its error and returns to the prompt: the shell stays open.

**A cursor paged by hand.** `open cursor …` prints a cursor id; `fetch cursor <cursor_id> [rows <n>] [bytes <n>]` returns one page, `(end of cursor)` when nothing is left; `close cursor <cursor_id>` releases it.

A lost connection ends the shell with exit status 3.

## Cursors

A one-shot cursor opens, drains and closes in one command:

```sh
icelatte-cli cursor of column title                           # one attribute's cells
icelatte-cli cursor of key type ordinal showing cpu, mem_mib  # several, aligned on the key
icelatte-cli cursor of column cpu with kernel latest          # the last cell of every node
icelatte-cli cursor of column cpu with kernel top 10 greatest # the ten greatest cells of every node
icelatte-cli cursor of column cpu with kernel aggregate avg   # one value per node
```

Every cursor is one ascending sequence of `(node, key)`. A column cursor narrows its rows with one selector — `of type <type>`, `in state <state>` (with `of type`), `under <address>`, `in graph <graph>`, `with attr <attr>`, `in set <set>` — or none for every node; with a key range, `from <k> [to <k>]`; with a value range, `on value from <v>` and `on value to <v>` together; and `limit <n>` caps the rows. A key-aligned cursor reads one node (`of <address>`) or a subtree (`under <address>`), shows the attributes `showing <attr> {, <attr>}` names, and filters a column with `where <attr> from <min> to <max> {, …}`. The kernels are `latest`, `top <n> greatest`, `top <n> least` and `aggregate <sum|avg|min|max|count|first|latest>`.

## Output and values

Data goes to standard output, diagnostics to standard error. A value is parsed against its attribute's declared type — `true`, `42`, `1.5`, `12.34`, text as written, `0x…` bytes, an RFC 3339 timestamp, `1h30m`, `node:<reference>`, an enum value, or `{ f0 = 1, f1 = "x" }` for a record — so the same word means what its attribute says.

**On a terminal, an answer is laid out for the terminal's width** — `COLUMNS` when it is set, else the terminal's own size. A table wider than the terminal is wrapped column by column, its headers never broken; one whose headers do not fit becomes one block per record. `plan schema` is one card per operation: what it does, its verdict, what it uses and the way out of a refusal. A refusal prints what is wrong on the first line and the detail on the next. A node's reference is shown with its path and its alias beside it where they exist — `@backlog /pm/projects/alpha <reference>` — in every answer that shows one; the tool reads them itself, and a command asked for nothing of them. The shell reads the width again before each answer, and draws the line being edited again when the terminal is resized. In a pipe, in a file and in JSON nothing is ever wrapped or rearranged: those answers are what a script reads, and they do not change.

The complete grammar and every command with its slots is in [Command line](../reference/cli.md); what a refusal prints and when is in [Error codes](../reference/error-codes.md).
