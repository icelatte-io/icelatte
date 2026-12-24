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
           nothing; a file of a bundle named as the site's own files
           (`versions.json`, `search.json`), or a page slugged `search`.
  embed    rewrites every `<!-- include: PATH -->` block from PATH, relative
           to the repository root.
  selftest the gate against copies of the tree it gates, each changed in
           one way: every refusal is refused, and the unchanged copy passes
  bundle   writes `docs/`, the manifest's included files and every file a page
           embeds as one reproducible `tar.gz`: entries sorted, owner 0,
           mtime 0, beside `docs-bundle.json` (what it is), `llms.txt` and
           `llms-full.txt` (the map an agent reads), and `SHA256SUMS`; the
           manifest as packed says every member (`files`), every tracked
           feature (`features`) and the grammar's keywords (`grammar`).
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
CATEGORIES = {"getting-started", "concepts", "guides", "tutorials", "reference", "notices", "index"}
# The section of notices stands last in the navigation.
NOTICES = "notices"
# The site's own files, and the slug of its search (`docs-delivery.md` §8): the site
# answers them before any file of a bundle, so a bundle holds neither name and no page
# has the slug.
SITE_FILES = {"versions.json", "search.json", "notices.json"}
SITE_SLUG = "search"
# A tracked feature's id, and a version a notice may name (`next` too).
FEATURE_ID = re.compile(r"^[a-z0-9]+(-[a-z0-9]+)*$")
VERSION = re.compile(r"^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$")
# The marker of a tracked feature: the line before a heading.
MARKER = re.compile(r"^<!-- feature: ([^ ]+) -->$")
HEADING = re.compile(r"^#{1,6} +(.*)$")
REPO_URL = "https://github.com/icelatte-io/icelatte"
# A page's description, as a search result shows it under the title.
DESCRIPTION_SHOWN = 160
# The diagrams of `docs/assets/`: their size, and the tokens of the site a colour may name.
ASSET_BYTES = 100 * 1024
ASSET_TOKENS = {
    "--ink-primary", "--ink-secondary", "--ink-muted", "--bg-canvas", "--bg-surface",
    "--bg-surface-2", "--border-subtle", "--border-strong", "--signal-transition",
    "--signal-guard", "--signal-refusal",
}
VAR = re.compile(r"var\(\s*(--[a-z0-9-]+)\s*(,\s*([^()]*?)\s*)?\)")
# The six tags of a fence (`docs-delivery.md` §9); the two last are for a file a page embeds.
FENCE_TAGS = {"sh", "text", "toml", "json", "icelatte-schema", "icelatte-script"}
PRODUCT_TAGS = {"icelatte-schema", "icelatte-script"}
# What a line of an `sh` block may begin with: the product, the tools its pages run, and
# any script named by its path.
COMMANDS = {
    "icelatte", "icelatte-cli", "icelatte-pooler", "cargo", "curl", "docker", "git", "sh", "sudo",
    "cd", "cp", "echo", "cat", "printf", "export", "mkdir", "rm", "tar", "sha256sum",
    "systemctl", "journalctl", "loginctl", "kill", "ps", "ls", "sleep",
}
FENCED = re.compile(r"```([^\n`]*)\n(.*?)```", re.S)
# The site's root, where an agent's index leads: a release under its version, `next` under its word.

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
        self.warnings = []

    def fail(self, where, what):
        self.problems.append(f"{where}: {what}")

    def warn(self, where, what):
        self.warnings.append(f"{where}: {what}")

    def done(self):
        if self.problems:
            shown = self.problems[:60]
            more = f"\n  … and {len(self.problems) - len(shown)} more" if len(self.problems) > len(shown) else ""
            sys.exit("the documentation gate refused:\n  " + "\n  ".join(shown) + more)
        print("the documentation gate passes")
        for warning in self.warnings:
            print(f"  warns: {warning}")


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
            if len(fields.get("description", "")) > DESCRIPTION_SHOWN:
                report.warn(rel(path), f"the description is {len(fields['description'])} characters; a search result shows about {DESCRIPTION_SHOWN}")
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
    # A file the manifest includes travels in the bundle (`CHANGELOG.md`): the
    # rule of the pages is its rule. The site found the one link that got
    # through (its letter of 2026-12-22): the rule read the pages alone.
    for extra in (manifest.get("include", []) if manifest else []):
        path = ROOT / extra
        if path.is_file() and "engineering/" in path.read_text():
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


def heading_id(text):
    """The id a heading's text gets, as GitHub makes it: lower case, every
    mark dropped but `-` and `_`, a space a hyphen — on the text without the
    marks of inline code, and with the text of a link and not its address."""
    text = re.sub(r"`([^`]*)`", r"\1", text)
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"<[^>]+>", "", text)
    text = text.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
    kept = "".join(c if c.isalnum() or c in "-_ " else "" for c in text.lower())
    return kept.strip().replace(" ", "-")


def heading_ids(path):
    """The ids of a page's headings; a second heading of one text is numbered
    `-1`, a third `-2`. Code blocks are not prose."""
    ids, seen, fenced = set(), {}, False
    for line in path.read_text().splitlines():
        if line.startswith("```"):
            fenced = not fenced
            continue
        match = re.match(r"#{1,6} +(.*)$", line) if not fenced else None
        if not match:
            continue
        slug = heading_id(match.group(1).strip())
        count = seen.get(slug, 0)
        seen[slug] = count + 1
        ids.add(slug if count == 0 else f"{slug}-{count}")
    return ids


def check_links(report, manifest):
    included = set(manifest.get("include", [])) if manifest else set()

    def targets(text):
        return [m.group(1) for m in LINK.finditer(text)]

    for path in [README] + markdown_pages() + [ROOT / "CONTRIBUTING.md", ROOT / "DEVELOPMENT.md", ROOT / "GOVERNANCE.md", ROOT / "SECURITY.md"]:
        if not path.is_file():
            continue
        for target in targets(path.read_text()):
            if target.startswith(("http://", "https://", "mailto:")):
                continue
            clean, _, anchor = target.partition("#")
            if clean.startswith("/"):
                # From any page of the bundle: a `/` link addresses the root of it.
                if not path.resolve().is_relative_to(DOCS.resolve()) or clean[1:] not in included:
                    report.fail(rel(path), f"link `{target}`: a `/` link addresses an included file of the bundle")
                continue
            dest = path if not clean else (path.parent / clean).resolve()
            if not dest.exists():
                report.fail(rel(path), f"link `{target}` resolves to nothing")
            elif anchor and dest.is_file() and dest.suffix == ".md":
                if anchor not in heading_ids(dest):
                    report.fail(rel(path), f"link `{target}`: `{anchor}` is no heading of {rel(dest)}")


def slug_of(path):
    return rel(path)[len("docs/"):-3]


def pages_in_order(manifest):
    """The index page and every listed page, in reading order: paths under `docs/`."""
    names = [str(manifest["index"])] if manifest.get("index") else []
    names += [f"{slug}.md" for section in manifest.get("sections", []) for slug in section.get("pages", [])]
    return [DOCS / name for name in names]


def tracked(path):
    """What a page says of tracked features: `(ids of its front matter, its markers, its notice)` —
    a marker as `(line number, id, the heading's id)`; a notice as `(feature, since)`."""
    text = path.read_text()
    fields = front_matter(path) or {}
    lines = text.splitlines()
    markers = []
    for number, line in enumerate(lines):
        match = MARKER.match(line.strip())
        if not match:
            continue
        heading = next((later for later in lines[number + 1 :] if later.strip()), "")
        said = HEADING.match(heading)
        markers.append((number + 1, match.group(1), heading_id(said.group(1).strip()) if said else None))
    notice = (fields.get("feature", ""), fields.get("since", "")) if fields.get("kind") == "notice" else None
    return fields.get("features", "").split(), markers, notice


def check_notices(report, manifest):
    """The convention of change notices (`docs-delivery.md` §5.2): an id in kebab-case and once
    on a page; a marker the line before a heading; a notice with `feature` and `since`, for a
    feature the same tree documents; the section of notices last."""
    sections = [section.get("id") for section in manifest.get("sections", [])] if manifest else []
    if NOTICES in sections and sections[-1] != NOTICES:
        report.fail("docs/manifest.json", f"the section `{NOTICES}` stands last in the navigation")
    listed = {slug for section in (manifest or {}).get("sections", []) if section.get("id") == NOTICES for slug in section.get("pages", [])}
    documented = set()
    notices = []
    for path in markdown_pages():
        names, markers, notice = tracked(path)
        # An id is kebab-case; the front matter names it once; and one marker
        # of a feature stands on a page — the site shows one notice under a
        # marker. To name a feature in the front matter and to mark one of its
        # headings is the ordinary shape of the page that documents it.
        for said in names + [marker[1] for marker in markers]:
            if not FEATURE_ID.match(said):
                report.fail(rel(path), f"the id `{said}` of a feature is not kebab-case")
        for named in names:
            if names.count(named) > 1:
                report.fail(rel(path), f"the feature `{named}` is named twice in the front matter")
        marked = [marker[1] for marker in markers]
        for feature in marked:
            if marked.count(feature) > 1:
                report.fail(rel(path), f"the feature `{feature}` is marked twice on the page")
        for number, said, heading in markers:
            documented.add(said)
            if heading is None:
                report.fail(rel(path), f"line {number}: the marker of `{said}` does not precede a heading")
        if notice is not None:
            feature, since = notice
            for key, value in (("feature", feature), ("since", since)):
                if not value:
                    report.fail(rel(path), f"a notice names no `{key}`")
            if feature and not FEATURE_ID.match(feature):
                report.fail(rel(path), f"the id `{feature}` of a notice is not kebab-case")
            if since and since != "next" and not VERSION.match(since):
                report.fail(rel(path), f"`{since}` is neither a version nor `next`")
            if slug_of(path) not in listed:
                report.fail(rel(path), f"a notice stands in the section `{NOTICES}`")
            notices.append((path, feature))
        documented.update(names)
    for path, feature in notices:
        if feature and feature not in documented:
            report.fail(rel(path), f"the feature `{feature}` is named nowhere else in this tree: no marker, no front matter")


def check_fences(report):
    """The rules of fences (`docs-delivery.md` §9): six tags and no others (R1); an `sh` block
    holds commands only, and a `$` prompt is never written, in any block (R2, R3); the two
    languages of the tool are for a file a page embeds (R4)."""
    for path in [README] + markdown_pages():
        text = path.read_text()
        lines = text.splitlines()
        for match in FENCED.finditer(text):
            tag = match.group(1).strip()
            where = text.count("\n", 0, match.start()) + 1
            if tag not in FENCE_TAGS:
                report.fail(rel(path), f"line {where}: the fence carries `{tag or 'no tag'}`, and not one of {sorted(FENCE_TAGS)}")
                continue
            body_lines = match.group(2).splitlines()
            for offset, line in enumerate(body_lines):
                if line.lstrip().startswith("$ "):
                    report.fail(rel(path), f"line {where + 1 + offset}: a `$` prompt is drawn by the site and never written")
            if tag != "sh":
                continue
            continued = False
            for offset, line in enumerate(body_lines):
                stripped = line.strip()
                if not stripped or continued or stripped.startswith(("#", "\\")):
                    continued = stripped.endswith("\\")
                    continue
                first = re.sub(r"^(?:[A-Z_][A-Z0-9_]*=\S*\s+)+", "", stripped).split()[0]
                if first not in COMMANDS and "/" not in first:
                    report.fail(rel(path), f"line {where + 1 + offset}: `{first}` is no command of an `sh` block — output belongs in a `text` block below")
                continued = stripped.endswith("\\")
        # R4: the two languages are embedded files, and nothing else.
        for match in FENCED.finditer(text):
            if match.group(1).strip() in PRODUCT_TAGS:
                where = text.count("\n", 0, match.start())
                before = lines[where - 1] if where >= 1 else ""
                if not before.startswith("<!-- include: "):
                    report.fail(rel(path), f"line {where + 1}: `{match.group(1).strip()}` is for a file a page embeds (`<!-- include: PATH -->` the line before)")
                    break


def check_assets(report):
    """The diagrams of `docs/assets/` (`docs-delivery.md` §9): an SVG that is small,
    well-formed, with no script and no address outside the file, coloured by the tokens
    of the site with a literal fallback, and made from a text source that stands beside
    it. Nothing else stands in the directory."""
    assets = DOCS / "assets"
    if not assets.is_dir():
        return
    import xml.etree.ElementTree as ElementTree

    names = sorted(path.name for path in assets.iterdir() if path.is_file())
    for name in names:
        path = assets / name
        if not name.endswith(".svg"):
            if not any(other.startswith(name.rsplit(".", 1)[0] + ".") and other.endswith(".svg") for other in names):
                report.fail(rel(path), "stands in docs/assets/ beside no diagram: only the text source of a diagram may")
            continue
        if path.stat().st_size > ASSET_BYTES:
            report.fail(rel(path), f"is over {ASSET_BYTES // 1024} KB")
        sources = [other for other in names if other != name and other.rsplit(".", 1)[0] == name[:-4]]
        if not sources or all((assets / source).stat().st_size == 0 for source in sources):
            report.fail(rel(path), "has no text source beside it: a diagram is generated, never drawn alone")
        try:
            root = ElementTree.fromstring(path.read_bytes())
        except ElementTree.ParseError as e:
            report.fail(rel(path), f"is not well-formed XML: {e}")
            continue
        for element in root.iter():
            if element.tag.rsplit("}", 1)[-1] == "script":
                report.fail(rel(path), "holds a `<script>`")
            for key, value in element.attrib.items():
                if key.startswith("xmlns"):
                    continue
                if "http://" in value or "https://" in value:
                    report.fail(rel(path), f"names an address outside the file in `{key}`")
                for match in VAR.finditer(value):
                    token, fallback = match.group(1), match.group(3)
                    if token not in ASSET_TOKENS:
                        report.fail(rel(path), f"names `{token}`, which is no token of the site")
                    if not fallback:
                        report.fail(rel(path), f"`{token}` is written without a literal fallback")
                for match in VAR.finditer(element.text or ""):
                    if match.group(1) not in ASSET_TOKENS:
                        report.fail(rel(path), f"names `{match.group(1)}`, which is no token of the site")


def bundle_members():
    """Every file a bundle holds, as the builder packs them (`docs-delivery.md` §4): `docs/`,
    the files the manifest includes, and every file a page embeds."""
    members = [path for path in DOCS.rglob("*") if path.is_file()]
    if MANIFEST.is_file():
        try:
            manifest = json.loads(MANIFEST.read_text())
        except ValueError:
            manifest = {}
        included = manifest.get("include") if isinstance(manifest, dict) else None
        members += [ROOT / extra for extra in (included if isinstance(included, list) else []) if isinstance(extra, str)]
    for path in markdown_pages():
        for match in re.finditer(r"<!-- include: ([^ ]+) -->", path.read_text()):
            members.append(ROOT / match.group(1))
    return members


def check_addresses(report):
    """The site's own addresses (`docs-delivery.md` §8): the site answers `versions.json`,
    `search.json` and `notices.json` before any file of a bundle, so a bundle holds no file of
    either name; and
    `search` is no page's slug."""
    for path in bundle_members():
        if path.name in SITE_FILES:
            report.fail(rel(path), f"is named as the site's own file `{path.name}`: the site answers that address before any file of a bundle — another name")
    for path in markdown_pages():
        if slug_of(path) == SITE_SLUG:
            report.fail(rel(path), f"has the slug `{SITE_SLUG}`: `/docs/{SITE_SLUG}.json` is the site's own address — another slug")


def check(report):
    manifest = check_manifest(report)
    check_pages(report, manifest)
    check_includes(report)
    check_fences(report)
    check_assets(report)
    check_addresses(report)
    check_notices(report, manifest)
    check_links(report, manifest)
    report.done()


def stage_of(version):
    """`alpha`, `beta`, `rc` or `stable`, from the version's prerelease."""
    first = version.split("-", 1)[1].split(".", 1)[0] if "-" in version else ""
    return {"alpha": "alpha", "beta": "beta", "rc": "rc"}.get(first, "stable")


def features_object(paths, since_of):
    """What the bundle says of every tracked feature, derived from the pages: where it is
    documented, the ids of the headings its markers precede, and its notices."""
    out = {}

    def entry(feature):
        return out.setdefault(feature, {"pages": [], "markers": [], "notices": []})

    for path in paths:
        slug = slug_of(path)
        names, markers, notice = tracked(path)
        for feature in names + [marker[1] for marker in markers]:
            pages = entry(feature)["pages"]
            if slug not in pages:
                pages.append(slug)
        for _, feature, heading in markers:
            entry(feature)["markers"].append({"page": slug, "heading": heading})
        if notice is not None:
            entry(notice[0])["notices"].append({"page": slug, "since": since_of(notice[1])})
    return out


def llms(manifest, channel, version):
    """`llms.txt`, the map an agent reads, and `llms-full.txt`, every page in reading order."""
    base = f"/docs/v{version}" if channel == "release" else "/docs/next"
    index = f"""# IcelatteDB {version} — the documentation

> The documentation of IcelatteDB {version} as this bundle holds it. Every address below is
> absolute on the documentation site and belongs to this documentation alone.

"""
    index += f"- [The documentation]({base}): every page, in reading order\n"
    for section in manifest.get("sections", []):
        index += f"\n## {section.get('title', section.get('id', ''))}\n\n"
        for slug in section.get("pages", []):
            fields = front_matter(DOCS / f"{slug}.md") or {}
            index += f"- [{fields.get('title', slug)}]({base}/{slug}): {fields.get('description', '')}\n"
    for extra in manifest.get("include", []):
        if extra.endswith(".md"):
            index += f"\n- [{extra[:-3]}]({base}/{extra[:-3]})\n"
    whole = ""
    for path in pages_in_order(manifest):
        fields = front_matter(path) or {}
        text = path.read_text()
        body = text[text.find("\n---\n", 4) + 5 :] if text.startswith("---\n") else text
        whole += f"# {fields.get('title', slug_of(path))}\n\nSource: {base}/{slug_of(path)}\n\n{body.strip()}\n\n---\n\n"
    return index, whole


def bundle(out, tag, commit, channel, date=""):
    """`docs/` and the included files as one reproducible tar.gz, with what the site reads
    beside them (`docs-delivery.md` §4)."""
    if date and not re.match(r"^\d{4}-\d{2}-\d{2}$", date):
        raise SystemExit("docs.py: --date is YYYY-MM-DD, the day of the release")
    manifest = json.loads(MANIFEST.read_text())
    version = manifest["version"]
    paths = pages_in_order(manifest)
    entries = {}
    for path in sorted(DOCS.rglob("*")):
        if path.is_file():
            entries[f"docs/{path.relative_to(DOCS).as_posix()}"] = path.read_bytes()
    for extra in manifest.get("include", []):
        entries[extra] = (ROOT / extra).read_bytes()
    # Every file a page embeds travels at its path: a tutorial's seed is the page's own.
    for path in markdown_pages():
        for match in re.finditer(r"<!-- include: ([^ ]+) -->", path.read_text()):
            entries[match.group(1)] = (ROOT / match.group(1)).read_bytes()

    # A notice is written once: in a release `since: next` is the version of the release.
    def since_of(since):
        return version if channel == "release" and since == "next" else since

    for path in paths:
        if (tracked(path)[2] or ("", ""))[0] and channel == "release":
            name = f"docs/{path.relative_to(DOCS).as_posix()}"
            entries[name] = re.sub(rb"(?m)^since: next$", f"since: {version}".encode(), entries[name])
    index, whole = llms(manifest, channel, version)
    entries["llms.txt"] = index.encode()
    entries["llms-full.txt"] = whole.encode()
    # Every member is declared, and the declaration is made when they are all
    # known: the pages and the embedded files, the manifest, the two indexes
    # beside it, the list of checksums — and nothing that is not there.
    packed = dict(manifest)
    packed["files"] = sorted(
        set(entries) | {"docs/manifest.json", "docs-bundle.json", "SHA256SUMS"}
    )
    packed["features"] = features_object(paths, since_of)
    packed["grammar"] = json.loads((DOCS / "grammar.json").read_text())
    entries["docs/manifest.json"] = (
        json.dumps(packed, indent=2, ensure_ascii=False) + "\n"
    ).encode()
    tag = tag or f"v{version}"
    info = {
        "schema": 1,
        "product": manifest["product"],
        "version": version,
        "stage": stage_of(version),
        "channel": channel,
        "tag": tag,
        "commit": commit,
        "released_at": date or None,
        "repo_url": REPO_URL,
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

    def ok(condition, what):
        """One check that is neither a refusal nor a let-through of the gate."""
        nonlocal checks
        if not condition:
            shutil.rmtree(work, ignore_errors=True)
            sys.exit(f"docs.py selftest failed: {what}")
        checks += 1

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

    def lets(name, change, what):
        """What the gate lets through: the changed copy passes."""
        nonlocal checks
        where = work / name
        shutil.copytree(work / "base", where)
        change(where)
        code, report = run(where)
        if code != 0:
            shutil.rmtree(work, ignore_errors=True)
            sys.exit(f"docs.py selftest failed: {what} was refused:\n{report}")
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

        # The contract names what the gate refuses (`docs-delivery.md` §8).
        contract = (ROOT / "engineering/docs-delivery.md").read_text()
        ok(all(f"`{name}`" in contract for name in sorted(SITE_FILES)) and f"`{SITE_SLUG}` is no page's slug" in contract, "the contract names the site's own files and the slug")

        page = "docs/concepts/data-model.md"
        case("vocabulary", lambda w: (w / page).write_text((w / page).read_text() + "\nSee SPEC-02 §12.16.\n"), "internal vocabulary `SPEC-02`")
        case("milestone", lambda w: (w / "README.md").write_text((w / "README.md").read_text() + "\nDelivered in M4.1.\n"), "internal vocabulary `M4.1`")
        case("task", lambda w: (w / page).write_text((w / page).read_text() + "\nFixed (T-421, ED-98).\n"), "internal vocabulary `T-421`")
        case("pronoun", lambda w: (w / page).write_text((w / page).read_text() + "\nYou can read a node.\n"), "pronoun `You`")
        case("script", lambda w: (w / page).write_text((w / page).read_text() + "\nПривет\n"), "non-Latin character U+041F")
        case("engineering", lambda w: (w / page).write_text((w / page).read_text() + "\nThe design is under engineering/.\n"), "names `engineering/`")
        case("link", lambda w: (w / page).write_text((w / page).read_text() + "\n[Nothing](no-such-page.md)\n"), "link `no-such-page.md` resolves to nothing")
        # A `/` link addresses the root of the bundle from any page of it.
        nested = "docs/getting-started/installation.md"
        slash = lambda w: (w / nested).write_text((w / nested).read_text() + "\nSee the [changelog](/CHANGELOG.md).\n")  # noqa: E731
        lets("slash-link", slash, "a `/` link from a page under docs/")
        case("slash-link-outside", lambda w: (w / page).write_text((w / page).read_text() + "\n[Nothing](/no-such-file.md)\n"), "a `/` link addresses an included file of the bundle")
        case("slash-link-from-outside", lambda w: (w / "CONTRIBUTING.md").write_text((w / "CONTRIBUTING.md").read_text() + "\n[Nothing](/CHANGELOG.md)\n"), "a `/` link addresses an included file of the bundle")
        # An anchor is verified against the headings of its page.
        case("anchor", lambda w: (w / page).write_text((w / page).read_text() + "\n[Nothing](../getting-started/installation.md#no-such-heading)\n"), "`no-such-heading` is no heading of")
        case("anchor-here", lambda w: (w / page).write_text((w / page).read_text() + "\n[Nothing](#nowhere)\n"), "`nowhere` is no heading of")
        lets("anchor-there", lambda w: (w / page).write_text((w / page).read_text() + "\n[How to run it](../getting-started/installation.md#run-as-a-service), [this one](#the-hierarchy), and [the sixth](#deep)\n\n###### Deep\n"), "a link to a heading that is there, to the sixth level")
        # A second heading of one text is numbered.
        lets("anchor-twins", lambda w: (w / page).write_text((w / page).read_text() + "\n## Twins\n\n## Twins\n\n[The second](#twins-1) and [the first](#twins)\n"), "the second of two headings of one text")
        # A `#` line inside a code block is no heading.
        case("anchor-in-code", lambda w: (w / page).write_text((w / page).read_text() + "\n```text\n# not a heading\n```\n\n[Nothing](#not-a-heading)\n"), "`not-a-heading` is no heading of")
        stray = "docs/stray.md"
        case("outside", lambda w: (w / stray).write_text("---\ntitle: Stray\ndescription: A page outside the manifest\nslug: stray\ncategory: concepts\n---\n\n# Stray\n"), "not in docs/manifest.json")
        current = f'"version": "{workspace_version()}"'
        case("version", lambda w: edit(w / "docs/manifest.json", current, '"version": "9.0.0"'), "is not the workspace's")
        case("slug", lambda w: edit(w / page, "slug: concepts/data-model", "slug: concepts/elsewhere"), "front matter slug")
        case("front-matter", lambda w: (w / page).write_text((w / page).read_text().split("\n---\n", 1)[1]), "no front matter")
        case("embedded", lambda w: edit(w / "docs/tutorials/workflow-pipeline.md", "graph create pm \"Project management\"\nkey-type create ordinal dense ordinal\nattr create title string", "graph create pm \"Project management\"\nkey-type create ordinal sparse ordinal\nattr create title string"), "differs from the file")
        index = "docs/README.md"
        case("index", lambda w: [w.joinpath(index).write_text("\n".join(line for line in w.joinpath(index).read_text().splitlines() if "(guides/pooler.md)" not in line))], "the index does not link `guides/pooler.md`")

        # The rules of fences (`docs-delivery.md` §9).
        case("fence-untagged", lambda w: (w / page).write_text((w / page).read_text() + "\n```\nplain text\n```\n"), "the fence carries `no tag`")
        case("fence-other-tag", lambda w: (w / page).write_text((w / page).read_text() + "\n```output\nkey  demo\n```\n"), "the fence carries `output`")
        case("fence-prompt", lambda w: (w / page).write_text((w / page).read_text() + "\n```sh\n$ icelatte-cli status\n```\n"), "a `$` prompt is drawn by the site and never written")
        case("fence-prompt-in-text", lambda w: (w / page).write_text((w / page).read_text() + "\n```text\n$ icelatte-cli status\n```\n"), "a `$` prompt is drawn by the site and never written")
        case("fence-output-in-sh", lambda w: (w / page).write_text((w / page).read_text() + "\n```sh\nicelatte-cli status\nkey  demo\n```\n"), "`key` is no command of an `sh` block")
        case("fence-product-tag-without-include", lambda w: (w / page).write_text((w / page).read_text() + "\n```icelatte-schema\ngraph create pm \"Project management\"\n```\n"), "is for a file a page embeds")
        lets("fence-sh", lambda w: (w / page).write_text((w / page).read_text() + "\n```sh\n# a comment\nNO_COLOR=1 icelatte-cli status \\\n  --format json\ndocker/up.sh run --rm client status\n```\n"), "commands, a comment, a continuation and a script by its path")

        # A long description is warned of, and refuses nothing.
        where = work / "long-description"
        shutil.copytree(work / "base", where)
        (where / page).write_text((where / page).read_text().replace("category: concepts\n", "category: concepts\ndescription: " + "x" * 200 + "\n", 1))
        code, report = run(where)
        ok(code == 0 and "warns:" in report and "200 characters" in report, "a long description is warned of, and refuses nothing")

        # The diagrams (`docs-delivery.md` §9).
        def asset(w, svg, source="graph pm; pm --> task;"):
            (w / "docs/assets").mkdir(exist_ok=True)
            (w / "docs/assets/one.mmd").write_text(source)
            (w / "docs/assets/one.svg").write_text(svg)
        good_svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect fill="var(--ink-primary, #141414)"/></svg>\n'
        lets("asset", lambda w: asset(w, good_svg), "a diagram made from a text source, coloured by a token with a fallback")
        case("asset-script", lambda w: asset(w, '<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>'), "holds a `<script>`")
        case("asset-address", lambda w: asset(w, '<svg xmlns="http://www.w3.org/2000/svg"><image href="https://example.org/x.png"/></svg>'), "names an address outside the file")
        case("asset-token", lambda w: asset(w, '<svg xmlns="http://www.w3.org/2000/svg"><rect fill="var(--no-such, #fff)"/></svg>'), "names `--no-such`, which is no token of the site")
        case("asset-no-fallback", lambda w: asset(w, '<svg xmlns="http://www.w3.org/2000/svg"><rect fill="var(--ink-primary)"/></svg>'), "is written without a literal fallback")
        case("asset-no-source", lambda w: (asset(w, good_svg), (w / "docs/assets/one.mmd").unlink()), "has no text source beside it")
        case("asset-empty-source", lambda w: asset(w, good_svg, source=""), "has no text source beside it")
        case("asset-large", lambda w: asset(w, '<svg xmlns="http://www.w3.org/2000/svg"><!-- ' + "x" * 110000 + ' --></svg>'), "is over 100 KB")
        case("asset-stray", lambda w: (asset(w, good_svg), (w / "docs/assets/notes.txt").write_text("a note")), "beside no diagram")
        case("asset-ill-formed", lambda w: asset(w, "<svg><rect></svg>"), "is not well-formed XML")

        # The site's own addresses (`docs-delivery.md` §8).
        def listed(w, slug, category):
            # A page under docs/, in the manifest's section of its category and in the index.
            path = w / f"docs/{slug}.md"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(f"---\ntitle: A page\ndescription: A page the selftest lists\nslug: {slug}\ncategory: {category}\n---\n\n# A page\n")
            manifest = json.loads((w / "docs/manifest.json").read_text())
            next(item for item in manifest["sections"] if item["id"] == category)["pages"].append(slug)
            (w / "docs/manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n")
            index = w / "docs/README.md"
            index.write_text(index.read_text() + f"\n- [A page]({slug}.md)\n")

        def included(w, name):
            # A file outside docs/ that the manifest includes travels at the bundle's root.
            (w / name).write_text("{}\n")
            manifest = json.loads((w / "docs/manifest.json").read_text())
            manifest["include"].append(name)
            (w / "docs/manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n")

        def embedded(w, name):
            # A page embeds a file of that name, and the block is the file.
            (w / name).parent.mkdir(parents=True, exist_ok=True)
            (w / name).write_text("{}\n")
            (w / "docs/concepts/data-model.md").write_text((w / "docs/concepts/data-model.md").read_text() + f"\n<!-- include: {name} -->\n```json\n{{}}\n```\n")

        case("site-file", lambda w: (w / "docs/search.json").write_text("{}\n"), "is named as the site's own file `search.json`")
        case("site-file-versions", lambda w: (w / "docs/versions.json").write_text("[]\n"), "is named as the site's own file `versions.json`")
        case("site-file-included", lambda w: included(w, "search.json"), "search.json: is named as the site's own file")
        case("site-file-embedded", lambda w: embedded(w, "examples/search.json"), "examples/search.json: is named as the site's own file")
        case("site-file-notices", lambda w: (w / "docs/notices.json").write_text("{}\n"), "is named as the site's own file `notices.json`")
        # A file the manifest includes is held to the rule of the pages: it
        # names `engineering/` never (the site's letter of 2026-12-22).
        case("engineering-included", lambda w: (w / "CHANGELOG.md").write_text((w / "CHANGELOG.md").read_text() + "\nThe stages are in [the policy](engineering/VERSIONING.md).\n"), "names `engineering/`")
        case("site-slug", lambda w: listed(w, "search", "concepts"), "has the slug `search`")
        lets("site-slug-nested", lambda w: listed(w, "reference/search", "reference"), "a page slugged `reference/search`")

        # The convention of change notices (`docs-delivery.md` §5.2).
        concept = "docs/concepts/state-machines.md"

        def marked(w, marker, what_follows="## A heading\n"):
            (w / concept).write_text((w / concept).read_text() + f"\n{marker}\n{what_follows}\n")

        def notice(w, fields, slug="first", body="[The states](../concepts/state-machines.md#a-heading)"):
            path = "docs/manifest.json"
            manifest = json.loads((w / path).read_text())
            section = next((item for item in manifest["sections"] if item["id"] == "notices"), None)
            if section is None:
                section = {"id": "notices", "title": "Notices", "pages": []}
                manifest["sections"].append(section)
            section["pages"].append(f"notices/{slug}")
            (w / path).write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n")
            (w / "docs/notices").mkdir(exist_ok=True)
            (w / f"docs/notices/{slug}.md").write_text(
                f"---\ntitle: A notice\ndescription: What changed in a feature, and where to read it\nslug: notices/{slug}\ncategory: notices\n{fields}---\n\n# A notice\n\n{body}\n"
            )
            index = w / "docs/README.md"
            index.write_text(index.read_text() + f"\n- [A notice](notices/{slug}.md)\n")

        marker = "<!-- feature: deadlines -->"
        good = "kind: notice\nfeature: deadlines\nsince: next\n"
        lets("marker-and-notice", lambda w: (marked(w, marker), notice(w, good)), "a marker before a heading, and a notice of that feature")

        def named(w, feature):
            # In the front matter of the page: its `features` line, extended.
            text = (w / concept).read_text()
            if re.search(r"(?m)^features: ", text):
                text = re.sub(r"(?m)^(features: .*)$", rf"\1 {feature}", text, count=1)
            else:
                text = text.replace("category: concepts\n", f"category: concepts\nfeatures: {feature}\n", 1)
            (w / concept).write_text(text)

        def with_features(w):
            marked(w, marker)
            named(w, "inhibit")
            notice(w, good)
            notice(w, good.replace("deadlines", "inhibit"), slug="second", body="")

        lets("two-features-and-their-notices", with_features, "a feature marked and a feature named, each with a notice")

        case("marker-without-heading", lambda w: marked(w, marker, "A paragraph, not a heading."), "does not precede a heading")
        case("marker-id-form", lambda w: marked(w, "<!-- feature: State_Machines -->"), "is not kebab-case")
        case("feature-twice", lambda w: marked(w, f"{marker}\n## One\n\n{marker}\n## Two"), "is marked twice on the page")
        case("front-matter-id-form", lambda w: named(w, "Bad_Id"), "is not kebab-case")
        case("front-matter-twice", lambda w: (named(w, "deadlines"), named(w, "deadlines")), "is named twice in the front matter")
        case("notice-without-since", lambda w: (marked(w, marker), notice(w, "kind: notice\nfeature: deadlines\n")), "a notice names no `since`")
        case("notice-undocumented", lambda w: notice(w, good.replace("deadlines", "no-such-feature")), "is named nowhere else in this tree")
        case("notice-id-form", lambda w: notice(w, good.replace("deadlines", "Bad_Id")), "the id `Bad_Id` of a notice is not kebab-case")
        case("notice-since-form", lambda w: (marked(w, marker), notice(w, good.replace("next", "yesterday"))), "is neither a version nor `next`")
        case("notice-anchor", lambda w: (marked(w, marker), notice(w, good, body="[Nothing](../concepts/state-machines.md#no-such-heading)")), "`no-such-heading` is no heading of")

        # What the builder derives from that copy: a marker by its heading's
        # id, `since: next` resolved to the release, every member declared.
        out = work / "of-a-copy.tar.gz"
        done = subprocess.run(
            [sys.executable, str(script), "bundle", "--out", str(out), "--tag", "v0.1.0-alpha.3", "--date", "2026-12-20"],
            env=dict(os.environ, ICELATTE_DOCS_ROOT=str(work / "two-features-and-their-notices")), capture_output=True, text=True,
        )
        if done.returncode != 0:
            shutil.rmtree(work, ignore_errors=True)
            sys.exit(f"docs.py selftest failed: the bundle of a copy was not built:\n{done.stdout}{done.stderr}")
        with tarfile.open(out) as tar:
            held = {member.name: tar.extractfile(member).read() for member in tar.getmembers() if member.isfile()}
        packed = json.loads(held["docs/manifest.json"])
        info = json.loads(held["docs-bundle.json"])
        marked_feature = packed["features"]["deadlines"]
        named_feature = packed["features"]["inhibit"]
        for holds, what in [
            (marked_feature["markers"] == [{"page": "concepts/state-machines", "heading": "a-heading"}], "a marker is told by its page and its heading's id"),
            (marked_feature["notices"] == [{"page": "notices/first", "since": "0.1.0-alpha.3"}], "a notice is told by its page, and `since: next` is the release's version"),
            (marked_feature["pages"] == ["concepts/state-machines"], "a feature is told by the pages that document it, and its notices apart"),
            (named_feature["markers"] == [] and named_feature["pages"] == ["concepts/state-machines"] and named_feature["notices"] == [{"page": "notices/second", "since": "0.1.0-alpha.3"}], "a feature named in the front matter alone is documented, not marked, and has its notice"),
            (b"since: 0.1.0-alpha.3\n" in held["docs/notices/first.md"] and b"since: next" not in held["docs/notices/first.md"], "the notice itself says the release's version"),
            (sorted(held) == packed["files"], "every member is declared, and nothing else is"),
            (info["stage"] == "alpha" and info["released_at"] == "2026-12-20", "the stage from the version, the day from the input"),
            (b"(/docs/v0.1.0-alpha.3/notices/first)" in held["llms.txt"] and b"/docs/next/" not in held["llms.txt"], "the map of a release leads by the addresses of its version"),
            (b"slug: " not in held["llms-full.txt"] and b"# A notice\n" in held["llms-full.txt"], "the whole holds a page under its title, and not its front matter"),
        ]:
            ok(holds, what)

        def section_moved(w, where):
            # The page of the notice is listed again as the test wrote it; only the
            # presence or the place of its section changes.
            manifest = json.loads((w / "docs/manifest.json").read_text())
            notices = [section for section in manifest["sections"] if section["id"] == "notices"]
            others = [section for section in manifest["sections"] if section["id"] != "notices"]
            manifest["sections"] = {"gone": others, "first": notices + others}[where]
            (w / "docs/manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n")

        case("notice-outside-its-section", lambda w: (marked(w, marker), notice(w, good), section_moved(w, "gone")), "a notice stands in the section `notices`")
        case("notices-not-last", lambda w: (marked(w, marker), notice(w, good), section_moved(w, "first")), "stands last in the navigation")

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
    pack.add_argument("--date", default="", help="the day of the release, YYYY-MM-DD, written into the bundle")
    args = parser.parse_args()
    if args.command == "check":
        check(Report())
    elif args.command == "selftest":
        selftest()
    elif args.command == "embed":
        embed()
    else:
        bundle(args.out, args.tag, args.commit, args.channel, args.date)


if __name__ == "__main__":
    main()
