#!/usr/bin/env python3
"""The reference sync: how a documentation site fetches one version's docs.

    python3 tools/docs/sync.py versions                        # every published version, newest first
    python3 tools/docs/sync.py key <ref> [--state FILE]        # the content key of `docs/` at a ref
    python3 tools/docs/sync.py fetch <target> --dest DIR       # a version's documentation into DIR
    python3 tools/docs/sync.py verify DIR                      # what was fetched is whole
    python3 tools/docs/sync.py --selftest                      # the sync against a local server, offline

`<ref>` is a tag, a branch or a commit. `<target>` is a tag, a version,
`latest` (the newest version) or `next` (the `main` branch: unreleased).

The contract this implements — the channels, the cache keys, the bundle's
form, what a site may assume — is `engineering/docs-delivery.md`. Everything
here is the Python standard library, so the logic is short enough to port to
whatever the site is built with; a site is expected to run it at build time
or from a webhook, never on a request.

  versions   `GET /repos/{r}/releases` and `/tags`: every `v…` tag, newest
             first; a version is a release when its release is published.
  key        `GET /repos/{r}/git/trees/{ref}:docs` — the git tree id of
             `docs/` at the ref, a content key: it changes when and only
             when the content of `docs/` changes. With `--state FILE` the
             last key and the response's ETag are kept, the next call sends
             `If-None-Match`, and a `304` costs no rate limit and prints
             `unchanged` (exit status 3).
  fetch      A version: its release asset `icelatte-docs-<tag>.tar.gz` when
             the release has one — checked against the `.sha256` asset — and
             otherwise the tag's archive, from which `docs/` and the files
             the manifest includes are taken. `next` is always the branch's
             archive.
  verify     `docs/manifest.json` parses and every page it names is there;
             when the bundle's `SHA256SUMS` is present, every file matches it.

`GITHUB_TOKEN`, when set, authenticates the calls (a read-only token on a
public repository raises the rate limit from 60 to 5 000 requests an hour).
"""

import argparse
import hashlib
import io
import json
import os
import pathlib
import re
import shutil
import sys
import tarfile
import tempfile
import threading
import urllib.error
import urllib.parse
import urllib.request

API = "https://api.github.com"
CODELOAD = "https://codeload.github.com"
REPO = "icelatte-io/icelatte"
VERSION = re.compile(r"^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$")
ASSET = "icelatte-docs-{tag}.tar.gz"


class SyncError(Exception):
    """A refusal: the answer was not what the contract says."""


class NotFound(SyncError):
    """The address answered 404: a road that is not there, and another may be
    tried — a bundle of `main` not published yet, a tag without an asset."""


# The bundle of `main` — `next` by its first road (`docs-delivery.md` §6.3): the
# documentation job keeps it on an orphan branch of the repository, with its
# checksum beside it, and the site takes it as it takes a release's.
RAW = "https://raw.githubusercontent.com"
NEXT_BRANCH = "docs-next"
NEXT_BUNDLE = "icelatte-docs-next.tar.gz"


# ---- the transport -------------------------------------------------------------


class Client:
    def __init__(self, api=API, codeload=CODELOAD, repo=REPO, token=None, raw=RAW):
        self.api = api.rstrip("/")
        self.codeload = codeload.rstrip("/")
        self.raw = raw.rstrip("/")
        self.owner, _, self.name = repo.partition("/")
        if not self.name:
            raise SyncError(f"the repository is `{repo}`, not `owner/name`")
        self.token = token or os.environ.get("GITHUB_TOKEN") or ""

    def _open(self, url, headers=None, etag=None):
        head = {
            "Accept": "application/vnd.github+json",
            "User-Agent": "icelatte-docs-sync",
            "X-GitHub-Api-Version": "2022-11-28",
        }
        if self.token:
            head["Authorization"] = f"Bearer {self.token}"
        if etag:
            head["If-None-Match"] = etag
        head.update(headers or {})
        request = urllib.request.Request(url, headers=head)
        try:
            return urllib.request.urlopen(request, timeout=60)
        except urllib.error.HTTPError as e:
            if e.code == 304:
                return e
            if e.code == 404:
                raise NotFound(f"not found: {url}") from e
            if e.code in (403, 429):
                reset = e.headers.get("X-RateLimit-Reset", "")
                raise SyncError(f"rate limited (resets at {reset}): set GITHUB_TOKEN") from e
            raise SyncError(f"{e.code} from {url}") from e
        except urllib.error.URLError as e:
            raise SyncError(f"{url}: {e.reason}") from e

    def get_json(self, path, etag=None):
        """(data, etag, status): `status` is 304 with `data` empty when unchanged."""
        with self._open(f"{self.api}{path}", etag=etag) as response:
            status = response.status if hasattr(response, "status") else response.code
            if status == 304:
                return None, etag, 304
            return json.load(response), response.headers.get("ETag", ""), 200

    def get_pages(self, path, etag=None):
        """`(items, etag, status)` of a list that may span pages. Every page is
        followed (`Link: rel="next"`): a repository of a hundred tags and more
        has its oldest versions past the first page, and "every tag" is meant.
        The ETag is the first page's — the one that says whether the list
        changed. `status` is 304 with `items` empty when it did not."""
        items, first_etag, url, pages = [], "", f"{self.api}{path}", 0
        while url and pages < 100:
            with self._open(url, etag=etag if pages == 0 else None) as response:
                status = response.status if hasattr(response, "status") else response.code
                if status == 304:
                    return None, etag, 304
                items.extend(json.load(response))
                if pages == 0:
                    first_etag = response.headers.get("ETag", "")
                url = _next_page(response.headers.get("Link", ""))
            pages += 1
        return items, first_etag, 200

    def download(self, url, etag=None):
        with self._open(url, headers={"Accept": "application/octet-stream"}, etag=etag) as response:
            status = response.status if hasattr(response, "status") else response.code
            if status == 304:
                return None
            return response.read()

    def repo_path(self, suffix):
        return f"/repos/{self.owner}/{self.name}{suffix}"

    def archive_url(self, ref):
        return f"{self.codeload}/{self.owner}/{self.name}/tar.gz/{ref}"

    def next_bundle_url(self):
        """Where the bundle of `main` is kept: the orphan branch, as raw files."""
        return f"{self.raw}/{self.owner}/{self.name}/{NEXT_BRANCH}/{NEXT_BUNDLE}"


def _next_page(link):
    """The address `rel="next"` names in a `Link` header, or nothing."""
    match = re.search(r'<([^>]+)>\s*;\s*rel="next"', link or "")
    return match.group(1) if match else ""


# ---- versions ------------------------------------------------------------------


def version_key(tag):
    """A sort key that follows SemVer: prereleases sort below their release."""
    match = VERSION.match(tag)
    if not match:
        return None
    major, minor, patch, pre = match.groups()
    # A prerelease is lower than the same release: (core, 0, prerelease parts) < (core, 1, ()).
    if pre is None:
        return (int(major), int(minor), int(patch), 1, ())
    parts = []
    for part in pre.split("."):
        parts.append((0, int(part), "") if part.isdigit() else (1, 0, part))
    return (int(major), int(minor), int(patch), 0, tuple(parts))


def versions(client):
    """Every `v…` tag with a release's state and assets, newest first."""
    releases, _, _ = client.get_pages(client.repo_path("/releases?per_page=100"))
    tags, _, _ = client.get_pages(client.repo_path("/tags?per_page=100"))
    if releases is None or tags is None:
        raise SyncError("GitHub answered nothing")
    by_tag = {r["tag_name"]: r for r in releases}
    out = []
    for tag in tags:
        key = version_key(tag["name"])
        if key is None:
            continue
        release = by_tag.get(tag["name"])
        out.append({
            "tag": tag["name"],
            "commit": tag["commit"]["sha"],
            "prerelease": release["prerelease"] if release else key[3] == 0,
            "published": bool(release and not release.get("draft")),
            "assets": [a["name"] for a in (release or {}).get("assets", [])],
            "_key": key,
        })
    out.sort(key=lambda v: v["_key"], reverse=True)
    for v in out:
        del v["_key"]
    return out


def latest_tag(client):
    found = versions(client)
    if not found:
        raise SyncError("no `v…` tag is published")
    # A draft is no release: its documentation is not published. Among the
    # published versions first, and among all the tags only when none is.
    published = [v for v in found if v["published"]]
    candidates = published or found
    stable = [v for v in candidates if not v["prerelease"]]
    return (stable or candidates)[0]["tag"]


# ---- the content key ------------------------------------------------------------


def docs_key(client, ref, state_file=None):
    """The git tree id of `docs/` at `ref`; (key, changed) with a state file."""
    path = client.repo_path(f"/git/trees/{urllib.parse.quote(ref, safe=':')}:docs")
    state = {}
    if state_file and state_file.exists():
        try:
            state = json.loads(state_file.read_text())
        except ValueError:
            state = {}
    known = state.get(ref, {})
    data, etag, status = client.get_json(path, etag=known.get("etag") or None)
    if status == 304:
        return known.get("sha", ""), False
    sha = data.get("sha", "")
    if not re.fullmatch(r"[0-9a-f]{40}", sha):
        raise SyncError(f"`{ref}:docs` is not a tree")
    if state_file:
        state[ref] = {"sha": sha, "etag": etag}
        state_file.parent.mkdir(parents=True, exist_ok=True)
        state_file.write_text(json.dumps(state, indent=2, sort_keys=True) + "\n")
    return sha, True


# ---- fetching -------------------------------------------------------------------


def _members(archive):
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as tar:
        return {m.name: tar.extractfile(m).read() for m in tar.getmembers() if m.isfile()}


def _manifest(text):
    try:
        manifest = json.loads(text)
    except ValueError as e:
        raise SyncError(f"docs/manifest.json does not parse: {e}") from e
    if not isinstance(manifest, dict) or "index" not in manifest or "sections" not in manifest:
        raise SyncError("docs/manifest.json is not a manifest")
    return manifest


def _safe(name):
    parts = pathlib.PurePosixPath(name).parts
    return not name.startswith("/") and ".." not in parts and "\\" not in name


def _write(dest, name, data):
    if not _safe(name):
        raise SyncError(f"the archive holds `{name}`, which leaves its directory")
    target = dest / name
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(data)


def fetch(client, target, dest, archive_only=False):
    """The documentation of `target` under `dest`; what was fetched, as text."""
    if dest.exists() and any(dest.iterdir()):
        raise SyncError(f"{dest} holds files: fetch into an empty directory")
    tag = target
    if target == "latest":
        tag = latest_tag(client)
    if target == "next":
        tag = None
        if not archive_only:
            # The first road of `next`: the bundle of `main` at its address. The
            # archive is the fallback — the tree, not the bundle (§6.3).
            got = _from_next_bundle(client, dest)
            if got:
                return got
        ref = "refs/heads/main"
    else:
        ref = f"refs/tags/{tag}"
    if tag:
        if not archive_only:
            got = _from_release(client, tag, dest)
            if got:
                return got
        ref = f"refs/tags/{tag}"
    archive = client.download(client.archive_url(ref))
    _from_archive(archive, dest)
    return f"{tag or 'main'}: taken from the repository archive of `{ref}`"


def _from_release(client, tag, dest):
    releases, _, _ = client.get_json(client.repo_path("/releases?per_page=100"))
    release = next((r for r in releases or [] if r["tag_name"] == tag and not r.get("draft")), None)
    if not release:
        return ""
    assets = {a["name"]: a for a in release.get("assets", [])}
    wanted = ASSET.format(tag=tag)
    if wanted not in assets:
        return ""
    bundle = _asset_bytes(client, assets[wanted])
    sidecar = assets.get(f"{wanted}.sha256")
    if sidecar:
        expected = _asset_bytes(client, sidecar).decode().split()[0]
        if hashlib.sha256(bundle).hexdigest() != expected:
            raise SyncError(f"{wanted} does not match its .sha256 — not extracted")
    for name, data in _members(bundle).items():
        _write(dest, name, data)
    return f"{tag}: taken from the release asset {wanted}" + (" (checked against its .sha256)" if sidecar else " (no .sha256 asset)")


def _from_next_bundle(client, dest):
    """`next` from the bundle of `main` at its address, checked against its
    `.sha256` before anything is written. Empty when the address answers 404 —
    the archive is the road then; a bundle that does not match its checksum, or
    an address that fails in any other way, is refused: the caller keeps what it
    has (§8, failure isolation)."""
    url = client.next_bundle_url()
    try:
        bundle = client.download(url)
        sidecar = client.download(f"{url}.sha256")
    except NotFound:
        return ""
    expected = sidecar.decode().split()[0]
    if hashlib.sha256(bundle).hexdigest() != expected:
        raise SyncError(f"{NEXT_BUNDLE} does not match its .sha256 — not extracted")
    for name, data in _members(bundle).items():
        _write(dest, name, data)
    return f"main: taken from the bundle of the branch `{NEXT_BRANCH}`, {NEXT_BUNDLE} (checked against its .sha256)"


def _asset_bytes(client, asset):
    if client.token:
        data = client.download(f"{client.api}{client.repo_path(f'/releases/assets/{asset['id']}')}")
    else:
        data = client.download(asset["browser_download_url"])
    if data is None:
        raise SyncError(f"the asset `{asset['name']}` answered nothing")
    return data


def _from_archive(archive, dest):
    members = _members(archive)
    # Before anything is read or written: a member that leaves its directory
    # is refused by name, wherever under the prefix it claims to stand — not
    # skipped, for a skipped member is a guess about what it was doing here.
    for name in members:
        if not _safe(name):
            raise SyncError(f"the archive holds `{name}`, which leaves its directory")
    prefixes = {name.split("/", 1)[0] for name in members if "/" in name}
    if len(prefixes) != 1:
        raise SyncError("the archive is not one repository's")
    prefix = next(iter(prefixes)) + "/"
    manifest_name = prefix + "docs/manifest.json"
    if manifest_name not in members:
        raise SyncError("the archive holds no docs/manifest.json")
    included = _manifest(members[manifest_name].decode()).get("include", [])
    for name, data in members.items():
        rest = name[len(prefix):] if name.startswith(prefix) else ""
        if rest.startswith("docs/") or rest in included:
            _write(dest, rest, data)


# ---- verifying ------------------------------------------------------------------


def verify(dest):
    """The manifest parses and names pages that are there; a checksum list holds."""
    manifest_path = dest / "docs" / "manifest.json"
    if not manifest_path.is_file():
        raise SyncError(f"{dest} holds no docs/manifest.json")
    manifest = _manifest(manifest_path.read_text())
    if manifest.get("schema") != 1:
        raise SyncError(f"manifest schema {manifest.get('schema')!r} is not 1")
    pages = [p for section in manifest.get("sections", []) for p in section.get("pages", [])]
    missing = [f"docs/{p}.md" for p in pages if not (dest / "docs" / f"{p}.md").is_file()]
    if not (dest / "docs" / manifest["index"]).is_file():
        missing.append(f"docs/{manifest['index']}")
    if (dest / "engineering").exists():
        raise SyncError("the bundle holds `engineering/`: it is not a documentation bundle")
    if missing:
        raise SyncError("pages the manifest names are missing: " + ", ".join(missing))
    checked = 0
    sums = dest / "SHA256SUMS"
    if sums.is_file():
        for line in sums.read_text().splitlines():
            digest, _, name = line.partition("  ")
            path = dest / name
            if not _safe(name) or not path.is_file():
                raise SyncError(f"SHA256SUMS names `{name}`, which is not in the bundle")
            if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
                raise SyncError(f"`{name}` does not match SHA256SUMS")
            checked += 1
    return f"verified: version {manifest.get('version')}, {len(pages)} pages, {checked} checksums"


# ---- the selftest ---------------------------------------------------------------


def selftest():
    """The sync against a local server: every path, offline."""
    import http.server
    import subprocess

    root = pathlib.Path(__file__).resolve().parents[2]
    work = pathlib.Path(tempfile.mkdtemp(prefix="icelatte-sync-selftest-"))
    checks = 0

    def ok(condition, what):
        nonlocal checks
        if not condition:
            shutil.rmtree(work, ignore_errors=True)
            raise SystemExit(f"sync.py selftest failed: {what}")
        checks += 1

    def refuses(callable_, what):
        try:
            callable_()
        except SyncError:
            ok(True, what)
            return
        ok(False, f"{what}: it was not refused")

    # A real bundle, by the release workflow's own builder.
    bundle = work / "bundle.tar.gz"
    subprocess.run([sys.executable, str(root / "tools" / "docs" / "docs.py"), "bundle", "--out", str(bundle), "--tag", "v0.1.0-alpha.3", "--commit", "c" * 40], check=True, stdout=subprocess.DEVNULL)
    good = bundle.read_bytes()
    digest = hashlib.sha256(good).hexdigest()
    (work / "bundle.tar.gz.sha256").write_text(f"{digest}  bundle.tar.gz\n")
    # The bundle of `main`: the channel `next`, as the documentation job builds it.
    next_bundle = work / "next-bundle.tar.gz"
    subprocess.run([sys.executable, str(root / "tools" / "docs" / "docs.py"), "bundle", "--out", str(next_bundle), "--channel", "next", "--commit", "e" * 40], check=True, capture_output=True)
    next_good = next_bundle.read_bytes()
    (work / "next-bundle.tar.gz.sha256").write_text(f"{hashlib.sha256(next_good).hexdigest()}  {NEXT_BUNDLE}\n")
    # An archive of a tag: the repository's layout under one prefix.
    archive = io.BytesIO()
    with tarfile.open(fileobj=archive, mode="w:gz") as tar:
        tree = sorted(p for p in (root / "docs").rglob("*") if p.is_file())
        tree += [root / "CHANGELOG.md", root / "src" / "main.rs", root / "engineering" / "MANIFEST.md"]
        for path in tree:
            data = path.read_bytes() if path.is_file() else b"x\n"
            info = tarfile.TarInfo(f"icelatte-{'d' * 7}/{path.relative_to(root).as_posix()}")
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    archive_bytes = archive.getvalue()
    # An archive with a whole documentation and one member that leaves its
    # directory, outside `docs/`: refused by that member, and by nothing else
    # first (a two-byte manifest used to be refused before it was reached).
    evil = io.BytesIO()
    with tarfile.open(fileobj=evil, mode="w:gz") as tar:
        for name in ("docs/README.md", "docs/manifest.json", "../escape.md"):
            data = (root / name).read_bytes() if not name.startswith("..") else b"x\n"
            info = tarfile.TarInfo(f"x/{name}")
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    evil_bytes = evil.getvalue()
    tree_sha = "1" * 40
    state = {"sha": tree_sha}

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def _send(self, code, body, content_type="application/json", headers=None):
            self.send_response(code)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(len(body)))
            for key, value in (headers or {}).items():
                self.send_header(key, value)
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            path = urllib.parse.urlparse(self.path).path
            none = self.headers.get("If-None-Match")
            if path == "/api/repos/o/r/releases":
                files = f"http://{self.headers.get('Host')}/files/"
                releases = [
                    # Newer than every published release, and a draft.
                    {"tag_name": "v0.2.0", "prerelease": False, "draft": True, "assets": [
                        {"id": 9, "name": "icelatte-docs-v0.2.0.tar.gz", "browser_download_url": files + "bundle.tar.gz"}]},
                    {"tag_name": "v0.1.0-alpha.3", "prerelease": True, "draft": False, "assets": [
                        {"id": 7, "name": "icelatte-docs-v0.1.0-alpha.3.tar.gz", "browser_download_url": files + "bundle.tar.gz"},
                        {"id": 8, "name": "icelatte-docs-v0.1.0-alpha.3.tar.gz.sha256", "browser_download_url": files + "bundle.tar.gz.sha256"}]},
                    {"tag_name": "v0.1.0-alpha.1", "prerelease": True, "draft": False, "assets": []},
                ]
                self._send(200, json.dumps(releases).encode())
            elif path == "/api/repos/o/r/tags":
                # The tags span two pages, the newest first, as GitHub lists them.
                first = [{"name": "v0.2.0", "commit": {"sha": "d" * 40}}, {"name": "v0.1.0-alpha.3", "commit": {"sha": "b" * 40}}, {"name": "t529-dec56", "commit": {"sha": "e" * 40}}]
                second = [{"name": "v0.1.0-alpha.1", "commit": {"sha": "a" * 40}}, {"name": "v0.1.0-alpha.0", "commit": {"sha": "c" * 40}}]
                page = urllib.parse.parse_qs(urllib.parse.urlparse(self.path).query).get("page", ["1"])[0]
                if page == "2":
                    self._send(200, json.dumps(second).encode())
                elif none == '"tags-1"':
                    # A list answers a conditional request like any other resource.
                    self._send(304, b"", headers={"ETag": '"tags-1"'})
                else:
                    self._send(200, json.dumps(first).encode(), headers={"ETag": '"tags-1"', "Link": f'<http://{self.headers.get("Host")}/api/repos/o/r/tags?per_page=100&page=2>; rel="next"'})
            elif path.endswith(":docs"):
                if none == f'"{tree_sha}"':
                    self._send(304, b"", headers={"ETag": f'"{tree_sha}"'})
                else:
                    sha = "not-a-tree-id" if path.endswith("bad:docs") else tree_sha
                    self._send(200, json.dumps({"sha": sha, "tree": []}).encode(), headers={"ETag": f'"{sha}"'})
            elif path == "/api/repos/o/r/releases/assets/9":
                self._send(200, bundle.read_bytes(), "application/octet-stream")
            elif path in ("/api/repos/o/r/releases/assets/7", "/files/bundle.tar.gz"):
                self._send(200, bundle.read_bytes(), "application/octet-stream")
            elif path in ("/api/repos/o/r/releases/assets/8", "/files/bundle.tar.gz.sha256"):
                self._send(200, (work / "bundle.tar.gz.sha256").read_bytes(), "application/octet-stream")
            elif path == "/raw/o/r/docs-next/icelatte-docs-next.tar.gz":
                self._send(200, next_good, "application/gzip")
            elif path == "/raw/o/r/docs-next/icelatte-docs-next.tar.gz.sha256":
                self._send(200, (work / "next-bundle.tar.gz.sha256").read_bytes(), "text/plain")
            elif path == "/codeload/o/r/tar.gz/refs/tags/v0.1.0-alpha.1":
                self._send(200, archive_bytes, "application/gzip")
            elif path == "/codeload/o/r/tar.gz/refs/heads/main":
                self._send(200, archive_bytes, "application/gzip")
            elif path == "/evil/o/r/tar.gz/refs/tags/v9.9.9":
                self._send(200, evil_bytes, "application/gzip")
            else:
                self._send(404, b"{}")

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{server.server_address[1]}"
    client = Client(api=f"{base}/api", codeload=f"{base}/codeload", repo="o/r", token="", raw=f"{base}/raw")
    try:
        found = versions(client)
        ok([v["tag"] for v in found] == ["v0.2.0", "v0.1.0-alpha.3", "v0.1.0-alpha.1", "v0.1.0-alpha.0"], "versions are the v… tags of every page, newest first, without the task tags")
        tags_path = client.repo_path("/tags?per_page=100")
        items, etag, status = client.get_pages(tags_path)
        ok(len(items) == 5 and etag == '"tags-1"' and status == 200, "a list of two pages is whole, and its ETag is its first page's")
        ok(client.get_pages(tags_path, etag=etag) == (None, etag, 304), "an unchanged list answers 304 to its ETag, before any page is read")
        refuses(lambda: versions(Client(api=f"{base}/nothing", codeload=f"{base}/codeload", repo="o/r", token="")), "an API that answers nothing")
        ok([v["published"] for v in found] == [False, True, True, False], "published is a release that is no draft; a draft or a bare tag is not")
        ok(not found[0]["prerelease"] and all(v["prerelease"] for v in found[1:]), "a prerelease is named")
        ok(latest_tag(client) == "v0.1.0-alpha.3", "latest is the newest published version — never a draft")

        state_file = work / "state.json"
        ok(docs_key(client, "main", state_file) == (tree_sha, True), "a first key is the tree id")
        ok(docs_key(client, "main", state_file) == (tree_sha, False), "an unchanged ref answers 304 through the ETag")
        ok(json.loads(state_file.read_text())["main"]["sha"] == tree_sha, "the state file keeps the key")
        refuses(lambda: docs_key(client, "bad"), "a ref whose `docs` is not a tree")

        dest = work / "release"
        how = fetch(client, "latest", dest)
        ok("release asset" in how and ".sha256" in how, f"latest is taken from its release asset ({how})")
        with_token = Client(api=f"{base}/api", codeload=f"{base}/codeload", repo="o/r", token="s3cret")
        how = fetch(with_token, "latest", work / "authenticated")
        ok("release asset" in how and ".sha256" in how, f"with a token the asset is downloaded through the API ({how})")
        verify(work / "authenticated")
        refuses(lambda: fetch(client, "v0.2.0", work / "draft"), "a draft release: its asset is not taken, and its archive is not looked for")
        report = verify(dest)
        ok((dest / "docs" / "manifest.json").is_file() and (dest / "CHANGELOG.md").is_file(), "the bundle holds docs/ and the included changelog")
        ok(not (dest / "src").exists(), "nothing of the source is in the bundle")

        dest = work / "archive"
        how = fetch(client, "v0.1.0-alpha.1", dest)
        ok("archive" in how, f"a tag without an asset falls back to its archive ({how})")
        verify(dest)
        ok(not (dest / "src" / "main.rs").exists() and not (dest / "engineering").exists(), "the archive fallback takes docs/ and the included files only")

        dest = work / "next"
        how = fetch(client, "next", dest)
        ok("bundle of the branch" in how and ".sha256" in how, f"next is taken from the bundle of `main` at its address, checked against its .sha256 ({how})")
        verify(dest)
        ok(json.loads((dest / "docs-bundle.json").read_text())["channel"] == "next", "the bundle of `main` is the channel next")
        manifest = json.loads((dest / "docs" / "manifest.json").read_text())
        ok("files" in manifest and (dest / "llms.txt").is_file() and any(name.startswith("examples/") for name in manifest["files"]), "it declares its files and carries the examples and the llms texts — what the archive never did")
        ok(client.next_bundle_url() == f"{base}/raw/o/r/{NEXT_BRANCH}/{NEXT_BUNDLE}", "the address of the bundle is the orphan branch's, as raw files")

        dest = work / "next-archive"
        no_bundle = Client(api=f"{base}/api", codeload=f"{base}/codeload", repo="o/r", token="", raw=f"{base}/nothing")
        how = fetch(no_bundle, "next", dest)
        ok("archive" in how, f"when the address answers 404, next falls back to the archive ({how})")
        dest = work / "next-archive-only"
        how = fetch(client, "next", dest, archive_only=True)
        ok("archive" in how, f"and when only the archive is asked for ({how})")

        (work / "next-bundle.tar.gz.sha256").write_text("0" * 64 + f"  {NEXT_BUNDLE}\n")
        refuses(lambda: fetch(client, "next", work / "next-corrupt"), "the bundle of `main` that does not match its checksum: refused, and the archive is not looked for")
        ok(not (work / "next-corrupt").exists() or not any((work / "next-corrupt").iterdir()), "and nothing of it is written")
        dead = Client(api=f"{base}/api", codeload=f"{base}/codeload", repo="o/r", token="", raw="http://127.0.0.1:9")
        refuses(lambda: fetch(dead, "next", work / "next-dead"), "an address of the bundle that fails in any way but 404: refused, not fallen back from")

        def message(callable_):
            try:
                callable_()
            except SyncError as e:
                return str(e)
            return ""
        hostile = Client(api=f"{base}/api", codeload=f"{base}/evil", repo="o/r", token="")
        said = message(lambda: fetch(hostile, "v9.9.9", work / "evil"))
        ok("leaves its directory" in said and "escape.md" in said, f"an archive that leaves its directory is refused by that member, by name ({said})")
        ok(not (work / "evil").exists() or not any((work / "evil").iterdir()), "and nothing of it is written")

        (work / "bundle.tar.gz.sha256").write_text("0" * 64 + "  bundle.tar.gz\n")
        corrupt = work / "corrupt"
        refuses(lambda: _from_release(client, "v0.1.0-alpha.3", corrupt), "a bundle that does not match its checksum")

        broken = work / "broken"
        shutil.copytree(work / "release", broken)
        (broken / "docs" / "manifest.json").write_text("{")
        refuses(lambda: verify(broken), "a manifest that does not parse")
        broken = work / "broken2"
        shutil.copytree(work / "release", broken)
        manifest = json.loads((broken / "docs" / "manifest.json").read_text())
        (broken / "docs" / f"{manifest['sections'][0]['pages'][0]}.md").unlink()
        refuses(lambda: verify(broken), "a page the manifest names and the bundle lacks")
        print(f"sync.py selftest passes ({checks} checks)")
    finally:
        server.shutdown()
        shutil.rmtree(work, ignore_errors=True)


# ---- the command line -----------------------------------------------------------

UNCHANGED = 3


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--repo", default=REPO)
    parser.add_argument("--api-base", default=API, help=argparse.SUPPRESS)
    parser.add_argument("--codeload-base", default=CODELOAD, help=argparse.SUPPRESS)
    parser.add_argument("--selftest", action="store_true")
    sub = parser.add_subparsers(dest="command")
    sub.add_parser("versions")
    key = sub.add_parser("key")
    key.add_argument("ref")
    key.add_argument("--state", type=pathlib.Path)
    fetch_ = sub.add_parser("fetch")
    fetch_.add_argument("target")
    fetch_.add_argument("--dest", required=True, type=pathlib.Path)
    fetch_.add_argument("--archive-only", action="store_true", help="never read a release asset")
    verify_ = sub.add_parser("verify")
    verify_.add_argument("dest", type=pathlib.Path)
    args = parser.parse_args()
    try:
        if args.selftest:
            return selftest()
        client = Client(api=args.api_base, codeload=args.codeload_base, repo=args.repo)
        if args.command == "versions":
            for v in versions(client):
                print(f"{v['tag']:24s} {'published' if v['published'] else 'tag only ':10s} {', '.join(v['assets']) or '-'}")
        elif args.command == "key":
            sha, changed = docs_key(client, args.ref, args.state)
            if not changed:
                print("unchanged")
                return UNCHANGED
            print(sha)
        elif args.command == "fetch":
            dest = args.dest.resolve()
            staging = dest.parent / f".{dest.name}.staging"
            shutil.rmtree(staging, ignore_errors=True)
            staging.mkdir(parents=True)
            try:
                how = fetch(client, args.target, staging, archive_only=args.archive_only)
                report = verify(staging)
            except Exception:
                shutil.rmtree(staging, ignore_errors=True)
                raise
            if dest.exists():
                shutil.rmtree(dest)
            staging.rename(dest)
            print(f"{how}\n{report}")
        elif args.command == "verify":
            print(verify(args.dest.resolve()))
        else:
            parser.print_help()
    except SyncError as e:
        sys.exit(f"sync.py: {e}")


if __name__ == "__main__":
    sys.exit(main() or 0)
