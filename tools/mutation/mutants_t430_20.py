"""T-430.20 mutants: the kit's counts are read from the process records by one
written rule — `session_counts` and `sessions_sentence` of
`tools/test-evidence/audit-kit.py` (the third audit's F1). The oracle is the
test that writes records and asks the builder for the counts and the sentence.

Not mutated, and why:
  - the exit when the records' launches and the summary's differ: the summary's
    own count is the same enumeration of the same records; the test's records
    are read through the builder's function directly.
"""

COUNTS = ["cargo", "test", "-p", "icelatte", "--test", "audit_kit"]
KIT = "tools/test-evidence/audit-kit.py"

MUTANTS = [
    # No launch is a session.
    ("C01", KIT, '                if "shell" in argv[1:] or "script" in argv[1:]:', "                if False:", COUNTS),
    # Every session is typed.
    ("C02", KIT, '                    if argv[-1:] == ["shell"] or argv[-2:] == ["script", "-"]:', "                    if True:", COUNTS),
    # A typed session is one that starts with the words.
    ("C03", KIT, '                    if argv[-1:] == ["shell"] or argv[-2:] == ["script", "-"]:', '                    if argv[1:2] == ["shell"] or argv[1:2] == ["script"]:', COUNTS),
    # The sentence keeps the number and loses the rule.
    ("C04", KIT, '        "typed sessions, ending with `shell` or with `script -`; the rest read a script "\n        "from a file."', '        "typed sessions.",', COUNTS),
]
