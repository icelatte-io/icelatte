#!/usr/bin/env bash
# Puts `icelatte-evidence` on PATH (~/.local/bin) for the checkout this file
# is in (TASKS.md T-509; engineering/TEST-EVIDENCE.md).
#   tools/test-evidence/install.sh [--dir <bin-dir>]
set -euo pipefail
here="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
target="${HOME}/.local/bin"
if [ "${1:-}" = "--dir" ]; then target="$2"; fi
mkdir -p "$target"
cat > "$target/icelatte-evidence" <<LAUNCHER
#!/usr/bin/env bash
# IcelatteDB test evidence as a command (TASKS.md T-509) — installed from $here.
exec python3 "$here/cli.py" "\$@"
LAUNCHER
chmod +x "$target/icelatte-evidence"
echo "installed $target/icelatte-evidence -> $here/cli.py"
echo "  icelatte-evidence              # the latest report and its totals"
echo "  icelatte-evidence --help       # run, list, show, pair, gaps, check"
