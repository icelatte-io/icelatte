#!/usr/bin/env bash
# An image is checked before it is pushed and after it is published: a Host
# starts from it, the tool connects from inside the container, the guide's
# schema and tour run, and — stopped and started again over the same volumes
# — the node read before is the node read after. The binaries in it are the
# release archive's, byte for byte, when the archive is named.
#
#   tools/release/check-image.sh IMAGE [ARCHIVE]
#
# IMAGE is a name Docker can run; ARCHIVE, when named, is the release's
# archive for the image's platform.
set -euo pipefail
export NO_COLOR=1

fail() {
    echo "check-image.sh: $1" >&2
    exit 1
}

IMAGE="${1:?an image}"
ARCHIVE="${2:-}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
NAME="icelatte-check-$$"
PASSWORD="check-image-pass"
VOLS=""
WORK="$(mktemp -d)"

cleanup() {
    docker rm -f "$NAME" >/dev/null 2>&1 || true
    for volume in $VOLS; do
        docker volume rm "$volume" >/dev/null 2>&1 || true
    done
    rm -rf "$WORK"
}
trap cleanup EXIT

for v in data config run; do
    docker volume create "${NAME}-$v" >/dev/null
    VOLS="$VOLS ${NAME}-$v"
done

# A Host from the image, over the volumes, waited for by its health check.
start() {
    docker run -d --name "$NAME" \
        -e ICELATTE_INIT_PASSWORD="$PASSWORD" \
        -v "${NAME}-data:/var/lib/icelatte" \
        -v "${NAME}-config:/etc/icelatte" \
        -v "${NAME}-run:/run/icelatte" \
        "$IMAGE" >/dev/null
    for _ in $(seq 1 150); do
        health="$(docker inspect --format '{{.State.Health.Status}}' "$NAME" 2>/dev/null || echo starting)"
        if [ "$health" = healthy ]; then
            return 0
        fi
        if [ "$health" = unhealthy ]; then
            break
        fi
        sleep 0.2
    done
    docker logs --tail 20 "$NAME" >&2
    fail "the Host did not come up from $IMAGE"
}

# The tool, from inside the container, over its socket — as a client of the
# running Host, never as a second writer of the database.
cli() {
    docker exec \
        -e ICELATTE_PASSWORD="$PASSWORD" \
        -e ICELATTE_URL="icelatte://admin@/demo?host=/run/icelatte/icelatte.sock" \
        "$NAME" /usr/bin/icelatte-cli "$@"
}

start
cli status >/dev/null || fail "the tool does not connect from inside the container"
# Not as root: the server runs as the service user the image made.
[ "$(docker exec "$NAME" /usr/bin/id -u)" != 0 ] || fail "the container runs as root"
docker cp "$ROOT/examples/quickstart/schema.txt" "$NAME:/tmp/schema.txt" >/dev/null
docker cp "$ROOT/examples/quickstart/tour.txt" "$NAME:/tmp/tour.txt" >/dev/null
cli apply schema /tmp/schema.txt >/dev/null
cli script /tmp/tour.txt >/dev/null
# The tour's second project, by the reference it was given.
SECOND=00000000-0000-4000-8000-000000000002
before="$(cli read node "$SECOND")"
# Stopped, removed, started again over the same volumes: what was written is read.
docker stop "$NAME" >/dev/null
docker rm "$NAME" >/dev/null
start
after="$(cli read node "$SECOND")"
[ "$before" = "$after" ] || fail "what the Host was told did not survive a restart: before '$before', after '$after'"
echo "$after" | sed -n '1,4p'

said=" — a Host answers, keeps what it was told"
# The binaries are the ones of the release, by byte.
if [ -n "$ARCHIVE" ]; then
    said="$said, and holds the binaries of the archive"
    [ -f "$ARCHIVE" ] || fail "no archive at $ARCHIVE"
    cid="$(docker create "$IMAGE")"
    docker cp -L "$cid:/usr/bin/icelatte" "$WORK/icelatte" >/dev/null
    docker cp -L "$cid:/usr/bin/icelatte-cli" "$WORK/icelatte-cli" >/dev/null
    docker rm "$cid" >/dev/null
    mkdir -p "$WORK/archive"
    tar -xzf "$ARCHIVE" -C "$WORK/archive" --wildcards '*/bin/icelatte' '*/bin/icelatte-cli'
    for binary in icelatte icelatte-cli; do
        cmp --silent "$WORK/$binary" "$WORK/archive"/*/bin/"$binary" \
            || fail "$binary in $IMAGE is not the one in $ARCHIVE"
    done
fi
echo "check-image.sh: $IMAGE$said"
