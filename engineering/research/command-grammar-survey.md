# The Grammar of a Command Line — Research Survey

> **Status:** Research report (surveyed 2026-12-20). Formalized from working material that
> is not part of the repository. It answers the owner's proposal of 2026-12-20: that the
> commands of the tool read as English sentences — `create node <name> with alias <alias>
> of type <type> with parent <path> in graph <graph> set <attribute> <value> …` — with
> the optional words (`with`, `of`, `in`, `and`) chosen so that the line is a natural
> composition. It informs `engineering/NODE-ADDRESSING.md`, where the recommended grammar
> stands, and the specification questions recorded with it.
>
> **Provenance and verification.** Every statement about another system was read on the day
> of the survey from that system's own documentation and is cited by its page in §6; the
> one encyclopedia source is marked as such. The guideline of [8] was read from its source
> repository. The report was produced with the assistance of an AI research tool and is
> submitted for the maintainers' review.

## 1. The question

The tool has one command table for its three readers at a prompt — a one-shot command, a
line of a script, a line of the shell (SPEC-02 §12.16) — and today its lines are a verb
with a hyphen and flags: `create-node --graph pm --type project --parent 4 title="P"`.
The proposal makes the line a sentence. Three questions follow:

1. What do the systems that read well do — keywords, flags, or sentences?
2. May a word be optional and still carry meaning? What does an optional word cost?
3. What must a grammar reserve, and how are things named in it — by a reference, by a
   name, by a path?

## 2. Three families of command line

**Keywords in a fixed order.** SQL: `INSERT INTO table_name [ AS alias ] [ ( column_name
[, ...] ) ] … { DEFAULT VALUES | VALUES ( { expression | DEFAULT } [, ...] ) [, ...] |
query }` [1]. Every word of the statement is either a required key word or a value: `INTO`
and `VALUES` are not decoration — each opens a slot. Lists are comma-separated inside
parentheses. Its identifiers "must begin with a letter (a - z, but also letters with
diacritical marks and non-Latin letters) or an underscore (_)", and "Key words and unquoted
identifiers are case-insensitive" [2].

**Named arguments.** GraphQL: a field's arguments are `name: value`, and "Arguments can be
required. An argument is required if the argument type is non-null and does not have a
default value. Otherwise, the argument is optional." [3] Which arguments exist, and
whether each is required, is a property of the type, not of the position.

**A verb, a resource, a name — then flags.** `kubectl create job NAME --image=image
[--from=cronjob/name]` [4]; a resource is addressed as `TYPE1/name1 TYPE1/name2
TYPE2/name3` [4]. PowerShell names every command as a pair: "PowerShell uses a verb-noun
pair for the names of cmdlets and for their derived .NET classes." [5]

**Sentences.** Two languages are written to be read as English. KQL, a query language: "The
request is stated in plain text, using a data-flow model that is easy to read, author, and
automate"; "Operators are sequenced by a | (pipe). Data flows, or is piped, from one
operator to the next." [6] Inform, a programming language: "Inform is a programming
language for creating interactive fiction, using natural language syntax." [7] Both are
formal: each sentence has one parse, by a grammar and not by guesswork.

**HyperTalk** (encyclopedia [9]) is the precedent closest to the proposal, in two ways.
Its objects had two names: "Every container in the stack was given a unique ID number
when created and could also be given an optional name. Scripts could refer to objects by
using either of these identifiers, along with an object type specified using the `of`
operator." And its references were read in a context: "Various contextual aspects of
statements could be inferred by the interpreter."

## 3. Optional words

No system in §2 makes a word optional *and* meaningful. SQL's key words are required;
GraphQL's optionality is per argument, declared by the type; KQL's operators are each a
required word of the pipeline. Where a word is omitted in those systems, the slot itself
is omitted — the line means less, not the same.

An optional word that changes nothing has three costs:

1. **Two grammars.** Every clause can be written in two ways; the help shows both or
   neither; the completion must offer both; every test runs twice or protects one form
   only.
2. **A larger reserved set for no meaning.** `with`, `of`, `in`, `and` join the words a
   name cannot be — and the key grammar of SPEC-01 §2, `^[a-z][a-z0-9_]{0,63}$`, admits
   them all today as attribute keys.
3. **An error that cannot be named.** When a word is optional, its absence is never wrong,
   and a line that misses a *value* — `create node n of type` — is the only failure left
   to report.

A word that is **required** has none of these costs and reads as well: `of type task`
is the same English whether or not `of` could have been dropped.

## 4. Flags or words

The guideline of [8] argues for flags: "Prefer flags to args. It's a bit more typing, but
it makes it much more clear what is going on. It also makes it easier to make changes to
how you accept input in the future. Sometimes when using args, it's impossible to add new
input without breaking existing behavior or creating ambiguity." And: "If possible, make
arguments, flags and subcommands order-independent. A lot of CLIs, especially those with
subcommands, have unspoken rules on where you can put various arguments."

Both sentences are about **position**. A flag names its slot; a bare positional argument
does not, so a second one added later shifts the first. A phrase grammar reaches the same
safety as a flag when every slot has a **required introducer** — a preposition or a key
word — so that no slot is identified by where it stands: `under /pm/alpha` and `of type
task` name their slots as `--parent` and `--type` do. A phrase grammar that keeps any
positional slot beyond the first (the node's name after `create node`) would lose that
safety.

The guideline's first rule applies to either family: "Use a command-line argument parsing
library where you can." [8] — for the tool, one parser module with a golden test, as
SPEC-02 §12.16 already requires.

## 5. Naming a thing in a line

- **Two names for one thing.** HyperTalk's unique number and optional name [9]; `kubectl`'s
  `TYPE/name` [4]; SQL's `AS alias` on a table in the same statement that names it [1].
- **A path.** The convention every reader knows: "every directory has the entries "." and
  "..", which refer to the directory itself and to its parent directory, respectively";
  "One cannot walk up past the root" [10]. A path is read against a base — absolute from
  the root, relative to a base the reader holds; HyperTalk inferred that base from where
  the script ran [9].
- **Reserved words.** Every grammar has them: SQL's key words [2], GraphQL's field and
  argument names, KQL's operators [6]. What keeps them small: a closed set, published,
  and a way to write a name that collides — SQL's quoted identifier.

## 6. Conclusions, and what follows for IcelatteDB

**C1. A sentence grammar is a keyword grammar whose slots are introduced by words.** It is
as formal, and as safe against later additions, as flags are, on one condition: every slot
has a required introducer. [1, 3, 4, 8]

**C2. Required words, never optional ones.** The line reads as English because of its
prepositions; making them optional would double the grammar for no gain. A slot that may
be absent is omitted whole. [§3]

**C3. One form for one meaning.** One separator between the items of a list (the comma,
inside parentheses, as SQL); no alternative words (`and`, `,`) for the same job. [1]

**C4. Values are single tokens: bare literals, quoted strings, addressed references.**
A number and a boolean are bare; a string is quoted; a reference to a node is told by its
first character — `/` a path, `@` an alias, `#` a reference — so that no reserved word is
needed to tell one from a value. [§2, §5]

**C5. The reserved set is the introducers alone, and it is published.** With `set` last
and the attribute list read as pairs to the end of the line, attribute keys never meet a
reserved word; only names and aliases — new today — must stand outside it. [§3, §5]

**C6. A thing has a reference, and may have readable names.** The reference is the
identity; a name in its parent, an alias in its database and a path from a root are ways
to reach it, resolved before the command is checked or run. [4, 9]

**C7. A relative path needs a base the reader can see.** In a session the base is the
session's own, shown at the prompt; in a script and a one-shot command it is named on the
line, so that a line means the same thing wherever it is replayed. [9, 10]

**C8. The verb set is two words where the noun helps.** `create node`, `delete node`,
`append rows` — the pattern of SQL's `CREATE TABLE` and of `kubectl create job`;
the hyphenated `create-node` retires with the flags. [1, 4, 5]

**What follows:** the grammar in `engineering/NODE-ADDRESSING.md` §5; one parser module
with a golden test; the tests of the three readers run on the one grammar; and a decision
entry on SPEC-02 §12.16, whose DEC pins the verb set of today.

## 7. Sources

All read on 2026-12-20.

| # | Source |
|---|---|
| 1 | PostgreSQL documentation, `INSERT` — <https://www.postgresql.org/docs/current/sql-insert.html> |
| 2 | PostgreSQL documentation, *Lexical Structure* — <https://www.postgresql.org/docs/current/sql-syntax-lexical.html> |
| 3 | GraphQL specification, October 2021 — <https://spec.graphql.org/October2021/>: §2.9.8 Input Object Values; *Field Arguments* |
| 4 | Kubernetes documentation, *Command line tool (kubectl)* — <https://kubernetes.io/docs/reference/kubectl/>; `kubectl create job` — <https://kubernetes.io/docs/reference/kubectl/generated/kubectl_create/kubectl_create_job/> |
| 5 | Microsoft Learn, *Approved Verbs for PowerShell Commands* — <https://learn.microsoft.com/en-us/powershell/scripting/developer/cmdlet/approved-verbs-for-windows-powershell-commands> |
| 6 | Microsoft Learn, *Kusto Query Language overview* — <https://learn.microsoft.com/en-us/kusto/query/> |
| 7 | Inform 7 — <https://ganelson.github.io/inform-website/> |
| 8 | Command Line Interface Guidelines — <https://clig.dev/> (read from its source, `cli-guidelines/cli-guidelines` on GitHub): *Arguments and flags* |
| 9 | Wikipedia, *HyperTalk* — <https://en.wikipedia.org/wiki/HyperTalk> (encyclopedia; the language's own manuals of 1987 are not published online) |
| 10 | Linux man-pages, `path_resolution(7)` — <https://man7.org/linux/man-pages/man7/path_resolution.7.html> |
