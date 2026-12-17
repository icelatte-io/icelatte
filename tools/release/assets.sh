#!/usr/bin/env bash
# What a release carries, built from the tree that is checked out
# (`engineering/docs-delivery.md` §4; DEC-64, DEC-65):
#
#   icelatte-docs-<tag>.tar.gz and .sha256              the documentation bundle, reproducible
#   icelatte-<tag>-<target triple>.tar.gz and .sha256   the binaries, static, one archive per platform
#   install.sh                                          the bootstrap, with the release's version and
#                                                       its platforms written in, at the release's address
#   SHA256SUMS                                          every one of the above, once
#
#   tools/release/assets.sh docs DIST TAG COMMIT DATE
#   tools/release/assets.sh binaries DIST TAG COMMIT TARGET
#   tools/release/assets.sh finish DIST TAG
#
# TAG defaults to `v` and the workspace's version; DATE is the day of the release,
# YYYY-MM-DD, an input of the documentation's builder. `binaries` builds one
# platform, on a runner of that platform; the workflow of the tag runs it once
# per platform, a leg each, and `finish` joins what the legs built. A rehearsal
# runs the three and keeps DIST as artifacts of the run. Nothing here touches
# a release.
set -eu

fail() {
    echo "assets.sh: $1" >&2
    exit 1
}

# The workspace's version: the one number, in `Cargo.toml`.
workspace_version() {
    sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1
}

# A `v…` tag names the assets; any other ref (a branch, in a rehearsal) is
# named by the workspace's version, for its tree is what is built.
normalize_tag() {
    case "$TAG" in
        v[0-9]*) ;;
        *) TAG="v$(workspace_version)" ;;
    esac
}

# The documentation bundle of exactly this commit, its gate passed first.
docs() {
    DIST="${1:?an output directory}"
    TAG="${2:-}"
    COMMIT="${3:-$(git rev-parse HEAD)}"
    DATE="${4:-$(git log -1 --format=%cs "$COMMIT" 2>/dev/null || date +%F)}"
    normalize_tag
    mkdir -p "$DIST"
    python3 tools/docs/docs.py check
    python3 tools/docs/docs.py bundle --out "$DIST/icelatte-docs-$TAG.tar.gz" --tag "$TAG" --commit "$COMMIT" --date "$DATE"
    # The digest beside a file names it alone, as `sha256sum -c` reads it beside it.
    (cd "$DIST" && sha256sum "icelatte-docs-$TAG.tar.gz" > "icelatte-docs-$TAG.tar.gz.sha256")
}

# The binaries of one platform: static, three of them and the bootstrap, under
# one directory named by the tag and the target triple.
binaries() {
    DIST="${1:?an output directory}"
    TAG="${2:-}"
    COMMIT="${3:-$(git rev-parse HEAD)}"
    TARGET="${4:?a target triple}"
    normalize_tag
    case "$TARGET" in
        *-*-*.*) ;;
        *) fail "not a target triple: $TARGET" ;;
    esac
    NAME="icelatte-$TAG-$TARGET"

    mkdir -p "$DIST"
    rustup target add "$TARGET"
    sudo apt-get install -y -qq musl-tools > /dev/null
    cargo build --release --target "$TARGET" -p icelatte -p icelatte-cli -p icelatte-pooler
    STAGE="$(mktemp -d)"
    trap 'rm -rf "$STAGE"' EXIT
    mkdir -p "$STAGE/$NAME/bin"
    for binary in icelatte icelatte-cli icelatte-pooler; do
        install -m 0755 "target/$TARGET/release/$binary" "$STAGE/$NAME/bin/$binary"
    done
    install -m 0644 install.sh "$STAGE/$NAME/install.sh"
    # Sorted, owned by root, at the commit's time: the same tree is the same archive.
    tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="$(git log -1 --format=%cI "$COMMIT")" \
        -czf "$DIST/$NAME.tar.gz" -C "$STAGE" "$NAME"
    (cd "$DIST" && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256")
}

# What the legs built, joined: the bootstrap with the release's version and
# platforms written in, and one list of digests over everything — checked
# first beside each file, as a downloader does.
finish() {
    local dist="${1:?an output directory}" tag="${2:-}" version platforms="" archive triple
    local triples=()
    TAG="$tag"
    normalize_tag
    version="${TAG#v}"
    [ -d "$dist" ] || fail "no output directory at $dist"
    [ -f "$dist/icelatte-docs-$TAG.tar.gz" ] || fail "the documentation bundle icelatte-docs-$TAG.tar.gz is not in $dist: docs runs first"
    # The platforms the release has: one archive, with its checksum, for each.
    for archive in "$dist"/icelatte-"$TAG"-*.tar.gz; do
        [ -f "$archive" ] || fail "no binary archive of $TAG in $dist: binaries runs once per platform first"
        [ -f "$archive.sha256" ] || fail "no checksum beside $archive"
        triple="${archive##*/icelatte-$TAG-}"
        triples+=("${triple%.tar.gz}")
    done
    # x86-64 first, the platform the documentation names first; the rest after it.
    for triple in "${triples[@]}"; do
        if [[ "$triple" == x86_64-* ]]; then
            platforms="$platforms $triple"
        fi
    done
    for triple in $(printf '%s\n' "${triples[@]}" | LC_ALL=C sort); do
        if [[ "$triple" != x86_64-* ]]; then
            platforms="$platforms $triple"
        fi
    done
    platforms="${platforms# }"
    # What the legs built is still what their digests name — checked first,
    # as a downloader does, so that nothing is written over an altered file.
    (cd "$dist" && sha256sum -c --quiet ./*.sha256)
    # The bootstrap a release carries is this tree's, with the release's
    # version as the one installed when none is named and its platforms as
    # those a refusal names — each written into the line that holds it, and
    # each checked to have been written before the copy takes its place: a
    # renamed line fails here, never at a user's terminal.
    rendered="$(mktemp)"
    sed -e "s|^VERSION=\"\${ICELATTE_VERSION:-}\"\$|VERSION=\"\${ICELATTE_VERSION:-$version}\"|" \
        -e "s|^PLATFORMS=\".*\"\$|PLATFORMS=\"$platforms\"|" install.sh > "$rendered"
    grep -qF "VERSION=\"\${ICELATTE_VERSION:-$version}\"" "$rendered" \
        || { rm -f "$rendered"; fail "install.sh no longer carries the line a release's version is written into"; }
    grep -qF "PLATFORMS=\"$platforms\"" "$rendered" \
        || { rm -f "$rendered"; fail "install.sh no longer carries the line a release's platforms are written into"; }
    mv "$rendered" "$dist/install.sh"
    # One list of everything the release carries.
    (cd "$dist" && ls -A | LC_ALL=C sort | grep -v '^SHA256SUMS$' | xargs sha256sum > SHA256SUMS)
    (cd "$dist" && sha256sum -c --quiet SHA256SUMS)
    ls -l "$dist"
}

command="${1:?docs, binaries or finish}"
shift
case "$command" in
    docs) docs "$@" ;;
    binaries) binaries "$@" ;;
    finish) finish "$@" ;;
    *) fail "docs, binaries or finish — not $command" ;;
esac
