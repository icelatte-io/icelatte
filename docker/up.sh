#!/usr/bin/env bash
# The IcelatteDB server and client image, built from local release binaries,
# and the Compose stack of docker/.
#
#   cargo build --release --target x86_64-unknown-linux-musl -p icelatte -p icelatte-cli
#   export ICELATTE_INIT_PASSWORD=change-me
#   docker/up.sh up -d --wait
#   docker/up.sh run --rm client status
#   docker/up.sh run --rm client apply schema /work/schema.txt
#   docker/up.sh run --rm client script /work/tour.txt
#   docker/up.sh down
#
# Every argument is docker compose's. The image builds from a directory that
# holds the two binaries beside docker/ and examples/ — the layout of a
# release package — so this script stages that directory under target/docker
# (ICELATTE_DOCKER_STAGE moves it) and runs compose there. The binaries are
# ICELATTE_SERVER and ICELATTE_CLI when named, else the release build; the
# image is Alpine, so they must be built static — or the published image is
# started instead: docker compose -f docker/compose.yaml up -d --wait.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
STAGE="${ICELATTE_DOCKER_STAGE:-$ROOT/target/docker}"
SERVER="$ROOT/target/release/icelatte"
CLI="$ROOT/target/release/icelatte-cli"
PROJECT="${ICELATTE_PROJECT:-icelatte}"

if [ ! -x "$SERVER" ] || [ ! -x "$CLI" ]; then
    echo "docker/up.sh: build the release binaries first: cargo build --release -p icelatte -p icelatte-cli" >&2
    exit 2
fi
# The image is Alpine: the binaries must be static, or they will not run in it.
SERVER="${ICELATTE_SERVER:-$SERVER}"
CLI="${ICELATTE_CLI:-$CLI}"
"$ROOT/docker/static-or-refuse.sh" "$SERVER" "$CLI"
VERSION="$("$CLI" --version | awk '{print $NF}')"

mkdir -p "$STAGE/docker" "$STAGE/examples"
cp "$SERVER" "$STAGE/icelatte"
cp "$CLI" "$STAGE/icelatte-cli"
for f in Dockerfile entrypoint.sh docker-compose.yml; do
    sed "s|{{VERSION}}|$VERSION|g" "$ROOT/docker/$f" > "$STAGE/docker/$f"
done
chmod 0755 "$STAGE/docker/entrypoint.sh"
cp "$ROOT/docker/.dockerignore" "$STAGE/.dockerignore"
cp "$ROOT/examples/quickstart/schema.txt" "$ROOT/examples/quickstart/tour.txt" "$STAGE/examples/"

exec docker compose -p "$PROJECT" -f "$STAGE/docker/docker-compose.yml" "$@"
