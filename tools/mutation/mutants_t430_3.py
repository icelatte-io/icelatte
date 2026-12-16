"""T-430.3 mutants: the rules of fences, the assets and the description's
warning in `tools/docs/docs.py`. The oracle is the gate's selftest, which holds
every refusal and every let-through on changed copies of the tree.

Not mutated, and why:
  - the continuation of a line of an `sh` block (a line ending in a backslash
    is not a command): two identical lines carry it, and neither is alone;
  - the refusal of an ill-formed SVG: the XML parser's own error, not a
    condition of the gate;
  - the pages themselves: held by `examples/run.sh` and by the gate.
"""

DC = ["python3", "tools/docs/docs.py", "selftest"]
DOCS = "tools/docs/docs.py"

MUTANTS = [
    ("F01", DOCS, "            if tag not in FENCE_TAGS:", "            if False:", DC),
    ("F02", DOCS, '                if line.lstrip().startswith("$ "):', "                if False:", DC),
    ("F03", DOCS, '                if first not in COMMANDS and "/" not in first:', "                if False:", DC),
    ("F04", DOCS, '                if not before.startswith("<!-- include: "):', "                if False:", DC),
    ("F05", DOCS, "                first = re.sub(r\"^(?:[A-Z_][A-Z0-9_]*=\\S*\\s+)+\", \"\", stripped).split()[0]", "                first = stripped.split()[0]", DC),
    ("N03", DOCS, "            if names.count(named) > 1:", "            if False:", DC),
    ("N03b", DOCS, "            if marked.count(feature) > 1:", "            if False:", DC),
    ("D01", DOCS, '            if len(fields.get("description", "")) > DESCRIPTION_SHOWN:', "            if False:", DC),
    ("A01", DOCS, "        if path.stat().st_size > ASSET_BYTES:", "        if False:", DC),
    ("A02", DOCS, '            if not any(other.startswith(name.rsplit(".", 1)[0] + ".") and other.endswith(".svg") for other in names):', "            if False:", DC),
    ("A03", DOCS, "        if not sources or all((assets / source).stat().st_size == 0 for source in sources):", "        if False:", DC),
    ("A04", DOCS, '            if element.tag.rsplit("}", 1)[-1] == "script":', "            if False:", DC),
    ("A05", DOCS, '                if "http://" in value or "https://" in value:', "                if False:", DC),
    ("A06", DOCS, "                    if token not in ASSET_TOKENS:", "                    if False:", DC),
    ("A07", DOCS, "                    if not fallback:", "                    if False:", DC),
    ("A08", DOCS, '                if key.startswith("xmlns"):', "                if True:", DC),
]
