"""T-420 mutants: the repository presentation and the documentation delivery.

What the tests must see:
- the configuration key reference is what the code does — every range the one
  `validate` enforces, every reload class the one `plan_reload` applies, the
  reserved list made of keys, and the committed page equal to what prints (R01–R06);
- the error-code and metrics pages are the registries (E01–E02, M01–M02);
- the Host's help carries no internal vocabulary (H01);
- the workflow gates the documentation and bundles it on a tag (W01–W02);
- the documentation gate refuses each of its refusals, and its bundle is
  reproducible (D01–D14);
- the reference sync refuses what it must and orders what it lists (S01–S08).
"""

CR = ["cargo", "test", "-p", "icelatte", "--test", "config_reference"]
RP = ["cargo", "test", "-p", "icelatte-tx", "--test", "reference_pages"]
PH = ["cargo", "test", "-p", "icelatte", "--test", "public_help"]
CW = ["cargo", "test", "-p", "icelatte", "--test", "ci_workflow"]
DB = ["cargo", "test", "-p", "icelatte", "--test", "docs_bundle"]

REF = "crates/icelatte/src/config/reference.rs"
ERR = "crates/icelatte-tx/src/error.rs"
MET = "crates/icelatte-tx/src/metrics.rs"
MAIN = "crates/icelatte/src/main.rs"
CI = ".github/workflows/ci.yml"
DOCS = "tools/docs/docs.py"
SYNC = "tools/docs/sync.py"

MUTANTS = [
    ("R01", REF, 'num "bytes", 1024, 64 * MIB, Restart', 'num "bytes", 1024, 65 * MIB, Restart', CR),
    ("R02", REF, 'num "misses", 1, 100, Live', 'num "misses", 2, 100, Live', CR),
    ("R03", REF, 'num "frames", 1, 1_048_576, Live', 'num "frames", 1, 1_048_576, Restart', CR),
    ("R04", REF, '    "engine.stall_grace_ms",\n    "engine.propagation_queue_cap",', '    "engine.no_such_key",\n    "engine.propagation_queue_cap",', CR),
    ("R05", REF, 'Kind::Address => "empty, or `ip:port`".to_string(),', 'Kind::Address => "a path".to_string(),', CR),
    ("R06", REF, r'if s.is_empty() => "``\"\"``".to_string(),', 'if s.is_empty() => String::new(),', CR),
    ("E01", ERR, '            TERMINAL => "An action on a node in a terminal state.",', '            TERMINAL => "An action on a node.",', RP),
    ("E02", ERR, '            INTERNAL => "A failure inside the kernel; the database may have stopped serving.",', '            INTERNAL => "A failure inside the kernel; the database may have stopped serving.",\n            0x0300 => "not a code",', RP),
    ("M01", MET, '            "Journal units committed since open.",', '            "Units.",', RP),
    ("M02", MET, '            let _ = writeln!(out, "# TYPE {name} {kind}");', '            let _ = writeln!(out, "");', RP),
    ("H01", MAIN, "run the built-in smoke workload twice and verify replay identity", "run the M1 exit-criteria workload twice and verify replay identity", PH),
    ("W01", CI, "          python3 tools/docs/docs.py check\n          python3 tools/docs/docs.py selftest\n", "          python3 tools/docs/docs.py check\n", CW),
    ("W02", CI, "    permissions:\n      contents: write\n", "", CW),
    ("D01", DOCS, r"DEC-\d+|T-\d+(?:\.\d+)?|ED-\d+", r"DEC-\d+|ED-\d+", DB),
    ("D02", DOCS, '    if manifest.get("version") != version:', "    if False:", DB),
    ("D03", DOCS, '            if fields.get("slug") != slug:', "            if False:", DB),
    ("D04", DOCS, '        report.fail(rel(path), "not in docs/manifest.json")', '        report.fail(rel(path), "elsewhere")', DB),
    ("D05", DOCS, '        if f"]({slug}.md)" not in index_text:', "        if False:", DB),
    ("D06", DOCS, '                report.fail(rel(path), "no front matter between two `---` lines")', '                report.fail(rel(path), "x")', DB),
    ("D07", DOCS, "        for match in PRONOUNS.finditer(text):", "        for match in ():", DB),
    ("D08", DOCS, "        for match in NON_LATIN.finditer(text):", "        for match in ():", DB),
    ("D09", DOCS, '        if path != README and "engineering/" in path.read_text():', "        if False:", DB),
    ("D10", DOCS, "            if match.group(2) != source.read_text():", "            if False:", DB),
    ("D11", DOCS, '                report.fail(rel(path), f"link `{target}` resolves to nothing")', '                report.fail(rel(path), "x")', DB),
    ("D12", DOCS, "                    member.mtime = 0", "                    member.mtime = 1700000000", DB),
    ("D13", DOCS, "                    member.uid = member.gid = 0", "                    member.uid = member.gid = 1000", DB),
    ("D14", DOCS, 'r"\\b(?:we|our|ours|us|I(?!/|-)|me|my|mine|you|your|yours|let\'s)\\b"', 'r"\\b(?:ze|zir)\\b"', DB),
    ("S01", SYNC, "        if hashlib.sha256(bundle).hexdigest() != expected:", "        if False:", DB),
    ("S02", SYNC, '    return not name.startswith("/") and ".." not in parts and "\\\\" not in name', "    return True", DB),
    ("S03", SYNC, '        return known.get("sha", ""), False', '        return known.get("sha", ""), True', DB),
    ("S04", SYNC, '    out.sort(key=lambda v: v["_key"], reverse=True)', '    out.sort(key=lambda v: v["_key"])', DB),
    ("S05", SYNC, "        if key is None:", "        if False:", DB),
    ("S06", SYNC, "    if missing:", "    if False:", DB),
    ("S07", SYNC, '        if rest.startswith("docs/") or rest in included:', "        if True:", DB),
    ("S08", SYNC, '    if not re.fullmatch(r"[0-9a-f]{40}", sha):', "    if False:", DB),
]
