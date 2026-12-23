#!/usr/bin/env bash
# The Compose file a user is given is checked against a published image: the
# stack comes up from the image's name alone — no checkout, nothing built —
# the tool connects from a second container, takes a schema and a node, and
# reads the same node after the stack is taken down and brought up again.
#
#   tools/release/check-compose.sh IMAGE
#
# IMAGE is the published name and tag the file's `image:` resolves to
# (ICELATTE_IMAGE is set to it here).
set -euo pipefail
export NO_COLOR=1

fail() {
    echo "check-compose.sh: $1" >&2
    exit 1
}

IMAGE="${1:?an image}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FILE="$ROOT/docker/compose.yaml"
PROJECT="icelatte-compose-check-$$"
export ICELATTE_INIT_PASSWORD="check-compose-pass"

# The file names its image as ICELATTE_IMAGE at ICELATTE_VERSION: the two
# parts of the name it was given (a colon in a registry's address is a port).
name="$IMAGE"
tag="latest"
case "$IMAGE" in
    *:*) candidate="${IMAGE##*:}" ;;
    *) candidate="" ;;
esac
case "$candidate" in
    "" | */*) ;;
    *) name="${IMAGE%:*}"; tag="$candidate" ;;
esac
export ICELATTE_IMAGE="$name"
export ICELATTE_VERSION="$tag"

compose() {
    docker compose -p "$PROJECT" -f "$FILE" "$@"
}

# The client container: the service of the `client` profile, run once.
client() {
    docker compose -p "$PROJECT" -f "$FILE" --profile client run --rm -T client "$@"
}

cleanup() {
    compose down -v --remove-orphans >/dev/null 2>&1 || true
}
trap cleanup EXIT

compose up -d --wait >/dev/null || fail "the stack did not come up from $IMAGE"
client status >/dev/null || fail "the tool does not connect from the client container"
# The guide's schema and tour, given to the client container on its standard input.
client schema apply /dev/stdin < "$ROOT/examples/quickstart/schema.txt" >/dev/null
client script - < "$ROOT/examples/quickstart/tour.txt" >/dev/null
# The tour's second project, by the reference it was given.
SECOND=00000000-0000-4000-8000-000000000002
before="$(client read-node "$SECOND")"

# Taken down and brought up again over the same volumes: the same node.
compose down >/dev/null
compose up -d --wait >/dev/null
after="$(client read-node "$SECOND")"
[ "$before" = "$after" ] || fail "what the stack was told did not survive down and up: before '$before', after '$after'"
echo "$after" | sed -n '1,4p'
echo "check-compose.sh: $IMAGE — the stack comes up, the tool connects, and the data survives down and up"
