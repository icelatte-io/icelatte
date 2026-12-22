#!/usr/bin/env bash
# An archive is checked where it was built, before it is attached to a
# release: it opens, its binaries are static and name the release's version,
# and the guide's walkthrough and the tutorials run against them — the first
# answer that differs from what the tutorials show fails the check.
#
#   tools/release/check-archive.sh ARCHIVE VERSION
#
# ARCHIVE is `icelatte-<tag>-<target triple>.tar.gz`; VERSION is what its
# binaries print to `--version`.
set -euo pipefail

fail() {
    echo "check-archive.sh: $1" >&2
    exit 1
}

ARCHIVE="${1:?an archive}"
VERSION="${2:?the version the binaries print}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

[ -f "$ARCHIVE" ] || fail "no archive at $ARCHIVE"
tar -xzf "$ARCHIVE" -C "$WORK"
BIN=""
for candidate in "$WORK"/*/bin; do
    [ -d "$candidate" ] || continue
    [ -z "$BIN" ] || fail "more than one tree in $ARCHIVE"
    BIN="$candidate"
done
[ -n "$BIN" ] || fail "no bin/ under one directory in $ARCHIVE"

# Static: nothing is needed from the system the binaries run on — one archive
# for every distribution, and the base of an image that is no distribution.
for binary in icelatte icelatte-cli icelatte-pooler; do
    [ -x "$BIN/$binary" ] || fail "no $binary in $ARCHIVE"
    if readelf -d "$BIN/$binary" | grep -q NEEDED; then
        fail "$binary needs a library of the system it runs on: $(readelf -d "$BIN/$binary" | grep NEEDED | tr -s ' ' | tr '\n' ';')"
    fi
done
# The version is the release's: the first two words of the first line.
for binary in icelatte icelatte-cli icelatte-pooler; do
    first="$("$BIN/$binary" --version)"
    first="${first%%$'\n'*}"
    # shellcheck disable=SC2086
    set -- $first
    [ "$1" = "$binary" ] && [ "$2" = "$VERSION" ] || fail "$binary --version says \"$first\", not \"$binary $VERSION\""
done

# The guide and the tutorials, against these binaries and nothing else.
if ! NO_COLOR=1 ICELATTE_SERVER="$BIN/icelatte" ICELATTE_CLI="$BIN/icelatte-cli" \
    "$ROOT/examples/run.sh" > "$WORK/examples.out" 2>&1; then
    cat "$WORK/examples.out" >&2
    fail "the guide or a tutorial did not run as documented against $ARCHIVE"
fi
echo "check-archive.sh: $ARCHIVE — static, $VERSION, the guide and the tutorials run"
