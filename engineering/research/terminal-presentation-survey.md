# The Terminal Presentation of a Command-Line Tool — Research Survey

> **Status:** Research report (surveyed 2026-12-20). Formalized from working material that
> is not part of the repository. It answers the human gate of the third external audit
> (`002-2026-12-20-end-user-audit-kit/HUMAN-GATE-REPORT-2026-12-20.md`, H1): the worded
> plan of `schema plan` is unreadable on a narrow terminal, and the gate asks that the fix
> be a designed presentation layer and not a patch of the width — researched before it is
> coded. It informs `engineering/TERMINAL-PRESENTATION.md`, the design the implementation
> follows, and the tasks it is scheduled as (`TASKS.md`, `M4.2`).
>
> **Provenance and verification.** Every statement about another tool was read on the day
> of the survey from that tool's own documentation and is cited by its page in §8. Two
> pages could not be fetched and are not cited: the progress modes of Docker Compose (the
> page moved; every candidate address answered 404) and the format of npm's error logs.
> The report was produced with the assistance of an AI research tool and is submitted for
> the maintainers' review.

## 1. The question

The tool `icelatte-cli` prints for three readers: a program (JSON Lines), a script or a
pipe (one line per record), and a person at a terminal. The third reader was served, until
now, by the second reader's layout plus a bold header over a rule: the table is computed
from the widest cell of each column and never looks at the terminal. On a terminal narrower
than the table, the terminal itself breaks the lines — a header splits in two, the rule
breaks into three pieces, a cell's continuation is indistinguishable from the next row.

Four questions are asked of the tools that solved this before:

1. How does a tool learn the terminal's width, and what does it do without one?
2. What does it do when the content is wider than the terminal?
3. What is the unit a tool presents — a diagnostic, an item of a plan — and of what parts?
4. Which rules make outputs of one tool a family: indentation, rules, colour, wording?

Full-screen programs are out of scope: the tool prints and exits, or prints between two
prompts. The guide cited below says of itself that it "doesn't cover full-screen terminal
programs like emacs and vim" [1].

## 2. The width: how it is learned, and what happens without it

**Three sources, in a fixed order.** `psql` states the order in one sentence: a width set
explicitly, else the environment variable `COLUMNS`, "or the detected screen width if
`COLUMNS` is not set" — and, when none was set explicitly, "the `wrapped` format only
affects screen output"; only an explicit width makes a file or a pipe wrapped as well [2].
Rich reads `COLUMNS` and `LINES` when no width is given to the console [9]. The guideline
lists `LINES` and `COLUMNS` among the variables a program reads "for output that's
dependent on screen size (e.g. tables)" [1]. Git's column formatter "will detect the
terminal width, or fall back to 80 if it is unable to do so" [3].

**Is anyone reading?** The guideline: "The most simple and straightforward heuristic for
whether a particular output stream (`stdout` or `stderr`) is being read by a human is
*whether or not it's a TTY*" [1]. Rust answers it in the standard library — "Trait to
determine if a descriptor/handle refers to a terminal/tty" [10] — and the size by the
`ioctl` the terminal answers, as an option: "A simple utility for getting the size of the
terminal" [11].

**A resize.** The kernel tells a process by a signal: `SIGWINCH`, "Window resize signal",
ignored by default [14]. A program that prints and exits never needs it; a session that
prints between prompts does — or reads the size again before each answer.

**Without a width.** Nothing is wrapped. The guideline's rule for the machine reader is
one record per line [1]; `psql` leaves a file and a pipe unwrapped unless told otherwise
[2].

## 3. Wider than the terminal: three answers

**Wrap the cells, not the header.** `psql`'s `wrapped` format "is like `aligned` but wraps
wide data values across lines to make the output fit in the target column width", and
"psql will not attempt to wrap column header titles; therefore, `wrapped` format behaves
the same as `aligned` if the total width needed for column headers exceeds the target"
[2]. Rich "will calculate the optimal column sizes to fit your content, and will wrap text
to fit if the terminal is not wide enough to fit the contents", with each column bound by
`min_width` — "When set to an integer will prevent the column from shrinking below this
amount" — and by `no_wrap`, which prevents a column from wrapping at all [8].

**Change the layout.** `psql`'s expanded mode displays "query results … in two columns,
with the column name on the left and the data on the right. This mode is useful if the data
wouldn't fit on the screen in the normal “horizontal” mode", and `auto` chooses it
"whenever the query output has more than one column and is wider than the screen"
[2]. Git's `column.ui` has `auto`: "show in columns if the output is to the terminal", and
`plain` — one column [3].

**Mark a continuation.** A line the tool broke is told from a line that begins a record:
"`wrapped` format wraps data from one line to the next without a newline character, a dot
(`.`) is shown in the right-hand margin of the first line, and again in the left-hand
margin of the following line" [2]. Rich's default overflow is "fold": it "will put any
excess characters on the following line, creating as many new lines as required to fit the
text" [9].

**How a paragraph is broken.** GNU `fmt` keeps a goal apart from the maximum: it "initially
tries to make lines goal characters wide" and fills them "up to width characters (default
75 or goal plus 10, if goal is provided)" [4]. Python's `textwrap` names the parts a
wrapper needs: `subsequent_indent`, "String that will be prepended to all lines of wrapped
output except the first" — the hanging indent; `break_long_words`, which decides whether a
word longer than the width is broken; `break_on_hyphens`; and truncation with a marker —
`max_lines` with `placeholder` (default `' [...]'`) [7].

**The machine reader keeps its line.** The guideline: "you might choose to split a cell
into multiple lines, fitting in more information while keeping it within the width of the
screen. This breaks the expected behavior of there being one piece of data per line, so
you should provide a `--plain` flag for scripts, which disables all such manipulation and
outputs one record per line" [1].

## 4. The unit of presentation

**A diagnostic.** The compiler states its parts: "The main parts of a diagnostic error are
the following:" — the level with the message, the error code, the place, the source window
with a primary and a secondary label, then a note; and "Any error can have multiple
sub-diagnostics that look similar to the main part of the error" — notes, and help [6].
Two rules of wording go with it: "Error, Warning, Note and Help messages start with a
lowercase letter and do not end with punctuation" [6].

**A plan.** Terraform prints a plan as one block per resource: a first line that names the
resource and what will happen to it — `# aws_s3_bucket.new_bucket will be created`,
`# aws_instance.api will be updated in-place`, `# aws_instance.web must be replaced` —
then the attributes, then one line for the whole: "Plan: 2 to add, 1 to change, 2 to
destroy." A legend precedes the blocks: "+ Create", "- Destroy", "~ In-place update",
"-/+ Replace" [5]. The same plan has a machine form — "`-json` - Enables the machine
readable JSON UI output" — and a plain one: "`-no-color` - Disables terminal formatting
sequences in the output" [5]. The renderer was "completely rewritten" in 1.4 with the
promise that "Users should not see any material change in the plan output between 1.3 and
1.4" [5]: the human layout is a contract too.

**A refusal and a way out.** The guideline: "Catch errors and rewrite them for humans";
"If the user did something wrong and you can guess what they meant, suggest it"; "Put the
most important information at the end of the output"; "Let the user escape. Make it clear
how to get out" [1].

**Help by reflex.** "Display extensive help text when asked. Display help when passed `-h`
or `--help` flags. This also applies to subcommands which might have their own help
text", and "you should be able to add `-h` to the end of anything and it should show help"
[1].

## 5. Colour

The guideline: "Use color with intention"; "Don't overuse it—if everything is a different
color, then the color means nothing and only makes it harder to read"; and it is off when
the stream is not a terminal, under `NO_COLOR`, when `TERM` is `dumb`, or by a flag [1].
The convention's own words: software "should check for a NO_COLOR environment variable
that, when present and not an empty string (regardless of its value), prevents the addition
of ANSI color" — and of the rest: "Should the presence of NO_COLOR disable other styling
such as bold, underline, and italic? No." [13]. Terraform has the flag [5].

## 6. The width of a character

A column is not a character. The crate the Rust ecosystem measures with: "Determine
displayed width of char and str types according to Unicode Standard Annex #11", where
"Characters with an East_Asian_Width of Fullwidth or Wide have width 2" and combining marks
have width 0 [12]. A table that pads by counting characters misaligns on the first wide
character in a column.

## 7. Conclusions, and what follows for IcelatteDB

Each conclusion names what it stands on; the design that follows is
`engineering/TERMINAL-PRESENTATION.md`.

**C1. The width is an input of the terminal layout alone.** `COLUMNS` when set, else the
terminal's size when the stream is a terminal, else none; none means never wrap. The
machine streams — JSON Lines, the compact table, a pipe, a file — do not learn a width
at all. [1, 2, 3, 8, 9, 10, 11]

**C2. A table is one layout among several, and fit chooses.** Aligned when it fits; a
wrapped table when the cells alone are too wide — each cell broken at a word, its
continuation lines indented under the cell, the header never broken, no column narrower
than its header; and the vertical form — one record as a block of `name  value` lines —
when even the headers do not fit. [2, 3, 8]

**C3. The vertical form is the general one, and it is a card.** A first line that names the
thing and says what happens to it, then the indented lines that explain it, then the line
that says the way out. Terraform's plan is a list of such cards with a legend and a sum;
the compiler's diagnostic is one: level and message, the labelled window, the notes, the
help. A card that fits on one line is a row. [5, 6]

**C4. A card has four parts and no more.** The artifact — what it is about; the status —
the verdict, the level; the description — what it uses, what it contains; the suggestion —
the way out. The status is a word; colour may accompany it and never replaces it. [5, 6, 1]

**C5. Every terminal layout has a machine twin, and the twin does not move.** JSON Lines
and the compact table are the twins; the terminal layout is computed for each answer from
the same content, never stored, never a second source. [1, 5, 2]

**C6. Rules make the family.** One indent step; a continuation line is indented under the
line it continues and a record begins at the first column; a rule is drawn under a table's
header and nowhere else; padding counts columns; colour marks the status alone, and is off
without a terminal and under `NO_COLOR`, while bold remains; a message begins in lower case
without a final stop; nothing is cut without a mark that says so. [1, 2, 6, 12, 13]

**C7. Help is reached by every reflex, in a session too.** `help`, `--help`, `-h`, before
or after the verb; per verb, not only as one page; and a refusal names the way out in the
vocabulary of the place it is read — a session names its dot-commands, a one-shot names
its flags. [1]

**C8. A goal narrower than the maximum reads better than lines that end at the edge.**
The wrapper has a goal and a width. [4]

**What follows for the tool.**

1. A presentation layer between what happened and the stream: the content stays what it is
   (records, narrations, refusals), and three readers are served from it — JSON Lines and
   the compact table as today, byte for byte; the terminal layout computed per answer.
2. The width rule of C1 in one function; the line editor's own reading of the terminal
   is the second caller, not the first.
3. Three terminal layouts — aligned, wrapped, cards — chosen by fit, with the rules of C2;
   and the card of C3–C4 as the shape of a plan item, of an advisory, of a refusal that
   has a way out, of a verb's help.
4. `schema plan` reads at any width; the refusal prose and the help of the shell's findings
   (H3, H4) are rendered from the same layer and follow C6 and C7.
5. Evidence as the gate asks: the transcripts of one plan, one refusal and one help page
   at three widths, on pseudo-terminals, in the suite.

## 8. Sources

All read on 2026-12-20.

| # | Source |
|---|---|
| 1 | Command Line Interface Guidelines — <https://clig.dev/> (read from its source, `cli-guidelines/cli-guidelines` on GitHub): *Help*, *Output*, *Errors*, *Interactivity* |
| 2 | PostgreSQL 19 documentation, `psql` — <https://www.postgresql.org/docs/current/app-psql.html>: `\pset columns`, `\pset expanded`, `\pset format`, `\pset border` |
| 3 | Git documentation, `git-column` — <https://git-scm.com/docs/git-column>: `--width`, `column.ui` |
| 4 | GNU coreutils, `fmt` invocation — <https://www.gnu.org/software/coreutils/manual/html_node/fmt-invocation.html>: `-width`, `-goal` |
| 5 | HashiCorp, Terraform CLI — `terraform plan` — <https://developer.hashicorp.com/terraform/cli/commands/plan>: *Understand plan output*, `-json`, `-no-color`; and the `CHANGELOG.md` of `v1.4` — <https://raw.githubusercontent.com/hashicorp/terraform/v1.4/CHANGELOG.md>: upgrade notes of 1.4.0 |
| 6 | The rustc dev guide, *Diagnostics* — <https://rustc-dev-guide.rust-lang.org/diagnostics.html> |
| 7 | Python 3 documentation, `textwrap` — <https://docs.python.org/3/library/textwrap.html>: `textwrap.TextWrapper` |
| 8 | Rich, *Tables* — <https://rich.readthedocs.io/en/stable/tables.html>: `min_width`, `max_width`, `ratio`, `no_wrap` |
| 9 | Rich, *Console* — <https://rich.readthedocs.io/en/stable/console.html>: overflow styles, `COLUMNS` and `LINES`; and the console reference — <https://rich.readthedocs.io/en/stable/reference/console.html>: `Console.width` |
| 10 | Rust standard library, `std::io::IsTerminal` — <https://doc.rust-lang.org/std/io/trait.IsTerminal.html> |
| 11 | The `terminal_size` crate — <https://docs.rs/terminal_size/latest/terminal_size/> |
| 12 | The `unicode-width` crate — <https://docs.rs/unicode-width/latest/unicode_width/>: *Rules for determining width* |
| 13 | NO_COLOR — <https://no-color.org/> |
| 14 | Linux man-pages, `signal(7)` — <https://man7.org/linux/man-pages/man7/signal.7.html>: `SIGWINCH` |
