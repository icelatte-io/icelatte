"""T-430.18 mutants: removing the binaries is documented (`docs/getting-started/
installation.md`), and the gate admits the one command the page needs — `rm`
(`tools/docs/docs.py`; the third audit's F3). The oracle is the gate on the
tree that holds the page: without the word it refuses the page.

Not mutated, and why:
  - the removal's effect (the three files gone, the data whole): the test of
    the bootstrap reads the command off the page and runs it; it mutates a
    scratch prefix, not the tool.
"""

GATE = ["python3", "tools/docs/docs.py", "check"]
DOCS = "tools/docs/docs.py"

MUTANTS = [
    # The gate no longer knows the command the page gives.
    ("D01", DOCS, '"mkdir", "rm", "tar", "sha256sum",', '"mkdir", "tar", "sha256sum",', GATE),
]
