# IcelatteDB {{VERSION}} — the logs of the release's test run

Package built {{DATE}}. The test run was made on the tree the release was cut from, commit `{{COMMIT}}`.

This package carries no binary. The product is evaluated the way a customer gets it: installed from the public release, by the documentation alone, or started from the published image. What is here is what the release's own test run left: a log for every test, and, for every process a test started, the command line beside the product's own log and output.

## Get the product, as a customer does

Everything is public:

| What | Where |
|---|---|
| The release, with its archives and their checksums | {{RELEASE_URL}} |
| The image | `icelattedb/icelatte:{{VERSION}}` on Docker Hub, and `ghcr.io/icelatte-io/icelatte:{{VERSION}}` on GitHub |
| The installation page | {{DOCS}}/getting-started/installation.md |
| The quickstart | {{DOCS}}/getting-started/quickstart.md |
| The repository | {{REPO_URL}} |

Linux on x86-64 or ARM64, with `curl` and a shell and nothing else:

```sh
curl -fsSL {{INSTALL_URL}} | sh
export PATH="$HOME/.local/bin:$PATH"   # only when the script says that directory is not on the PATH
icelatte --version
```

Or with Docker, and nothing built:

```sh
docker run -d --name icelatte -e ICELATTE_INIT_PASSWORD=change-me \
  -v icelatte-data:/var/lib/icelatte -v icelatte-config:/etc/icelatte \
  icelattedb/icelatte:{{VERSION}}
docker exec -e ICELATTE_PASSWORD=change-me \
  -e ICELATTE_URL="icelatte://admin@/demo?host=/run/icelatte/icelatte.sock" \
  icelatte icelatte-cli status
```

From there the documentation is the guide. The quickstart walks through a first schema, data, an action and a read, with every command explained. The installation page covers the service, the three layouts a Host lives in, and upgrading. The release page carries the notes of this version.

## What this package holds

| Path | What it is |
|---|---|
| `README.md` | This guide |
| `tests/SUMMARY.md` | The table of the test sets: what each covers, how many tests, how many passed |
| `tests/<set>/SUMMARY.md` | One set: every test with its result and its time |
| `tests/<set>/tests/` | A log per test: what the test printed, and how it ended |
| `tests/<set>/evidence/<test>/test.jsonl` | For every process the test started: the exact command line, when it started and ended, and its exit status |
| `tests/<set>/evidence/<test>/app/` | For every such process: what the product wrote to its error stream and to its output; a session — a launch whose command line names `shell` or `script` — keeps its whole output, the transcript |
| `SHA256SUMS` | The digest of every file: `sha256sum -c SHA256SUMS` before use |

{{TESTS}} tests across {{SETS}} sets, and all of them passed. Between them they started {{LAUNCHES}} processes of the release's binaries, and each has its command line beside its own log and output. Every launch is paired, no log holds a value shaped like a secret, and every session keeps its transcript: the builder of this package refuses one where any of the three fails.

## How the logs were made

Every test ran alone, in its own process, against the release build. A test that starts a product binary starts it through a recorder, which keeps the command line and the time window of the launch, and what the binary wrote, beside the test's own log. The four gates of the project ran whole before the tests: the formatting check, the linter with warnings refused, the whole suite, and the tests of the documentation. Their logs are not in this package; the release's own run on GitHub shows them, at the commit above.

## What to check first

1. `sha256sum -c SHA256SUMS` in this directory: every file is as it was made.
2. `tests/SUMMARY.md`: every set, and its counts.
3. Install by the command above, on a machine with nothing of this repository. `icelatte --version` names {{VERSION}}.
4. Take any line of a `test.jsonl`: the command line is one a customer can run with the installed binaries, and the files beside it are what the release answered when it ran.
5. Follow the quickstart with the installed tool, and compare what it answers with the transcripts of the sets `icelatte-cli--acceptance` and `icelatte-cli--client_server_e2e`.
