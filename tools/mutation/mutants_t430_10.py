"""T-430.10 (the rename, DEC-67) mutants: the guard that holds the tree to the
former name's absence — `crates/icelatte/tests/ci_workflow.rs`,
`the_former_name_is_in_no_tracked_file` (`LW`).

A mutant here is the former name put back into one tracked file — a comment,
a ledger line, an image name, an address, a path — and the guard must fail on
each. The name is put together at run time: this file, too, is clean.
"""

LW = ["cargo", "test", "-p", "icelatte", "--test", "ci_workflow", "the_former_name"]

FORMER = "lat" + "tice" + "db"
FORMER_IMAGE = "lat" + "tice" + "db" + "/" + "lat" + "tice" + "db"

MUTANTS = [
    ('R01', "README.md", "# IcelatteDB\n", "# IcelatteDB\n<!-- " + FORMER + " -->\n", LW),
    ('R02', "engineering/ledgers/STATE.md",
     "# STATE — Current Session Handoff (Volatile)\n",
     "# STATE — Current Session Handoff (Volatile)\n<!-- " + FORMER.upper() + " -->\n", LW),
    ('R03', ".github/workflows/ci.yml",
     'check-image.sh "icelattedb/icelatte:$tag"',
     'check-image.sh "' + FORMER_IMAGE + ':$tag"', LW),
    ('R04', "Cargo.toml",
     'repository = "https://github.com/icelatte-io/icelatte"',
     'repository = "https://github.com/' + FORMER + '-io/' + FORMER + '"', LW),
    ('R05', "docs/reference/cli.md",
     'icelatte-cli --connect "icelatte:///demo?host=/run/icelatte/icelatte.sock"',
     FORMER + '-cli --connect "' + FORMER + ':///demo?host=/run/icelatte/icelatte.sock"', LW),
    ('R06', "docs/getting-started/installation.md", "`/etc/icelatte/`", "`/etc/" + FORMER + "/`", LW),
    ('R07', "tools/release/push-image.sh", "HUB=icelattedb/icelatte", "HUB=" + FORMER_IMAGE, LW),
]
