#!/usr/bin/env bash
# Every example under examples/, run against a Host started from the binaries
# at hand: the quickstart walkthrough (a script of its own), then the workflow
# and the telemetry tutorials on fresh databases. The run fails on the first
# answer that differs from what the tutorials show.
#
#   examples/run.sh                 # ICELATTE_SERVER and ICELATTE_CLI, else target/release, else the PATH
set -euo pipefail
export NO_COLOR=1
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
HERE="$ROOT/examples"
# The binaries: the ones named, else the release build of this checkout, else the PATH.
SERVER="${ICELATTE_SERVER:-$( [ -x "$ROOT/target/release/icelatte" ] && echo "$ROOT/target/release/icelatte" || echo icelatte )}"
CLI="${ICELATTE_CLI:-$( [ -x "$ROOT/target/release/icelatte-cli" ] && echo "$ROOT/target/release/icelatte-cli" || echo icelatte-cli )}"
if ! command -v -- "$SERVER" >/dev/null 2>&1 || ! command -v -- "$CLI" >/dev/null 2>&1; then
    echo "examples/run.sh: no binary at '$SERVER' or '$CLI' — build them: cargo build --release -p icelatte -p icelatte-cli" >&2
    exit 2
fi
# Absolute: the walkthrough changes its directory.
SERVER="$(cd "$(dirname "$(command -v -- "$SERVER")")" && pwd)/$(basename "$(command -v -- "$SERVER")")"
CLI="$(cd "$(dirname "$(command -v -- "$CLI")")" && pwd)/$(basename "$(command -v -- "$CLI")")"

WORK="$(mktemp -d)"
SERVE_PID=""

cleanup() {
    if [ -n "$SERVE_PID" ] && kill -0 "$SERVE_PID" 2>/dev/null; then
        kill -TERM "$SERVE_PID" 2>/dev/null || true
        wait "$SERVE_PID" 2>/dev/null || true
    fi
    rm -rf "$WORK"
}
trap cleanup EXIT

fail() {
    echo "examples/run.sh: $1" >&2
    cat "$2" >&2
    exit 1
}

# `has REGEX FILE`: the answer carries a line the tutorial shows.
has() {
    grep -Eq -- "$1" "$2" || fail "no line matches \`$1'" "$2"
}

# `lacks REGEX FILE`: the answer carries no such line.
lacks() {
    ! grep -Eq -- "$1" "$2" || fail "a line matches \`$1'" "$2"
}

# The tutorials name a node by its reference (a UUID in version 4's layout):
# the first host of the telemetry tutorial, 00000000-0000-4000-8000-000000000001;
# its probe, 00000000-0000-4000-8000-000000000002.
# The workflow tutorial's tasks, 00000000-0000-4000-8000-000000000002 and
# 00000000-0000-4000-8000-000000000003, are the sources its blockers name.

# `count N REGEX FILE`: exactly N lines match.
count() {
    [ "$(grep -Ec -- "$2" "$3")" -eq "$1" ] || fail "expected $1 lines matching \`$2'" "$3"
}

echo "==> 1. The quickstart walkthrough"
ICELATTE_SERVER="$SERVER" ICELATTE_CLI="$CLI" "$HERE/quickstart/quickstart.sh" > "$WORK/quickstart.out"
has '^### 9\. Local administration' "$WORK/quickstart.out"

echo "==> 2. A Host for the tutorials"
mkdir -p "$WORK/run"
chmod 0700 "$WORK/run"
export XDG_RUNTIME_DIR="$WORK/run"
PW="examples-pass"
printf '%s\n' "$PW" | "$SERVER" init --dir "$WORK/host" --profile dev --password-stdin > "$WORK/init.out"
SOCK="$(awk '/^socket/{print $2}' "$WORK/init.out")"
"$SERVER" serve --dir "$WORK/host" > "$WORK/serve.out" 2> "$WORK/serve.err" &
SERVE_PID=$!
for _ in $(seq 1 200); do
    if [ -S "$SOCK" ] && grep -q 'serving ' "$WORK/serve.out" 2>/dev/null; then
        break
    fi
    sleep 0.05
done
grep -q 'serving ' "$WORK/serve.out"
export ICELATTE_PASSWORD="$PW"

# `on DATABASE command…`: one command of a tutorial, on its database.
on() {
    local db="$1"
    shift
    "$CLI" --connect "icelatte://admin@/$db?host=$SOCK" "$@"
}

# `fresh KEY`: a database nothing holds, served at once.
fresh() {
    on demo database create "$1" > /dev/null
}

echo "==> 3. The workflow tutorial: a guard, an aggregation, a derived state"
fresh workflow
on workflow schema plan "$HERE/workflow/schema.txt" > "$WORK/plan.out"
lacks ' false ' "$WORK/plan.out"
on workflow schema apply "$HERE/workflow/schema.txt" > /dev/null
on workflow script "$HERE/workflow/tasks.txt" > "$WORK/workflow.out"
has '^unmet_rule     settle      requirement `all_tasks_done` unmet for transition `settle`$' "$WORK/workflow.out"
has '^pending_guard  settle      guard pending for `settle`: source 00000000-0000-4000-8000-000000000002 must reach `done`$' "$WORK/workflow.out"
has '^pending_guard  settle      guard pending for `settle`: source 00000000-0000-4000-8000-000000000003 must reach `done`$' "$WORK/workflow.out"
has '^state   closed$' "$WORK/workflow.out"
has '^title  "Release 1.0"$' "$WORK/workflow.out"
has 'guard_fired +guard fired `settle` active → closed +guard$' "$WORK/workflow.out"

echo "==> 4. The workflow tutorial: a deadline fires by itself"
fresh deadline
on deadline schema apply "$HERE/workflow/deadline-schema.txt" > /dev/null
on deadline script "$HERE/workflow/deadline-create.txt" > "$WORK/deadline-create.out"
has '^state   open$' "$WORK/deadline-create.out"
sleep 3
on deadline script "$HERE/workflow/deadline-read.txt" > "$WORK/deadline-read.out"
has '^state   overdue$' "$WORK/deadline-read.out"
has 'deadline_fired  `kickoff`'"'"'s deadline fired `overdue` open → overdue  timer$' "$WORK/deadline-read.out"

echo "==> 5. The telemetry tutorial: vectors, aligned cursors, kernels"
fresh telemetry
on telemetry schema apply "$HERE/telemetry/schema.txt" > /dev/null
on telemetry script "$HERE/telemetry/samples.txt" > "$WORK/telemetry.out"
has '^cpu      3      0        2       0:0.12 1:0.3 2:0.05  0:0.12 1:0.3 2:0.05$' "$WORK/telemetry.out"
# The last sample (0.05) is listed three times — the column cursor, `latest`,
# and the second of `top:2:greatest`. Columns are padded to the widest value,
# so the checks allow any run of spaces between them.
count 3 '^00000000-0000-4000-8000-000000000001 +2 +[0-9]+ +0\.05[[:space:]]*$' "$WORK/telemetry.out"
count 1 '^00000000-0000-4000-8000-000000000001 +2 +[0-9]+ +0\.1566' "$WORK/telemetry.out"
count 1 '^00000000-0000-4000-8000-000000000001 +2 +[0-9]+ +1[[:space:]]*$' "$WORK/telemetry.out"
# The two rows the `--where` filter keeps are the unfiltered cursor's first
# two: both cursors print them, so four lines match.
count 4 '^00000000-0000-4000-8000-000000000001 +[01] +0\.(12|3)@[0-9]+ +(40|44)@[0-9]+[[:space:]]*$' "$WORK/telemetry.out"
count 3 '^00000000-0000-4000-8000-000000000002 +(1000000|1500000|2000000) +[0-9]+ +(42|55|38)[[:space:]]*$' "$WORK/telemetry.out"

echo "==> every example answered what its tutorial shows"
