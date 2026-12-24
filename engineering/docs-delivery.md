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
the extension; `category` is its section; and `search` is no page's slug
(section 8). A page may embed a file verbatim:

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
gate — in the pages, in `README.md` and in every file the manifest's
`include` names, for an included file travels in the bundle — and does not
exist in a bundle.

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
| `latest` | The newest *published* version; until a stable release exists, the newest published prerelease. A draft release is no release, and a tag without a published release is a version without documentation — neither is ever `latest` while one published version exists. Until any release is published, the site serves the documentation of `next` as `latest`, under its banner | When a version is published |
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
├── examples/…                  every file a page embeds (`<!-- include: PATH -->`), at its path
├── llms.txt                    the map an agent reads: every page, by the address of this bundle's channel
├── llms-full.txt               every page in reading order, each under its title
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
| `stage` | `alpha`, `beta`, `rc` or `stable`, from the version's prerelease |
| `released_at` | The day of the release, `YYYY-MM-DD`, an input of the builder (`--date`); `null` when none was given — never read from the clock, or two builds of one tree would differ |
| `manifest`, `index` | Where the manifest and the index page are inside the bundle |
| `repo_url` | `https://github.com/icelatte-io/icelatte` |
| `files` | How many files `SHA256SUMS` lists |

**Every member is declared.** The manifest as packed names every member of
the bundle in `files` (section 5): a site serves what `files` names and
nothing else, so that no link can lead to a file nothing vouched for.

**The bundle of `main`.** Every push to `main` builds the same file with the channel
`next` — `icelatte-docs-next.tar.gz`, with `icelatte-docs-next.tar.gz.sha256` beside
it — and keeps it on the orphan branch `docs-next` of the repository, as two files at
its root: one commit replacing the last, written by the documentation job after the
gate. A site takes `next` from it (section 6.3), and `next` is then the equal of a
release in what it holds: the files declared and served, the diagrams inlined, the
examples at their paths, the grammar, the features, the `llms` texts.

**Reproducible.** Entries are sorted by name, owned by uid and gid 0, with
mtime 0, in a gzip stream without a time or a name: two builds of one tree are
one file. A site may therefore key a cached bundle by its digest alone.

**The builder** is `python3 tools/docs/docs.py bundle --out FILE [--tag T]
[--commit SHA] [--channel release|next] [--date YYYY-MM-DD]`. CI runs the gate
(`docs.py check`) before it builds; a bundle is what passed the gate.

**`llms.txt`** leads by absolute addresses of the documentation site, and they
belong to the bundle's channel alone: a release bundle writes
`/docs/v<version>/<slug>`, the `next` channel writes `/docs/next/<slug>`. A
bundle is immutable and its map must stay true for as long as it is read. The
site's own `/llms.txt`, at its root, is the catalogue of the site. In
`llms-full.txt` a page stands under its title, with the address of its source.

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

As packed, the manifest carries three keys more than the repository's, derived
by the builder and never written by hand; a site that knows `schema` `1` may
ignore them, and loses only what they carry:

| Key | Meaning |
|---|---|
| `files` | Every member of the bundle, sorted — the declaration of what it holds |
| `features` | Every tracked feature (section 5.2), by id: `pages` (where it is documented), `markers` (`page`, and the `heading`'s id each marker precedes), `notices` (`page`, `since`) |
| `grammar` | The keywords of the two languages of the tool — `icelatte-schema.verb`, `icelatte-schema.kind`, `icelatte-script.command`, `icelatte-script.txn`, `icelatte-script.introducer`, each sorted — as `docs/grammar.json` holds them: generated from the tool's own tables by a test of the tool, never typed. A command is two words where the verb has a noun (`create node`, `append cells`), joined by one space; the introducers are the words a sentence's slots are introduced by, reserved for the grammar (SPEC-02 §12.67 (8)) |

`version` is what a page's documentation is; nothing in a page says "since
which version" in this schema, but a notice does (section 5.2).

### 5.2 Change notices

A reader of an older version is told, in the page, where a feature they read
about has changed in a newer version. The HTML of a version's page never
changes; the site joins the notice on in the browser. The convention is
upstream's, and is in the gate:

1. A **tracked feature** has an id in kebab-case. A page may name features in
   its front matter (`features: <id> <id> …`) and may put a **marker**, an
   HTML comment `<!-- feature: <id> -->`, on the line before a heading: the
   notice is shown there. An id is permanent: a released page cannot be marked
   again, and an id renamed is a feature forgotten.
2. A **notice** is a page of the documentation with `kind: notice`, `feature:
   <id>` and `since:` in its front matter — `since` the version the change
   landed in, or `next` — in the section `notices`, which stands last in the
   navigation. Its body says what changed and why, and links to the section of
   the new documentation; the gate verifies the link and its anchor. A notice
   is never removed while a version that carries its marker is served.
3. **`since: next` is resolved by the builder**: a release bundle writes the
   version of the release, the `next` channel keeps `next`. A notice is
   written once, and no release step can forget to rewrite it.
4. The site shows, on a page of version V, the newest notice whose `since` is
   greater than V, and reads it from the newest bundle; a notice whose `since`
   is `next` and no release says that it is not released.
5. A **heading's id** is the slug GitHub makes of its text: lower case, every
   mark dropped but `-` and `_`, a space a hyphen, a second heading of one text
   numbered `-1`. One function computes it for a marker and for the
   verification of an anchor.
6. **The gate refuses**: a notice without `feature` or `since`; a `since` that
   is neither a version nor `next`; an id in another form than kebab-case, or
   twice on a page; a marker that does not precede a heading; a notice whose
   link or anchor does not resolve; a notice outside the section `notices`; a
   section `notices` that does not stand last; and a feature that a notice
   names and the same tree documents nowhere else.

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
└──────────────────────────────────┘                  │ 6  render:   /docs/<channel>/<slug>         │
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

Both lists are **paged**, and every page is followed: a `Link` header names the
next page (`rel="next"`), and the list is whole only when no next page is
named. This repository gains a tag with each task; the oldest versions fall
off the first page, and "every tag" is meant. The `ETag` of a list is its
first page's.

A version is *published* when its release is not a draft; its documentation
bundle is the asset `icelatte-docs-<tag>.tar.gz`. Order versions by SemVer
(a prerelease sorts below the release it qualifies); `latest` is, among the
published versions, the newest without a prerelease when one exists, else the
newest published — and among all the tags only when none is published.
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
| **The bundle of `next`** `icelatte-docs-next.tar.gz` (+ `.sha256`), at `https://raw.githubusercontent.com/icelatte-io/icelatte/docs-next/icelatte-docs-next.tar.gz` | Always for `next` (section 4) | One download, anonymous; reproducible; the gate passed before it was built |
| **The release asset** `icelatte-docs-<tag>.tar.gz` (+ `.sha256`) | The version's release has it — every tag cut after this contract | One download; reproducible; the gate passed before it was built |
| **The tag's archive** `https://codeload.github.com/icelatte-io/icelatte/tar.gz/refs/tags/<tag>` | A tag without an asset; a branch whose bundle is not found (`…/tar.gz/refs/heads/main`) — a fallback and a degradation: the tree, not the bundle, so no file is served from it (section 8) | One download of the whole repository; `docs/` and the manifest's `include` are taken from under the archive's one top-level directory |
| **Git** — a sparse, partial clone (`git clone --filter=blob:none --sparse --branch <tag>`, then `git sparse-checkout set docs`) | A site that builds in an environment with git | No API at all; the same tree as the archive |

Download rules: verify the asset against its `.sha256` before extracting;
refuse an archive whole of which any member leaves its destination (`..`, an
absolute path, a backslash) — by that member's name, before anything is
written, never by skipping the member; from the repository's archive take
`docs/` and the files the manifest includes, nothing else; fetch into an empty
staging directory and swap it in — a half-written directory is never served.
With a token, an asset is downloaded from the API
(`/repos/<owner>/<repo>/releases/assets/<id>` with
`Accept: application/octet-stream`), by its address and not by its path.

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

## 8. Addresses and caching

The site serves the documentation at these addresses, and no others; the
`Cache-Control` of each is the contract's. (The site's decisions `DEC-20`,
`DEC-23` and `DEC-26`, agreed here.)

| Address | What it is | `Cache-Control` |
|---|---|---|
| `/docs` | The index page of `latest` | `public, s-maxage=300, stale-while-revalidate=86400` |
| `/docs/<slug>` | A page of `latest` — the rolling address: a bookmark of it follows the current documentation | as `/docs` |
| `/docs/next`, `/docs/next/<slug>` | The unreleased channel | `public, s-maxage=60, stale-while-revalidate=300` |
| `/docs/v<version>`, `/docs/v<version>/<slug>` | A published release only — the address of a citation | `public, max-age=31536000, immutable` |
| `/docs/CHANGELOG`, and the same under `/docs/next` and `/docs/v<version>` | A Markdown file the bundle includes, served as a page | as its channel |
| `/docs/<channel>/examples/<path>`, `/docs/<channel>/assets/<file>` | A file of the bundle that is not a page, from the day the bundle carries one — `next` carries one from the bundle of `main` (section 4); a snapshot of a branch taken from the archive is the degradation of section 6.3 and serves pages and the changelog alone | as its channel |
| `/docs/versions.json` (the site's own list) | — | `public, s-maxage=60` |
| `/docs/search.json`, and the same under `/docs/next` and `/docs/v<version>` (the site's own file of words, for its search) | — | as its channel |
| `/docs/notices.json?channel=<tag>` (the site's own file of the change notices of a version, by page — section 5.2) | — | as its channel |
| `/llms.txt` | The site's own catalogue: the documentation channel by channel, and the pages of the site; English, at the root alone | `public, s-maxage=60` |
| `/llms-full.txt` | The whole of `latest`, as the builder wrote it | as the rolling address |
| `/docs/<channel>/llms.txt`, `/docs/<channel>/llms-full.txt` | The bundle's own files, served as files of the bundle, `text/plain` | as the channel |
| `/docs/<channel>/<page>.md` | A page's source, as the bundle holds it — a file of the bundle | as the channel |
| `/docs/<channel>/<page>`, asked with `Accept: text/markdown` | The page's source in place of the page | as the channel; `Vary: Accept` |

Five rules the addresses keep:

1. **`latest` has no word of its own.** `/docs/latest` is a permanent redirect
   to `/docs`; `/docs/latest/<slug>` is no address. The page of a version is
   for a citation; the rolling address follows the documentation.
2. **No trailing slash.** The slashed form is a permanent redirect.
3. **An included Markdown file is a page**, at its name without the extension.
   A link written `/CHANGELOG.md` is rewritten by the site to that page.
4. **Until a release is published, `latest` is the documentation of `next`**,
   under its banner. A tag whose release is a draft, or that has no release,
   is refused with `404` and never served, so that no address of a version
   ever changes what it holds.
5. **The site's own files are no names of a bundle.** `/docs/versions.json`,
   `/docs/search.json` and `/docs/notices.json` are the site's: it answers
   them before any file of a bundle, so a member of any of the three names
   would be carried and never served. A bundle holds no file named
   `versions.json`, `search.json` or `notices.json` — under `docs/`, among
   the included files or among the embedded ones — and `search` is no page's
   slug. The gate refuses each.
6. **Markdown is asked for.** `text/markdown`, named and more acceptable
   than `text/html`, is answered with the page's source; a browser, which
   asks for HTML, and a client that accepts anything, with the page. A link
   in the source is relative, as the page wrote it, and leads to the `.md`
   twin of its target, which answers. The page's own answer promises no
   `Vary`: the Markdown answer says it varies with `Accept`, the page's does
   not — the site sets the header on a page it renders and keeps the one it
   sets. On a page of an older version that carries a notice, the Markdown
   names the notices in a last section, *Changes in newer versions*, with
   where to read each: that answer changes when the newest bundle does, and
   is kept for a minute, and not as the version is.

A page of the documentation varies by path alone, never by a cookie, and is
the first HTML the proxies may cache. **Failure isolation:** when GitHub is
unreachable, rate-limited or answers something that fails verification, the
site keeps what it has; nothing is fetched on a request; a failed sync is
logged and retried at the next schedule.

## 9. The pages

**Markdown.** GitHub-flavored Markdown; no MDX and no components inside the
pages, so any renderer works. The navigation is the manifest's `sections` in
order; a page's `title` and `description` are its own (a description is kept
within about 160 characters — the gate warns past them, for a search result
shows it under the title). A page with `generated: true` is generated from the
code; the site may mark it so, and must not expect it to be edited. `next` is
shown with an "unreleased" banner.

**Links.** A relative link resolves inside a version; a link that starts with
`/` addresses the root of the bundle — an included file — from any page; an
`http(s)` link is external. The gate refuses a link that resolves to nothing,
and one whose `#anchor` is no heading of the page it addresses (the id of
section 5.2, rule 5).

**Fences.** Six tags, and no others:

| Tag | What it holds | The copy button |
|---|---|---|
| `sh` | Commands only | on |
| `icelatte-schema` | A schema file | on |
| `icelatte-script` | A script file | on |
| `toml`, `json` | A configuration, a record | on |
| `text` | Output, and any preformatted text that is not one of the above | off |

Five rules, held by the gate:

- **R1.** Every fence carries one of the six tags.
- **R2.** An `sh` block holds commands only: no `$` prompt, no program output.
  Comments (`#`) and line continuations are allowed. The gate refuses a line
  whose first word is not a command it knows.
- **R3.** Output is a `text` block directly below the block of the command
  that produced it. A renderer may join the two into one terminal — a prompt
  drawn by the site before each command and never copied, the answer in a
  secondary ink, and one copy button, which takes the commands and nothing
  else.
- **R4.** `icelatte-schema` and `icelatte-script` are for text embedded with
  `<!-- include: PATH -->` only: an embedded block is held to its file byte for
  byte, so a coloured block is always text that runs.
- **R5.** Re-embedding a block (`docs.py embed`) keeps its tag.

The classes of token that are no keyword — a `#` comment where a word would
start, a `"…"` string, a `--word` flag, the key of a `key=value` — are for a
renderer to know. The keywords are not guessed: the manifest as packed carries
the tool's own lists (section 5, `grammar`).

**A tutorial page is a scenario.** Its id is the slug of the page and its
version the bundle's; its seed is the files the page embeds, in the order it
embeds them before the first command; its steps are the blocks of `sh`, in
order, and the expected output of a step is the block of `text` under it. A
tutorial whose steps start a Host or a Compose project is no scenario; one that
runs against a single database is.

**What varies in an output.** On a fresh database, the same seed and the same
commands give the same answers, except for: the time stamps and durations a
log line or a timing begins with; LSNs, epochs and the numbers of a
generation; the identifiers of a session; paths, ports and the name of a
machine; the version of the product; and the data of a certificate. A site
masks these before it compares, and nothing else.

**Assets.** `docs/assets/` holds diagrams, and nothing else: an SVG of at most
100 KB, well-formed, with no `<script>` and no address outside the file, made
from a text source that stands beside it; a colour is written
`var(--token, fallback)` with a literal fallback, so that the file shows on
GitHub and takes the theme of the page on the site.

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
GitHub from a local HTTP server, and checks: the version order over two pages
of tags, and `latest` — never a draft; the content key and its `304`; a fetch
from the release asset with its checksum, without a token and with one; the
archive fallback for a tag without an asset and for `next`; and the refusals —
an archive that leaves its directory, refused by that member and by name, a
draft release that is no source, a bundle that does not match its checksum, a
manifest that does not parse, a page the manifest names and the bundle lacks.
`docs.py selftest` holds the gate to every refusal on changed copies of the
tree, the convention of notices among them, and to what it lets through. The sync's
selftest also holds `next` to its first road — the bundle of `main` at its address,
checked against its `.sha256`, the fallback to the archive when the address answers
`404`, and the refusal of a bundle that does not match, with nothing written.

## 11. What was verified, and what waits for the first tag

Verified in this repository: the gate and its selftests; the bundle and its
reproducibility (a test builds it twice and compares bytes, lists its members,
checks its checksums with `sha256sum`, and reads back what it declares: every
member, the stage, the addresses of its channel, every page under its title,
the embedded files byte for byte, the tool's keywords); the reference sync end
to end against a local server; the live `versions` and `key` calls against
GitHub.

Not yet exercised, because no tag was cut after this contract: the CI job
that attaches a bundle to a release, and a site's webhook receiver. The first
`v…` tag pushed after this change is the first release with a
`icelatte-docs-<tag>.tar.gz` asset; the documentation site's first build
against it is the end-to-end proof.
