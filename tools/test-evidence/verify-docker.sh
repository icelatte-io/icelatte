#!/usr/bin/env bash
# T-518 / T-523 end-to-end Docker acceptance: stages a directory shaped for
# the run (release binaries + docker/ + examples/ only, no source) and drives
# the stack; a directory of that shape may be passed as $1.
#
#   tools/test-evidence/verify-docker.sh               # stage from release build
#   tools/test-evidence/verify-docker.sh /path/to/dir  # a directory of that shape
#
# What the script prints is the transcript of the run — its stages, and at
# the end the server container's own log (T-426). The audit kit carries no
# Docker file since 2026-12-19 and keeps no transcript of this run.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DOCKER="$ROOT/docker"
QUICKSTART="$ROOT/examples/quickstart"
PROJECT="icelatte-verify-$$"
STAGE=""
KIT_DIR=""
BUILT_TAG=""

cleanup() {
    local rc=$?
    if [ -n "$KIT_DIR" ] && [ -f "$KIT_DIR/docker/docker-compose.yml" ]; then
        ICELATTE_INIT_PASSWORD=dummy docker compose -p "$PROJECT" -f "$KIT_DIR/docker/docker-compose.yml" --profile client down -v --remove-orphans >/dev/null 2>&1 || true
    fi
    if [ -n "$BUILT_TAG" ]; then
        docker rmi "$BUILT_TAG" >/dev/null 2>&1 || true
    fi
    if [ -n "$STAGE" ] && [ -d "$STAGE" ]; then
        rm -rf "$STAGE"
    fi
    exit "$rc"
}
trap cleanup EXIT

if [ "$#" -ge 1 ]; then
    KIT_DIR="$(cd "$1" && pwd)"
    VERSION="$("$KIT_DIR/icelatte-cli" --version | awk '{print $NF}')"
else
    SERVER_BIN="$ROOT/target/release/icelatte"
    CLI_BIN="$ROOT/target/release/icelatte-cli"
    if [ ! -x "$SERVER_BIN" ] || [ ! -x "$CLI_BIN" ]; then
        echo "build release binaries first: cargo build --release -p icelatte -p icelatte-cli" >&2
        exit 2
    fi
    VERSION="$("$CLI_BIN" --version | awk '{print $NF}')"
    STAGE="$(mktemp -d /tmp/opencode/docker-kit-XXXXXX)"
    KIT_DIR="$STAGE"
    mkdir -p "$KIT_DIR/docker" "$KIT_DIR/examples"
    cp "$SERVER_BIN" "$KIT_DIR/icelatte"
    cp "$CLI_BIN" "$KIT_DIR/icelatte-cli"
    for f in Dockerfile entrypoint.sh docker-compose.yml; do
        sed "s|{{VERSION}}|$VERSION|g" "$DOCKER/$f" > "$KIT_DIR/docker/$f"
    done
    chmod 0755 "$KIT_DIR/docker/entrypoint.sh"
    cp "$DOCKER/.dockerignore" "$KIT_DIR/.dockerignore"
    cp "$QUICKSTART/schema.txt" "$QUICKSTART/tour.txt" "$KIT_DIR/examples/"
fi

# The image is Alpine: the binaries the kit carries must be static, or they
# will not run in it — said here, with the way out.
ROOT_FOR_CHECK="$(cd "$(dirname "$0")/../.." && pwd)"
if [ -f "$ROOT_FOR_CHECK/docker/static-or-refuse.sh" ]; then
    "$ROOT_FOR_CHECK/docker/static-or-refuse.sh" "$KIT_DIR/icelatte" "$KIT_DIR/icelatte-cli"
fi

BUILT_TAG="icelatte:${VERSION}"
COMPOSE="docker compose -p $PROJECT -f $KIT_DIR/docker/docker-compose.yml"
TEST_PW="docker-audit-s3cret-$$"

echo "==> 1. Build image $BUILT_TAG from kit directory alone"
ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE build

echo "==> 2. Verify empty volume without ICELATTE_INIT_PASSWORD refuses cleanly (exit 2)"
set +e
no_pw_out="$(docker run --rm "$BUILT_TAG" serve 2>&1)"
no_pw_rc=$?
set -e
if [ "$no_pw_rc" -ne 2 ]; then
    echo "expected exit 2 without password, got $no_pw_rc: $no_pw_out" >&2
    exit 1
fi
echo "$no_pw_out" | grep -q "ICELATTE_INIT_PASSWORD"

echo "==> 3. Launch server via docker compose up -d --wait"
ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE up -d --wait

echo "==> 4. Verify non-root service user, PID 1 is icelatte serve, and secret absent from /proc/1/environ"
uid="$(ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE exec -T icelatte id -u)"
uname_out="$(ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE exec -T icelatte id -un)"
if [ "$uid" = "0" ] || [ "$uname_out" != "icelatte" ]; then
    echo "expected non-root user icelatte, got uid=$uid user=$uname_out" >&2
    exit 1
fi
pid1_cmd="$(ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE exec -T icelatte sh -c 'tr "\0" " " < /proc/1/cmdline')"
echo "$pid1_cmd" | grep -q "/usr/bin/icelatte serve"
pid1_env="$(ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE exec -T icelatte sh -c 'tr "\0" "\n" < /proc/1/environ')"
if echo "$pid1_env" | grep -q "ICELATTE_INIT_PASSWORD"; then
    echo "ICELATTE_INIT_PASSWORD leaked into PID 1 environment" >&2
    exit 1
fi

run_client() {
    ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE run --rm -T client "$@"
}

echo "==> 5. Connect from ANOTHER container (TCP + STARTTLS) and run the guide's sequence"
# A node is named by its reference: the tour's second project, and the node
# the shell below creates, by the references they are given.
TOUR_SECOND=00000000-0000-4000-8000-000000000002
SHELL_NODE=00000000-0000-4000-8000-000000000003
out="$(run_client status)"
echo "$out" | grep -q "demo"
out="$(run_client list databases)"
echo "$out" | grep -q "demo"
out="$(run_client plan schema /work/schema.txt)"
echo "$out" | grep -q "true"
out="$(run_client apply schema /work/schema.txt)"
echo "$out" | grep -q "schema_epoch"
out="$(run_client script /work/tour.txt)"
echo "$out" | grep -q "Second project"

node1_json="$(run_client --format json read node "$TOUR_SECOND")"
echo "$node1_json" | grep -q '"state":"running"'
echo "$node1_json" | grep -q '"amount":10'

echo "==> 6. Interactive shell and piped script - from the client container"
shell_out="$(printf '.help\nbegin txn\ncreate node from_docker of type project in graph pm with reference %s set title "FromDockerShell"\ncommit txn\n.quit\n' "$SHELL_NODE" \
    | ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE run --rm -T client --format json shell)"
echo "$shell_out" | grep -q "LIVE WATCHES"
echo "$shell_out" | grep -q '"txn":"committed"'

piped_out="$(printf 'read node %s\n' "$SHELL_NODE" \
    | ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE run --rm -T client --format json script -)"
echo "$piped_out" | grep -q '"FromDockerShell"'

echo "==> 7. A database made over the wire (served at once) + verify_full TLS with generated cert"
created_out="$(run_client --format json create database second)"
echo "$created_out" | grep -q '"served":"at once"'
out="$(run_client --connect "icelatte://admin@icelatte:7432/second?tls=require" --format json status)"
echo "$out" | grep -q '"key":"second"'

CERT_TMP="$(mktemp /tmp/opencode/docker-cert-XXXXXX.pem)"
trap 'rm -f "$CERT_TMP"; cleanup' EXIT
ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE cp icelatte:/var/lib/icelatte/tls/server-cert.pem "$CERT_TMP"
verified="$(ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE run --rm -T \
    -v "$CERT_TMP:/tmp/server-cert.pem:ro" \
    -e "ICELATTE_URL=icelatte://admin@icelatte:7432/demo?tls=verify_full&tls_ca=/tmp/server-cert.pem" \
    client --format json read node "$TOUR_SECOND")"
echo "$verified" | grep -q '"state":"running"'

# The server container's own log, kept for the transcript: `down` takes the
# container, and its log with it.
server_log_first="$(ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE logs --no-color --no-log-prefix icelatte 2>&1 || true)"

echo "==> 8. Volume persistence across docker compose down && up"
ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE down
ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE up -d --wait
persisted="$(run_client --format json read node "$TOUR_SECOND")"
echo "$persisted" | grep -q '"state":"running"'
echo "$persisted" | grep -q '"amount":10'
out="$(run_client --format json read node "$SHELL_NODE")"
echo "$out" | grep -q '"FromDockerShell"'
out="$(run_client list databases)"
echo "$out" | grep -q "second"

echo "==> 9. The server container's own log: what the stages above made it write"
echo "--- first run, up to docker compose down ---"
printf '%s\n' "$server_log_first"
echo "--- second run, after docker compose up ---"
ICELATTE_INIT_PASSWORD="$TEST_PW" $COMPOSE logs --no-color --no-log-prefix icelatte 2>&1 || true

echo "==> ALL DOCKER ACCEPTANCE CHECKS PASSED ($BUILT_TAG)"
