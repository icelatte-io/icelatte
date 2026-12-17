"""T-430.5 (the binaries without a toolchain) mutants: `install.sh` (I) and
`tools/release/assets.sh` (A), run by the bootstrap's tests through `sh`
(`LS`): they read both scripts from the copy and run them.

Not mutated, and why:
  - `tools/release/check-archive.sh`: it needs an archive built for a real
    platform and a Host that serves — it runs on the runner of that
    platform, in the workflow, and is rehearsed there (as `T-430.4` was);
  - `tools/release/assets.sh`'s `docs` and `binaries`: a build of the
    workspace and the documentation bundle's builder, each with its own
    tests (`ci_workflow` holds the words, `docs.py selftest` the bundle);
    rehearsed on the runner;
  - the check of `SHA256SUMS` right after it is written: only a file
    altered between the writing and the check fails it — no test makes
    that happen without the race itself, so it is an equivalent mutant by
    construction;
  - the words of each refusal: asserted by a needle, so a rewording is a
    failed needle — the ones listed are the conditions, not the words;
  - the lines of `install.sh` that `T-430` already mutates (`I01`–`I22` of
    `mutants_t430.py`): unchanged here, except `I09` and `I17`, whose text
    this task changed and whose entries follow the script.
"""

LS = ["cargo", "test", "-p", "icelatte", "--test", "install_sh"]

IN = "install.sh"
AS = "tools/release/assets.sh"

MUTANTS = [
    # --- install.sh: the version a release's copy carries.
    ('I40', IN, 'VERSION="${ICELATTE_VERSION:-}"', 'VERSION="x"', LS),
    ('I41', IN, '            VERSION="$2"\n            NAMED=1\n', '            VERSION="$2"\n            NAMED=0\n', LS),
    ('I42', IN, '[ -n "$ARCHIVE" ] && [ "$NAMED" -eq 1 ] && refuse', '[ -n "$ARCHIVE" ] && [ "$NAMED" -eq 2 ] && refuse', LS),
    ('I43', IN, '[ -n "$ARCHIVE" ] || [ -z "$VERSION" ] || ARCHIVE="$RELEASES/v${VERSION#v}/icelatte-v${VERSION#v}-$(target).tar.gz"', '[ -n "$ARCHIVE" ] || [ -z "$VERSION" ] || ARCHIVE="$RELEASES/v${VERSION#v}/icelatte-v${VERSION}-$(target).tar.gz"', LS),
    ('I56', IN, '[ -n "$ARCHIVE" ] || [ -z "$VERSION" ] || ARCHIVE=', '[ -z "$VERSION" ] || ARCHIVE=', LS),
    # --- install.sh: the platforms a release has.
    ('I44', IN, 'PLATFORMS="x86_64-unknown-linux-musl aarch64-unknown-linux-musl"', 'PLATFORMS="x86_64-unknown-linux-musl"', LS),
    ('I45', IN, '        x86_64-unknown-linux-*) echo "Linux on x86-64" ;;', '        x86_64-unknown-linux-*) echo "Linux" ;;', LS),
    ('I46', IN, '        aarch64-unknown-linux-*) echo "Linux on ARM64" ;;', '        aarch64-unknown-linux-*) echo "Linux on x86-64" ;;', LS),
    ('I47', IN, '        aarch64-apple-darwin) echo "macOS on Apple silicon" ;;', '        aarch64-apple-darwin) echo "macOS on x86-64" ;;', LS),
    ('I48', IN, '        [ -z "$list" ] || list="$list, "\n', '        :\n', LS),
    ('I49', IN, '        *" $triple "*) ;;', '        *" "*) ;;', LS),
    ('I50', IN, '        *) refuse "this release has no archive for $(words "$triple") — it has: $(platforms)" ;;', '        *) refuse "this release has no archive for $(words "$triple")" ;;', LS),
    ('I51', IN, '        aarch64 | arm64) machine=aarch64 ;;\n        *) refuse "no release archive is named for $system on $machine — this release has: $(platforms)" ;;', '        aarch64 | arm64) machine=aarch64 ;;\n        *) refuse "no release archive is named for $system on $machine" ;;', LS),
    ('I52', IN, '        aarch64 | arm64) machine=aarch64 ;;', '        aarch64 | arm64) machine=x86_64 ;;', LS),
    ('I53', IN, '        Linux) triple="$machine-unknown-linux-musl" ;;', '        Linux) triple="$machine-unknown-linux-gnu" ;;', LS),
    # --- install.sh: an address that names nothing.
    ('I54', IN, '        curl -fsSL -o "$2" -- "$1" || refuse "cannot fetch $1 — nothing is at that address, or the network does not reach it$HINT"', '        curl -fsSL -o "$2" -- "$1" || true', LS),
    ('I55', IN, '[ -z "$VERSION" ] || HINT=" — this release has: $(platforms)"', '[ -z "$VERSION" ] || HINT=""', LS),
    # --- assets.sh: what is joined, and in what order.
    ('A01', AS, '    (cd "$dist" && sha256sum -c --quiet ./*.sha256)\n', '    :\n', LS),
    ('A02', AS, '    [ -f "$dist/icelatte-docs-$TAG.tar.gz" ] || fail "the documentation bundle icelatte-docs-$TAG.tar.gz is not in $dist: docs runs first"', '    :', LS),
    ('A03', AS, '        [ -f "$archive" ] || fail "no binary archive of $TAG in $dist: binaries runs once per platform first"', '        :', LS),
    ('A04', AS, '        [ -f "$archive.sha256" ] || fail "no checksum beside $archive"', '        :', LS),
    ('A05', AS, '        if [[ "$triple" == x86_64-* ]]; then', '        if [[ "$triple" != x86_64-* ]]; then', LS),
    # --- assets.sh: the copy a release carries.
    ('A06', AS, r'VERSION=\"\${ICELATTE_VERSION:-$version}\"|', r'VERSION=\"\${ICELATTE_VERSION:-}\"|', LS),
    ('A07', AS, 'grep -qF "VERSION=\\"\\${ICELATTE_VERSION:-$version}\\"" "$rendered" \\\n', 'true \\\n', LS),
    ('A08', AS, 'grep -qF "PLATFORMS=\\"$platforms\\"" "$rendered" \\\n', 'true \\\n', LS),
    ('A09', AS, r'-e "s|^PLATFORMS=\".*\"\$|PLATFORMS=\"$platforms\"|" install.sh > "$rendered"', r'-e "s|^PLATFORMS=\".*\"\$|PLATFORMS=\"\"|" install.sh > "$rendered"', LS),
    ('A10', AS, '    mv "$rendered" "$dist/install.sh"', '    :', LS),
    # --- assets.sh: one list of everything.
    ('A11', AS, "grep -v '^SHA256SUMS$' | xargs sha256sum > SHA256SUMS", 'cat | xargs sha256sum > SHA256SUMS', LS),
    ('A12', AS, '    version="${TAG#v}"\n', '    version="$TAG"\n', LS),
    ('A13', AS, '        *-*-*-*) ;;', '        *) ;;', LS),
]
