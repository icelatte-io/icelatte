# Test Evidence & Traceability Guide

> **Scope:** Automated per-test logging and binary-to-log correlation (`TASKS.md` T-509, T-522,
> T-426). Tooling: `tools/test-evidence/` (`run.py`, `cli.py`, `gaps.toml`, `audit-kit.py`,
> `verify-docker.sh`) and `icelatte_tests::{evidence, piped}`.

A report is a numbered, named directory under `.reports/` inside the repository
(gitignored — kept separate from the external auditor mailbox at
`~/dev/isolated/icelatte-reports/`, which receives black-box audit kits only):

```
001-2026-12-08-full-suite-<commit>/
├── README.md      totals by level, the CI gates, the secrets scan, the suite's gaps
├── INDEX.tsv      one line per set
├── logs/          fmt, clippy, `cargo test --workspace`, the doc tests — as CI runs them
└── sets/NNN-<level>-<package>--<target>/
    ├── README.md  what the set covers, its pairs, its KNOWN GAPS
    ├── tests/NN-<test>.log
    ├── pair.json  every pair with its checks
    └── evidence/<test>/test.jsonl, app/<step>.stderr.log, app/<step>.stdout
```

`app/<step>.stdout` is the product's answers — its stdout, whole. For a `shell`
or `script -` session that is the transcript of everything it wrote.

## Producing one

```
python3 tools/test-evidence/run.py                 # the whole workspace (debug), gates included
python3 tools/test-evidence/run.py --release       # the whole workspace against RELEASE binaries (T-522)
python3 tools/test-evidence/run.py --only 'cli--audit_cli' --skip-gates
```

Every test runs **alone in its own process** (`--exact`, `--nocapture`) with
`ICELATTE_EVIDENCE_DIR` set, so each test's log is its own and each launch
of a product binary is recorded. The run prints one progress line per set
(done, elapsed, remaining); start it detached for a full run — it is a few
minutes.

## The command

`icelatte-evidence` (`~/.local/bin`, which runs `tools/test-evidence/cli.py`)
is the report from a shell — made for an audit session:

```
icelatte-evidence                        # the newest report and its totals
icelatte-evidence run --name audit-session
icelatte-evidence list --level e2e       # the sets on one table
icelatte-evidence show 098               # a set's README: coverage, pairs, gaps
icelatte-evidence show 098 --test sigterm
icelatte-evidence pair 102 export_then_import 2
                                          # one launch: the test's record beside the log
icelatte-evidence gaps                   # every gap, deduplicated (--all: per set)
icelatte-evidence check                  # whole? exit 1 when not
```

## Reading a pair

A test that launches `icelatte-cli`, `icelatte` or `icelatte-pooler` goes
through `icelatte_tests::evidence`. One launch is one pair:

- **the test's record** — `test.jsonl`, one line per launch: the case (the
  test's name), a step, the argv, the UTC start and end, the exit status, the
  child's pid, the sizes;
- **the application's own log** — `app/<step>.stderr.log`, the binary's
  stderr exactly as it wrote it (plain: a report run sets `NO_COLOR=1`), and
  its answers in `app/<step>.stdout`: the binary's stdout, whole.

The record names where each came from (`app_log_source`, `answers_source`):
`pipe` — the recorder read the pipe itself; `test` — the test drained the
pipes and handed the bytes over; `none` — nobody kept it. A session's answers
are its evidence as much as its log: a `script` or `shell` launch whose
answers nobody kept is **UNPAIRED**, and a kit is not built from a report
that has one.

`pair.json` checks three attributes and records each:

1. **the time window** — every log line's RFC 3339 timestamp lies between
   the launch's start and end;
2. **the event sequence against the argv** — `database create` logs
   `kernel.created`, `database export` logs `kernel.opened` then
   `kernel.checkpoint`, `user create` logs `security.subject_created`…;
3. **the ids** — what the product answered (`database_id`, `generation`,
   `last_lsn`…) against what it logged.

A pair is `paired`, `paired (the product logged nothing)`, `paired (the
test drained the pipes)`, or `UNPAIRED`. A report with an unpaired pair is
not finished: either the test or the matcher is wrong.

`icelatte-evidence pair SET CASE [STEP]` prints a launch's record beside its
log and its answers.

## Known gaps

Each set's README ends with its gaps: what the tests do **not** show, and
what closes it — a task ID, a decision, or "no task yet". They come from
two places:

- `tools/test-evidence/gaps.toml` — curated: `[set."<package>.<target>"]`,
  `[level.<level>]`, `[suite]`, `[structural]`. Add a note there when a
  task leaves something untested, and name the task that will close it;
- the test's own source — every `ED-n`/`SQ-n` it names, with its status in
  `BACKLOG.md`, extracted by the runner.

## Adding a test that launches the product

Spawn through the recorder; it is a plain passthrough unless a report run
sets the directory:

```rust
let mut argv = vec![env!("CARGO_BIN_EXE_icelatte-cli").to_string()];
argv.extend(args.iter().map(|arg| (*arg).to_string()));
let output = icelatte_tests::evidence::output(&argv, |command| command.output())?;
```

`argv[0]` is the program. Pipe the child's stderr — a log sent to
`Stdio::null()` is a pair nobody can match, and the report says so.

A process the test drives through a pipe — a `shell` or `script -` session
the test reads line by line, a running `icelatte serve` — is a
`icelatte_tests::piped::Session`:

```rust
let mut shell = piped::Session::start(&argv, |command| command.spawn())?;
shell.send("status\n")?;                 // its stdin
let line = shell.next_line(Duration::from_secs(5));   // its stdout, as lines
let ended = shell.finish(true, STEP_TIMEOUT)?;         // close stdin, wait, keep
assert_eq!(ended.status.code(), Some(0));
```

At `finish` two things are checked and the test fails on either: the
transcript is whole (the process's stdout, read back as lines, is exactly the
lines handed to the test, the unread ones included), and — in a report run —
the recorder kept both pipes as they were handed over
(`evidence::Spawned::settle_both`). A session dropped without `finish` (the
test failed first) is killed, and its pipes are handed over all the same. A
product that writes its log to a file has it read by `finish_with`.
`settle` — the log alone — is for a process whose two pipes the test merged.

**A launched product never sees the installation of whoever runs the suite.**
The recorder prepares every launch with a hermetic environment before the
closure runs: `HOME` is a scratch directory that holds nothing, and
`ICELATTE_CONFIG` and the `XDG_*` bases are unset — because the
configuration search order (`SPEC-02 §12.49`) reads them, and on a machine
that hosts a real IcelatteDB a test naming none of them took the real
configuration and reached the real database (BACKLOG ED-104). A variable the
test sets — or removes — on its own command is applied after, and wins: a
test of the search order names its places itself. The system layout's
`/etc/icelatte/config.toml` cannot be neutralized this way and is not: a
machine with a system installation is not a machine to run the suite on.

## The external audit kit

A report is internal: its gap notes name tasks and decisions. An external,
black-box audit gets a kit instead — both release binaries (`icelatte` and
`icelatte-cli`), the Docker server + client stack, and nothing of the inside:

```
cargo build --release -p icelatte -p icelatte-cli
python3 tools/test-evidence/run.py --release --name release-full
python3 tools/test-evidence/audit-kit.py --name second-audit-kit --verify-docker
```

It writes `~/dev/isolated/icelatte-reports/<NNN>-<date>-<name>/`:
both release binaries (`icelatte` and `icelatte-cli`), `docker/` (the server
on persistent volumes + separate client container), the guide (`kit/README.md`,
rendered), the guide's examples with the output they gave on the build (the
builder runs `examples/quickstart.sh` against the kit binaries and keeps
`quickstart.out`), `SHA256SUMS`, and `tests/` — all 14 client-facing release
test sets (`SETS` in the builder), without internal gap notes.

With `--verify-docker` the assembled package is driven through the Docker
stack from the package alone (`verify-docker.sh`: the image built, the server
started on its volumes, a client in another container over TCP + STARTTLS,
and the data still there after `docker compose down` and `up`). What the
script prints is shown as it comes and kept as `docker/verify-docker.out`,
under a header naming the window and the exit status; at its end is the
server container's own log. The transcript is scanned like every other file
of the package — internal vocabulary refuses the package, secret-shaped values
are replaced before it is kept — and is covered by `SHA256SUMS`.

Rules of the kit, enforced by `audit-kit.py`: the source report must be a
`release` build; every packaged set passed with no unpaired launch, no secret
shape in any of its logs and a transcript for every `shell` and `script -`
session (the guide claims all three, and the builder refuses a package
otherwise); every example in the guide runs on the build; all kit docs,
`icelatte-cli --help` and the Docker transcript are scanned for internal
vocabulary; and `--verify-docker` builds and runs the Docker Compose stack
from the kit alone.

## What a report does not claim

It is one run. It does not replace three runs under load, the Supervisor's
sign-off (T-505), or a fuzz campaign; and in-process tests — the kernel and
the listener inside the test process — keep no application log, because
their events reach no subscriber (T-510, proposed).
