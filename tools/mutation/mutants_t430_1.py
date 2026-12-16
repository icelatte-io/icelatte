"""T-430.1 mutants: the reference sync (`tools/docs/sync.py`, S) and the
documentation gate (`tools/docs/docs.py`, D). The two selftests are the
oracles: `python3 tools/docs/sync.py --selftest` and `python3 tools/docs/docs.py
selftest`.

Not mutated, and why:
  - `latest_tag`'s stable-first rule (`stable = [...]`): the selftest's
    repository holds no stable published release, so a mutant there is
    equivalent under its fixture; the rule is the contract's (section 6.1)
    and this task does not change it;
  - the ETag carried across pages: the selftest's pages carry none;
  - `heading_id`'s stripping of inline-code marks: a backtick is no letter,
    so the mark is dropped either way.
"""

SY = ["python3", "tools/docs/sync.py", "--selftest"]
DC = ["python3", "tools/docs/docs.py", "selftest"]

SYNC = "tools/docs/sync.py"
DOCS = "tools/docs/docs.py"

MUTANTS = [
    ("S01", SYNC, '    published = [v for v in found if v["published"]]', "    published = []", SY),
    ("S02", SYNC, "    candidates = published or found", "    candidates = found", SY),
    ("S03", SYNC, '            "published": bool(release and not release.get("draft")),', '            "published": bool(release),', SY),
    ("S04", SYNC, "        data = client.download(f\"{client.api}{client.repo_path(f'/releases/assets/{asset['id']}')}\")",
     "        data = client.download(client.repo_path(f'/releases/assets/{asset['id']}'))", SY),
    ("S05", SYNC, '    release = next((r for r in releases or [] if r["tag_name"] == tag and not r.get("draft")), None)',
     '    release = next((r for r in releases or [] if r["tag_name"] == tag), None)', SY),
    ("S06", SYNC, "        if not _safe(name):\n            raise SyncError(f\"the archive holds `{name}`, which leaves its directory\")",
     "        if False:\n            raise SyncError(f\"the archive holds `{name}`, which leaves its directory\")", SY),
    ("S07", SYNC, '            raise SyncError(f"the archive holds `{name}`, which leaves its directory")',
     '            raise SyncError(f"the archive holds `{name}`, which is refused")', SY),
    ("S08", SYNC, '    return not name.startswith("/") and ".." not in parts and "\\\\" not in name', "    return True", SY),
    ("S09", SYNC, '                url = _next_page(response.headers.get("Link", ""))', '                url = ""', SY),
    ("S10", SYNC, "                items.extend(json.load(response))", "                items = json.load(response)", SY),
    ("S11", SYNC, "    match = re.search(r'<([^>]+)>\\s*;\\s*rel=\"next\"', link or \"\")",
     "    match = re.search(r'<([^>]+)>\\s*;\\s*rel=\"last\"', link or \"\")", SY),
    ("S12", SYNC, "                if status == 304:\n                    return None, etag, 304\n                items.extend(json.load(response))",
     "                if False:\n                    return None, etag, 304\n                items.extend(json.load(response))", SY),
    ("D01", DOCS, "                if not path.resolve().is_relative_to(DOCS.resolve()) or clean[1:] not in included:",
     "                if clean[1:] not in included:", DC),
    ("D02", DOCS, "                if not path.resolve().is_relative_to(DOCS.resolve()) or clean[1:] not in included:",
     "                if not path.resolve().is_relative_to(DOCS.resolve()):", DC),
    ("D03", DOCS, "            if not dest.exists():", "            if False:", DC),
    ("D04", DOCS, '            elif anchor and dest.is_file() and dest.suffix == ".md":',
     '            elif False and anchor and dest.is_file() and dest.suffix == ".md":', DC),
    ("D05", DOCS, "                if anchor not in heading_ids(dest):", "                if False:", DC),
    ("D06", DOCS, '    return kept.strip().replace(" ", "-")', '    return kept.strip().replace(" ", "_")', DC),
    ("D07", DOCS, '        if line.startswith("```"):\n            fenced = not fenced\n            continue',
     '        if line.startswith("```"):\n            fenced = False\n            continue', DC),
    ("D08", DOCS, '        match = re.match(r"#{1,6} +(.*)$", line) if not fenced else None',
     '        match = re.match(r"#{1,5} +(.*)$", line) if not fenced else None', DC),
    ("D09", DOCS, '        ids.add(slug if count == 0 else f"{slug}-{count}")', "        ids.add(slug)", DC),
    ("D10", DOCS, '        ids.add(slug if count == 0 else f"{slug}-{count}")', '        ids.add(f"{slug}-{count}")', DC),
]
