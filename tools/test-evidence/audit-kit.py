#!/usr/bin/env python3
"""External black-box evaluation kit builder (TASKS.md T-509, T-523).

    tools/test-evidence/audit-kit.py [--report DIR] [--out DIR] [--name NAME] [--verify-docker]

What an auditor gets — and nothing else: the release server binary (`icelatte`),
the release CLI client (`icelatte-cli`), the Docker server+client stack, a
user-facing guide, runnable examples with their captured transcript on this
build, and the logs/evidence of the client-facing release test sets. No source
code, no internal vocabulary.

  <out>/<NNN>-<date>-<name>/
  ├── README.md              the guide (scanned for internal vocabulary)
  ├── icelatte              the server binary (release build)
  ├── icelatte-cli          the client & embedded tool (release build)
  ├── .dockerignore
  ├── SHA256SUMS
  ├── docker/                Dockerfile, entrypoint.sh, docker-compose.yml
  │   └── verify-docker.out  with --verify-docker: the transcript of the Docker
  │                         acceptance run on this package, and the server's log
  ├── examples/              schema.txt, tour.txt, audit-log.toml, quickstart.sh, quickstart.out
  └── tests/                 SUMMARY.md, and per set: SUMMARY.md, tests/, evidence/

With `--verify-docker` the assembled package is driven through the Docker
stack from the package alone (`verify-docker.sh`): what the script prints is
shown as it comes and kept whole as `docker/verify-docker.out`, under a header
that says when it ran and how it ended. It is scanned like every other file
of the package — for internal vocabulary and for secrets, whose values are
replaced before the transcript is kept — and it is covered by `SHA256SUMS`.
The server's log is kept plain: its colour escapes are removed, and the header
counts them.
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
import time

HERE = pathlib.Path(__file__).resolve().parent
KIT = HERE / "kit"
ROOT = HERE.parent.parent
# The canonical Docker files and the quickstart examples live at the repository
# root (`docker/`, `examples/quickstart/`); the kit copies them into its own layout.
DOCKER = ROOT / "docker"
QUICKSTART = ROOT / "examples" / "quickstart"
# Internal evidence reports live inside the repo (`.reports/`, gitignored);
# `DEFAULT_OUT` is the external auditor mailbox — only black-box kits go there.
DEFAULT_REPORTS = HERE.parent.parent / ".reports"
DEFAULT_OUT = pathlib.Path.home() / "dev" / "isolated" / "icelatte-reports"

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


def redact(text):
    """The text with every secret-shaped value replaced, and how many there were:
    what names the secret stays, its value — after the `=` or `:` — goes."""
    count = 0
    for pattern in secret_shapes().values():
        def swap(match):
            nonlocal count
            count += 1
            found = match.group(0)
            at = max(found.rfind("="), found.rfind(":"))
            return f"{found[: at + 1]}<redacted>" if at >= 0 else "<redacted>"
        text = pattern.sub(swap, text)
    return text, count


def verify_docker(kit_dir):
    """Run the Docker acceptance on the assembled package and keep its transcript
    as `docker/verify-docker.out`; the run's exit status."""
    print("verifying the Docker stack from the package alone ...", flush=True)
    started = datetime.datetime.now(datetime.timezone.utc)
    clock = time.monotonic()
    process = subprocess.Popen(
        [str(HERE / "verify-docker.sh"), str(kit_dir)],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    shown = []
    for line in process.stdout:
        print("  " + line, end="", flush=True)
        shown.append(line)
    code = process.wait()
    ended = datetime.datetime.now(datetime.timezone.utc)
    took = datetime.timedelta(seconds=int(time.monotonic() - clock))
    text, redacted = redact("".join(shown))
    # The server colours its log on a pipe as well; a kept transcript is plain,
    # as a report's logs are.
    ansi = runner().ANSI
    coloured = sum(1 for line in text.splitlines() if ansi.search(line))
    text = ansi.sub("", text)
    header = [
        "# The Docker acceptance run on this package, from the package alone.",
        "# Every stage is a `docker compose` call against the stack of docker/: the image",
        "# built, the server started, a client in another container connected over TCP +",
        "# STARTTLS, and the data still there after `docker compose down` and `up`.",
        f"# start {started.isoformat().replace('+00:00', 'Z')}   end {ended.isoformat().replace('+00:00', 'Z')}"
        f"   {took}   exit {code}",
    ]
    if redacted:
        header.append(
            f"# {redacted} secret-shaped value(s) in this transcript were replaced by <redacted>."
        )
    if coloured:
        header.append(f"# Colour escapes were removed from {coloured} line(s) of the transcript.")
    (kit_dir / "docker" / "verify-docker.out").write_text("\n".join(header) + "\n" + text)
    return code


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
    sessions = 0
    lines = [
        "# The tests we ran against this release build",
        "",
        "Every test below drove the release binaries (`icelatte` and `icelatte-cli`) as "
        "separate processes, the way a client and operator use them. All passed.",
        "",
        "| Folder | What it covers | Tests | Passed |",
        "|---|---|---|---|",
    ]
    for slug, covers in SETS:
        found = [p for p in sorted((report / "sets").iterdir()) if p.name.endswith(slug)]
        if not found:
            sys.exit(f"the report has no set for `{slug}`")
        found = found[0]
        rows = test_table(found)
        passed = sum(1 for _, result, _ in rows if result == "ok")
        if passed != len(rows):
            sys.exit(f"set `{slug}` had failing tests ({passed}/{len(rows)})")
        pairs, sessions_of_set = checked_sets(found, slug)
        sessions += len(sessions_of_set)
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
            "error stream (`NNNN.stderr.log`) and to its output (`NNNN.stdout` — for a `shell` or "
            "`script -` session, its whole output, the transcript).\n"
        )
    lines += [
        f"| **total** | | **{total}** | **{total}** |",
        "",
        f"In all, {launches} processes of the release binaries were started by these tests; "
        "each has its command line paired beside its own log and output. "
        f"{sessions} of them were `shell` or `script -` sessions, and each keeps its whole "
        "output as a transcript.",
    ]
    (kit_dir / "tests").mkdir(parents=True, exist_ok=True)
    (kit_dir / "tests" / "SUMMARY.md").write_text("\n".join(lines) + "\n")
    return total, launches


def scan_internal_vocab(kit_dir):
    """Fail if any user-facing kit document mentions internal spec/task/decision IDs."""
    checked = [
        kit_dir / "README.md",
        kit_dir / "tests" / "SUMMARY.md",
        kit_dir / "docker" / "Dockerfile",
        kit_dir / "docker" / "entrypoint.sh",
        kit_dir / "docker" / "docker-compose.yml",
        kit_dir / "examples" / "schema.txt",
        kit_dir / "examples" / "tour.txt",
        kit_dir / "examples" / "quickstart.sh",
    ]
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
    parser.add_argument("--name", default="second-audit-kit")
    parser.add_argument("--verify-docker", action="store_true", help="run verify-docker.sh against the built kit")
    args = parser.parse_args()

    out = pathlib.Path(args.out)
    report = pathlib.Path(args.report) if args.report else latest_release_report(DEFAULT_REPORTS)
    if "Build profile: **release**" not in (report / "README.md").read_text():
        sys.exit(f"{report} is not a release-binary report — run `run.py --release` first")

    server_bin = ROOT / "target" / "release" / "icelatte"
    cli_bin = ROOT / "target" / "release" / "icelatte-cli"
    for b, pkg in ((server_bin, "icelatte"), (cli_bin, "icelatte-cli")):
        if not b.exists():
            sys.exit(f"build the release binary first: cargo build --release -p {pkg}")

    version = subprocess.check_output([str(cli_bin), "--version"], text=True).splitlines()[0].split()[1]
    srv_version = subprocess.check_output([str(server_bin), "--version"], text=True).splitlines()[0].split()[1]
    if version != srv_version:
        sys.exit(f"binary version mismatch: icelatte={srv_version}, icelatte-cli={version}")

    date = datetime.date.today().isoformat()
    kit_dir = out / f"{next_number(out):03d}-{date}-{args.name}"
    if kit_dir.exists():
        sys.exit(f"{kit_dir} exists")

    (kit_dir / "docker").mkdir(parents=True)
    (kit_dir / "examples").mkdir()
    shutil.copy2(server_bin, kit_dir / "icelatte")
    shutil.copy2(cli_bin, kit_dir / "icelatte-cli")
    for name in ("Dockerfile", "entrypoint.sh", "docker-compose.yml"):
        text = (DOCKER / name).read_text().replace("{{VERSION}}", version)
        (kit_dir / "docker" / name).write_text(text)
    (kit_dir / "docker" / "entrypoint.sh").chmod(0o755)
    for name in ("schema.txt", "tour.txt", "quickstart.sh"):
        shutil.copy2(QUICKSTART / name, kit_dir / "examples" / name)
    shutil.copy2(ROOT / "examples" / "audit-log.toml", kit_dir / "examples" / "audit-log.toml")
    shutil.copy2(DOCKER / ".dockerignore", kit_dir / ".dockerignore")
    (kit_dir / "examples" / "quickstart.sh").chmod(0o755)

    # Run the guide's sequence against the kit's own binaries and keep the transcript.
    transcript = subprocess.run(
        [str(kit_dir / "examples" / "quickstart.sh")],
        capture_output=True,
        text=True,
        env={"PATH": "/usr/bin:/bin", "HOME": str(pathlib.Path.home())},
    )
    if transcript.returncode != 0:
        sys.exit(
            f"the guide's sequence failed on this build (exit {transcript.returncode}):\n"
            f"STDOUT:\n{transcript.stdout[-2000:]}\nSTDERR:\n{transcript.stderr[-2000:]}"
        )
    (kit_dir / "examples" / "quickstart.out").write_text(transcript.stdout)

    tests, launches = copy_tests(report, kit_dir)

    readme = (KIT / "README.md").read_text()
    readme = (
        readme.replace("{{VERSION}}", version)
        .replace("{{DATE}}", date)
        .replace("{{TESTS}}", str(tests))
        .replace("{{SETS}}", str(len(SETS)))
        .replace("{{LAUNCHES}}", str(launches))
        .replace(
            "{{DOCKER}}",
            " With `--verify-docker`, `docker/verify-docker.out` is the transcript of the "
            "Docker acceptance run on this package — every stage from the image build to the "
            "data still there after a restart — with the server container's own log at its end."
            if args.verify_docker
            else "",
        )
    )
    (kit_dir / "README.md").write_text(readme)

    # Verify --help of the packaged CLI also carries zero internal references.
    help_text = subprocess.check_output([str(kit_dir / "icelatte-cli"), "--help"], text=True)
    m = INTERNAL_VOCAB.search(help_text)
    if m:
        sys.exit(f"internal vocabulary `{m.group(0)}` leaked in `icelatte-cli --help`")

    scan_internal_vocab(kit_dir)

    if args.verify_docker:
        # Before the digests: the transcript is a file of the package, covered
        # by `SHA256SUMS` like every other.
        code = verify_docker(kit_dir)
        transcript = kit_dir / "docker" / "verify-docker.out"
        hits = [
            shape
            for shape, pattern in secret_shapes().items()
            if pattern.search(transcript.read_text())
        ]
        if hits:
            sys.exit(f"a secret shape survived redaction in docker/verify-docker.out: {', '.join(hits)}")
        leak = INTERNAL_VOCAB.search(transcript.read_text())
        if leak:
            sys.exit(f"internal vocabulary `{leak.group(0)}` leaked in docker/verify-docker.out")
        if code != 0:
            sys.exit(f"the Docker acceptance run failed (exit {code}) — its transcript is in {transcript}")

    digests = "".join(
        f"{sha256(path)}  {path.relative_to(kit_dir)}\n"
        for path in sorted(kit_dir.rglob("*"))
        if path.is_file() and path.name != "SHA256SUMS"
    )
    (kit_dir / "SHA256SUMS").write_text(digests)
    print(f"{kit_dir}")
    print(f"  icelatte + icelatte-cli {version}; {tests} tests across {len(SETS)} sets, {launches} launches logged")
    if args.verify_docker:
        print("  the Docker stack verified from the package alone — docker/verify-docker.out")


if __name__ == "__main__":
    main()
