# IcelatteDB — server and command-line client

Version {{VERSION}} · package built {{DATE}}

This package is for evaluating IcelatteDB the way a client uses a database:
start the server, connect to it over the network or a Unix socket, or run the
same tool directly against a local data directory. Nothing here needs the
source code.

## What is in the package

| Path | What it is |
|---|---|
| `icelatte` | The server binary for Linux x86-64: initializes a Host (`init`), serves databases over UDS and TCP with STARTTLS (`serve`), installs it, answers for it and removes it as a systemd service (`service`), and inspects or validates host configurations (`config show\|validate\|autodetect`). |
| `icelatte-cli` | The command-line client and local tool for Linux x86-64: connects to a running server via `--connect` or `ICELATTE_URL`, opens an interactive session (`shell`), streams piped scripts (`script -`), or drives a local data directory directly (`--dir` / `--config`). |
| `docker/` | Server + client Docker image (`Dockerfile`, `entrypoint.sh`, `docker-compose.yml`): starts the server on persistent volumes and connects from a separate client container over TCP + STARTTLS.{{DOCKER}} |
| `examples/` | `schema.txt`, `tour.txt`, `audit-log.toml`, `quickstart.sh`, and `quickstart.out` — every command of this guide with the exact output it gave on this build. |
| `tests/` | Logs and per-process evidence pairs from the release-binary test suite run against this build. |
| `SHA256SUMS` | Verify every file before use: `sha256sum -c SHA256SUMS`. |

## Launch and connect in Docker

```sh
cd docker
export ICELATTE_INIT_PASSWORD=change-me
docker compose up -d --wait

# Connect from a SEPARATE container over TCP + STARTTLS:
docker compose run --rm client status
docker compose run --rm client database list
docker compose run --rm client schema plan /work/schema.txt
docker compose run --rm client schema apply /work/schema.txt
docker compose run --rm client script /work/tour.txt
docker compose run --rm client read-node 1
```

- On an empty volume, the container entrypoint runs `icelatte init --system`
  as the non-root `icelatte` service user using `ICELATTE_INIT_PASSWORD` (or
  `ICELATTE_INIT_PASSWORD_FILE` — there is no default password), clears the
  secret from the environment, and runs `icelatte serve` as PID 1.
- The `client` container has no access to the server's data, config, or socket
  volumes; it connects strictly over TCP + STARTTLS (`SCRAM-SHA-256-PLUS`) to
  `icelatte:7432`.
- Data and configuration persist across `docker compose down` and
  `docker compose up -d --wait` in the named volumes `icelatte-data` and
  `icelatte-config`. `docker compose down -v` deletes them.
- Start an interactive session from the client container:

  ```sh
  docker compose run --rm client shell
  ```

- Verify the server certificate strictly (`tls=verify_full`) from another
  container using the generated certificate:

  ```sh
  docker compose cp icelatte:/var/lib/icelatte/tls/server-cert.pem /tmp/icelatte-ca.pem
  docker compose run --rm \
    -v /tmp/icelatte-ca.pem:/tmp/ca.pem:ro \
    -e "ICELATTE_URL=icelatte://admin@icelatte:7432/demo?tls=verify_full&tls_ca=/tmp/ca.pem" \
    client status
  ```

## Launch and connect directly on Linux

Needs Linux x86-64 with glibc 2.39 or newer (Debian 13, Ubuntu 24.04, or
equivalent).

```sh
chmod +x icelatte icelatte-cli
./icelatte --version
./icelatte-cli --version
```

### 1. Initialize and start a server

One command writes everything a Host needs — configuration (`config.toml`),
policy table (`policies.toml`), identity map (`identity.toml`), database
registry (`databases.toml`), initial database `demo`, owner subject `admin`,
SCRAM verifier (`secrets.toml`, mode 0600), and with `--tcp`, a self-signed
development TLS certificate under `tls/`:

```sh
export ICELATTE_PASSWORD="change-me"
printf '%s\n' "$ICELATTE_PASSWORD" | ./icelatte init \
    --dir ./my-host \
    --profile dev \
    --tcp 127.0.0.1:7432 \
    --password-stdin

./icelatte serve --dir ./my-host
```

`icelatte init` also supports the system layout (`icelatte init`, writing
`/etc/icelatte`, `/var/lib/icelatte`, `/run/icelatte` as a non-root service
user) and a user layout (`icelatte init --user`, using XDG directories).
Neither `init` nor `serve` runs as root.

### 2. Connect over the network or Unix socket

The connection string takes URL form or `key=value` form, via `--connect` or
`ICELATTE_URL`:

```sh
# TCP with STARTTLS and full certificate verification:
export ICELATTE_URL="icelatte://admin@127.0.0.1:7432/demo?tls=verify_full&tls_ca=./my-host/tls/server-cert.pem"
export ICELATTE_PASSWORD="change-me"

./icelatte-cli status
./icelatte-cli database list
```

- **A password is never accepted on the command line.** Passing `password=...`
  in the connection string is refused with exit status 2. Supply the password
  via `--password-file <file>`, `ICELATTE_PASSWORD_FILE`,
  `ICELATTE_PASSWORD`, or the interactive tty prompt.
- **TCP requires an explicit `tls` mode** (`disable`, `require`, `verify_ca`,
  or `verify_full`) — there is no silent default or fallback.
- **Unix socket:** `icelatte://admin@/demo?host=/path/to/icelatte.sock` (or
  omit `host` to use the standard layout socket).

## First ten minutes

All examples below work identically over `--connect` / `ICELATTE_URL` (against
a running server) and in embedded mode (`--dir <data> --profile dev --db demo`).

### 1. Apply a schema

A schema file is one operation per line (`examples/schema.txt`):

```text
graph create pm "Project management"
key-type create ordinal dense ordinal
attr create title string
attr create amount i64 --monotonicity increasing
set create task_meta scalar title amount
model create task_flow finalizing --initial open open running done@success failed@failure
transition add start --model task_flow --from open --to running --actor human
transition add complete --model task_flow --from running --to done --actor human
transition add fail --model task_flow --from running --to failed --actor human
node-type create project "Project" --model task_flow --key-type ordinal --set task_meta
```

`schema plan` checks every operation without changing the database;
`schema apply` commits atomically or applies nothing:

```sh
./icelatte-cli schema plan examples/schema.txt
./icelatte-cli schema apply examples/schema.txt
```

On a terminal the plan says of every operation what it does, what it uses,
and — where the database would refuse it — why and the way out; it ends with
what the plan would change and with advisories, which never block
(`schema advise` lists them for the catalog as it stands). Through a pipe the
plan is the compact table it always was; `--explain` writes a sentence per
operation, and `--format json` writes records an agent reads.

To keep a schema as a declaration rather than a list of operations, read the
same file as desired state: `schema reconcile` compiles what the catalog
lacks or holds differently into the fewest operations, refuses the whole file
where no operation makes an edit, and leaves everything it does not name:

```sh
./icelatte-cli schema reconcile examples/schema.txt            # what would change
./icelatte-cli schema reconcile examples/schema.txt --apply    # one transaction, or "in sync"
```

Applied twice, a converged spec answers `in sync` and commits nothing.

### 2. Write and drive state transitions

State is always derived by transitions — there is no direct state write:

```sh
./icelatte-cli create-node --graph pm --type project title="First project"
./icelatte-cli create-node --graph pm --type project title="Second project"
./icelatte-cli set-attr 1 amount 10
./icelatte-cli action 1 start
```

### 3. Read, time-travel, and cursors

```sh
./icelatte-cli read-node 1
./icelatte-cli snapshot --graph pm
./icelatte-cli history 1
./icelatte-cli blockers 1
./icelatte-cli cursor --attr title
```

- `snapshot` shows every node, edge, and cell at `k = 0`. For a vector
  attribute, text output states how many cells the vector holds and its key
  range; JSON rows carry `kind: "vector"`, `count`, `first_k`, and `last_k`.
- `snapshot --at-epoch <lsn>` reads the state as of a past LSN; it goes
  back only to the last checkpoint (`checkpoint` or automatic journal-size
  checkpoint) — older epochs are refused and name the oldest readable epoch.
- `cursor --attr <a>` supports `--kernel latest`,
  `--kernel top:<k>:<greatest|least>`, and
  `--kernel agg:<sum|avg|min|max|count|first|latest>`.

### 4. Streaming scripts (`script -`) and interactive shell (`shell`)

`script <file>` executes a file in one session (whole-tokenized before line 1
runs). `script -` reads standard input **line by line as input arrives**,
flushing each command's output before reading the next line, spanning
transactions across lines, and stopping immediately on failure while keeping
everything committed before it:

```sh
printf 'txn begin\ncreate-node --graph pm --type project title="Atomic"\ntxn commit\n' \
  | ./icelatte-cli script -
```

`shell` holds one session open interactively (over `--connect` or `--dir`):

```sh
./icelatte-cli shell
```

Inside the shell:

- On a terminal the line is edited — arrows, Home/End, Backspace/Delete,
  Ctrl-W/U/K — with a history kept across sessions, Tab completion for the
  verbs, the dot-commands and the catalog's keys, and a line ending in `\`
  continued on the next line. The prompt `icelatte(<db>)> ` names an open
  transaction `(txn)` and a failed one `(aborted)`.
- `.help` lists every shell command and session verb; `.format [text|json]`
  switches output format live; `.timing on|off` shows how long each command
  took; `.headers on|off` shows or hides the column names of the tables;
  `.theme [plain|color]` shows or switches the terminal presentation (a
  table's column names in bold over a rule; `--no-color` or `NO_COLOR` keeps
  everything plain); `.watches` lists active subscriptions;
  `.quit` / `.exit` closes cleanly.
- `watch sub [--since lsn] [--kinds state,attr,struct,action,enabled,timer]
  [--subtree id]` subscribes live: in client mode, events committed by other
  sessions print asynchronously as they happen while the shell is idle
  (and server keepalives are answered automatically). `watch unsub <id>` stops
  delivery.
- `txn begin` / `txn commit` / `txn rollback` span arbitrary lines; a refused
  command prints on stderr and returns to the prompt without closing the shell.
- `cursor open <flags>` / `cursor fetch <id> [--rows n] [--bytes n]` /
  `cursor close <id>` pages results step by step.

### 5. Machine-readable output (`--format json`)

Add `--format json` before the command for JSON Lines (one JSON object per
record on stdout, diagnostics and logs on stderr):

```sh
./icelatte-cli --format json read-node 1
./icelatte-cli --format json database list
```

### 6. Multiple databases over the wire

A session holding `administer` can manage databases live:

```sh
./icelatte-cli database create analytics_db     # born owned by the creator, served at once
./icelatte-cli database list
./icelatte-cli database status analytics_db
./icelatte-cli database drop analytics_db       # refused while any session is open on it
```

### 7. Custom configurations (`--config`) and all four profiles

Four profiles ship built in: `dev`, `laptop`, `server`, `analytics`. To build
a custom configuration file, materialize a profile, edit it, and validate
it strictly (every key is required; unknown or missing keys are refused by name):

```sh
./icelatte config show server > host.toml
./icelatte config validate host.toml
```

`examples/audit-log.toml` is a ready-to-adapt `dev` configuration that writes
structured JSON logs to a file for `audit export`.

### 8. Local administration: subjects, backups, verification, and audit export

File-level administrative commands run on the Host directly (not over the wire):

```sh
# Subjects (SCRAM verifiers in secrets.toml, mode 0600):
./icelatte-cli --config host.toml user create alice
./icelatte-cli --config host.toml user list

# Consistent backup, replay-identity check, and restore:
./icelatte-cli --config host.toml database export demo --to ./backup
./icelatte-cli --config host.toml --db demo verify
./icelatte-cli --dir ./restore --profile dev database import demo --from ./backup

# Security audit log export and verification:
./icelatte-cli audit export --log /path/to/server.log.YYYY-MM-DD --to audit.jsonl
./icelatte-cli audit verify audit.jsonl
```

### 9. Embedded mode trust model

When `icelatte-cli` is invoked with `--dir` / `--config` (without `--connect`),
it works directly on the database files with the rights of the user running it:
it asks for no password and checks no grants. `--subject` only labels the author
of `ACTION` records. Authentication and grant enforcement act on network
sessions served by `icelatte serve`.

## Schema file reference

One operation per line, `#` starts a comment, no control flow. Keys match
`^[a-z][a-z0-9_]{0,63}$`.

| Operation | Line |
|---|---|
| Graph | `graph create <key> "<title>"` |
| Key type | `key-type create <key> dense\|sparse ordinal\|temporal` |
| Enum | `enum create <key> <value> …` |
| Attribute | `attr create <key> <type> [--required] [--default <value>] [--monotonicity increasing\|decreasing]` |
| Set of attributes | `set create <key> scalar <attr> …` or `set create <key> table <attr> …` |
| State model | `model create <key> finalizing\|endless --initial <state> <state> … [<end>@success\|failure …]` |
| Transition | `transition add <key> --model <m> --from <state> --to <state> [--require <rule>] … [--actor human\|agent] [--lag <ms>] [--deadline <ms> --on-deadline <transition>]` |
| Node type | `node-type create <key> "<title>" --model <m> --key-type <k> [--parent <type>] [--set <set>] … [--lock <state>=<set>]` |
| Rule | `rule create <key> <predicate>` |
| Role | `role create <key> <right> …` |
| Index | `index create <key> by-state --type <type>` (also `attr-presence`, `set-presence`) |

A guard edge's predicate names a **declared rule key**, never an inline
predicate call:

```sh
./icelatte-cli link 0 1 --kind guard --guard running,complete,predicate=amount_gte_10,lag=5000
```

Transition timing and actor rules:

- `--lag <ms>` is a cooling-off gate (blocks firing until `ms` of journal time have
  elapsed since entering `--from`); a bare `--lag` never auto-fires by itself.
- `--deadline <ms> --on-deadline <transition>` arms a deadline timer that auto-fires
  `<transition>` (author `timer`) if the node has not left `--from` when `ms` elapse.
- Omitting `--actor` declares an engine-only transition, triggered only by a guard edge
  or `--on-deadline`; invoking it directly returns `FORBIDDEN`.

Keep user copies of `examples/` outside the Host data directory (`~/.local/share/icelatte/`
under `init --user`), for example under `~/.local/share/doc/icelatte/examples/` — `init`
refuses to initialize into a non-empty directory.

Attribute types: `bool`, `i64`, `f64`, `string`, `bytes`, `timestamp`,
`duration`, `node_ref`, `decimal(<p>,<s>)`, `enum:<key>`, and `vector<…>`.
Record literals (`{ f0 = 1, f1 = "x" }`) are used for `action --payload`.
Three built-in schema bundles ship: `process-mgmt`, `state-driver`, `analytics`
(`schema bundle list` / `schema bundle install <name>`).

## Exit status

| Code | Meaning |
|---|---|
| `0` | Success |
| `1` | Refused by the server or database (`CODE: hint — detail` on stderr), rejected schema plan, or failed verification |
| `2` | Usage, grammar, connection string, or configuration error |
| `3` | I/O, transport, or internal error |

## The test logs

`tests/` holds the test suite executed against this **release** build: {{TESTS}} tests
across {{SETS}} client-facing test sets — {{LAUNCHES}} real binary launches,
each paired with its exact command line (`test.jsonl`), its application log and
its whole output (`app/`): every `shell` and `script -` session keeps its
transcript. All passing, with 0 unpaired launches and 0 secret hits — both
checked by the package's builder, which refuses a package otherwise. Start
with `tests/SUMMARY.md`.
