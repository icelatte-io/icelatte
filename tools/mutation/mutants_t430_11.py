"""T-430.11 mutants: the site's own addresses in `tools/docs/docs.py` — no file of a
bundle named `versions.json` or `search.json`, and `search` no page's slug
(`engineering/docs-delivery.md` §8). The oracle is the gate's selftest, which holds
every refusal and every let-through on changed copies of the tree, and holds the
contract to naming what the gate refuses.

Not mutated, and why:
  - the guard that keeps a broken manifest from stopping the gate: the gate's own
    refusals of that manifest are what the reader meets first;
  - the words of the two refusals: held by the selftest's `refused` text.
"""

DC = ["python3", "tools/docs/docs.py", "selftest"]
DOCS = "tools/docs/docs.py"

MUTANTS = [
    ("S01", DOCS, "        if path.name in SITE_FILES:", "        if False:", DC),
    ("S02", DOCS, 'SITE_FILES = {"versions.json", "search.json"}', 'SITE_FILES = {"versions.json"}', DC),
    ("S03", DOCS, 'SITE_FILES = {"versions.json", "search.json"}', 'SITE_FILES = {"search.json"}', DC),
    ("S04", DOCS, '    members = [path for path in DOCS.rglob("*") if path.is_file()]', "    members = []", DC),
    ("S05", DOCS, "        members += [ROOT / extra for extra in (included if isinstance(included, list) else []) if isinstance(extra, str)]", "        pass", DC),
    ("S06", DOCS, "            members.append(ROOT / match.group(1))", "            pass", DC),
    ("S07", DOCS, "        if slug_of(path) == SITE_SLUG:", "        if False:", DC),
    ("S08", DOCS, "        if slug_of(path) == SITE_SLUG:", "        if SITE_SLUG in slug_of(path):", DC),
    ("S09", DOCS, 'SITE_SLUG = "search"', 'SITE_SLUG = ""', DC),
]
