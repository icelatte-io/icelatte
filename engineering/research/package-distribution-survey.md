# Package Distribution — Research Survey

> **Status:** Research report (surveyed 2026-12-18). Formalized from working material
> that is not part of the repository. It answers the owner's question of 2026-12-18:
> through which public installation sources IcelatteDB should be published — apt,
> Homebrew, npm and the others — and in what order. It extends
> [`distribution-survey.md`](distribution-survey.md) (binaries and images,
> `DEC-65`); the scheduling is the owner's, and nothing here is scheduled by
> this report.
>
> **Provenance and verification.** The survey was produced with the assistance of
> an AI research tool and is submitted for the maintainers' review. Every quoted
> statement was read from the publisher's own documentation on the day of the
> survey and is cited in §7. A channel described without a quotation was not read
> today and is marked so; its description is what the channel is known to be, to
> be verified on the day a task for it is written.

## 1. The question

IcelatteDB is installed today by one script (`install.sh`, from a GitHub release)
and by its image. The owner asks that it be published also through the public
installation sources a user looks in first — apt on Debian and Ubuntu, Homebrew
on macOS, npm for JavaScript, and the others of their kind — and that the work be
scheduled after the next `0.x` version, in the stretch after the third audit and
around the first SDK.

## 2. What exists, and what is already planned

| Channel | State |
|---|---|
| GitHub Releases with `install.sh` | Done (`DEC-65`): one archive per platform, static |
| Docker Hub and GHCR | Done (`T-430.6`) |
| System packages (`.deb`, `.rpm`, `apk`) | Not built; `BL-11` (v1.x), `T-504.3` (V1: the packages) |
| Homebrew | Not published; `BL-11` names a formula and `cargo binstall` (v1.x) |
| Maven Central | The Kotlin SDK is `T-431` (`M4.3`); its publication is that task's |
| npm | The Node.js SDK is `T-438` (`M4.3`); its publication is that task's |
| PyPI | The Python SDK is `T-437` (`M4.3`); its publication is that task's |
| crates.io | The Rust SDK is `T-436`; the policy is publication from `1.0.0` (`engineering/VERSIONING.md` §8 #3) |

GitHub Packages, which hosts the image, is no help for the rest: it offers
registries for npm, RubyGems, Maven, Gradle, Docker and NuGet and for OCI images,
and none for apt, yum, Homebrew or a binary archive (`distribution-survey.md` §4.1).

## 3. Findings

### 3.1 Who may publish where, and what it costs

| Channel | What it gives a user | Who may publish, and what it takes | Cost |
|---|---|---|---|
| **An apt repository of one's own** | `apt install icelatte`, upgrades with the system | A signed repository: packages built (`.deb`), an index, a GPG key, and a host for static files. A flat repository fits any static host; packagecloud hosts one with Debian, RPM and the other formats | packagecloud's free plan: 2 GB of storage and 10 GB of bandwidth a month (read today); a static host of one's own: the price of that host |
| **A PPA on Launchpad** | The same, on Ubuntu only | A Launchpad account and a signed code-of-conduct; packages are built by Launchpad from source | Free (not read today) |
| **Homebrew, in `homebrew-core`** | `brew install icelatte` | Only software with a stable release: "Software without a stable release is difficult to reproduce, bottle and support and is not eligible for homebrew/core." Homebrew builds each formula itself and distributes the result as a bottle | Free |
| **A Homebrew tap of one's own** | `brew install <owner>/tap/icelatte` | Anyone: "Taps are external sources of Homebrew formulae, casks and/or external commands. They can be created by anyone". A formula may install the release's static binary or build from source | Free |
| **The AUR** | `yay -S icelatte` on Arch | A `PKGBUILD` in the Arch User Repository; any user may submit one; the AUR is unsupported by Arch and a package is as trusted as its maintainer | Free |
| **Snap, Flathub** | `snap install`, a Flatpak | Snap runs under confinement that a server with the layout of `DEC-49` would need permissions for; Flathub is for desktop applications. Neither was read today | Free |
| **winget, Scoop, Chocolatey** | `winget install icelatte` on Windows | winget takes a pull request with a manifest to a community repository (`microsoft/winget-pkgs`); Scoop takes a bucket of one's own; Chocolatey takes a community package. The product does not run on Windows yet | Free |
| **Maven Central** | A dependency of a Gradle or Maven build | A namespace, verified once — by a DNS record of the domain, when the namespace is the domain's (the domain `icelatte.io` is the owner's). Not read today | Free |
| **npm** | `npm install @icelatte/sdk` for the Node.js SDK | An npm account and a package name. npm also carries binaries: a package may depend "on a separate optional package for each platform-specific binary executable" (esbuild's installer), and a `bin` field links a command when the package is installed globally | Free |
| **PyPI** | `pip install icelatte` for the Python SDK | An account and a name; two-factor authentication to publish | Free |
| **cargo-binstall** | `cargo binstall icelatte-cli` for a Rust developer | "a low-complexity mechanism for installing Rust binaries" by their names in a repository's releases; it reads the crates.io metadata, and falls back to a repository | Free |

### 3.2 The patterns that recur

1. **The developer registries come with the SDKs.** A Kotlin SDK nobody can
   `implementation(…)` is not an SDK. Each SDK task in `M4.3` ends in a
   publication to the registry its language reads first.
2. **The system packages come when a version can be called stable.** `homebrew-core`
   says so in as many words; a distribution's own archive asks for a track of
   releases; an `apt` repository of one's own can start earlier, because it is the
   publisher's.
3. **A tap and an AUR package are the early forms.** Both can be created by one
   person, both hand the release's own binary to the user, and both are the
   user's own trust in the publisher.
4. **One build, every channel.** The archive a channel delivers should be the
   release's own binary, by digest — a package is a wrapper around it, never a
   second build (as the image is the release's binaries: `DEC-65`).

## 4. Where there is a real choice

| The choice | Options | Consequence |
|---|---|---|
| **The host of an apt repository** | (a) A static host of one's own (a flat repository) (b) packagecloud (c) a PPA | (a) is the cheapest and needs a signing key kept well; (b) is the fastest to start and is a second account with a free quota; (c) is Ubuntu only and builds from source — a second build |
| **What a Homebrew formula installs** | (a) The release's static binary (b) A build from source | (a) is the release's own binary; (b) is what `homebrew-core` will want at `1.0.0`, for bottles |
| **npm for the tool** | (a) The Node.js SDK alone (b) The SDK and `icelatte-cli`, by the esbuild route | (b) gives `npm i -g icelatte-cli` to a JavaScript developer; a server through npm is unusual, and the SDK's task decides |
| **When** | (a) With the SDKs (b) After the next `0.x` and the first SDK, as the owner proposes (c) At `1.0.0` | The registries of the SDKs: (a). The apt repository, the tap, `cargo-binstall`: (b). `homebrew-core`, a distribution's archive, Snap: (c) |

## 5. Recommendation

Three phases, each at its moment:

1. **With the SDKs (`M4.3`).** Each SDK task ends in its registry: Maven Central
   (the namespace verified at the start of `T-431`, since the domain is the
   owner's), npm (`T-438`), PyPI (`T-437`). The Rust SDK stays a git dependency
   until `1.0.0`, as the policy says. One decision inside this phase: whether npm
   also carries the tool.
2. **After the next `0.x` and the first SDK — the owner's slot.** An apt
   repository of one's own with `.deb` packages built from the release's
   archives; a Homebrew tap whose formula installs the static binary;
   `cargo-binstall` metadata, so that a Rust developer has one command; and, if
   a maintainer wants it, an AUR package. The `.rpm` joins when a user asks for
   Fedora or RHEL.
3. **At `1.0.0`.** A formula in `homebrew-core`; a package in a distribution's
   own archive; Snap if the confinement can be lived with; the Windows channels
   when the product runs on Windows.

Every phase keeps the one rule of the image: a channel delivers the release's
binary by digest, and the documentation says which channels a version is in.

## 6. Decisions for the owner

| # | Decision | Recommended |
|---|---|---|
| 1 | The moment of the first packages | After the next `0.x` and the first SDK, as proposed; the registries of the SDKs with the SDKs |
| 2 | The host of the apt repository | A static host of one's own with a flat repository, or packagecloud's free plan to start — the choice of a second account against a signing key |
| 3 | npm and the tool | Decided in `T-438`: the SDK alone, or the SDK and the tool by the esbuild route |
| 4 | Homebrew before `1.0.0` | A tap of one's own, the formula installing the static binary |
| 5 | `BL-11` | Split: what moves to phase 2 leaves the v1.x list |

## 7. Sources

- Homebrew, *Acceptable Formulae* — <https://docs.brew.sh/Acceptable-Formulae>
- Homebrew, *How to Create and Maintain a Tap* — <https://docs.brew.sh/How-to-Create-and-Maintain-a-Tap>
- npm, *package.json* (`bin`, `optionalDependencies`) — <https://docs.npmjs.com/cli/v11/configuring-npm/package-json>
- esbuild, *Getting started* (a binary for each platform as an optional package) — <https://esbuild.github.io/getting-started/>
- packagecloud, *Pricing* — <https://packagecloud.io/pricing>
- Arch Wiki, *Arch User Repository* — <https://wiki.archlinux.org/title/Arch_User_Repository>
- `microsoft/winget-pkgs` — <https://github.com/microsoft/winget-pkgs>
- `cargo-bins/cargo-binstall` — <https://github.com/cargo-bins/cargo-binstall>
- The Debian Reference, chapter 2 (repositories) — <https://www.debian.org/doc/manuals/debian-reference/ch02.en.html>
- The registry of GitHub Packages (what it has no registry for) — `distribution-survey.md` §4.1

Not read today: Launchpad's PPA documentation, Sonatype's Central Portal, snapcraft's pages on confinement, the Open Build Service. Their rows say so.
