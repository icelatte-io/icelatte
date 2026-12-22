#!/usr/bin/env python3
"""External audit kit builder (TASKS.md T-509, T-523; the owner's direction of
2026-12-18: the kit carries no binaries).

    tools/test-evidence/audit-kit.py [--report DIR] [--out DIR] [--name NAME]
                                     [--version X.Y.Z] [--commit SHA]

What an auditor gets — and nothing else: the guide, which says how a customer
obtains the product (the public release, the published image, the public
documentation), and the logs of the release's own test run. No binary, no
Docker file, no example, no source code, no internal vocabulary: the auditor
acts as an end user and installs by the documentation alone.

  <out>/<NNN>-<date>-<name>/
  ├── README.md              the guide (scanned for internal vocabulary)
  ├── SHA256SUMS
  └── tests/                 SUMMARY.md, and per set: SUMMARY.md, tests/, evidence/

Every packaged set passed, with no unpaired launch, no secret shape in any of
its logs and a transcript for every `shell` or `script -` session; the guide
claims all three, and the builder refuses a package where any of them fails.
The version is read from the release tool of this checkout when none is named,
and the commit from the report's name.
"""

import argparse
import datetime
import hashlib
import importlib.util
import json
import pathlib
import re
import shutil
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
KIT = HERE / "kit"
ROOT = HERE.parent.parent
# Internal evidence reports live inside the repo (`.reports/`, gitignored);
# `DEFAULT_OUT` is the external auditor mailbox — only black-box kits go there.
DEFAULT_REPORTS = ROOT / ".reports"
DEFAULT_OUT = pathlib.Path.home() / "dev" / "isolated" / "icelatte-reports"
REPO_URL = "https://github.com/icelatte-io/icelatte"
IMAGE = "icelattedb/icelatte"
IMAGE_GITHUB = "ghcr.io/icelatte-io/icelatte"

# Client-facing release test sets packaged into the audit kit.
SETS = [
    ("icelatte-cli--client_server_e2e", "real server and CLI client across all four profiles, --config, UDS + TCP+STARTTLS, live shell watch, and server audit export"),
    ("icelatte-cli--client_mode", "dual-mode text and JSON parity across every verb, wire database lifecycle, and auth channels"),
    ("icelatte-cli--acceptance", "every command class on a real database, through the tool"),
    ("icelatte-cli--script_stream", "streaming piped scripts (`script -`) in embedded and client modes"),
    ("icelatte-cli--shell", "interactive shell: live pushed watches, multi-line transactions, cursor paging, keepalive, and .help"),
    ("icelatte-cli--database_cli", "databases: create, list, status, drop, rebuild-from-snapshot; refusals by name"),
    ("icelatte-cli--export_import_cli", "consistent backup export, verified restore import, and refusals"),
    ("icelatte-cli--user_cli", "subjects: create, passwd, list, drop, and key-grammar checks"),
    ("icelatte-cli--audit_cli", "security audit log export and verification"),
    ("icelatte-cli--audit_findings", "regression checks for vector snapshots, --config, guard predicates, trust docs, time-travel bounds, and error formatting"),
    ("icelatte-cli--connect", "connection-string parsing, password-on-CLI refusal, and mode exclusivity"),
    ("icelatte-cli--layout", "configuration search order and relative-path resolution"),
    ("icelatte--init_serve", "Host initialization across layouts and live server startup over UDS and STARTTLS"),
    ("icelatte--config_wpt10", "configuration show, strict validation, and autodetect"),
]

# Internal identifiers that must never leak into black-box kit documentation.
INTERNAL_VOCAB = re.compile(
    r"\b(?:SPEC-0[1-4]|DEC-\d+|TASKS\.md|BACKLOG\.md|BACKLOG|ED-\d+|SQ-\d+|SGT-\d+|WPT-\d+|SFT-\d+|MCT-\d+|T-5\d\d|ARCHITECTURE\.md|ARCHITECTURE\s+§)\b"
)


def runner():
    """`run.py` beside this file, as a module: its scanners, one for every report."""
    spec = importlib.util.spec_from_file_location("evidence_run", HERE / "run.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def secret_shapes():
    return runner().SECRET_SHAPES


def is_session(pair):
    """A multi-command session — `script` or `shell`: its stdout is a transcript."""
    return runner().is_session(pair)


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def next_number(out):
    out.mkdir(parents=True, exist_ok=True)
    used = [int(p.name[:3]) for p in out.iterdir() if p.is_dir() and p.name[:3].isdigit()]
    return max(used, default=0) + 1


def latest_release_report(out):
    reports = sorted(p for p in out.iterdir() if (p / "INDEX.tsv").exists()) if out.exists() else []
    release = [
        p for p in reports
        if (p / "README.md").exists() and "Build profile: **release**" in (p / "README.md").read_text()
    ]
    if release:
        return release[-1]
    if reports:
        sys.exit(f"no RELEASE report under {out} — run `python3 tools/test-evidence/run.py --release` first")
    sys.exit(f"no report under {out} — run `python3 tools/test-evidence/run.py --release` first")


def release_version():
    """What the release tool of this checkout answers to `--version`, or nothing."""
    cli = ROOT / "target" / "release" / "icelatte-cli"
    if not cli.exists():
        return None
    return subprocess.check_output([str(cli), "--version"], text=True).splitlines()[0].split()[1]


def commit_of(report):
    """The commit a report's name ends with — `run.py` writes it there."""
    match = re.search(r"-([0-9a-f]{7,40})$", report.name)
    return match.group(1) if match else "unknown"


def checked_sets(found, slug):
    """The set's pairs, once the package's claims of them hold: every launch
    paired, no secret shape in any of its logs, every session with its transcript."""
    pairs = json.loads((found / "pair.json").read_text()) if (found / "pair.json").exists() else []
    unpaired = sum(1 for pair in pairs if pair["verdict"].startswith("UNPAIRED"))
    if unpaired:
        sys.exit(
            f"set `{slug}` has {unpaired} unpaired launch(es) — the package's guide claims none; "
            "read its README.md"
        )
    hits = runner().scan_secrets(found)
    if hits:
        sys.exit(
            f"set `{slug}` carries {len(hits)} secret-shaped string(s) — the package's guide claims none; "
            + "; ".join(f"`{hit['file']}` ({hit['shape']})" for hit in hits[:5])
        )
    sessions = [pair for pair in pairs if is_session(pair)]
    lost = [pair for pair in sessions if pair.get("answers_source") == "none"]
    if lost:
        sys.exit(
            f"set `{slug}` has {len(lost)} session(s) without a transcript — the package's guide claims every; "
            + "; ".join(f"step {pair['step']} of `{pair['case']}`" for pair in lost[:5])
        )
    return pairs, sessions


def kit_sets(report):
    """The report's directory of each set the kit copies, in the kit's order."""
    found_sets = []
    for slug, _ in SETS:
        found = [p for p in sorted((report / "sets").iterdir()) if p.name.endswith(slug)]
        if not found:
            sys.exit(f"the report has no set for `{slug}`")
        found_sets.append(found[0])
    return found_sets


def session_counts(found_sets):
    """The sessions among the launches of the kit's sets, read from the process
    records by one written rule (T-430.20; the third audit's F1 — the kit said
    55 `shell` or `script -` sessions and the auditor counted 34): a launch
    whose command line names `shell` or `script` is a session, and keeps its
    whole output as a transcript; among them, the typed sessions are those that
    end with `shell` or with `script -`. `(launches, sessions, typed)`."""
    launches = sessions = typed = 0
    for found in found_sets:
        for record_file in sorted((found / "evidence").glob("*/test.jsonl")):
            for raw in record_file.read_text().splitlines():
                try:
                    argv = json.loads(raw).get("argv", [])
                except ValueError:
                    continue
                launches += 1
                if "shell" in argv[1:] or "script" in argv[1:]:
                    sessions += 1
                    if argv[-1:] == ["shell"] or argv[-2:] == ["script", "-"]:
                        typed += 1
    return launches, sessions, typed


def sessions_sentence(launches, sessions, typed):
    """What the summary says of the sessions: the counts, and the rule of each."""
    return (
        f"In all, {launches} processes of the release binaries were started by these tests; "
        "each has its command line paired beside its own log and output. "
        f"{sessions} of them were sessions — a launch whose command line names `shell` or "
        f"`script` — and each keeps its whole output as a transcript; {typed} of those were "
        "typed sessions, ending with `shell` or with `script -`; the rest read a script "
        "from a file."
    )


def test_table(set_dir):
    """(name, result, seconds) per test, from the set README's table."""
    rows = []
    for line in (set_dir / "README.md").read_text().splitlines():
        match = re.match(r"\|\s*\d+\s*\|\s*`([^`]+)`\s*\|\s*(\w+)\s*\|\s*([\d.]+)\s*\|", line)
        if match:
            rows.append((match.group(1), match.group(2), float(match.group(3))))
    return rows


def copy_tests(report, kit_dir):
    total = 0
    launches = 0
    lines = [
        "# The tests we ran against this release build",
        "",
        "Every test below drove the release binaries (`icelatte` and `icelatte-cli`) as "
        "separate processes, the way a client and operator use them. All passed.",
        "",
        "| Folder | What it covers | Tests | Passed |",
        "|---|---|---|---|",
    ]
    for (slug, covers), found in zip(SETS, kit_sets(report), strict=True):
        rows = test_table(found)
        passed = sum(1 for _, result, _ in rows if result == "ok")
        if passed != len(rows):
            sys.exit(f"set `{slug}` had failing tests ({passed}/{len(rows)})")
        checked_sets(found, slug)
        total += len(rows)
        target = kit_dir / "tests" / slug
        shutil.copytree(found / "tests", target / "tests")
        if (found / "evidence").exists():
            shutil.copytree(found / "evidence", target / "evidence")
            launches += sum(
                1
                for record in (target / "evidence").glob("*/test.jsonl")
                for line in record.read_text().splitlines()
                if line.strip()
            )
        lines.append(f"| `{slug}` | {covers} | {len(rows)} | {passed} |")
        (target / "SUMMARY.md").write_text(
            f"# {slug}\n\n"
            f"{covers[0].upper()}{covers[1:]}.\n\n"
            f"{len(rows)} tests, {passed} passed.\n\n"
            "| test | result | seconds |\n|---|---|---|\n"
            + "".join(f"| `{n}` | {r} | {s:.2f} |\n" for n, r, s in rows)
            + "\n## The files here\n\n"
            "- `tests/` — every test's own log, one file per test.\n"
            "- `evidence/<test>/test.jsonl` — for every process the test started: the exact "
            "command line, when it started and ended, and its exit status.\n"
            "- `evidence/<test>/app/` — for every such process: what the binary wrote to its "
            "error stream (`NNNN.stderr.log`) and to its output (`NNNN.stdout` — for a session, "
            "a launch whose command line names `shell` or `script`, its whole output, the "
            "transcript).\n"
        )
    # The counts are read from the records, once, by the written rule.
    counted, sessions, typed = session_counts(kit_sets(report))
    if counted != launches:
        sys.exit(f"the records hold {counted} launches and the summary counted {launches}")
    lines += [
        f"| **total** | | **{total}** | **{total}** |",
        "",
        sessions_sentence(counted, sessions, typed),
    ]
    (kit_dir / "tests").mkdir(parents=True, exist_ok=True)
    (kit_dir / "tests" / "SUMMARY.md").write_text("\n".join(lines) + "\n")
    return total, launches


def scan_internal_vocab(kit_dir):
    """Fail if any document of the kit mentions internal spec/task/decision IDs."""
    checked = [kit_dir / "README.md", kit_dir / "tests" / "SUMMARY.md"]
    checked += sorted(path for path in (kit_dir / "tests").glob("*/SUMMARY.md"))
    leaks = []
    for path in checked:
        text = path.read_text(errors="replace")
        for m in INTERNAL_VOCAB.finditer(text):
            leaks.append(f"{path.relative_to(kit_dir)}: `{m.group(0)}`")
    if leaks:
        sys.exit("internal vocabulary leaked into kit docs:\n  " + "\n  ".join(leaks))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--report", default=None, help="the release internal report (default: newest release report)")
    parser.add_argument("--out", default=str(DEFAULT_OUT))
    parser.add_argument("--name", default="audit-kit")
    parser.add_argument("--version", default=None, help="the release's version (default: what the release tool of this checkout answers)")
    parser.add_argument("--commit", default=None, help="the commit the report was made on (default: the end of the report's name)")
    args = parser.parse_args()

    out = pathlib.Path(args.out)
    report = pathlib.Path(args.report) if args.report else latest_release_report(DEFAULT_REPORTS)
    if "Build profile: **release**" not in (report / "README.md").read_text():
        sys.exit(f"{report} is not a release-binary report — run `run.py --release` first")

    version = args.version or release_version()
    if not version:
        sys.exit("name the release's version with --version, or build the release tool of this checkout")
    commit = args.commit or commit_of(report)
    tag = f"v{version}"

    date = datetime.date.today().isoformat()
    kit_dir = out / f"{next_number(out):03d}-{date}-{args.name}"
    if kit_dir.exists():
        sys.exit(f"{kit_dir} exists")

    tests, launches = copy_tests(report, kit_dir)

    readme = (KIT / "README.md").read_text()
    for mark, value in (
        ("{{VERSION}}", version),
        ("{{DATE}}", date),
        ("{{TESTS}}", str(tests)),
        ("{{SETS}}", str(len(SETS))),
        ("{{LAUNCHES}}", str(launches)),
        ("{{TAG}}", tag),
        ("{{COMMIT}}", commit),
        ("{{REPO_URL}}", REPO_URL),
        ("{{RELEASE_URL}}", f"{REPO_URL}/releases/tag/{tag}"),
        ("{{INSTALL_URL}}", f"{REPO_URL}/releases/download/{tag}/install.sh"),
        ("{{DOCS}}", f"{REPO_URL}/blob/{tag}/docs"),
        ("{{IMAGE}}", IMAGE),
        ("{{IMAGE_GITHUB}}", IMAGE_GITHUB),
    ):
        readme = readme.replace(mark, value)
    leftover = re.findall(r"\{\{[A-Z_]+\}\}", readme)
    if leftover:
        sys.exit(f"the guide still holds {', '.join(sorted(set(leftover)))}")
    (kit_dir / "README.md").write_text(readme)

    # The release tool's own help is read by the auditor: it carries no internal reference either.
    help_leak = None
    cli = ROOT / "target" / "release" / "icelatte-cli"
    if cli.exists():
        help_text = subprocess.check_output([str(cli), "--help"], text=True)
        help_leak = INTERNAL_VOCAB.search(help_text)
    if help_leak:
        sys.exit(f"internal vocabulary `{help_leak.group(0)}` leaked in `icelatte-cli --help`")

    scan_internal_vocab(kit_dir)

    digests = "".join(
        f"{sha256(path)}  {path.relative_to(kit_dir)}\n"
        for path in sorted(kit_dir.rglob("*"))
        if path.is_file() and path.name != "SHA256SUMS"
    )
    (kit_dir / "SHA256SUMS").write_text(digests)
    print(f"{kit_dir}")
    print(f"  {tag}, commit {commit}: {tests} tests across {len(SETS)} sets, {launches} launches logged; no binary in the package")


if __name__ == "__main__":
    main()
