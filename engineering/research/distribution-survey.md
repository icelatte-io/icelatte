# Prebuilt Binaries and Container Images — Research Survey

> **Status:** Research report (surveyed 2026-12-17). Formalized from working material that
> is not part of the repository. It answers a question of the owner's (2026-12-17): how a
> user who is not a Rust developer obtains IcelatteDB — prebuilt binaries placed on the
> host by a script, a prebuilt image started the way a database is started with Docker,
> and the build from the source kept for developers. The decisions it informs are the
> owner's; once taken, they are recorded in `engineering/MANIFEST.md` §10 and scheduled
> in `TASKS.md`. The work it bears on: `T-430.4` (the alpha's binary archive), `T-504.3`
> (the V1 release packaging pipeline), `BL-07` and `BL-11`. Decided: `DEC-65`
> (`engineering/MANIFEST.md` §10), scheduled as `T-430.5` and `T-430.6`.
>
> **Provenance and verification.** The survey was produced with the assistance of an AI
> research tool and is submitted for the maintainers' review. Every statement about a
> platform's limits, prices and features was read from that platform's own documentation
> on the day of the survey and is cited in §8. Every statement about a comparable
> project was read on the same day from its documentation or from its newest release
> through the GitHub REST API (`GET /repos/{owner}/{repo}/releases/latest`). Image sizes
> are the compressed sums of the layers of the `linux/amd64` variant, read from the
> registries' manifests. What was not verified is marked so.

## 1. The question

Three ways of obtaining the product are wanted, in the order of the reader each serves:

1. **On the host, with shipped binaries.** A user with `curl` and a shell, and no
   toolchain, obtains a version's binaries with one command; the script verifies them and
   puts them on the `PATH`.
2. **In Docker, as PostgreSQL is started.** A developer with Docker, and no checkout,
   starts a Host with one command from a published image and connects to it.
3. **From the source.** A developer builds the checkout — the way that exists, kept for
   those it serves.

Two strategies are asked for: **where the binaries are stored and how they are tracked
by platform** — beginning with Linux on AMD64, with runners and pipelines able to build
for several platforms; and **which pipelines build them** — on a tag, or on every push to
`main`, as happens during the alpha. For images: where they are stored and whether that
costs anything. The third audit will hold the friendliness and the usability of the
installation to what a user meets.

## 2. Method

The repository's own distribution surface was read first (§3). The documentation of
GitHub and of Docker was read for every limit, price and feature a decision depends on
(§4). The newest releases of ten comparable projects were read through the GitHub REST
API for what a release carries and how its assets are named, and the documentation of
seven projects for the other ways each is installed (§5). Ten images were measured.
The release tools of the Rust ecosystem were read for the mechanisms they automate. Raw
material — the fetched pages and the API answers — is not part of the repository.

## 3. What exists today

### 3.1 The mechanisms that are built

| Where | What it does |
|---|---|
| `tools/release/assets.sh` | Builds one target, `x86_64-unknown-linux-musl`, static; writes `icelatte-<tag>-<target triple>.tar.gz` (three binaries and `install.sh`) with a `.sha256` beside it, the documentation bundle with its digest, and `install.sh` at the release's address; the archive is reproducible (sorted, owned by root, at the commit's time) |
| `.github/workflows/ci.yml`, `release-tag` | On every `v…` tag: verifies the tag, runs `assets.sh`, and attaches `dist/*` to a draft release — or to the release when it exists; the owner publishes the draft |
| `release-rehearsal` | By `workflow_dispatch`: the same script on a named tag; `dist` kept as the run's artifacts for 14 days |
| `install.sh` | From a checkout: `cargo build --release -p icelatte -p icelatte-cli`. From an archive — a file or a URL — whose `.sha256` sits beside it: the digest is checked, the entries are checked, the binaries go under `--prefix` (`~/.local`, `/usr/local` as root) and each is asked its version. `--version <v>` composes `…/releases/download/v<v>/icelatte-v<v>-<triple>.tar.gz`. `--service` hands over to `icelatte service install` |
| `docker/` | `Dockerfile` on `debian:trixie-slim`: the two binaries copied in, a non-root user, the three directories of the system layout, a health check. `entrypoint.sh`: an empty volume is initialized by `icelatte init --system` with the password from the environment, then `serve` replaces the shell as PID 1. `docker-compose.yml` with a `client` profile; `up.sh` stages the binaries and runs Compose |

The tag job was rehearsed twice on the runner (`T-430.4`): its artifacts were downloaded,
verified, installed by the released `install.sh`, and served a Host. Nothing is missing in
the mechanism. `engineering/ARCHITECTURE.md` §10 already states it: "Before the package,
`install.sh` is the install."

### 3.2 What is not published

Read on 2026-12-17: the repository has **no release** — the tag `v0.1.0-alpha.1` carries
none, and `v0.1.0-alpha.2` is not cut; `ghcr.io/icelatte-io/icelatte` answers 404;
neither `icelatte` nor `icelatte-io` is a user or an organization on Docker Hub. The
archive that `install.sh --version` names is not at its address, so every path a user
without a toolchain could take ends in a refusal or a 404.

### 3.3 What a user without a toolchain meets

| Where | What the user reads | Why a user without a toolchain stops there |
|---|---|---|
| `README.md`, the quickstart | "Linux, x86-64, and a Rust toolchain": `git clone`, `cargo build --release` | The first path shown builds from the source |
| `README.md`, after the quickstart | `docker/up.sh up -d --wait` "builds the image from the release binaries"; "From a release, no toolchain: the one command of the Installation page" | The Docker path needs binaries that `cargo` built first; the release path leads to a page, not to a command |
| `docs/getting-started/installation.md` | The one command names `v0.1.0-alpha.2` | That release is not published; and the page's first paragraph says "the binaries are built from the source", which its *Install* section then contradicts |
| `install.sh`, piped with no argument | `install.sh: no archive and no checkout here: name one with --archive <file \| URL>…` | There is no default version to install |

Four things are missing, then: a published release; a published image; builds for more
than one platform; and the order in which the ways are presented — with a default
version, so that the landing command needs no argument.

## 4. Findings — the platforms

### 4.1 GitHub Releases

| Fact | As GitHub documents it |
|---|---|
| Capacity | "Up to 1000 release assets may be associated with a single release. Each file included in a release must be under 2 GiB. There is no limit on the total size of a release, nor bandwidth usage." |
| A release is not a tag | A tag is a Git reference; a release carries notes and binary assets. A **draft** is listed only to users with push access; a **pre-release** is published and labelled as not ready for production |
| What *latest* is | "The latest release is the most recent non-prerelease, non-draft release"; "Drafts and prereleases cannot be set as latest" |
| Stable addresses | `<repository>/releases/latest` is the latest release's page and `<repository>/releases/latest/download/<asset>` a direct download of one of its assets; `<repository>/releases/download/<tag>/<asset>` names a release. These are web addresses, not calls of the REST API |
| Immutable releases | Once a release is published its assets "cannot be added, replaced, or deleted", and its tag cannot "move or be deleted while the release exists"; the title, the notes, the pre-release flag and the *latest* designation stay editable. The documented flow: a draft first, every asset attached, then publish |
| The REST API | "The primary rate limit for unauthenticated requests is 60 requests per hour", counted per originating IP address — an installer that resolves the newest release through the API inherits that limit, and a shared network address shares it |

Two consequences follow. A repository has no registry for binaries but Releases: GitHub
Packages "offers different package registries for commonly used package managers, such as
npm, RubyGems, Apache Maven, Gradle, Docker, and NuGet", and the Container registry for
OCI images — none for an archive of executables. And while every release is a
pre-release — as an alpha is — the *latest* addresses point at nothing unless the
pre-release flag is left unset.

### 4.2 GitHub Packages: the Container registry

- Images are stored "within your organization or personal account"; a package can be
  linked to a repository, shows that repository's README, and inherits its permissions.
  "You can also access public container images anonymously."
- A workflow publishes "packages associated with the workflow repository" with the
  workflow's own `GITHUB_TOKEN` — no credential is stored for the primary registry.
- "GitHub Packages usage is free for public packages." The plan's quota (500 MB of
  storage on GitHub Free) is drawn by private packages only.

### 4.3 GitHub Actions: runners, artifacts, attestations

| Fact | As GitHub documents it |
|---|---|
| Price | "Use of the standard GitHub-hosted runners is free and unlimited on public repositories"; "Larger runners are billed for public repositories." |
| Linux arm64 | `ubuntu-24.04-arm`, `ubuntu-22.04-arm`: 4 vCPU, "generally available" for public repositories since 2025-01-30, "at no cost", "only available in public repositories" |
| macOS, Windows on arm | `macos-15`, `macos-26` (arm64), `macos-15-intel`, `macos-26-intel`, `windows-11-arm`; "During periods of high demand, jobs that run on macOS runners may take longer to start" |
| Matrix | "A job matrix can generate a maximum of 256 jobs per workflow run." |
| Artifacts | An artifact belongs to a workflow run: another workflow needs a token and that run's identifier to fetch one; "By default, GitHub stores build logs and artifacts for 90 days". A hand-off between jobs, not a channel to a user |
| The workflow token's limit | "1,000 requests per hour per repository" |
| Artifact attestations | `actions/attest-build-provenance` signs statements that "enable you to create unfalsifiable provenance and integrity guarantees for the software you build" — "SLSA v1.0 Build Level 2" by itself; for a public repository the bundles use "the Sigstore Public Good Instance" and are "written to an immutable transparency log"; a consumer verifies with `gh attestation verify`. Its price was not read |

### 4.4 Docker Hub

| Fact | As Docker documents it |
|---|---|
| Price, public | "Public repos: number of repos: Unlimited (fair use)"; "Public repos: storage: Unlimited (fair use)". The free plan includes one private repository; the Teams plan is "$15 /mo per user per month", with unlimited pulls and unlimited private repositories |
| Pull limits | "Pull rate limit per 6 hours": unauthenticated, "100 per IPv4 address or IPv6 /64 subnet"; the free plan, authenticated, 200; the paid plans unlimited. A version check does not count; "A pull for a multi-arch image will count as one pull for each different architecture" |
| A discrepancy | The pricing card and the product page's FAQ still quote hourly figures ("100 image pulls per hour per user … 10 image pulls per hour per IP address"); the usage documentation's six-hour table is the operative one. Neither binds a publisher: the limits concern who pulls |
| The name of an image | `[HOST[:PORT]/]NAMESPACE/REPOSITORY[:TAG]`; without a host it is Docker Hub; without a namespace it is `library`, "the namespace reserved for" Official Images |
| A Docker ID | "Your Docker ID is permanent." Its username "Must be between 4 and 30 characters long" and "Can only contain letters and numbers" — no hyphen |
| An organization | "Before you onboard your organization, you need a Docker Team or Business subscription"; a converted account "gets a Docker Team subscription"; after a paid plan is canceled the account returns "to Docker Personal or a basic organization account". The comparison table: "Number of Docker Hub organizations — Not included" on Personal and on Pro, 1 on Teams, unlimited on Business; organization access tokens — none, none, 10, 100 |
| A namespace | An organization's namespace "is the permanent, unique identifier for your organization. It becomes the first part of every image name you push … You can't change it after you create the organization. Docker IDs and organization namespaces must be unique." A converted account keeps its Docker ID as the namespace, "so repository namespaces and names stay the same" |

Cost has one answer, then: a public image of a public repository costs nothing on either
registry. Payment buys private repositories and unlimited pulls; a public alpha needs
neither. The one thing Docker Hub does sell that bears on the name is the organization:
an organization's namespace is a Team subscription, and a hyphen is an organization's
to use — `icelatte-io` cannot be a Docker ID, `icelatte` can.

### 4.5 Docker Official Images

The badge is a program, not a setting: "Docker, Inc. sponsors a dedicated team that's
responsible for reviewing and publishing all content in Docker Official Images", in
collaboration with upstream maintainers, and a project is proposed by a pull request to
`docker-library/official-images`. The review holds an image to, among others: one
`Dockerfile` per entry "that can be used for multiple architectures", with the same
`FROM` line on each; versions pinned so that a rebuild yields the same image or fails;
source, author and content verified inside the `Dockerfile`; and the tag conventions —
an Alpine variant of `xyz:latest` is `xyz:alpine`, never `xyz:latest-alpine`. Tags removed
from the library file "do not get removed from the Docker Hub". Beside the program, two
for a publisher's own namespace: Docker-Sponsored Open Source and Docker Verified
Publisher.

### 4.6 Image sizes, measured

Compressed, the `linux/amd64` variant, from the registries' manifests, 2026-12-17:

| Image | MiB |
|---|---|
| `alpine:3.22` | 3.6 |
| `debian:trixie-slim` — the base of `docker/Dockerfile` | 28.5 |
| `redis:8-alpine` | 43.3 |
| `qdrant/qdrant:latest` | 73.8 |
| `surrealdb/surrealdb:latest` | 93.2 |
| `postgres:17-alpine` | 114.6 |
| `postgres:17` | 168.4 |
| `surrealdb/surrealdb:latest-dev` | 205.0 |
| `clickhouse/clickhouse-server:latest-alpine` | 259.3 |

The three IcelatteDB binaries are about 38 MiB as `cargo build --release` writes them with
the default profile on the development machine. A static musl binary takes nothing from
its base image: an Alpine base adds a shell and 3.6 MiB; the Debian base of the current
`Dockerfile` adds 28.5 MiB and nothing the binaries use.

## 5. Findings — how comparable software is distributed

### 5.1 The surveyed projects

| Project | Binaries | System packages | Image |
|---|---|---|---|
| PostgreSQL | A source archive; a download page per platform and a "Software Catalogue" | The PGDG repositories — `apt.postgresql.org` for Debian and Ubuntu, a yum repository beside it — and every distribution's own | Docker Official Image `postgres`: a Debian variant and `-alpine` variants, tagged by major, by major.minor, by full version and `alpine`; `docker run --name some-postgres -e POSTGRES_PASSWORD=mysecretpassword -d postgres`; "The default `postgres` user and database are created in the entrypoint with `initdb`" |
| ClickHouse | — | `packages.clickhouse.com`: "Official packages for ClickHouse — deb and rpm" | `clickhouse/clickhouse-server`, with an alpine tag |
| HashiCorp Vault | A binary download with "SHA256 checksums" and "the checksums signature file which has been signed using HashiCorp's GPG key" | `apt.releases.hashicorp.com`, `rpm.releases.hashicorp.com`; Homebrew | An official image |
| etcd | GitHub Releases: `etcd-v3.7.5-linux-amd64.tar.gz`, `-linux-arm64`, `-linux-ppc64le`, `-linux-s390x`, two for macOS, one for Windows; one `SHA256SUMS` | — | — |
| Prometheus | GitHub Releases, 37 assets: `prometheus-3.17.0.linux-amd64.tar.gz`, `-linux-arm64` and twelve more Linux architectures, macOS, Windows, the BSDs | — | — |
| SurrealDB (Rust) | GitHub Releases: `surreal-v4.0.2.linux-amd64.tgz`, `.linux-arm64.tgz`, macOS, Windows | — | Docker Hub `surrealdb/surrealdb:latest`: `docker run --rm --pull always -p 8000:8000 surrealdb/surrealdb:latest start`; `latest-dev` "includes a shell and package manager" |
| Qdrant (Rust) | GitHub Releases: `qdrant-x86_64-unknown-linux-musl.tar.gz`, `qdrant-aarch64-unknown-linux-musl.tar.gz`, a glibc archive beside each, macOS, Windows, an AppImage, a `.deb` | a `.deb` in the release | — |
| DuckDB | GitHub Releases: `duckdb-cli-linux-amd64.tar.gz` and `duckdb-cli-linux-amd64-musl.tar.gz` side by side, arm64 both ways, macOS, Windows | — | — |
| NATS Server | GitHub Releases, 53 assets: a `.tar.gz` per platform with an `.sbom.spdx.json` beside it, and a `.deb` and an `.rpm` for five architectures | in the release | — |
| Caddy | GitHub Releases, 129 assets: archives, a `.deb`, a `.sig`, an `.sbom` and a certificate per file | an apt repository hosted on Cloudsmith; Fedora and RHEL packages; Arch | Docker Hub `caddy` |
| uv (Rust, built by `cargo-dist`) | GitHub Releases: `uv-<target triple>.tar.gz` and `.sha256`, musl and glibc; `uv-installer.sh`, `uv-installer.ps1` and `dist-manifest.json` | PyPI, Homebrew | — |
| ripgrep (Rust, built by `cargo-dist`) | GitHub Releases: `ripgrep-16.0.0-<target triple>.tar.gz` and `.sha256`, sixteen platforms, and a `.deb` | — | — |
| Meilisearch | GitHub Releases: `meilisearch-linux-amd64`, `-linux-aarch64`, `-linux-riscv64`, macOS, Windows, `meilisearch.deb` | a `.deb` in the release | — |

The release tools of the Rust ecosystem: `cargo-dist` makes "tarballs and installers"
and distributes them through GitHub Releases with shell, PowerShell, npm and Homebrew
installers; `release-plz` "opens a PR with the changes to CHANGELOG.md, Cargo.toml and
Cargo.lock. When you merge the PR, release-plz creates the tag and the release"; `cross`
provides "all the ingredients needed for cross compilation" in Docker containers;
`cargo-zigbuild` links through Zig and pins a glibc baseline with a target suffix
(`aarch64-unknown-linux-gnu.2.17`) and says of static binaries: "Use a `*-musl` target
instead if you need a fully static binary." They are cited for their mechanisms, not for
adoption: `icelatte release` already derives the version and refuses what the policy
forbids (`engineering/VERSIONING.md` §9), which neither tool does.

### 5.2 The patterns that recur

1. **The version tag is the unit.** Every surveyed project that ships binaries ships them
   per tag, in one archive per platform named `<product>-<version>-<platform>` — a
   target triple where the project is Rust, an operating system and an architecture where
   it is Go — with a checksum per asset (`.sha256`, uv and ripgrep; `.sig`, Caddy) or one
   list (`SHA256SUMS`, etcd).
2. **GitHub Releases is the store of a project without a domain of its own.** The
   projects that have one keep package repositories behind it — PostgreSQL, ClickHouse,
   HashiCorp — and a download page or GitHub Releases beside it.
3. **A database's image starts with one command and one secret.** `postgres` asks for
   `POSTGRES_PASSWORD` and runs `initdb` in its entrypoint when the data directory is
   empty; the same tag is offered on Debian and on Alpine. IcelatteDB's `entrypoint.sh`
   has this shape already: `ICELATTE_INIT_PASSWORD`, `icelatte init` on an empty
   volume, the server as PID 1.
4. **A minimal default image and a debugging variant.** SurrealDB's `latest` is 93.2 MiB;
   its `latest-dev`, "with a shell and package manager", 205.0.
5. **A Rust project publishes musl and glibc side by side when it supports both** (uv,
   ripgrep, Qdrant, DuckDB); the musl archive is the static one, and the base of the
   Alpine image.
6. **Release automation presumes the *latest* address.** `cargo-dist`'s installer and
   `release-plz`'s release PR rely on a newest release that is not a pre-release — the
   constraint of §4.1.

## 6. Where there is a real choice

### 6.1 Where the binaries are stored

| Option | What it gives | What it costs |
|---|---|---|
| **(a) GitHub Releases** | The tag's job already writes there; no limit on total size or bandwidth; one address per asset for ever; drafts under immutable releases; the release page is the list of versions | Names the repository's address, not the product's |
| (b) A domain in front (`icelatte.io`) | A shorter address; the site's own links | A second system to keep consistent — `install.sh` already takes `ICELATTE_RELEASES` for a base of its own |
| (c) A rolling release or a moving tag | "The newest build" at one address | Fights immutable releases; a release list that shows builds instead of versions |

**(a), now; (b) later as an alias and never as a second copy.** An archive exists once,
at its release; a domain in front redirects to it.

### 6.2 How "the newest release" is resolved while every release is an alpha

| Option | Mechanism | Consequence |
|---|---|---|
| **(a) The pre-release flag is left unset** | `/releases/latest/download/<asset>` is the newest cut; no call of the API | *latest* is the newest cut, which `-alpha.N` in its name already qualifies; the same rule the documentation site follows — "until a stable release exists, the newest published prerelease" is `latest` (`engineering/docs-delivery.md`) |
| (b) The flag is set; the installer asks the API | The newest non-draft release of `/repos/…/releases` | "60 requests per hour" per network address: the landing command can be refused on a shared one |
| (c) A moving tag | A `latest` reference, moved at each cut | §6.1 (c) |

**(a) while no stable release exists; the flag from `1.0.0` on.** The designation stays
editable after publishing (§4.1): nothing is locked by it.

### 6.3 The landing command

| Option | The command | Where it is right and where it is wrong |
|---|---|---|
| **(a) No version to type** | `curl -fsSL https://github.com/icelatte-io/icelatte/releases/latest/download/install.sh \| sh` | Right on `main` at any time: *latest* is a release that exists |
| (b) The version is named | the same, with `sh -s -- --version 0.1.0-alpha.2` — the documentation today | Right inside the documentation of a tagged release. **Wrong on `main`**, which always carries the next version: `README.md` and the Installation page name a release that does not exist until its tag is cut |

**Both.** The landing command carries no version: `assets.sh` renders the release's own
copy of `install.sh` with the release's version as the default, so the script a release
carries installs that release and asks for nothing. "Install a given version" shows
`--version <v>` for pinning, and the documentation of a tagged release shows its own
version in both forms. `--dry-run`, the digest check and the refusal of an archive
without a digest are kept as they are. This amends `DEC-64`'s convention that the command
names its version — on the pages of `main` only.

### 6.4 Channels: by tag, or on every push

| Channel | What it carries | When | Where | Stable |
|---|---|---|---|---|
| **Release** | Archives per platform, checksums, `install.sh`; images `<version>` and `latest` | a `v…` tag | the release; GHCR, mirrored to Docker Hub | Immutable |
| **Edge** | Images `edge` and `sha-<7>` | every push to `main`, CI green | GHCR, mirrored | `edge` moves; `sha-<7>` does not |
| **Run artifacts** | The archives of one run | every push; kept 14 days | the run's page | Neither a version nor a channel: the team's, between tags |

A tag stays the only unit a user installs: `engineering/VERSIONING.md` §4 already cuts
one "whenever an installable build is wanted in between". Not recommended: a rolling
GitHub release (§6.1 (c)); a tag per push, which would multiply versions that promise
nothing; and artifacts as a channel to a user, which they are not built to be (§4.3). Whether `main` takes changes through pull requests
is independent of distribution — the `edge` image is built from the same commit either
way — and `release-plz`'s release PR is the mechanism to adopt on the day it does.

### 6.5 The registry of the images

| Option | What it gives | What it costs |
|---|---|---|
| **(a) GHCR — `ghcr.io/icelatte-io/icelatte`** | No account to create: the namespace is the GitHub organization's; published by the workflow's own token, no stored credential; anonymous pulls; free for a public package; the package page shows the repository's README | Not in Docker Hub's search; a longer name to type. The GitHub organization `icelatte` exists and is a third party's — the owner confirmed on 2026-12-17 that it is not theirs — so `ghcr.io/icelatte/…` is not available |
| **(b) Docker Hub — a Docker ID the owner registers: `icelattedb`** | Where `docker run postgres` is looked for: the search, the shortest name — `icelattedb/icelatte`, as `surrealdb/surrealdb` and `qdrant/qdrant`; the Docker ID holds the namespace against every organization | A second login with its own verified mailbox, to keep for the product's life; one access token as an Actions secret; the pull limits of §4.4, which concern the puller. `icelatte-io` is not a name this route gives: a Docker ID takes letters and numbers only |
| (b′) A Docker Hub organization — `icelatte-io/icelatte`, the same path as on GHCR | One path on both registries | A Team subscription: "$15 /mo per user per month", "2+ users" — for a name |
| (c) An Official Image — `docker.io/library/icelatte` | The badge; `docker run icelatte` | The program of §4.5 — a review, a record of releases, maintainers who answer; after a stable release and a measured demand |

**(a) is the source of truth; (b) is a mirror.** Built once per tag, pushed to GHCR, then
copied to Docker Hub by digest (`crane copy` or `regctl image copy`: the same digest on
both, no second build). The Docker ID `icelattedb` is registered on the day the decision
is taken, for it is permanent and unique: no organization can take a Docker ID's name.
It is converted into an organization — the same namespace, the owner's own account named
as its owner — when shared access or organization access tokens are worth a Team
subscription; not before. (c) is proposed after `1.0.0`.

### 6.6 The image variants

| Variant | Base | For |
|---|---|---|
| `icelatte:<version>` — the default | `alpine:<pinned release>`; the static musl binaries copied in; `entrypoint.sh` as it is | Everyone: 3.6 MiB of base and the three binaries; a shell for `docker exec`; `icelatte-cli` inside |
| `icelatte:<version>-dev` | The default and `curl`, `ca-certificates`, the usual shell utilities | Debugging — SurrealDB's `latest-dev` |
| `icelatte:<version>-alpine<release>` | The default, the base's release named | Pinning the base |

No Debian variant: the binaries are static, and Debian would add 25 MiB for nothing. One
measured fact could bring a glibc build — the allocator of musl is a known consideration
for a multi-threaded server, the workspace declares no allocator of its own (no
`#[global_allocator]` in the tree, 2026-12-17), and nothing has been measured: §7.3 (10).

### 6.7 Platforms and the order of their builds

| Order | Platform | Target triple | Runner | How |
|---|---|---|---|---|
| 1 — built | Linux on AMD64 | `x86_64-unknown-linux-musl` | `ubuntu-24.04` | `rustup target add` and `musl-tools`, as `assets.sh` does |
| 2 | Linux on ARM64 | `aarch64-unknown-linux-musl` | `ubuntu-24.04-arm` | Natively, on the free arm64 runner, with `musl-tools` of the same architecture. `cross` or `cargo-zigbuild` on an AMD64 runner is the fallback, not the plan |
| 3 | macOS, Apple silicon and Intel | `aarch64-apple-darwin`, `x86_64-apple-darwin` | `macos-15`, `macos-15-intel` | Natively — **and a product decision that macOS is supported**: `init`, `serve`, the XDG layout and the length limit of a socket's path (the family of `ED-121`) have not been exercised there |
| 4 | Windows | `x86_64-pc-windows-msvc` | `windows-2022` or later | A product decision after a research of its own: the layout of `DEC-49` is Unix's |
| 5 | Linux on armv7, riscv64, ppc64le, s390x | their musl triples | through `cross` | On demand, when a user asks |

How a platform is tracked: by its target triple, in the name of its asset — the
convention `DEC-64` chose, and the one uv, ripgrep and Qdrant use; by the platform of
each triple in one `SHA256SUMS` per release, which `sha256sum -c` reads; and by the
Requirements table of the Installation page, which lists what a release carries.
`install.sh` already maps `uname` to a triple and already names the two Linux triples and
Apple's; its refusal on another platform gains the list of those a release has.

One build, three forms. Each leg of the matrix builds one archive and tests it on its
own runner before it is attached; the image job copies the verified archives into the
image; the binaries in the image are the binaries of the release, by digest.

### 6.8 Trust beyond the checksum

The `.sha256` beside an archive proves the transport, not the publisher: both come from
one release. Three steps, in order of cost: one `SHA256SUMS` per release beside the
per-asset digests; a build provenance attestation per asset (`actions/attest-build-provenance`),
verified with `gh attestation verify`, which binds an archive to the workflow run and to
the commit of the tag; and, for the images, the provenance and the SBOM that BuildKit
attaches (`--provenance=true --sbom=true`), with a `cosign` signature after them.

## 7. Recommendation

### 7.1 The whole

| Way | The user's command | Where it comes from |
|---|---|---|
| On the host | `curl -fsSL https://github.com/icelatte-io/icelatte/releases/latest/download/install.sh \| sh`, then `icelatte --version`; `--version <v>` pins | The release's assets, on GitHub Releases |
| In Docker | `docker run -d --name icelatte -e ICELATTE_INIT_PASSWORD=… -v icelatte-data:/var/lib/icelatte -p 127.0.0.1:<port>:<port> ghcr.io/icelatte-io/icelatte` — the port a user chooses, since none is defaulted before the IANA assignment (`DEC-59`) — and a Compose file that pulls, without `build:` | GHCR, mirrored to Docker Hub |
| From the source | `cargo build --release -p icelatte -p icelatte-cli`, under *Build from source*, after the two above | The checkout |

Built by: a matrix of one leg per platform on every `v…` tag, each archive tested on its
runner (`--version`, `init`, `serve`, a client answered) before it is attached to the
draft; an image job on the same archives, per tag and per push to `main`; and a `README`
and an Installation page that lead with the two commands that need no toolchain.

What it costs: nothing. A public repository's standard runners, its Releases and its
public packages are free; a public image on Docker Hub is free. The owner's three
prerequisites are settings, not payments: register the Docker ID `icelattedb` — a login
of its own, never the personal account's namespace, since a Docker ID is permanent and
holds its name against every organization; admit the actions of the image job
(`docker/*`, `actions/attest-*`) to the repository's Actions allow-list, which is
`selected`; and store that Docker ID's access token as a secret, for the mirror.

The owner's steps, in order, as the platforms document them:

1. **Docker Hub.** Sign up the Docker ID `icelattedb` with a unique email address and
   verify it; "Your Docker ID is permanent." Turn on two-factor authentication; create
   the public repository `icelattedb/icelatte`; create one access token for it.
2. **GHCR.** Nothing to register: the organization exists. The workflow's first push
   creates the package, and "the default visibility is private"; the owner makes it
   public once — the package's *Package settings*, *Change visibility* — and "Once you
   make your package public, you cannot make your package private again." The label
   `org.opencontainers.image.source`, which `docker/metadata-action` writes, links the
   package to the repository before it is published, so the package shows the
   repository's README.
3. **The Actions allow-list.** It admits today GitHub's own actions and two patterns,
   `dtolnay/rust-toolchain@*` and `Swatinem/rust-cache@*`. The image job needs
   `docker/login-action`, `docker/build-push-action`, `docker/metadata-action` and
   `docker/setup-buildx-action`, each admitted and pinned to a full-length commit SHA —
   as GitHub's own tutorial for publishing images pins them ("Pin actions to a
   full-length commit SHA"). The workflow token's default permission is `read`; the
   image job declares `packages: write`.

A name that is taken: the bare login `icelatte` is another's on GitHub (since
2015) and on Docker Hub (since 2019), and the former name's organization on GitHub,
created 2023-09-15, belongs to a third party. Hence the organization `icelatte-io` and
the Docker ID `icelattedb` (`DEC-67`, 2026-12-19; the survey's Docker ID followed the
rename). GitHub's username rule is "first come, first served" and a name "may not be
reserved"; a name alone is no violation, and only the holder of a registered trademark
can report one that confuses.

### 7.2 What the audit can hold the installation to

| # | A clean machine, and what is asked |
|---|---|
| A1 | Linux on AMD64 and on ARM64; `curl` and a POSIX `sh`; no toolchain and no checkout: the one command of `README.md` installs, and `icelatte --version` names the newest release, in under a minute on an ordinary connection |
| A2 | The same on Debian, Ubuntu, Fedora and Alpine — one archive runs on each |
| A3 | An altered archive is refused; one without its digest is refused; `--dry-run` prints every step and does nothing; a platform without an archive is refused, naming those a release has |
| A4 | `--version <v>` installs exactly that version |
| A5 | Docker and no checkout: the documented `docker run`, and the Compose file, start a Host; the tool connects from a second container; the data survives `down` and `up` |
| A6 | The binaries in the image are the release's, by digest |
| A7 | The first screen of `README.md` shows the two commands that need no toolchain; the toolchain is named first under *Build from source* |
| A8 | Between two tags the documentation says how a developer obtains an unreleased build, and labels it so |

### 7.3 Decisions for the owner

| # | Decision | Recommended |
|---|---|---|
| 1 | Where the binaries are stored | GitHub Releases; one `SHA256SUMS` beside the per-asset `.sha256` |
| 2 | What *latest* is while every release is an alpha | Published without the pre-release flag until a stable release exists; flagged from `1.0.0` |
| 3 | The landing command | No version to type; the release's `install.sh` carries its version; `--version <v>` pins — `DEC-64`'s convention amended on the pages of `main` |
| 4 | The channels | A release per tag; an `edge` image per push to `main`; run artifacts for the team; a tag whenever an installable build is wanted |
| 5 | The registry | GHCR is the source of truth (`ghcr.io/icelatte-io/icelatte`); Docker Hub a mirror by digest (`icelattedb/icelatte`, from the Docker ID `icelattedb`); no payment — an organization's hyphenated name on Docker Hub is a Team subscription, not worth a name |
| 6 | The variants | Alpine is the default; a `-dev` variant; no Debian variant |
| 7 | The platforms, in order | AMD64 Linux (built); ARM64 Linux; macOS (a product decision); Windows (after a research of its own) |
| 8 | The first cut | `DEC-64` cuts `v0.1.0-alpha.2` after the third audit approves. An audit of the public installation needs a published release: cut it before, and cut `v0.1.0-alpha.3` after the audit's fixes |
| 9 | The schedule | Two tasks before the audit, at the end of `M4.2` (§7.4); `T-504.3` narrowed; `BL-07` and `BL-11` revised |
| 10 | The libc of the stable release | Open: measure a musl build against a glibc build before it is fixed |

**Amended (2026-12-17, `DEC-66`).** At the cut of the first release the owner
reversed items 2 and 3 of the table above: before `1.0.0` every release is
published with the pre-release label and nothing is published under `latest`.
The consideration §6.2 weighed too lightly is that a `latest` which moves
with every alpha hands a user a build nobody reviewed for that user — wrong
for a database whose alpha versions do not open one another's files. Every
documented command names the version; the landing command is the release's
own copy, `…/releases/download/v<version>/install.sh | sh`. The release page
carries a description written for customers (option B of §6.3's question on
notes); the changelog stays the complete record.

### 7.4 Scheduling proposal

Rule 16 places the work at its slot: the end of `M4.2`, before the audit that holds the
installation to §7.2.

- **`T-430.5` — The binaries without a toolchain.** `assets.sh` takes a target; a matrix
  builds a leg per platform and tests each archive on its runner; one `SHA256SUMS`; the
  release's `install.sh` rendered with its version; `README.md` and the Installation page
  lead with the two commands that need no toolchain — the Requirements table per
  platform, *Build from source* after them. Acceptance: A1–A4, A7, A8.
- **`T-430.6` — The published image.** A multi-stage `Dockerfile` — the builder, an
  Alpine runtime, `entrypoint.sh` as it is — built for `linux/amd64` and `linux/arm64`
  from the release's archives; pushed per tag and per push to `main`; mirrored to Docker
  Hub by digest; a Compose file that pulls; the kit's Docker stages run from the published
  image. Acceptance: A5, A6.
- **`T-504.3`** keeps what is left for V1: system packages (`.deb`, `.rpm`, `apk`), a
  Homebrew formula, the platforms of orders 3–5, signatures, the verification of the
  IANA port.
- **`BL-07`** closes with `T-430.6`; **`BL-11`** keeps the packages and gives up the
  image.

## 8. Sources

GitHub:

- *About releases* — <https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases>
- *Linking to releases* — <https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases>
- *Managing releases in a repository* — <https://docs.github.com/en/repositories/releasing-projects-on-github/managing-releases-in-a-repository>
- *REST API: Releases* — <https://docs.github.com/en/rest/releases/releases>
- *Rate limits for the REST API* — <https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api>
- *GitHub-hosted runners reference* — <https://docs.github.com/en/actions/reference/runners/github-hosted-runners>
- *GitHub Changelog, 2025-01-30: arm64 hosted runners for public repositories are now generally available* — <https://github.blog/changelog/2025-01-30-arm64-hosted-runners-for-public-repositories-are-now-generally-available/>
- *Limits* — <https://docs.github.com/en/actions/reference/limits>
- *Remove workflow artifacts* (retention) — <https://docs.github.com/en/actions/how-tos/manage-workflow-runs/remove-workflow-artifacts>
- *About billing for GitHub Actions* — <https://docs.github.com/en/billing/concepts/product-billing/github-actions>
- *About billing for GitHub Packages* — <https://docs.github.com/en/billing/concepts/product-billing/github-packages>
- *GitHub's plans* — <https://docs.github.com/en/get-started/learning-about-github/githubs-plans>
- *Introduction to GitHub Packages* — <https://docs.github.com/en/packages/learn-github-packages/introduction-to-github-packages>
- *Working with the Container registry* — <https://docs.github.com/en/packages/working-with-a-github-packages-registry/working-with-the-container-registry>
- *Connecting a repository to a package* — <https://docs.github.com/en/packages/learn-github-packages/connecting-a-repository-to-a-package>
- *Configuring a package's access control and visibility* — <https://docs.github.com/en/packages/learn-github-packages/configuring-a-packages-access-control-and-visibility>
- *Publishing Docker images* (GitHub's tutorial) — <https://docs.github.com/en/actions/tutorials/publish-packages/publish-docker-images>; *Security hardening* (pinning) — <https://docs.github.com/en/actions/reference/security/secure-use>
- *GitHub Trademark Policy* — <https://docs.github.com/en/site-policy/content-removal-policies/github-trademark-policy>
- *About artifact attestations* — <https://docs.github.com/en/actions/concepts/security/artifact-attestations>

Docker:

- *Usage and pull limits* — <https://docs.docker.com/docker-hub/usage/pulls/> and <https://docs.docker.com/docker-hub/usage/>
- *Pricing* — <https://www.docker.com/pricing/>; *Docker Hub* (its FAQ) — <https://www.docker.com/products/docker-hub/>
- *Create an account* (what a Docker ID may be) — <https://docs.docker.com/accounts/individual/create-account/>; *Set up a Docker organization* (names versus namespaces) — <https://docs.docker.com/accounts/organization/setup/>; *Create an organization* — <https://docs.docker.com/accounts/organization/setup/orgs/>; *Convert an account* — <https://docs.docker.com/accounts/organization/setup/convert-account/>; *Onboard* — <https://docs.docker.com/accounts/organization/setup/onboard/>
- *Docker subscriptions and features* — <https://docs.docker.com/subscription-billing/plans/docker/>
- *Personal access tokens* — <https://docs.docker.com/security/access-tokens/personal-access-tokens/>; *Organization access tokens* — <https://docs.docker.com/security/access-tokens/organization-access-tokens/>; *Core roles* — <https://docs.docker.com/security/roles-and-permissions/core-roles/>
- *Docker Official Images* — <https://docs.docker.com/docker-hub/repos/manage/trusted-content/official-images/>; the program's repository — <https://github.com/docker-library/official-images>
- *Trusted content programs* — <https://docs.docker.com/docker-hub/repos/manage/trusted-content/>
- *docker image tag* (the name of an image) — <https://docs.docker.com/reference/cli/docker/image/tag/>
- *Multi-platform image with GitHub Actions* — <https://docs.docker.com/build/ci/github-actions/multi-platform/>; *Multi-platform builds* — <https://docs.docker.com/build/building/multi-platform/>
- *Base images* — <https://docs.docker.com/build/building/base-images/>; *Distroless* — <https://github.com/GoogleContainerTools/distroless>
- *The `postgres` image* — <https://github.com/docker-library/docs/blob/master/postgres/README.md>

Comparable software:

- PostgreSQL — <https://www.postgresql.org/download/>; <https://www.postgresql.org/download/linux/>; <https://wiki.postgresql.org/wiki/Apt>; <https://apt.postgresql.org/pub/repos/yum/>
- ClickHouse packages — <https://packages.clickhouse.com/>
- HashiCorp Vault, *Install Vault* — <https://developer.hashicorp.com/vault/install>
- SurrealDB, *Docker* — <https://surrealdb.com/docs/running/docker>
- Caddy, *Install* — <https://caddyserver.com/docs/install>
- uv, *Installation* — <https://docs.astral.sh/uv/getting-started/installation/>
- The release asset listings of prometheus/prometheus, etcd-io/etcd, duckdb/duckdb, astral-sh/uv, qdrant/qdrant, meilisearch/meilisearch, nats-io/nats-server, caddyserver/caddy, surrealdb/surrealdb and BurntSushi/ripgrep — `GET https://api.github.com/repos/{owner}/{repo}/releases/latest`, 2026-12-17
- Image sizes — the registries' manifests under `https://registry-1.docker.io/v2/`, 2026-12-17

Rust tooling:

- `cargo-dist`, the book — <https://axodotdev.github.io/cargo-dist/book/>
- release-plz — <https://release-plz.dev/>
- `cross` — <https://github.com/cross-rs/cross>; `cargo-zigbuild` — <https://github.com/rust-cross/cargo-zigbuild>

The repository:

- `install.sh`, `tools/release/assets.sh`, `.github/workflows/ci.yml`, `docker/*`, `README.md`, `docs/getting-started/installation.md`
- `engineering/ARCHITECTURE.md` §10; `engineering/VERSIONING.md` §4–§6 and §9; `engineering/docs-delivery.md`; `engineering/MANIFEST.md` §10 (`DEC-49`, `DEC-59`, `DEC-64`); `engineering/ledgers/BACKLOG.md` (`BL-07`, `BL-11`); `engineering/ledgers/TASKS.md` (`T-430.4`, `T-504.3`)
- The repository's state through `gh` — releases, tags, rulesets, the Actions permissions, the organizations `icelatte` and `icelatte-io` on GitHub — and the registries' answers for `ghcr.io/icelatte-io/icelatte` and for `icelatte` on Docker Hub, 2026-12-17
