#!/usr/bin/env bash
# The image is Alpine: a binary that needs the libraries of a glibc system
# does not run in it. Said here, with the way out, before Docker says less.
#
#   docker/static-or-refuse.sh BINARY…
set -eu
way_out="build it static — rustup target add x86_64-unknown-linux-musl, then cargo build --release --target x86_64-unknown-linux-musl, with musl-tools installed — or start a published image: docker compose -f docker/compose.yaml up -d --wait"
for binary in "$@"; do
    if command -v readelf >/dev/null 2>&1 && readelf -d "$binary" 2>/dev/null | grep -q NEEDED; then
        echo "static-or-refuse.sh: $binary needs the libraries of this system, and the image is Alpine: it would not run in it" >&2
        echo "static-or-refuse.sh: $way_out" >&2
        exit 2
    fi
done
