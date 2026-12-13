# Documentation delivery — the contract with the documentation site

> **Status:** In force (2026-12-13, T-420). This document is the contract between
> this repository and the project that publishes the documentation site: what
> is published, in what form, under which version, and how the site fetches and
> caches it. The reference implementation of the client half is
> `tools/docs/sync.py`; its tests run offline and in CI.

## 1. Roles

| | This repository | The documentation site |
|---|---|---|
| Owns | The content: every page, the manifest, the examples, the generated reference, the release bundle | The presentation: layout, navigation, search, version picker, analytics, the marketing pages |
| Changes | By pull request, gated (`tools/docs/docs.py check`) | By its own process |
| Never | Renders pages, chooses a version for a reader, edits a page for the site | Edits a page's content, scrapes the repository tree, guesses a path |

A correction to a page is a pull request against this repository. The site
consumes what a release carries and nothing else.

## 2. What is published

```text
docs/                       the published product documentation — the single source of truth
├── manifest.json           what this is: the version, the pages in order, the included files
├── README.md               the index
├── getting-started/  concepts/  guides/  tutorials/  reference/
└── …
CHANGELOG.md                included in every bundle (the manifest's `include`)
```

Every page is GitHub-flavored Markdown with a front matter of four required
keys — `title`, `description`, `slug`, `category` — and, on the three pages
generated from the code, `generated: true`. `slug` is the page's path without
the extension; `category` is its section. A page may embed a file verbatim:

````text
<!-- include: examples/workflow/schema.txt -->
```text
… the file, byte for byte …
```
````

The gate holds an embedded block equal to its file. Code blocks are never
executed by the site; the examples they carry are executed in this
repository's CI (`examples/run.sh`).

**Links.** A link between pages is relative to its page. A link that starts
with `/` addresses the root of the bundle — the included files
(`/CHANGELOG.md`). A link to anything under `engineering/` is refused by the
gate and does not exist in a bundle.

**Never published:** `engineering/` — the contract, the design documents, the
ledgers, the research — and `AGENTS.md`, `DEVELOPMENT.md`, `CONTRIBUTING.md`,
`GOVERNANCE.md`. They stay in the repository.

## 3. Versions and channels

A documentation version is a product version, and a product version is a git
tag `v<X.Y.Z>[-<pre>]`. The documentation of a version is `docs/` at that tag:
it changes when the tag is cut and never afterwards.

| Channel | What it holds | Changes |
|---|---|---|
| `v<X.Y.Z>…` | The documentation of the release with that tag | Never — a tag is immutable |
| `latest` | The newest version; until a stable release exists, the newest prerelease | When a version is published |
| `next` | `docs/` at the `main` branch — unreleased, and to be shown as such | On every push to `main` that touches `docs/` |

Before `1.0.0` there are no documentation backports: a fix to a released
page lands on `main` and reaches readers with the next tag. How many version
lines the site keeps side by side after `1.0.0`, and which are deprecated with
a banner, is decided when that milestone opens (`engineering/VERSIONING.md`).

## 4. The bundle

Every `v…` tag builds one file in CI, reproducibly, and attaches it to the
tag's release:

```text
icelatte-docs-v<version>.tar.gz
icelatte-docs-v<version>.tar.gz.sha256        "<sha256>  icelatte-docs-v<version>.tar.gz"
```

```text
icelatte-docs-v<version>.tar.gz
├── docs/…                      the documentation tree, as in the repository
├── CHANGELOG.md                every file the manifest's `include` names, at the bundle's root
├── docs-bundle.json            what the bundle is
└── SHA256SUMS                  one line per other file: "<sha256>  <path>"
```

`docs-bundle.json`:

| Field | Meaning |
|---|---|
| `schema` | `1` — the number of this contract's bundle form |
| `product` | `icelatte` |
| `version` | The product version the tag names |
| `channel` | `release` for a tag's bundle; `next` when the bundle is built from a branch |
| `tag` | The tag, or the version's tag for a branch build |
| `commit` | The commit the bundle was built from; empty when unknown |
| `manifest`, `index` | Where the manifest and the index page are inside the bundle |
| `files` | How many files `SHA256SUMS` lists |

**Reproducible.** Entries are sorted by name, owned by uid and gid 0, with
mtime 0, in a gzip stream without a time or a name: two builds of one tree are
one file. A site may therefore key a cached bundle by its digest alone.

**The builder** is `python3 tools/docs/docs.py bundle --out FILE [--tag T]
[--commit SHA] [--channel release|next]`. CI runs the gate (`docs.py check`)
before it builds; a bundle is what passed the gate.

## 5. The manifest

```json
{
  "schema": 1,
  "product": "icelatte",
  "version": "0.1.0-alpha.2",
  "index": "README.md",
  "sections": [
    { "id": "getting-started", "title": "Getting started",
      "pages": ["getting-started/quickstart", "getting-started/installation", "getting-started/first-database"] }
  ],
  "include": ["CHANGELOG.md"],
  "redirects": []
}
```

| Field | Meaning |
|---|---|
| `schema` | `1`; a site refuses a bundle whose schema it does not know |
| `version` | Equal to the workspace's version at the commit — checked by the gate and by a test |
| `index` | The index page, relative to `docs/` |
| `sections[].pages[]` | Every page's slug, in reading order — the navigation tree; every page under `docs/` is in exactly one section, in none twice |
| `include` | Files outside `docs/` that travel in the bundle, at its root |
| `redirects` | Reserved: `{ "from": "<slug>", "to": "<slug>" }` pairs when a page moves; empty until a page moves |

`version` is what a page's documentation is; nothing in a page says "since
which version" in this schema.

## 6. How the site fetches

The site runs the sync at build time, or from a webhook — **never on a
request**. A reader's request is answered from what is already stored and
rendered; GitHub's availability and rate limits never reach a page.

```text
icelatte-io/icelatte (GitHub)                       the documentation site
┌──────────────────────────────────┐                  ┌────────────────────────────────────────┐
│ tag vX.Y.Z  ─► CI ─► bundle ─────┼── asset ───────► │ 1  discover: releases, tags → versions  │
│ main: docs/ ─────────────────────┼── archive ─────► │ 2  key:      tree id of docs/ at a ref  │
│                                  │                  │ 3  fetch:    asset, else the archive    │
│ webhook `release` / `push` ──────┼────────────────► │ 4  verify:   manifest, pages, checksums │
│                                  │                  │ 5  store:    by version and content key │
└──────────────────────────────────┘                  │ 6  render:   /docs/<version>/<slug>/    │
                                                       └────────────────────┬───────────────────┘
                                                                            │ publish
                                                       ┌────────────────────▼───────────────────┐
                                                       │ origin + CDN: what is stored is served │
                                                       └────────────────────────────────────────┘
```

### 6.1 Discover — which versions exist

| Call | Answer |
|---|---|
| `GET /repos/icelatte-io/icelatte/releases?per_page=100` | The published and draft releases, each with its assets |
| `GET /repos/icelatte-io/icelatte/tags?per_page=100` | Every tag; a tag matching `^v\d+\.\d+\.\d+` is a version |

A version is *published* when its release is not a draft; its documentation
bundle is the asset `icelatte-docs-<tag>.tar.gz`. Order versions by SemVer
(a prerelease sorts below the release it qualifies); `latest` is the newest
version without a prerelease when one exists, else the newest version.
Non-release tags — the task checkpoints `t<NNN>-…` — are not versions.

### 6.2 Key — has anything changed

| Call | Answer |
|---|---|
| `GET /repos/icelatte-io/icelatte/git/trees/<ref>:docs` | The tree object of `docs/` at a tag, a branch or a commit; its `sha` is the content key |

The tree id is a content hash of the whole `docs/` directory: it changes when,
and only when, the content of `docs/` changes. A commit that touches only code
leaves it untouched — and needs no refetch.

**Conditional requests.** The first answer carries an `ETag`. Sending it back
as `If-None-Match` answers `304 Not Modified` when nothing changed — and a
`304` does not count against the rate limit. The reference sync keeps the
last key and ETag per ref in a state file and prints `unchanged` on a `304`.

For a released version the key is constant by construction: a tag does not
move. The key matters for `next`.

### 6.3 Fetch — one version's documentation

Three transports, in the order the reference sync tries them:

| Transport | When | Cost |
|---|---|---|
| **The release asset** `icelatte-docs-<tag>.tar.gz` (+ `.sha256`) | The version's release has it — every tag cut after this contract | One download; reproducible; the gate passed before it was built |
| **The tag's archive** `https://codeload.github.com/icelatte-io/icelatte/tar.gz/refs/tags/<tag>` | A tag without an asset; always for `next` (`…/tar.gz/refs/heads/main`) | One download of the whole repository; `docs/` and the manifest's `include` are taken from under the archive's one top-level directory |
| **Git** — a sparse, partial clone (`git clone --filter=blob:none --sparse --branch <tag>`, then `git sparse-checkout set docs`) | A site that builds in an environment with git | No API at all; the same tree as the archive |

Download rules: verify the asset against its `.sha256` before extracting;
extract only members that stay inside the destination; extract the archive's
`docs/` and the files the manifest includes, nothing else; fetch into an empty
staging directory and swap it in — a half-written directory is never served.

### 6.4 Verify — what was fetched is whole

Refuse, and keep serving the previous copy, when: `docs/manifest.json` does
not parse, or its `schema` is not one the site knows; a page the manifest
names is missing; `SHA256SUMS` is present and a file does not match it; the
bundle holds `engineering/`. `python3 tools/docs/sync.py verify DIR` is this
check.

### 6.5 Store — what to keep

Keep one snapshot per version and one for `next`, each keyed by its version
and — for `next` — its content key. A snapshot is immutable once stored; a new
`next` key replaces the previous `next` snapshot whole.

### 6.6 Limits and authentication

| | |
|---|---|
| Unauthenticated | 60 requests an hour, per source address |
| `GITHUB_TOKEN` — a read-only token on the public repository | 5 000 requests an hour |
| A `304` | Not counted |
| Contents API (`/contents/<path>`) | A file up to 1 MB; a directory up to 1 000 entries — **not used here**: the tree id, the asset and the archive replace it |
| Trees API, recursive | 100 000 entries, 7 MB — **not needed here**: only the tree id is read |

Use a token in CI and in the webhook receiver; put `GITHUB_TOKEN` in the
environment and the reference sync picks it up.

## 7. When to sync

**Push.** Two webhook events from the repository, each verified by the
receiver — `X-Hub-Signature-256` is the HMAC-SHA256 of the payload with the
webhook's secret, as `sha256=<hex>`:

| Event | Action |
|---|---|
| `release` — `action: published` | The version is published: fetch its bundle, add it to the version list, recompute `latest` |
| `release` — `action: edited` (assets changed) | Re-fetch the version's bundle when the asset's size or digest changed |
| `push` — `ref: refs/heads/main`, `added`/`modified`/`removed` naming `docs/…` or an included file | Read `next`'s key; if it changed, fetch `next` |

A tag push (`ref: refs/tags/v…`) arrives as a `push` too; the release's own
event follows once the release is published, and the site waits for it — a
tag without a published release is a version without documentation.

**Pull.** A scheduled reconciliation, in case a webhook was lost: every 15
minutes, read `next`'s key with `If-None-Match` (one call; `304` most of the
time), and once an hour list the releases (one call). Compare with what is
stored and fetch what differs.

## 8. Caching

| Path | `Cache-Control` | Invalidated by |
|---|---|---|
| `/docs/v<version>/<slug>/` and its assets | `public, max-age=31536000, immutable` | Nothing — a version never changes |
| `/docs/latest/<slug>/` | `public, s-maxage=300, stale-while-revalidate=86400` | The `release` webhook: purge when `latest` moves |
| `/docs/next/<slug>/` | `public, s-maxage=60, stale-while-revalidate=300` | The `push` webhook: purge when `next`'s key changed |
| `/docs/versions.json` (the site's own list) | `public, s-maxage=60` | As `latest` |

`/docs/latest/…` may redirect to `/docs/v<version>/…` instead — then the
redirect carries the short cache and the page the long one. **Failure
isolation:** when GitHub is unreachable, rate-limited or answers something
that fails verification, the site keeps what it has; nothing is fetched on a
request; a failed sync is logged and retried at the next schedule.

## 9. Rendering

- GitHub-flavored Markdown; fenced code blocks with a language; no MDX and no
  components inside the pages, so any renderer works.
- The navigation is the manifest's `sections` in order; a page's `title` and
  `description` are its own.
- A page with `generated: true` is generated from the code; the site may mark
  it so, and must not expect it to be edited.
- Relative links between pages resolve inside a version. A `/…` link resolves
  to the bundle's root. An `http(s)` link is external.
- `next` is shown with an "unreleased" banner; a deprecated version — once
  any exist — with a banner naming `latest`.
- Search indexes one version by default (`latest`) and offers the others.

## 10. The reference implementation

`tools/docs/sync.py` — the Python standard library only, so that its logic is
short enough to port:

```sh
python3 tools/docs/sync.py versions                     # every version, newest first
python3 tools/docs/sync.py key main --state state.json  # next's content key; `unchanged` on a 304
python3 tools/docs/sync.py fetch latest --dest docs/latest
python3 tools/docs/sync.py fetch v0.1.0-alpha.2 --dest docs/v0.1.0-alpha.2
python3 tools/docs/sync.py fetch next --dest docs/next
python3 tools/docs/sync.py verify docs/latest
python3 tools/docs/sync.py --selftest                   # every path, against a local server, offline
```

The selftest builds a real bundle with the release builder, serves a fake
GitHub from a local HTTP server, and checks: the version order and `latest`;
the content key and its `304`; a fetch from the release asset with its
checksum; the archive fallback for a tag without an asset and for `next`; and
four refusals — an archive that leaves its directory, a bundle that does not
match its checksum, a manifest that does not parse, a page the manifest names
and the bundle lacks.

## 11. What was verified, and what waits for the first tag

Verified in this repository: the gate; the bundle and its reproducibility (a
test builds it twice and compares bytes, lists its members, checks its
checksums with `sha256sum`); the reference sync end to end against a local
server; the live `versions` and `key` calls against GitHub.

Not yet exercised, because no tag was cut after this contract: the CI job
that attaches a bundle to a release, and a site's webhook receiver. The first
`v…` tag pushed after this change is the first release with a
`icelatte-docs-<tag>.tar.gz` asset; the documentation site's first build
against it is the end-to-end proof.
