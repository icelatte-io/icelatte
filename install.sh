#!/bin/sh
# IcelatteDB onto the PATH — from a release, from a checkout, or from a
# release archive — and, when asked, as a service.
#
#   sh install.sh                                        # a release's own copy: that release, into ~/.local (root: /usr/local)
#   sh install.sh --prefix /opt/icelatte                # somewhere else (or PREFIX=<dir>)
#   sh install.sh --version <version>                    # another release's archive, by its name
#   sh install.sh --archive icelatte-<tag>-<target triple>.tar.gz
#   sh install.sh --archive https://…/icelatte-<tag>-<target triple>.tar.gz
#   sh install.sh                                        # a checkout's copy, in that checkout: built here
#   sh install.sh --service --user [--tcp <addr>]        # then the Host as a service of this user
#   sudo sh install.sh --service --system [--tcp <addr>] # … or as the system's
#   sh install.sh --dry-run                               # what would be done, nothing done
#
# A release archive holds `icelatte`, `icelatte-cli` and, when the release has
# it, `icelatte-pooler`. Its
# checksum sits beside it — `<archive>.sha256`, the line `sha256sum` writes —
# and an archive without one is refused. The service's password is the
# product's to ask for, on the terminal; it is never an argument here.
# A POSIX shell: `sh install.sh`, or `curl … | sh`.
set -eu

PROGRAM="install.sh"
DRY=0
PREFIX="${PREFIX:-}"
ARCHIVE=""
# The version installed when none is named. This copy names none: the copy a
# release carries has its own written in by `tools/release/assets.sh`, so
# `curl … | sh` installs that release. `ICELATTE_VERSION` names another.
VERSION="${ICELATTE_VERSION:-}"
NAMED=0
SERVICE=0
MODE=""
TCP=""
RELEASES="${ICELATTE_RELEASES:-https://github.com/icelatte-io/icelatte/releases/download}"
# The platforms a release has, by their target triples — said when a platform
# has no archive. A release's copy carries those it has.
PLATFORMS="x86_64-unknown-linux-musl aarch64-unknown-linux-musl"
# What a refusal adds when an address names nothing: the platforms of the
# release it came from.
HINT=""

# The heading of this file is the usage. Piped into `sh`, there is no file
# to read it from.
usage_text() {
    if [ -f "$0" ]; then
        sed -n '2,/^# A POSIX shell/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'
    else
        echo "$PROGRAM: [--prefix <dir>] [--archive <file | URL> | --version <version>] [--service (--user | --system) [--tcp <addr>]] [--dry-run]"
    fi
}

refuse() {
    echo "$PROGRAM: $1" >&2
    exit 2
}

say() {
    echo "$PROGRAM: $1"
}

# One line of a file's first field: what a `.sha256` file names.
expected_sha256() {
    [ -s "$1" ] || refuse "no checksum at $1: an archive is not trusted on its word"
    awk 'NR == 1 { print $1 }' "$1"
}

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum -- "$1" | awk '{ print $1 }'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 -- "$1" | awk '{ print $1 }'
    else
        refuse "neither sha256sum nor shasum is here to check an archive"
    fi
}

# Fetch a URL into a file: curl, else wget. An address that names nothing is
# refused in so many words, with the hint set by the caller.
fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL -o "$2" -- "$1" || refuse "cannot fetch $1 — nothing is at that address, or the network does not reach it$HINT"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O "$2" "$1" || refuse "cannot fetch $1 — nothing is at that address, or the network does not reach it$HINT"
    else
        refuse "neither curl nor wget is here to fetch $1"
    fi
}

# A platform in words: Linux on x86-64, macOS on Apple silicon.
words() {
    case "$1" in
        x86_64-unknown-linux-*) echo "Linux on x86-64" ;;
        aarch64-unknown-linux-*) echo "Linux on ARM64" ;;
        x86_64-apple-darwin) echo "macOS on x86-64" ;;
        aarch64-apple-darwin) echo "macOS on Apple silicon" ;;
        *) echo "$1" ;;
    esac
}

# The platforms a release has, in words, x86-64 first.
platforms() {
    local triple list=""
    for triple in $PLATFORMS; do
        [ -z "$list" ] || list="$list, "
        list="$list$(words "$triple")"
    done
    echo "$list"
}

# The target triple of a release archive's name: the libc and the ABI in it.
# Linux is built static, on musl — one archive runs on every distribution;
# macOS is Apple's. A platform no archive is named for, or one this release
# has none for, is refused naming those it has — before anything is fetched.
target() {
    local machine system triple
    machine="$(uname -m)"
    system="$(uname -s)"
    case "$machine" in
        x86_64 | amd64) machine=x86_64 ;;
        aarch64 | arm64) machine=aarch64 ;;
        *) refuse "no release archive is named for $system on $machine — this release has: $(platforms)" ;;
    esac
    case "$system" in
        Linux) triple="$machine-unknown-linux-musl" ;;
        Darwin) triple="$machine-apple-darwin" ;;
        *) refuse "no release archive is named for $system on $machine — this release has: $(platforms)" ;;
    esac
    case " $PLATFORMS " in
        *" $triple "*) ;;
        *) refuse "this release has no archive for $(words "$triple") — it has: $(platforms)" ;;
    esac
    echo "$triple"
}

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix)
            [ $# -ge 2 ] || refuse "--prefix needs a directory"
            PREFIX="$2"
            shift 2
            ;;
        --prefix=*)
            PREFIX="${1#--prefix=}"
            shift
            ;;
        --archive)
            [ $# -ge 2 ] || refuse "--archive needs a file or a URL"
            ARCHIVE="$2"
            shift 2
            ;;
        --version)
            [ $# -ge 2 ] || refuse "--version needs a version"
            VERSION="$2"
            NAMED=1
            shift 2
            ;;
        --service)
            SERVICE=1
            shift
            ;;
        --user | --system)
            MODE="${1#--}"
            shift
            ;;
        --tcp)
            [ $# -ge 2 ] || refuse "--tcp needs an address"
            TCP="$2"
            shift 2
            ;;
        --dry-run)
            DRY=1
            shift
            ;;
        --help | -h)
            usage_text
            exit 0
            ;;
        *)
            refuse "unexpected argument '$1' (--help lists every one)"
            ;;
    esac
done

[ -n "$ARCHIVE" ] && [ "$NAMED" -eq 1 ] && refuse "--archive and --version name one source: one of them"
# A release's address that names nothing — a release withdrawn, a network
# that does not reach it — is refused saying which it came from.
[ -z "$VERSION" ] || HINT=" — this release has: $(platforms)"
[ -n "$ARCHIVE" ] || [ -z "$VERSION" ] || ARCHIVE="$RELEASES/v${VERSION#v}/icelatte-v${VERSION#v}-$(target).tar.gz"
[ "$SERVICE" -eq 1 ] || [ -z "$MODE" ] || refuse "--$MODE says which service: it needs --service"
[ "$SERVICE" -eq 0 ] || [ -n "$MODE" ] || refuse "--service needs --user or --system"
[ "$SERVICE" -eq 1 ] || [ -z "$TCP" ] || refuse "--tcp is the service's: it needs --service"
[ -n "$PREFIX" ] || case "$(id -u)" in
    0) PREFIX=/usr/local ;;
    *) [ -n "${HOME:-}" ] || refuse "no home directory for ~/.local: name one with --prefix <dir>"
        PREFIX="$HOME/.local" ;;
esac
case "$PREFIX" in
    /*) ;;
    *) refuse "--prefix is absolute: '$PREFIX' is not" ;;
esac

# The directory of this script when it is a checkout's, else the working
# directory when that is one: `curl … | sh` has no script path to go by.
CHECKOUT=""
for dir in "$(cd "$(dirname "$0")" && pwd)" "$PWD"; do
    if [ -f "$dir/Cargo.toml" ] && [ -d "$dir/crates/icelatte" ]; then
        CHECKOUT="$dir"
        break
    fi
done

# The service's command, in the positional parameters: a POSIX shell has
# no arrays, and the arguments are parsed by now.
if [ "$SERVICE" -eq 1 ]; then
    set -- service install "--$MODE"
    [ -z "$TCP" ] || set -- "$@" --tcp "$TCP"
else
    set --
fi

if [ "$DRY" -eq 1 ]; then
    # Decided to the end before a line is said: a refusal leaves no half of
    # a report behind.
    if [ -n "$ARCHIVE" ]; then
        SOURCE="the archive $ARCHIVE — its checksum beside it, checked first"
    elif [ -n "$CHECKOUT" ]; then
        SOURCE="the checkout $CHECKOUT: cargo build --release -p icelatte -p icelatte-cli"
    else
        refuse "no archive and no checkout here: name one with --archive <file | URL> or --version <version>, pipe the copy a release carries (https://github.com/icelatte-io/icelatte/releases/download/v<version>/install.sh | sh — the releases page lists them), or run this script from a checkout"
    fi
    case ":$PATH:" in
        *":$PREFIX/bin:"*) ON_PATH="is on the PATH" ;;
        *) ON_PATH="is not on the PATH — add it: export PATH=\"$PREFIX/bin:\$PATH\"" ;;
    esac
    if [ "$SERVICE" -eq 1 ]; then
        ASKED="$PREFIX/bin/icelatte $*"
    else
        ASKED="none asked for (--service --user | --system)"
    fi
    echo "dry run — nothing is done:"
    echo "  source      $SOURCE"
    echo "  install     $PREFIX/bin/icelatte, $PREFIX/bin/icelatte-cli, $PREFIX/bin/icelatte-pooler"
    echo "  PATH        $PREFIX/bin $ON_PATH"
    echo "  service     $ASKED"
    exit 0
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# The binaries of a directory tree: exactly one of each by its name, wherever
# the archive keeps them. `icelatte` and `icelatte-cli` are the release's;
# `icelatte-pooler` is taken when the archive has it.
FOUND=""
from_tree() {
    local name found
    for name in icelatte icelatte-cli icelatte-pooler; do
        found="$(find "$1" -mindepth 1 -maxdepth 4 -type f -name "$name")"
        if [ -z "$found" ]; then
            [ "$name" = icelatte-pooler ] || refuse "no $name in the archive"
            continue
        fi
        [ "$(printf '%s\n' "$found" | wc -l)" -eq 1 ] || refuse "more than one $name in the archive"
        FOUND="$FOUND$found
"
    done
}

if [ -n "$ARCHIVE" ]; then
    case "$ARCHIVE" in
        *://*)
            fetch "$ARCHIVE.sha256" "$WORK/archive.tar.gz.sha256"
            fetch "$ARCHIVE" "$WORK/archive.tar.gz"
            ARCHIVE="$WORK/archive.tar.gz"
            ;;
    esac
    [ -f "$ARCHIVE" ] || refuse "no archive at $ARCHIVE"
    [ -f "$ARCHIVE.sha256" ] || refuse "no checksum beside $ARCHIVE ($ARCHIVE.sha256)"
    expected="$(expected_sha256 "$ARCHIVE.sha256")"
    found="$(sha256_of "$ARCHIVE")"
    [ "$expected" = "$found" ] || refuse "$ARCHIVE is not what its checksum names (expected $expected, found $found)"
    say "the archive's checksum matches"
    # Nothing of an archive leaves its directory, or overwrites a file: the
    # list is read first. (The loop runs in a pipeline's sub-shell: a refusal
    # there is the pipeline's status, and `set -e` ends the script on it.)
    entries="$(tar -tzf "$ARCHIVE")" || refuse "$ARCHIVE is not an archive tar reads"
    printf '%s\n' "$entries" | while IFS= read -r entry; do
        case "$entry" in
            /* | */../* | ../* | */..) refuse "the archive has an entry outside its tree: $entry" ;;
        esac
    done
    mkdir "$WORK/tree"
    tar -xzf "$ARCHIVE" -C "$WORK/tree"
    from_tree "$WORK/tree"
elif [ -n "$CHECKOUT" ]; then
    say "building the release binaries of $CHECKOUT"
    (cd "$CHECKOUT" && cargo build --release -p icelatte -p icelatte-cli)
    FOUND="$CHECKOUT/target/release/icelatte
$CHECKOUT/target/release/icelatte-cli
"
    [ -x "$CHECKOUT/target/release/icelatte" ] && [ -x "$CHECKOUT/target/release/icelatte-cli" ] || refuse "the build left no binaries under $CHECKOUT/target/release"
else
    refuse "no archive and no checkout here: name one with --archive <file | URL> or --version <version>, pipe the copy a release carries (https://github.com/icelatte-io/icelatte/releases/download/v<version>/install.sh | sh — the releases page lists them), or run this script from a checkout"
fi

mkdir -p "$PREFIX/bin"
printf '%s' "$FOUND" | while IFS= read -r binary; do
    [ -x "$binary" ] || refuse "$binary is not executable"
    install -m 0755 -- "$binary" "$PREFIX/bin/$(basename "$binary")"
done
# Installed is what runs: every binary is asked its version — one line each.
INSTALLED=""
for binary in icelatte icelatte-cli icelatte-pooler; do
    [ -x "$PREFIX/bin/$binary" ] && INSTALLED="$INSTALLED $PREFIX/bin/$binary,"
done
# Asked in an order that leaves the tool's line in hand for the report; a
# binary the archive did not hold is not asked.
for binary in icelatte icelatte-pooler icelatte-cli; do
    [ -x "$PREFIX/bin/$binary" ] || continue
    version="$("$PREFIX/bin/$binary" --version)" || refuse "$PREFIX/bin/$binary does not run here"
done
say "installed:${INSTALLED%,} ($version)"
case ":$PATH:" in
    *":$PREFIX/bin:"*) ;;
    *) say "$PREFIX/bin is not on the PATH — add it: export PATH=\"$PREFIX/bin:\$PATH\"" ;;
esac

if [ "$SERVICE" -eq 1 ]; then
    # The password of the first subject: the product asks for it on the
    # terminal, or reads one line of the standard input with --password-stdin.
    rm -rf "$WORK"
    trap - EXIT
    exec "$PREFIX/bin/icelatte" "$@"
fi
