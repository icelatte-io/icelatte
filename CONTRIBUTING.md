# Contributing to IcelatteDB

Thank you for considering a contribution. This page is the entry point: what can be contributed, how the repository is built and tested, and how a change is proposed and reviewed. Project governance, decision authority, and commit access rules live in [GOVERNANCE.md](GOVERNANCE.md); the engineering documentation behind the process is indexed in [DEVELOPMENT.md](DEVELOPMENT.md).

## What can be contributed

- **Bug reports and documentation errors** — opened through GitHub Issues using the structured issue forms. A defect report states what was run, what was expected, and what happened, with the version (`icelatte --version`) and the platform.
- **Feature ideas and design proposals** — opened in GitHub Discussions (*Ideas* category) before an issue or pull request is submitted. The maintainer records each proposal as accepted (promoted to an issue and milestone), parked, or declined.
- **Documentation** — every page under [`docs/`](docs/README.md) is in this repository and changes like code: a correction is a pull request. A page that does not match the behavior of the version it ships with is a defect.
- **Code** — a fix, a test, a performance improvement, or an accepted milestone issue. Unscheduled feature pull requests are not merged: IcelatteDB is developed against a written contract, and a change in what the database does starts with an accepted proposal and a contract amendment first.

The [non-goals](README.md#status) are settled: SQL, a query planner, a JSON type, a document store, a state-write API, arbitrary user code inside the database and multi-master distribution are not being built, and a pull request adding one will be declined.

## Prerequisites

| | |
|---|---|
| Platform | Linux on x86-64 |
| Toolchain | Rust, stable channel — `rust-toolchain.toml` names the channel and its components (`rustfmt`, `clippy`) |
| Also needed | A C compiler (the TLS library's primitives); `python3` for the documentation gate, the evidence tools and the release bundle |

## Build and test

```sh
cargo build --release -p icelatte -p icelatte-cli     # the server and the client
cargo fmt --all -- --check                              # formatting
cargo clippy --workspace --all-targets -- -D warnings   # lints: a warning fails
cargo test --workspace                                  # the whole suite — several minutes
```

Continuous integration runs exactly these four on every push and pull request, then the documentation gate and the examples:

```sh
python3 tools/docs/docs.py check                        # README.md and docs/: vocabulary, front matter, manifest, links, embedded examples
examples/run.sh                                         # the quickstart and the tutorials against the built binaries
sh install.sh --prefix "$RUNNER_TEMP/icelatte"        # the bootstrap from the checkout, after the release build
```

## Tests

A test is a real functional test: it asserts data, state, an error outcome or replay identity. "The process exited 0" is not a passing test. A fix arrives with a test that fails without it; a new behavior arrives with the tests its issue asked for.

The documentation is tested the same way:

- The tutorials embed their files from `examples/`, and `examples/run.sh` runs those files against a real Host and checks the answers the pages show. After changing an example: `python3 tools/docs/docs.py embed` rewrites the embedded blocks.
- The reference pages *Configuration keys*, *Error codes* and *Metrics* are generated from the code. A change to a configuration key, a profile, an error code or a metric regenerates them:

  ```sh
  ICELATTE_BLESS_REFERENCE=1 cargo test -p icelatte --test config_reference
  ICELATTE_BLESS_REFERENCE=1 cargo test -p icelatte-tx --test reference_pages
  ```

  Without the variable the same tests compare the committed pages with what the code prints, and fail on a difference.

## How a change is proposed and reviewed

1. **Discussion and issue first** for anything larger than a small fix: open-ended ideas start in GitHub Discussions (*Ideas*); accepted work and bug reports live in GitHub Issues with acceptance criteria before code is written.
2. **A fork, a branch, and a pull request** against `main`, citing the issue and filling out the pull request template. History on `main` is linear.
3. **CI and review** by the maintainer (`.github/CODEOWNERS`): the `fmt`, `clippy-test`, and `docs` checks must pass on an up-to-date branch, the contract is checked (a behavior change cites where the contract says so), the tests are read, and the change is verified. A change in what the database does — the model, the wire protocol, the storage format — is recorded as a decision entry in the owning specification before or with the pull request.
4. **Merge** once the checks are green, conversations are resolved, and the maintainer has approved. See [GOVERNANCE.md](GOVERNANCE.md) for commit access and revocation rules.

## AI-assisted contributions

AI-assisted contributions are allowed only when the contributor understands every changed line, has personally built and functionally tested the change, takes full accountability for correctness and licensing, and discloses AI assistance in the pull request description. Unreviewed or unverified generated pull requests may be closed without review. See [GOVERNANCE.md](GOVERNANCE.md).

## What every change carries

- `cargo fmt`, `cargo clippy` and `cargo test --workspace` green.
- A test that failed before the change, for a fix.
- A line under *Unreleased* in [CHANGELOG.md](CHANGELOG.md) for anything a user can see: a command, a flag, a key, a message, a format.
- The documentation page that describes the behavior, updated with it.
- Commit messages in concise imperative English, naming the task when there is one — `T-421: hot reload secrets.toml`.

## Code conventions

- No `unwrap()` or `expect()` outside tests: an error is a value of the module's own error type, propagated or mapped with context — never swallowed and never defaulted silently.
- No hardcoded tunable: a number a deployment may want to change is a configuration key.
- Comments state why, in formal English, without internal identifiers in anything a user reads — help text, messages, generated files.
- Documentation is written in formal, timeless prose, in English, without first- or second-person pronouns; the documentation gate enforces it.

## Asking for help

Questions about using IcelatteDB, building it, or contributing belong in GitHub Discussions (*Q&A* category). Report security vulnerabilities privately; see [SECURITY.md](SECURITY.md).
