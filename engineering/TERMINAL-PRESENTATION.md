# The terminal presentation — the design the tool's output follows

> **Status:** In force (2026-12-21, `T-430.14`). Written from
> `engineering/research/terminal-presentation-survey.md` at the human gate of the third
> external audit (H1), whose recommendation was that the fix be a designed presentation
> layer, researched before it is coded. Amended the same day at the owner's discussion:
> the resize signal is handled (W3), a long description is several lines by design (R13),
> and the commands of a session are words (§6, R14) — the last proposed for the owner's
> word. Built by `T-430.14` (2026-12-21); the resize signal (W3) is `T-430.14.1`. It governs
> what `icelatte-cli` prints for a person at a terminal; the streams a program reads are
> named here only to say that they do not change.

## 0. What the shell is

The shell of `icelatte-cli` is the native tool at the Host: simple, basic in its
interface, for reading and writing a database and for recovering one. A fully featured
terminal interface is an external solution that connects by the connection string, from
another machine as well as on the Host. So the shell takes no feature of a full
interface — no panes, no pickers, no live screens — and what it prints follows this
design because a person reads it, not because it is rich.

## 1. The seam

The tool answers three readers from one content — records, narrations, refusals:

| The reader | The stream | What it is held to |
|---|---|---|
| A program | JSON Lines | Byte-stable: one object per line; no width, no theme, no order but the content's |
| A script, a pipe, a file | The compact table: one line per record, a header when the command prints one | Byte-stable; never wrapped, never coloured |
| A person at a terminal | The terminal layout | Computed from the content for each answer; may change freely |

**Content is not layout.** Nothing a command decides depends on the width or the theme.
The terminal layout is a function of the content and the width, run when the answer is
written; it is never stored and is never a second source of what happened.

## 2. The width

- **W1.** The width is `COLUMNS` when it is set to a positive whole number; else the size
  of the terminal on the standard output, when that stream is a terminal; else none.
- **W2.** None means never wrap: the compact table's lines, a refusal on one line.
- **W3.** A session reads the width before each answer, and again when the terminal is
  resized — the session handles the signal of a resize (`SIGWINCH`): the line editor draws
  again at the new width at once, and the next answer is laid out for it. An answer being
  written when the resize comes is not re-flowed: an answer is computed as a whole.
  Nothing is written from the handler; it only marks the width as stale.

## 3. A record list: three layouts, chosen by fit

A record list is what `Out::table` prints today: rows of one shape — a status, the rows of
a cursor, a history, the table of configuration keys.

- **L1 — aligned**, when the table's natural width (every column at its widest cell) is at
  most the width, or when there is no width. One line per row; the header in bold over a
  rule on a terminal. This is the layout as it stands.
- **L2 — wrapped**, when the headers fit and a cell does not. Every column is at least as
  wide as its header; the room left is shared among the columns in proportion to their
  natural widths, and a column that fits in its share is not wrapped. A cell is broken at
  a space; a word longer than its column is broken at the column's edge. A continuation
  line begins two columns inside the cell it continues, so that a row's first line begins
  at the first column and no continuation does. The rule under the header spans the
  columns as they are laid out.
- **L3 — cards**, when the headers do not fit. One block per record: its first column in
  bold on the first line; then one line per other column, `name  value`, the names padded
  to the widest and the value wrapped under itself; one blank line between records. A list
  of one column is a list of lines.
- **An empty list** on a terminal prints its header and its rule, then `no rows` in the
  dim ink; a pipe prints nothing, as now.

## 4. The card

A card is the shape of whatever has a verdict: an operation of a plan, an advisory, a
refusal that has a way out, the help of one verb. It has four parts and no more:

| The part | What it holds |
|---|---|
| The artifact | What the item is about — one sentence, on the first line |
| The status | The verdict, in one word: `accepted`, `refused`, `advisory` |
| The description | What it uses and where that is; what it contains |
| The suggestion | The way out, when there is one |

```text
 1   create the graph `pm` — "Project management"                         accepted
 5   create the scalar set `task_meta` of `title`, `amount`                accepted
     uses: attribute `title` (op 3), attribute `amount` (op 4)
 6   create the finalizing model `task_flow` of `open`, `running`,
     `done@success`, `failed@failure`, starting at `open`
     accepted
 3   create the attribute `title` (string)
     refused — the catalog holds `title` already
     → drop it from the file, or `alter` it
net effect: +1 graph, +1 attribute, +1 attribute set, +1 state model — 3 of 4 op(s)
            accepted
```

- The first line begins at the first column with the ordinal or the mark, two spaces, the
  artifact. The status stands at the end of the first line when it fits after the
  artifact; else on its own line at the artifact's column.
- **A long description is several lines by design, before any wrapping**: one fact to a
  line — each thing an operation uses on its own line, a long content on lines of its
  own beneath what it belongs to. Wrapping (§3, §7) is for a single line that is still
  too long for the width; it is not the way a description is made readable.
- A description line (`uses: …`) and a continuation of the artifact begin at the
  artifact's column; a continuation of a description line begins two columns further in.
- The suggestion begins with `→` at the artifact's column.
- A card that fits on one line is a row. Nothing separates cards: a line at the first
  column begins one.
- The status is printed as a word always. On a terminal the theme colours the word —
  `accepted` in the secondary ink, `refused` in the refusal ink, `advisory` in the guard
  ink — and the word stands when colour does not.

## 5. A refusal

A refusal is one sentence of what is wrong, then its detail, then the way out. On a pipe
and in a file it is one line, as now. On a terminal with a width:

```text
icelatte-cli: FORBIDDEN: subject `bob` may not `write_attribute`: node 1
  — no grant covering node 1 with `write_attribute`
```

The first line is the program, the code and what is wrong; the detail follows on a line
of its own, introduced by the separator the one line uses today (` — `), indented two
columns and wrapped under itself. **The words do not change; where the line breaks does.**

## 6. Help

- `-h`, `--help` and `help` are one request, wherever they stand — before the verb or
  after it — and in a session as well as at the host's prompt.
- The help of one verb is a card: the usage line; the flags in two aligned columns, a
  name and a sentence wrapped under the sentence; then examples.
- **In the shell, the commands of the session are words, and no flag carries a dash.**
  `help` prints the help of the session; `help <verb>` the help of one verb; `format
  json`, `timing on`, `headers off`, `theme plain`, `watches` and `quit` are the session's
  own commands; `exit` and `quit` both leave. A dash is the convention of the host's
  command line, where another program — the shell that launched the tool — parses the
  line; inside the tool's own session the tool defines the grammar, and plain words are
  the simpler one. The dotted forms (`.help`, `.format`, …) stay as aliases, so that a
  hand trained on other database shells is not unlearned; the help and every refusal
  name the plain words. A line that begins with `-` in a session is refused by name:
  *in the shell, help is a word — `help`*.
- **The data verbs keep the grammar they share with the one-shot and the script** — flags
  and all (`create-node --graph pm --type project`): one command table serves the three
  (SPEC-02 §12.16), and a line that works in a script works in the shell. The session's
  own words are the ones that exist only in a session.

## 7. Prose

A note for a person — the net effect of a plan, the sentence a command ends with — is
wrapped with a hanging indent under its first word after the label, as the last line of
§4's example shows.

## 8. The rules

1. **Content is not layout** (§1).
2. **The width** is `COLUMNS`, else the terminal, else none; none means never wrap (§2).
3. **The machine twins do not move.** JSON Lines and the compact table keep their bytes.
4. **A record begins at the first column**; a continuation is indented under what it
   continues.
5. **A header is never broken**, and no column is narrower than its header.
6. **A rule is drawn under a table's header on a terminal, and nowhere else.**
7. **Padding counts columns, not characters** — a wide character is two, a combining mark
   none.
8. **The status is a word.** Colour accompanies it and never replaces it; colour is off
   without a terminal, under `NO_COLOR`, when `TERM` is `dumb`, and by `--no-color`; bold
   is not colour and stays.
9. **A refusal says what is wrong and the way out**, and the way out speaks the vocabulary
   of the place it is read: a session names its dot-commands, a one-shot its flags.
10. **A message begins in lower case and has no final stop**, a quoted sentence apart.
11. **Nothing is cut without a mark**: an elision ends in `…` and names where the whole is.
12. **No tunable hides in the layer.** The three layouts are chosen by their conditions of
    fit and by nothing else.
13. **A long description is several lines by design** — one fact to a line — before any
    wrapping (§4).
14. **In a session the commands are words**; a dash belongs to the host's command line
    (§6).

## 9. What each surface renders

| The surface | A pipe | A terminal |
|---|---|---|
| A record list | One line per row, as now | L1, L2 or L3 by fit |
| A node's reference | the reference alone — the text form of RFC 9562, lower case (`DEC-70` (11)) | the reference, and beside it the path and the alias where they exist — `@backlog /pm/projects 06c92459-…`; computed for the one answer, cached across no command |
| `schema plan`, compact | As now | As now, when asked for |
| `schema plan`, verbose | — (it is the terminal's shape) | Rows that fit; cards where they do not |
| `schema advise`, an advisory | As now | Cards |
| A refusal | One line, as now | The first line, then the indented detail |
| A note | One line, as now | Wrapped under its first word |
| Help | As now | A card per verb |

## 10. The evidence

The gate asks for transcripts of one plan at three widths. The suite holds the layer to:

- the wrapper, by unit tests: a break at a space, a word broken at the edge, the hanging
  indent, a wide character counted as two columns;
- the three layouts of one table at the widths 160, 100 and 60 on a pseudo-terminal — one
  plan with every operation accepted, one with an operation refused, one refusal with a
  way out, the help of one verb — each transcript kept with the test;
- the twins: the piped and the JSON answers of the same commands equal fixtures recorded
  before the layer existed;
- mutants of the conditions of fit and of the wrapper.

## 11. What the design does not do

It does not re-flow an answer that is being written when the terminal is resized (W3); it
does not cut a cell to make a table fit, other than by the explicit layouts of §3; it does
not page, scroll, or draw a screen; and it gives the shell nothing of a full terminal
interface (§0). It shows a node's path and alias beside its reference on a terminal only
(§9; `DEC-70` (11)): a pipe and JSON Lines carry the reference alone, so that a program
never parses a path out of an id column.
