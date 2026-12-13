#!/usr/bin/env python3
"""The documentation gate, the embedding of examples, and the release bundle.

    python3 tools/docs/docs.py check                 # what CI runs: the gate
    python3 tools/docs/docs.py embed                 # rewrite every embedded block from its file
    python3 tools/docs/docs.py bundle --out FILE [--tag v…] [--commit SHA] [--channel release|next]

The published product documentation is `docs/`: Markdown with a small front
matter, a manifest (`docs/manifest.json`) that names every page in order, and
example files embedded verbatim. The gate holds it to what a customer may
read; the bundle is what a release carries to the documentation site
(`engineering/docs-delivery.md`).

  check    fails on: a manifest that disagrees with the tree or with the
           workspace's version; a page without its front matter; internal
           vocabulary, a link into `engineering/`, a first- or second-person
           pronoun, or a non-Latin script in `README.md` or under `docs/`; an
           embedded block that differs from its file; a link that resolves to
           nothing.
  embed    rewrites every `<!-- include: PATH -->` block from PATH, relative
           to the repository root.
  selftest the gate against copies of the tree it gates, each changed in
           one way: every refusal is refused, and the unchanged copy passes
  bundle   writes `docs/` and the manifest's included files as one
           reproducible `tar.gz`: entries sorted, owner 0, mtime 0, beside
           `docs-bundle.json` (what it is) and `SHA256SUMS` (what it holds).
"""

import argparse
import gzip
import hashlib
import io
import json
import os
import pathlib
import re
import sys
import tarfile

ROOT = pathlib.Path(os.environ.get("ICELATTE_DOCS_ROOT") or pathlib.Path(__file__).resolve().parents[2])
DOCS = ROOT / "docs"
MANIFEST = DOCS / "manifest.json"
README = ROOT / "README.md"
CATEGORIES = {"getting-started", "concepts", "guides", "tutorials", "reference", "index"}

# Internal vocabulary: identifiers of the engineering process, never a customer's reading.
INTERNAL = re.compile(
    r"\b(?:SPEC-0[1-4]|DEC-\d+|T-\d+(?:\.\d+)?|ED-\d+|SQ-\d+|SGT-\d+(?:\.\d+)?|WPT-\d+(?:\.\d+)?"
    r"|SFT-\d+(?:\.\d+)?|MCT-\d+(?:\.\d+)?|BL-\d+|M[0-6](?:\.[0-9])?|P(?:1[0-6]|[1-9])"
    r"|TASKS|BACKLOG|STATE\.md|AGENTS\.md|MANIFEST\.md|ARCHITECTURE|MODEL\.md|Supervisor|pillar)s?\b"
)
# First- and second-person pronouns: the documentation is formal and timeless.
PRONOUNS = re.compile(r"\b(?:we|our|ours|us|I(?!/|-)|me|my|mine|you|your|yours|let's)\b", re.IGNORECASE)
# Scripts other than Latin and the typographic symbols.
NON_LATIN = re.compile("[\u0370-\u03FF\u0400-\u052F\u0590-\u05FF\u0600-\u06FF\u0E00-\u0E7F\u10A0-\u10FF\u1100-\u11FF\u3040-\u30FF\u3400-\u4DBF\u4E00-\u9FFF\uAC00-\uD7AF\U0001F300-\U0001FAFF]")
FENCE = re.compile(r"```[^\n]*\n(.*?)```", re.S)
INLINE = re.compile(r"`[^`\n]*`")
INCLUDE = re.compile(r"<!-- include: ([^ ]+) -->\n```[^\n]*\n(.*?)```", re.S)
LINK = re.compile(r"\[[^\]]*\]\(([^)\s]+)\)")


def workspace_version():
    text = (ROOT / "Cargo.toml").read_text()
    match = re.search(r'^version\s*=\s*"([^"]+)"', text, re.M)
    if not match:
        raise SystemExit("docs.py: the workspace Cargo.toml names no version")
    return match.group(1)


def markdown_pages():
    return sorted(p for p in DOCS.rglob("*.md") if p.is_file())


def front_matter(path):
    """The page's front matter: `key: value` lines between two `---` lines."""
    text = path.read_text()
    if not text.startswith("---\n"):
        return None
    end = text.find("\n---\n", 4)
    if end < 0:
        return None
    fields = {}
    for line in text[4:end].splitlines():
        key, sep, value = line.partition(":")
        if not sep or not key.strip():
            return None
        fields[key.strip()] = value.strip()
    return fields


def prose(path):
    """The page without its front matter, code blocks and inline code: what the reader reads."""
    text = path.read_text()
    if text.startswith("---\n"):
        end = text.find("\n---\n", 4)
        text = text[end + 5 :] if end >= 0 else text
    return INLINE.sub("", FENCE.sub("", text))


class Report:
    def __init__(self):
        self.problems = []

    def fail(self, where, what):
        self.problems.append(f"{where}: {what}")

    def done(self):
        if self.problems:
            shown = self.problems[:60]
            more = f"\n  … and {len(self.problems) - len(shown)} more" if len(self.problems) > len(shown) else ""
            sys.exit("the documentation gate refused:\n  " + "\n  ".join(shown) + more)
        print("the documentation gate passes")


def check_manifest(report):
    try:
        manifest = json.loads(MANIFEST.read_text())
    except ValueError as e:
        report.fail("docs/manifest.json", f"not JSON: {e}")
        return None
    if manifest.get("schema") != 1:
        report.fail("docs/manifest.json", "schema is not 1")
    version = workspace_version()
    if manifest.get("version") != version:
        report.fail("docs/manifest.json", f"version {manifest.get('version')!r} is not the workspace's {version!r}")
    index = manifest.get("index")
    if not index or not (DOCS / index).is_file():
        report.fail("docs/manifest.json", "the index page is missing")
    listed = []
    for section in manifest.get("sections", []):
        for slug in section.get("pages", []):
            listed.append(slug)
            path = DOCS / f"{slug}.md"
            if not path.is_file():
                report.fail("docs/manifest.json", f"page `{slug}` has no file")
                continue
            fields = front_matter(path) or {}
            if fields.get("slug") != slug:
                report.fail(rel(path), f"front matter slug {fields.get('slug')!r} is not `{slug}`")
            if fields.get("category") != section.get("id"):
                report.fail(rel(path), f"category {fields.get('category')!r} is not its section's `{section.get('id')}`")
    if len(set(listed)) != len(listed):
        report.fail("docs/manifest.json", "a page is listed twice")
    for path in markdown_pages():
        slug = rel(path)[len("docs/"):-3] if rel(path).startswith("docs/") else ""
        if path == DOCS / str(index) or slug in listed:
            continue
        report.fail(rel(path), "not in docs/manifest.json")
    for extra in manifest.get("include", []):
        if not (ROOT / extra).is_file():
            report.fail("docs/manifest.json", f"included file `{extra}` is missing")
    index_text = (DOCS / str(index)).read_text()
    for slug in listed:
        if f"]({slug}.md)" not in index_text:
            report.fail(rel(DOCS / str(index)), f"the index does not link `{slug}.md`")
    return manifest


def rel(path):
    return path.resolve().relative_to(ROOT).as_posix()


def check_pages(report, manifest):
    for path in [README] + markdown_pages():
        if path != README:
            fields = front_matter(path)
            if fields is None:
                report.fail(rel(path), "no front matter between two `---` lines")
                continue
            for key in ("title", "description", "slug", "category"):
                if not fields.get(key):
                    report.fail(rel(path), f"front matter lacks `{key}`")
            if fields.get("category") and fields["category"] not in CATEGORIES:
                report.fail(rel(path), f"category {fields['category']!r} is not one of {sorted(CATEGORIES)}")
        text = prose(path)
        for match in INTERNAL.finditer(text):
            report.fail(rel(path), f"internal vocabulary `{match.group(0)}`")
        for match in PRONOUNS.finditer(text):
            report.fail(rel(path), f"pronoun `{match.group(0)}`")
        for match in NON_LATIN.finditer(text):
            report.fail(rel(path), f"non-Latin character U+{ord(match.group(0)):04X}")
        if path != README and "engineering/" in path.read_text():
            report.fail(rel(path), "names `engineering/`: the published documentation does not point into it")


def check_includes(report):
    """Every `<!-- include: PATH -->` block is PATH, byte for byte."""
    count = 0
    for path in markdown_pages():
        for match in INCLUDE.finditer(path.read_text()):
            count += 1
            source = ROOT / match.group(1)
            if not source.is_file():
                report.fail(rel(path), f"embeds `{match.group(1)}`, which is missing")
                continue
            if match.group(2) != source.read_text():
                report.fail(rel(path), f"the embedded block of `{match.group(1)}` differs from the file — run `python3 tools/docs/docs.py embed`")
    if count == 0:
        report.fail("docs/", "no embedded example: the tutorials embed their files")


def embed():
    changed = 0
    for path in markdown_pages():
        text = path.read_text()

        def repl(match):
            return f"<!-- include: {match.group(1)} -->\n```{match.group(2)}\n{pathlib.Path(ROOT / match.group(1)).read_text()}```"

        new = re.sub(r"<!-- include: ([^ ]+) -->\n```([^\n]*)\n.*?```", repl, text, flags=re.S)
        if new != text:
            path.write_text(new)
            changed += 1
    print(f"embedded blocks rewritten in {changed} page(s)")


def check_links(report, manifest):
    included = set(manifest.get("include", [])) if manifest else set()

    def targets(text):
        return [m.group(1) for m in LINK.finditer(text)]

    for path in [README] + markdown_pages() + [ROOT / "CONTRIBUTING.md", ROOT / "DEVELOPMENT.md", ROOT / "GOVERNANCE.md", ROOT / "SECURITY.md"]:
        if not path.is_file():
            continue
        for target in targets(path.read_text()):
            if target.startswith(("http://", "https://", "mailto:", "#")):
                continue
            clean = target.split("#")[0]
            if not clean:
                continue
            if clean.startswith("/"):
                if path.parent != DOCS or clean[1:] not in included:
                    report.fail(rel(path), f"link `{target}`: a `/` link addresses an included file of the bundle")
                continue
            if not (path.parent / clean).resolve().exists():
                report.fail(rel(path), f"link `{target}` resolves to nothing")


def check(report):
    manifest = check_manifest(report)
    check_pages(report, manifest)
    check_includes(report)
    check_links(report, manifest)
    report.done()


def bundle(out, tag, commit, channel):
    """`docs/` and the included files as one reproducible tar.gz."""
    manifest = json.loads(MANIFEST.read_text())
    version = manifest["version"]
    entries = {}
    for path in sorted(DOCS.rglob("*")):
        if path.is_file():
            entries[f"docs/{path.relative_to(DOCS).as_posix()}"] = path.read_bytes()
    for extra in manifest.get("include", []):
        entries[extra] = (ROOT / extra).read_bytes()
    info = {
        "schema": 1,
        "product": manifest["product"],
        "version": version,
        "channel": channel,
        "tag": tag or f"v{version}",
        "commit": commit,
        "manifest": "docs/manifest.json",
        "index": f"docs/{manifest['index']}",
        "files": len(entries) + 1,
    }
    entries["docs-bundle.json"] = (json.dumps(info, indent=2, sort_keys=True) + "\n").encode()
    sums = "".join(f"{hashlib.sha256(data).hexdigest()}  {name}\n" for name, data in sorted(entries.items()) if name != "SHA256SUMS")
    entries["SHA256SUMS"] = sums.encode()
    out.parent.mkdir(parents=True, exist_ok=True)
    # A gzip header without a time or a name: two builds of one tree are one file.
    with out.open("wb") as raw:
        with gzip.GzipFile(fileobj=raw, mode="wb", filename="", mtime=0) as gz:
            with tarfile.open(fileobj=gz, mode="w", format=tarfile.PAX_FORMAT) as tar:
                for name in sorted(entries):
                    data = entries[name]
                    member = tarfile.TarInfo(name)
                    member.size = len(data)
                    member.mode = 0o644
                    member.uid = member.gid = 0
                    member.uname = member.gname = ""
                    member.mtime = 0
                    tar.addfile(member, io.BytesIO(data))
    print(f"{out} — version {version}, {info['files']} files, {out.stat().st_size} bytes")


def selftest():
    """Every refusal of the gate, on a copy of the tree changed in one way."""
    import shutil
    import subprocess
    import tempfile

    script = pathlib.Path(__file__).resolve()
    work = pathlib.Path(tempfile.mkdtemp(prefix="icelatte-docs-selftest-"))
    checks = 0

    def run(where):
        env = dict(os.environ, ICELATTE_DOCS_ROOT=str(where))
        done = subprocess.run([sys.executable, str(script), "check"], env=env, capture_output=True, text=True)
        return done.returncode, done.stdout + done.stderr

    def case(name, change, refused):
        nonlocal checks
        where = work / name
        shutil.copytree(work / "base", where)
        change(where)
        code, report = run(where)
        if code == 0 or refused not in report:
            shutil.rmtree(work, ignore_errors=True)
            sys.exit(f"docs.py selftest failed: `{name}` was not refused with `{refused}`:\n{report}")
        checks += 1

    def edit(path, old, new):
        text = path.read_text()
        if old not in text:
            raise SystemExit(f"docs.py selftest: `{old[:40]}` is not in {path.name}")
        path.write_text(text.replace(old, new, 1))

    try:
        base = work / "base"
        base.mkdir()
        # The tree without what is ignored of it, so that each link resolves as it
        # does here — by walking the files, not by asking git: a tree may have no
        # repository (an isolated copy under mutation has none).
        skipped = {".git", "target", ".reports", ".local-research", "__pycache__", "node_modules"}
        for path in sorted(ROOT.rglob("*")):
            relative = path.relative_to(ROOT)
            if set(relative.parts) & skipped or not path.is_file() or path.stat().st_size > 8 << 20:
                continue
            target = base / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, target)
        code, report = run(base)
        if code != 0:
            sys.exit(f"docs.py selftest failed: the unchanged copy does not pass:\n{report}")
        checks += 1

        page = "docs/concepts/data-model.md"
        case("vocabulary", lambda w: (w / page).write_text((w / page).read_text() + "\nSee SPEC-02 §12.16.\n"), "internal vocabulary `SPEC-02`")
        case("milestone", lambda w: (w / "README.md").write_text((w / "README.md").read_text() + "\nDelivered in M4.1.\n"), "internal vocabulary `M4.1`")
        case("task", lambda w: (w / page).write_text((w / page).read_text() + "\nFixed (T-421, ED-98).\n"), "internal vocabulary `T-421`")
        case("pronoun", lambda w: (w / page).write_text((w / page).read_text() + "\nYou can read a node.\n"), "pronoun `You`")
        case("script", lambda w: (w / page).write_text((w / page).read_text() + "\nПривет\n"), "non-Latin character U+041F")
        case("engineering", lambda w: (w / page).write_text((w / page).read_text() + "\nThe design is under engineering/.\n"), "names `engineering/`")
        case("link", lambda w: (w / page).write_text((w / page).read_text() + "\n[Nothing](no-such-page.md)\n"), "link `no-such-page.md` resolves to nothing")
        stray = "docs/stray.md"
        case("outside", lambda w: (w / stray).write_text("---\ntitle: Stray\ndescription: A page outside the manifest\nslug: stray\ncategory: concepts\n---\n\n# Stray\n"), "not in docs/manifest.json")
        current = f'"version": "{workspace_version()}"'
        case("version", lambda w: edit(w / "docs/manifest.json", current, '"version": "9.0.0"'), "is not the workspace's")
        case("slug", lambda w: edit(w / page, "slug: concepts/data-model", "slug: concepts/elsewhere"), "front matter slug")
        case("front-matter", lambda w: (w / page).write_text((w / page).read_text().split("\n---\n", 1)[1]), "no front matter")
        case("embedded", lambda w: edit(w / "docs/tutorials/workflow-pipeline.md", "graph create pm \"Project management\"\nkey-type create ordinal dense ordinal\nattr create title string", "graph create pm \"Project management\"\nkey-type create ordinal sparse ordinal\nattr create title string"), "differs from the file")
        index = "docs/README.md"
        case("index", lambda w: [w.joinpath(index).write_text("\n".join(line for line in w.joinpath(index).read_text().splitlines() if "(guides/pooler.md)" not in line))], "the index does not link `guides/pooler.md`")

        # What the gate lets through: a pronoun or an identifier inside code.
        where = work / "code-is-not-prose"
        shutil.copytree(base, where)
        text = (where / page).read_text() + "\nA code span `you`, a block:\n\n```text\nSPEC-02 §12.16 and we\n```\n"
        (where / page).write_text(text)
        code, report = run(where)
        if code != 0:
            sys.exit(f"docs.py selftest failed: code is prose to the gate:\n{report}")
        checks += 1
        print(f"docs.py selftest passes ({checks} checks)")
    finally:
        shutil.rmtree(work, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("check", help="the gate")
    sub.add_parser("selftest", help="the gate against changed copies of the tree")
    sub.add_parser("embed", help="rewrite the embedded blocks")
    pack = sub.add_parser("bundle", help="the release bundle")
    pack.add_argument("--out", required=True, type=pathlib.Path)
    pack.add_argument("--tag")
    pack.add_argument("--commit", default="")
    pack.add_argument("--channel", choices=["release", "next"], default="release")
    args = parser.parse_args()
    if args.command == "check":
        check(Report())
    elif args.command == "selftest":
        selftest()
    elif args.command == "embed":
        embed()
    else:
        bundle(args.out, args.tag, args.commit, args.channel)


if __name__ == "__main__":
    main()
