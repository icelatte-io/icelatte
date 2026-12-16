#!/usr/bin/env bash
# What a release carries, built from the tree that is checked out
# (`engineering/docs-delivery.md` §4; DEC-64):
#
#   icelatte-docs-<tag>.tar.gz and .sha256          the documentation bundle, reproducible
#   icelatte-<tag>-<target triple>.tar.gz and .sha256   the binaries, static, for Linux x86-64
#   install.sh                                       the bootstrap, at the release's address
#
#   tools/release/assets.sh DIST [TAG] [COMMIT] [DATE]
#
# TAG defaults to `v` and the workspace's version; DATE is the day of the release,
# YYYY-MM-DD, an input of the documentation's builder. The workflow of the tag
# runs this and attaches DIST to the release; a rehearsal runs it and keeps DIST
# as artifacts of the run. Nothing here touches a release.
set -eu
DIST="${1:?an output directory}"
VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
# A `v…` tag names the assets; any other ref (a branch, in a rehearsal) is
# named by the workspace's version, for its tree is what is built.
TAG="${2:-v$VERSION}"
case "$TAG" in
    v[0-9]*) ;;
    *) TAG="v$VERSION" ;;
esac
COMMIT="${3:-$(git rev-parse HEAD)}"
DATE="${4:-$(git log -1 --format=%cs "$COMMIT" 2>/dev/null || date +%F)}"
TARGET=x86_64-unknown-linux-musl
NAME="icelatte-$TAG-$TARGET"

mkdir -p "$DIST"
python3 tools/docs/docs.py check
python3 tools/docs/docs.py bundle --out "$DIST/icelatte-docs-$TAG.tar.gz" --tag "$TAG" --commit "$COMMIT" --date "$DATE"
# The digest beside a file names it alone, as `sha256sum -c` reads it beside it.
(cd "$DIST" && sha256sum "icelatte-docs-$TAG.tar.gz" > "icelatte-docs-$TAG.tar.gz.sha256")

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
install -m 0644 install.sh "$DIST/install.sh"
# What the release carries is what the digests name: checked once more, as a
# downloader does, beside the files.
(cd "$DIST" && sha256sum -c --quiet ./*.sha256)
ls -l "$DIST"
