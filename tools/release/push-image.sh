#!/usr/bin/env bash
# What the legs pushed by digest becomes: one image of every platform, under
# the tags of the run, on GHCR — the source of truth — and the same image on
# Docker Hub, copied by digest; then every tag is held to the same digest on
# both registries. Nothing is built here, and nothing is pulled.
#
#   tools/release/push-image.sh DIGESTS
#
# DIGESTS holds one file per platform and variant, the way the legs wrote
# them: `amd64-image`, `arm64-image`, `amd64-dev`, `arm64-dev` — each the
# digest of the image a leg pushed to GHCR. Both registries are logged in to
# already.
#
# The tags of a run: on a `v…` tag, the version and the tag, and `latest`
# only for a version without a pre-release label — before `1.0.0` nothing is
# published under `latest` (DEC-66); on a branch, `edge` and the commit. The
# debugging variant carries the suffix `-dev`.
set -euo pipefail

fail() {
    echo "push-image.sh: $1" >&2
    exit 1
}

DIGESTS="${1:?the directory that holds the digests of the legs}"
GHCR=ghcr.io/icelatte-io/icelatte
HUB=icelattedb/icelatte
# The copy is made by crane, one release of it, checked against its checksums.
CRANE_VERSION=v0.22.1
RELEASE="https://github.com/google/go-containerregistry/releases/download/$CRANE_VERSION"

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
[ -n "$version" ] || fail "Cargo.toml names no version"
case "${GITHUB_REF:-}" in
    refs/tags/v*)
        tags=("$version" "v$version")
        case "$version" in
            *-*) ;;
            *) tags+=(latest) ;;
        esac
        ;;
    *) tags=(edge "sha-${GITHUB_SHA:0:7}") ;;
esac

for part in amd64-image arm64-image amd64-dev arm64-dev; do
    [ -s "$DIGESTS/$part" ] || fail "no digest for $part in $DIGESTS: a leg did not push"
done

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
(
    cd "$WORK"
    curl -fsSLO "$RELEASE/go-containerregistry_Linux_x86_64.tar.gz"
    curl -fsSLO "$RELEASE/checksums.txt"
    grep ' go-containerregistry_Linux_x86_64.tar.gz$' checksums.txt | sha256sum -c --quiet
    tar -xzf go-containerregistry_Linux_x86_64.tar.gz crane
)
crane="$WORK/crane"

# The digests of a variant: every platform's, as the address each was pushed to.
sources() {
    local file
    for file in "$DIGESTS"/*"$1"; do
        printf '%s@%s\n' "$GHCR" "$(cat "$file")"
    done
}

for variant in image dev; do
    suffix=""
    [ "$variant" = dev ] && suffix="-dev"
    refs=()
    for tag in "${tags[@]}"; do
        refs+=(-t "$GHCR:$tag$suffix")
    done
    # shellcheck disable=SC2046
    if ! docker buildx imagetools create "${refs[@]}" $(sources "-$variant") > "$WORK/create$variant.log" 2>&1; then
        cat "$WORK/create$variant.log" >&2
        fail "the image of every platform was not made for the variant $variant"
    fi
    # The mirror: the same image, by digest — never a second build.
    for tag in "${tags[@]}"; do
        "$crane" copy "$GHCR:$tag$suffix" "$HUB:$tag$suffix" \
            || fail "$HUB:$tag$suffix did not receive the image"
    done
done

# One digest on both registries, for every tag: said, and kept for the release.
for tag in "${tags[@]}"; do
    for suffix in "" -dev; do
        here="$("$crane" digest "$GHCR:$tag$suffix")"
        there="$("$crane" digest "$HUB:$tag$suffix")"
        [ "$here" = "$there" ] || fail "$tag$suffix is $here on GHCR and $there on Docker Hub"
        echo "$tag$suffix $here"
    done
done
echo "push-image.sh: ${tags[*]} — one image on $GHCR and on $HUB"
