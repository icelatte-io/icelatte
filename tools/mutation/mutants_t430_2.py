"""T-430.2 mutants: the convention of change notices and the bundle's
derivations (`tools/docs/docs.py`, N and B), and the grammar's keywords
(`cli/src/{schema,command}.rs`, K).

Three oracles: the gate's selftest (`DC`), which builds a bundle of one of
its own copies and reads it back; the bundle's test (`DB`); the tool's own
tests of the tables (`CB`).

Not mutated, and why:
  - the order of `pages` and `markers` inside `features` (the reading order of
    the manifest): asserted whole by one check of `DC`, so a reordering is a
    failed equality — the mutants below are the conditions, not the order;
  - `REPO_URL`: a constant the contract fixes.
  - the refusal of a schema operation outside its table: the parser's last
    `match` arm gives it, and an early copy of the same refusal was an
    equivalent mutant — it survived the first run — and is gone; the test
    that asks the parser for every pair of the table stays.
"""

DC = ["python3", "tools/docs/docs.py", "selftest"]
DB = ["cargo", "test", "-p", "icelatte", "--test", "docs_bundle"]
CB = ["cargo", "test", "-p", "icelatte-cli", "--bin", "icelatte-cli"]

DOCS = "tools/docs/docs.py"
COMMAND = "cli/src/command.rs"

MUTANTS = [
    ("N01", DOCS, "            if not FEATURE_ID.match(said):", "            if False:", DC),
    ("N02", DOCS, "            if feature and not FEATURE_ID.match(feature):", "            if False and feature and not FEATURE_ID.match(feature):", DC),
    ("N03", DOCS, "            if names.count(named) > 1:", "            if False:", DC),
    ("N03b", DOCS, "            if marked.count(feature) > 1:", "            if False:", DC),
    ("N04", DOCS, "            if heading is None:", "            if False:", DC),
    ("N05", DOCS, "                if not value:", "                if False:", DC),
    ("N06", DOCS, '            if since and since != "next" and not VERSION.match(since):', "            if False:", DC),
    ("N07", DOCS, "            if slug_of(path) not in listed:", "            if False:", DC),
    ("N08", DOCS, "        if feature and feature not in documented:", "        if False:", DC),
    ("N09", DOCS, "    if NOTICES in sections and sections[-1] != NOTICES:", "    if False:", DC),
    ("N10", DOCS, "        documented.update(names)", "        pass", DC),
    ("N11", DOCS, "heading_id(said.group(1).strip()) if said else None))", "said.group(1) if said else None))", DC),
    ("B01", DOCS, '        return version if channel == "release" and since == "next" else since', "        return since", DC),
    ("B02", DOCS, '        if (tracked(path)[2] or ("", ""))[0] and channel == "release":', '        if (tracked(path)[2] or ("", ""))[0] and channel != "release":', DC),
    ("B03", DOCS, '    base = f"/docs/v{version}" if channel == "release" else "/docs/next"', '    base = "/docs/next"', DC),
    ("B04", DOCS, '    base = f"/docs/v{version}" if channel == "release" else "/docs/next"', '    base = f"/docs/v{version}"', DB),
    ("B05", DOCS, "            entries[match.group(1)] = (ROOT / match.group(1)).read_bytes()", "            pass", DB),
    ("B06", DOCS, '        set(entries) | {"docs/manifest.json", "docs-bundle.json", "SHA256SUMS"}', '        set(entries) | {"docs/manifest.json", "docs-bundle.json"}', DC),
    ("B07", DOCS, '        if extra.endswith(".md"):', "        if False:", DB),
    ("B08", DOCS, "    for path in pages_in_order(manifest):", "    for path in pages_in_order(manifest)[1:]:", DB),
    ("B09", DOCS, '        body = text[text.find("\\n---\\n", 4) + 5 :] if text.startswith("---\\n") else text', "        body = text", DC),
    ("B10", DOCS, '        "stage": stage_of(version),', '        "stage": "stable",', DB),
    ("B11", DOCS, '    return {"alpha": "alpha", "beta": "beta", "rc": "rc"}.get(first, "stable")', '    return {"beta": "beta", "rc": "rc"}.get(first, "stable")', DB),
    ("B12", DOCS, '        "released_at": date or None,', '        "released_at": date or "1970-01-01",', DB),
    ("B13", DOCS, '    if date and not re.match(r"^\\d{4}-\\d{2}-\\d{2}$", date):', "    if False:", DB),
    ("K02", COMMAND, "    words.sort_unstable();\n", "", CB),
    ("K03", COMMAND, "    words.dedup();\n", "", CB),
    ("K04", COMMAND, 'pub const TXN: [&str; 3] = ["begin", "commit", "rollback"];', 'pub const TXN: [&str; 3] = ["begin", "commit", "abort"];', CB),
]
