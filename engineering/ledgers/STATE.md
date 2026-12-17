# STATE — Current Session Handoff (Volatile)

> Updated: 2026-12-17 · Concise volatile handoff state only (durable rules live in `AGENTS.md`,
> task history in `engineering/ledgers/TASKS.md` and `CHANGELOG.md`, resolved questions and
> defects in `engineering/archive/DECISION-AND-DEFECT-REGISTER.md`).

## Current Position

- **Completed milestone:** `M4.1` (client/server core, `icelatte-client`, `icelatte init`,
  network + embedded `icelatte-cli`, streaming `script -`, interactive `shell`, Docker
  server + client Compose stack, release test evidence report
  `.reports/005-2026-12-11-release-full-00a6ddf`, second external audit kit
  `~/dev/isolated/icelatte-reports/004-2026-12-12-second-audit-kit`).
- **In review — `T-420`, repository presentation and documentation delivery (2026-12-13):**
  the customer's `README.md`; `CONTRIBUTING.md`, `DEVELOPMENT.md`, `SECURITY.md`,
  `CODE_OF_CONDUCT.md`; `docs/` as the published documentation (22 pages, a manifest,
  three generated reference pages — ED-83 closed); `engineering/` as the never-published
  tree; the documentation gate `tools/docs/docs.py`, the release bundle, the site's
  reference sync `tools/docs/sync.py`, the delivery contract
  `engineering/docs-delivery.md`; `docker/up.sh`, `examples/run.sh`; the CI `docs` job and
  the tag job's bundle. Pushed to `origin/main` (`cdb4afd`..`6824041`, CI green).
- **Completed — repository governance and GitHub hardening (2026-12-13):**
  added `GOVERNANCE.md`, `.github/CODEOWNERS`, `.github/PULL_REQUEST_TEMPLATE.md`, and
  structured issue forms under `.github/ISSUE_TEMPLATE/`; updated `CONTRIBUTING.md` and
  `DEVELOPMENT.md` (`7aa3ee4`, pushed to `origin/main`). Configured on
  `icelatte-io/icelatte`: org 2FA (secure methods only), three active rulesets
  (`main history`, `main contributions`, `release tags` on `v*`), release immutability,
  Actions fork approval and allow-list, linear merge settings, interaction and PR limits,
  Discussions, 17 triage/severity labels, milestone `v0.1.0-alpha.2`, public Roadmap
  project, description, website (`https://icelatte.io`), and 9 topics.
- **Completed — second-audit triage, formal decisions (`DEC-57`..`DEC-59`), and V1/post-V1 scheduling (2026-12-13):**
  approved `DEC-57` (`SQ-85`, demand-driven `ADVANCE_TIME`), `DEC-58` (`SQ-86`, derived
  `HISTORY` + `HistoryIndex` seam + pre-decode filtering + `advance-time` guard reporting),
  and `DEC-59` (IANA User Port registration for `icelatte` / `24042/tcp`; runbook written in
  `engineering/IANA-PORT-REGISTRATION.md`). Scheduled Before-V1 additions in `M4.2`
  (`T-427` shell UX + shared TTY renderer, `T-428` verbose planner + `--explain` + Advisor,
  `T-429` Stage 1 declarative schema compiler, `T-430` systemd host service + `install.sh`
  bootstrap + default port alignment) and `M5` (`T-500.1` 1M+ adaptive history index research,
  `T-504.3` V1 release packaging pipeline closing `BL-07`). Deferred to v1.x (`BL-08`–`BL-12`):
  standalone TUI shell, Stage 2 kernel spec ledger, core DB-managed node aliases (external
  atomic `alias <-> NodeId` map), native OS/crates/Alpine packaging, and client default port.
- **In review — `T-421`, hot reload of the auth files (2026-12-13, `DEC-60`):** pushed to
  `origin/main` (`13d759d`; IANA guide refined in `ffee63d`).
- **In review — `T-422`, refuse missing `secrets.toml` and uniform `AUTH_FAILED` hint
  (2026-12-14, `DEC-61`):** pushed to `origin/main` (`1aed986`).
- **In review — `T-423`, timer/lag docs, engine-only actor hint, CLI deadline/lag e2e,
  and `init --user` data-dir guidance (2026-12-14, ED-101, S10):** pushed to `origin/main`
  (`71e70f1`).
- **In review — `T-424`, demand-driven journal clock (`DEC-57`) + `init` bundle hint
  (2026-12-14, ED-102, S6, S8):** idle Host commits 0 LSNs/s under both `dev` (10 ms) and
  `server` (1 ms); `ADVANCE_TIME` commits only on due wheel timers, lazily before
  time-sensitive writes/`TXN_BEGIN`, or explicit operator `ADVANCE_TIME` (with immediate
  clock re-anchoring); `init` prints `starter schemas: … schema bundle list`. 10 of 10
  mutants killed.
- **In review — `T-425`, derived motions in `HISTORY`, the `HistoryIndex` seam,
  pre-decode scan filtering, `advance-time` guard reporting (2026-12-14, `DEC-58`,
  ED-103):** a derived ledger under each unit's COMMIT LSN, a read-only prefix
  replay after a checkpoint, `journal::scan` (skip before allocation, stop at the
  range's end), a 64-answer strictly consistent cache, `fired` holding guard
  firings. 10 of 10 mutants killed; `live == checkpoint + reopen` byte-identical.
  The ledger's growth at 1M+ nodes is `T-500.1`'s (SQ-89) input.
- **In review — `T-426`, session transcripts kept whole, the Docker transcript
  in the kit, and two databases under two writers (2026-12-14, audit test gaps
  #1, #7, #8):** `evidence::Spawned::settle_both` records both pipes of a
  drained launch and reads them back; `icelatte_tests::piped::Session` is the
  harness (`shell`, `script_stream`, `client_server_e2e`), checking at the end
  that the transcript is the lines handed over and, in a report run, that the
  kept files are the bytes handed over; a `script`/`shell` launch without kept
  answers is UNPAIRED in a report and refuses a kit; `audit-kit.py
  --verify-docker` keeps `docker/verify-docker.out` (the nine stages, then the
  server container's own log) under `SHA256SUMS`;
  `two_databases_take_concurrent_writers_over_one_running_server` (two open
  transactions, forty writes from each writer at once, node ids, state,
  journals and watches apart, the same snapshot after a stop and a restart).
  31 of 31 mutants killed. Release report
  `.reports/006-2026-12-14-release-full-b348105`: 970/970, 959 pairs, 0 unpaired,
  0 secret hits, sessions with their transcript 44 of 44.
- **In review — `T-427`, the shell on a terminal (2026-12-15, S11, S9, the
  shell proposal):** `cli/src/lineedit.rs` — raw mode, a key decoder, line
  editing (arrows, Home/End, Backspace/Delete, Ctrl-A/E/W/U/K/L/C/D), a
  history kept across sessions in `$XDG_STATE_HOME/icelatte/shell_history`,
  Tab completion, a backslash-continued line, `ExternalPrinter` printing a
  pushed watch above the line; `cli/src/shell.rs` — the prompt's `(txn)` and
  `(aborted)`, `.timing`, `.headers`, `.theme`; `cli/src/output.rs` —
  `Theme`, a table's bold names over a rule on a terminal, the global
  `--no-color`; pipes, scripts and JSON unchanged. `icelatte_tests::pty` is
  the test's terminal. 40 of 40 mutants killed; 997 workspace tests green.
- **In review — `T-428`, the schema plan worded, `--explain` and the Schema
  Advisor (2026-12-15, S12):** `icelatte_schema::advisor` (seven `ADV-*`
  ids, a lint and never a gate) and `icelatte_cli::planner` (one narration
  per op: what it uses and where, the way out of every refusal, the net
  effect); `schema plan` is verbose on a terminal, the compact table through
  a pipe, `--explain` and `--format json` from the same narrations;
  `schema advise`. 30 of 30 mutants killed; 1017 workspace tests green.
- **In review — `T-429`, a schema kept as a declaration (2026-12-15,
  `DEC-62`, SQ-88 decided by the owner):** `icelatte_schema::reconcile` — a
  spec is the schema file's grammar read as desired state; semantic equality
  on the declared fields, an unnamed field keeps the catalog's value,
  omission removes nothing; absent created, different altered where an op
  alters, an edit no op makes refuses the whole spec and names the way out;
  `schema reconcile <spec> [--apply]`, `in sync` with 0 ops and the epoch
  unchanged. 31 of 31 mutants killed; 1037 workspace tests green. The
  follow-ups are `BL-13` (post-V1 Schema project).
- **In review — `T-430`, the Host as a systemd service and the bootstrap
  (2026-12-15, DEC-49 D7, DEC-59 — the last task of `M4.2`):**
  `crates/icelatte/src/service.rs` — `icelatte service
  install|status|print-connection|uninstall` with exactly one of `--user` /
  `--system`; every refusal before anything is written; `--dry-run` prints
  every step, the report and the unit; the unit hardened and carrying the
  layout as resolved (`ICELATTE_CONFIG`, `ReadWritePaths` — no `%h`, no
  user `RuntimeDirectory`); the system roots prepared by the administrator's
  own documented commands; `uninstall` keeps the configuration and the data.
  `install.sh` (POSIX `sh`): a checkout or a checksum-verified archive onto
  the `PATH`, `--service` handing over to the installed server. The real flow
  is tested under the invoking user's own manager and skips, saying why, on
  CI and in the mutation copy. 92 mutants: 91 killed, 1 caught by timeout,
  0 survived (run 2); 1061 workspace tests green. **Follow-up the same day,
  the owner's decisions:** `DEC-63` — the system unit carries no
  `ConfigurationDirectory=` (the running Host never writes `/etc/icelatte`);
  two defects of older tests found through CI's failing runs are fixed
  (`ED-116`, `ED-117`). The port stays unset until
  the IANA assignment
  (`DEC-59`; the application is the owner's). Open: `SQ-90`
  (`ConfigurationDirectory=` in the system unit).
- **In review — `T-430.5`, the binaries without a toolchain (2026-12-17,
  `DEC-65`):** the copy a release carries installs that release with nothing
  named; a release has an archive for x86-64 and for ARM64, each checked
  where it was built; one `SHA256SUMS`; the README and the Installation page
  lead with the command that needs no toolchain. 1071 workspace tests green;
  30 of 30 mutants; rehearsed on the runner (#216 caught the target-triple
  check, #218 and #220 green); `ED-124` found by hand on the real archive and
  closed. **Next: `T-430.6`, the published image.**
- **Aligned execution sequence (AGENTS rule 16):**
   `M0–M3 (complete, in review) → M4.1 (complete) → M4.2 (T-420..T-430, T-430.1..T-430.4 complete, in review; T-430.5, T-430.6 scheduled by `DEC-65`) → M4.3 (T-431..T-439, SDKs & gateways — not started; waits for the owner) → M5 (T-500, T-500.1, T-501..T-504.3, T-505, hardening & V1.0.0 Supervisor gate) → M6 (T-601..T-606, sharding, post-V1)`.

## Immediate Next Actions

1. **Ready for the third audit session** (the owner opens it). Done
   2026-12-16, in order: `T-430.1` (the reference sync and the link gate;
   22 of 22 mutants), `T-430.2` (the bundle's contract with the site, the
   convention of change notices, the amendment of `docs-delivery.md`; 29
   killed, one equivalent documented), `T-430.3` (the pages: six fence tags,
   22 blocks split, nine features tracked, `concepts/architecture.md`, the
   gate of assets; 16 of 16), `T-430.4` (the release's assets by
   `tools/release/assets.sh`, rehearsed twice on the runner: run #210 caught
   the checksums naming `dist/<file>`, fixed; run #212 green, its artifacts
    downloaded and tested — `sha256sum -c` OK, the bundle verified, installed,
    statically linked, a Host served from them). Workspace: 1066+ tests
    green, CI green on `9933784`. **Waiting on the site, by agreement:** the diagrams
    are the site's to make and to send (`DEC-64`; their content specifications are
    `02b-diagram-specifications.md`), committed under `docs/assets/` when they arrive;
    and `03-comparison-ground.md`, which grounds `concepts/when-to-use.md` — that page
    waits for it and nothing else does. **Then, on the auditor's approval:** cut
    `v0.1.0-alpha.2` (`icelatte release --cut [--push]`; the tag's job
    attaches the bundle, the binaries and `install.sh` as a draft; the owner
    publishes it), then `M4.3` (`T-431`, the first SDK).
2. **`T-430.6`, then the cut — `DEC-65`:** `T-430.5` is in review; `T-430.6`
   (the published image: Alpine base, GHCR the source of truth, Docker Hub the
   mirror, a Compose file that pulls, the pages) comes next (rule 10's re-read
   first: `INSTALLATION.md` §5.5, `DEC-49`, `DEC-59`, the survey's §6.5–§6.6);
   it finishes with its tests, its mutant count, a changelog line and a
   commit; then the owner cuts `v0.1.0-alpha.2` before the third audit, and
   makes the GHCR package public after its first push. The third-party
   actions of the image job are pinned to commits: `docker/setup-buildx-action`
   `f87e5991a6d7451dcb8d9637bfbc97413f497069` (v4),
   `docker/login-action` `8aa5831fb8d48d8f76594c7ddde61ae58019f550` (v4),
   `docker/metadata-action` `dc802804100637a589fabce1cb79ff13a1411302` (v6),
   `docker/build-push-action` `10e90e3645eae34f1e60eeb005ba3a3d33f178e8` (v7);
   crane `v0.22.1` with its `checksums.txt`; Alpine `3.25`. What the
   prerequisites were (done): the Docker
   ID `icelatte` — a login of its own with a mailbox the company keeps, never
   the personal account's namespace; a Docker ID takes letters and numbers
   only, so `icelatte-io` is not one, and an organization's namespace on
   Docker Hub is a Team subscription ($15 per user per month, two users at
   least). GHCR needs nothing registered: `ghcr.io/icelatte-io/icelatte`; the
   GitHub organization `icelatte` (displayed `IcelatteDB`) is a third
   party's — the owner confirmed it on 2026-12-17: not theirs, no members
   shown — and nothing is to be done about it (GitHub: names are first come,
   first served and are not reserved). Then: the Actions allow-list (it is
   `selected`: GitHub's own actions and `dtolnay/rust-toolchain@*`,
   `Swatinem/rust-cache@*`; the image job's `docker/*` actions must be
   admitted and pinned to a commit) and that Docker ID's access token as a
   secret for the mirror. GHCR's first push makes a private package; the
   owner makes it public once, and cannot undo that.
3. **IANA User Port application — remind the owner in every report** (the
   owner's direction: track it; submitted once the public sites are ready).
   `icelatte` / `24042/tcp` per `DEC-59`; the filled copy is gitignored in
   `.local-research/iana/application-2026-12-14.md`; until the port is
   assigned, no port is defaulted.
4. **This machine hosts no production instance** (the owner, 2026-12-15):
   every IcelatteDB layout on it is a test's and may be cleaned freely.
5. **What the owner owes the site, later:** a webhook on the repository once
   the site's receiver is deployed, and the publishing of each release after
   its draft is reviewed.
6. **The mailbox of the service accounts** (the Docker ID's; the owner's
   choice, 2026-12-17): `icelatte.io` is delegated to REG.RU's nameservers
   and carries no MX, no SPF and no DMARC — mail to the domain is not
   delivered. `icelatte.io` is not the owner's (Apple's nameservers). The free
   routes read from the providers' pages: Cloudflare Email Service (forwarding;
   needs the zone on Cloudflare), Zoho Mail's free plan (one domain, five
   users, webmail only), Improvmx (forwarding). Role addresses — `docker@`,
   `admin@`, `security@` — not a person's. The owner's direction: Zoho first,
   and in parallel the price of Google. Read 2026-12-17: Google Workspace's
   pricing page shows no price for its three paid plans from this network
   (only *Enterprise — contact sales*); a rendered capture of 2026-11-18
   (US) shows Starter at $7 per user per month on the annual commitment
   (Standard $14, Plus $22; a 14-day trial at no cost). Zoho's free sign-up:
   `mail.zoho.com/signup?type=org&plan=free`; it asks for a mobile number
   that receives a text, and "the free plan may not be available in certain
   regions". One provider holds the domain's MX records at a time. **Done
   2026-12-17:** the owner bought REG.RU's mail hosting and made
   `docker@icelatte.io`; public DNS read the same day: MX `mxs1.reg.ru`
   (5), `mxs2.reg.ru` (10); SPF, DKIM (`dkim._domainkey`) and DMARC
   (`p=none`) present; the site's A records unchanged. Google Workspace
   cannot be bought from this network: its sign-up answers 404 (the owner
   saw it); Zoho's page showed the owner sign-in only. **The Docker ID
   `icelatte` exists** (2026-12-17 11:58 UTC; no repository yet). The
   repository's Actions allow-list was widened by this session the same
   day, read back as: GitHub's own actions;
   `dtolnay/rust-toolchain@*`, `Swatinem/rust-cache@*`,
   `docker/setup-buildx-action@*`, `docker/login-action@*`,
   `docker/metadata-action@*`, `docker/build-push-action@*` (the two
   Docker patterns will be pinned to commits in the workflow of `T-430.6`).
   The public repository `icelattedb/icelatte` exists (2026-12-17, public,
   with its description); two-factor authentication on the Docker ID is
   on; the repository secrets `DOCKERHUB_USERNAME` and `DOCKERHUB_TOKEN`
   exist (12:13 UTC, values never read here). The token never expires (the
   owner's choice, 2026-12-17): nothing to renew; it is revoked in Docker
   Hub the day it is suspected or no longer used, and replaced in the one
   secret. The
   registry prerequisites of `SQ-91` are closed; nothing is pushed yet.

## Session Notes (2026-12-13 → 2026-12-17)

- **2026-12-17, a power break, and the resume:** nothing tracked was lost — tree
  clean, `main` == `origin/main` at `0537a3c`, CI #213 green, no Host or unit left
  running. `/tmp/opencode` was wiped: the mutation copy, the CI repro scripts and
  the scratch reports of `T-426`/`T-427` are gone and are rebuilt by their own
  tools (`mutsync.sh` first). `.reports/` and the mailbox are intact. The local
  `target/` was not re-verified after the cut.

- **Working agreement with the owner:** commit each finished task with its task id,
   push to `origin/main` (admin bypass of the PR ruleset is intended for this flow),
   report in short plain lines (the terminal drops long bold lines), then continue
   in sequence unless told to stop. Decisions were taken point by point on the
   auditor's nine items and are recorded as `DEC-57`..`DEC-61` and `BL-08`..`BL-12`.
- **Product direction from the owner, binding on `T-427`..`T-430`:** the shell and
  the CLI must behave as a colleague, not as an adversary — every refusal says what
  is wrong and the way out (the `NotInvokable` hint of `T-423` is the model). The
  shell is for real users, not for tests: TTY output may change freely; piped,
  `NO_COLOR` and `--format json` output stays byte-stable. No shell-local aliases.
- **Mutation runs** (`tools/mutation/mutate2.py`, isolated copy under
  `/tmp/opencode/mutcopy`, target `/tmp/opencode/mut-target`): `mutsync.sh`, then the
  baseline of the mutant's own test in the copy, then the detached run and
  `wait_on.sh`. A surviving mutant has so far always meant a weak test, never an
  equivalent mutant — strengthen the test, do not retire the mutant. Two ways a
  mutant lies, both met on `T-426`: a test that execs another package's binary
  runs the stale one unless the command builds it (`sh -c "cargo build -p … &&
  cargo test …"`), and a harness made to wait forever is a TIMEOUT — give it a
  bound (`piped::Session` waits five seconds after a kill). Both are in
  `tools/mutation/README.md`. `--check` reads the copy: `mutsync.sh` first.
  **`T-430` met the first equivalent mutant** (`S32`, a whitespace clause an
  adjacent range check already covers): a survivor is read before a test is
  written for it — apply it by hand (backup, apply, run, restore, `cmp`) and
  keep it only when it changes nothing. The copy is under `/tmp`, so a test
  whose tree must not be under `/tmp` skips there by design: every mutant is
  killed by a manager-less test (`wait_for_ready_within`, `system_roots_commands`
  and the wrappers are unit-tested for that reason).
- **A rule learned the hard way (`T-430`):** never run `icelatte serve` or
  `icelatte service install` from the shell without a scratch `HOME` and the
  scratch `XDG_*` bases — this machine hosts a real Host, so neither asks for
  a password and both start it. Twice now (`serve` on 2026-12-14, `service
  install --user` on 2026-12-15, stopped within a minute; `demo/LOCK` the only
  file touched) — both disclosed to the owner. A probe of the service goes
  through `crates/icelatte/tests/service.rs` or a script that sets the
  scratch bases first.
- **A killed test left Hosts running (`T-430`):** `evidence::Spawned`'s
  `Drop` records a process the test never settled and does not stop it — so
  a test that fails between starting a Host and stopping it leaves the Host
  on the machine (two survived two mutation runs; stopped by hand, scratch
  layouts under `/tmp`, nothing of the real Host's). A test that serves by
  hand stops it through a guard whose `Drop` sends `SIGTERM` even while the
  test unwinds (`Served` in `crates/icelatte/tests/service.rs`; verified
  with a forced failure). After a mutation run: `pgrep -x icelatte`, and
  the kept `/tmp/icelatte-<label>-*` of the killed tests are the run's to
  remove.
- **The owner's directions of 2026-12-15 (evening):** `SQ-90` decided — drop
  `ConfigurationDirectory=` (`DEC-63`); the IANA application is tracked and
  the owner is reminded at every report, to be submitted when the public
  sites are ready; the sequence pauses before `M4.3` for the Public Site
  developers' documentation requirements, then the auditor kit of the third
  pre-release session; failed GitHub Actions are looked at first.
- **CI with `gh` (since 2026-12-16):** `gh run list --json databaseId,…`
  gives the run's id; `gh run view <id> --json jobs` its jobs;
  `gh run view --job <job id> --log` the log (ANSI-coloured; strip
  `\x1b[…m` before matching `warning:`). Before that, the public API
  answered what failed and
  where — `/repos/<owner>/<repo>/actions/runs` (conclusions per run),
  `<run>.jobs_url` (the failed step), `/check-runs/<job id>/annotations`
  (the exit code) — never the log, which needs an authenticated client. What
  is left is reproduction: `docker run` of `ubuntu:24.04` (the runner's base
  system) with the checkout mounted read-only, the host's `~/.rustup` and
  `~/.cargo` mounted, `CARGO_TARGET_DIR` outside the tree, and inside it
  `build-essential`, `python3`, `git`, an unprivileged uid and `ulimit -n`
  raised (Docker's soft 1024 breaks the 500-connection tests, and its
  network lets every uid bind port 1) — then `cargo test --workspace
  --no-fail-fast`. The scripts are `/tmp/opencode/t430-ci-repro*.sh`.
- **The documentation the site needs (`T-430.1`–`T-430.4`, DEC-64):** the
  correspondence is `.local-research/site-architect/` (ignored by git): the
  brief `07-…`, the letters `01`, `02`, `02a` (closing) and `02b` (the three
  diagram specifications). Lessons: a blanket `replace` over a test's block
  renamed a page's path with the feature's id and a rewrite of one block
  swallowed the cases that followed it — after each edit of `docs.py`'s
  selftest, count its checks (64 now); `sha256sum` writes the path it is
  given, so a digest beside a file is written from inside its directory.
- **A unit is verified only by the manager that starts it (`ED-122`):**
  `systemd-analyze verify` passes a unit systemd 255 refuses at exec. What
  the real-manager test cannot say from a green machine it says from the
  runner's journal: when a service does not come up, the failure carries
  `systemctl --user show` and `status`. A hosted runner is a systemd 255 —
  the oldest this product must start on is what CI runs, not the newest.
- **A port asked for and released is nobody's for an instant (`ED-119`):**
  a test that asserts *silence* on a port must hold it — `ReservedTcp` in
  `crates/icelatte/src/service.rs`'s tests (bound, not listening, until the
  test listens). The free-port helpers elsewhere are right to release: the
  product binds the port at once. This machine's kernel never reused a
  released port in 40 000 tries, so no local run could show CI's failure;
  the log did (the owner pasted it).
- **A test that idles a session outruns nothing (`ED-116`):** the harness's
  default keepalive closes a session after 500 ms × 3 without a read. A test
  that leaves a session idle while another works has a wall-clock budget —
  `mct_6_2` had a quarter of a second of it on the development machine and
  none on a runner. Such a test sets `keepalive_ms: 60_000`; it is not about
  the keepalive.
- **A real user manager from a test (`T-430`):** `systemctl --user` of the
  product process reaches the manager through `<XDG_RUNTIME_DIR>/systemd/private`
  (this systemd's local transport), so a scratch runtime directory needs that
  one symlink; the manager searches `/run/user/<uid>/systemd/user` for units,
  so the test links its unit there for its duration only; `enable` adds two
  symlinks to the real `~/.config/systemd/user/`, and `disable` removes them.
  `icelatte_tests::launch::{detached, sibling_binary}` keep a launch off the
  developer's terminal and find another package's binary.
- **Long runs** go detached (`setsid nohup … &`) with the log under `/tmp/opencode/`
  and are polled in slices (AGENTS rule 15).
- **The owner's direction of 2026-12-17 (`SQ-91`):** end users obtain the product
  through shipped binaries and a published image; building from the source stays for
  developers and experts; an Alpine image is wanted; GitHub is the store and the
  pipelines are to build for several platforms, AMD64 Linux first; nothing is to be
  paid for that a public repository gives free. The research was read from the
  platforms' own documentation on the day; a finding is cited by its page, never
  recalled. `.local-research/` is never cited from a tracked file (AGENTS rule 18).
- **Auditor material** (read-only, never tracked): `~/dev/isolated/icelatte-reports/
  004-2026-12-12-second-audit-kit/` (`AUDIT-REPORT.md`, `PROPOSAL-install-and-shell-
  2026-12-13.md`, `RECOVERY-EVIDENCE-2026-12-13.md`) and `~/dev/isolated/SESSION-NOTE-
  2026-12-13.md`. The triage matrix is `/tmp/opencode/auditor-2026-12-13-matrix.txt`.
  Expect kit `005` for the final audit: `S1`–`S4` fixes with regression tests,
  the `S6`/`S15` cure, shell readline with pty transcript evidence, install modes
  and the port, the service unit.
- **`SQ-88` is decided (`DEC-62`).** The owner's answers, point by point: (1)
  semantic equality; (2) the schema file's grammar for now — other formats
  (YAML, TOML, an extended DSL) are to be researched and discussed after V1;
  (3) omission removes nothing for now — a prune after V1, with (2), in a
  separate Schema project of a post-V1 portfolio; (4) the incompatibility rule
  approved. Recorded as `BL-13`.

## Environment & Tooling Notes

- **Build & test:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`.
- **Documentation:** `python3 tools/docs/docs.py check` (the gate), `python3 tools/docs/docs.py embed`
  (rewrite the embedded examples), `ICELATTE_BLESS_REFERENCE=1 cargo test -p icelatte --test config_reference`
  and `… -p icelatte-tx --test reference_pages` (regenerate the reference pages),
  `examples/run.sh` (the quickstart and the tutorials against the built binaries),
  `python3 tools/docs/sync.py --selftest`, `docker/up.sh up -d --wait`.
- **Internal evidence reports:** gitignored `.reports/` (`tools/test-evidence/run.py --release`).
- **External audit mailbox:** `~/dev/isolated/icelatte-reports/` (strictly black-box kits
  via `tools/test-evidence/audit-kit.py` — never internal reports).
- **Reporting style:** Use structured Markdown with headings, tables, and highlights.
- **Observed, not started by this session:** a `icelatte serve` from another checkout
  (`~/dev/sandbox/icelatte`) was running throughout; it holds that checkout's databases.
- **Mutation specs by task:** `tools/mutation/mutants_t421.py` .. `mutants_t429.py`
  (14, 9, 5, 10, 10, 31, 40, 30, 31 mutants — all killed).
- **Patching under rustfmt:** `cargo fmt` reflows a line between one edit and
  the next, so an exact-text patch misses; replace a whole function (from
  `fn name(` to the next `}` at its indentation) or match with
  whitespace-tolerant patterns, and write after each step.
- **Evidence harnesses:** a piped session is `icelatte_tests::piped::Session`
  (`engineering/TEST-EVIDENCE.md`); a terminal session is `icelatte_tests::pty`
  (the slave side as the three streams; the screen as a model; the terminal's
  lines handed to `settle_both`); `evidence::output` for a one-shot launch;
  `settle` only where a test merged the two pipes (the pooler's binary test).
- **Reports and kits at handoff:** release report
  `.reports/006-2026-12-14-release-full-b348105` (gitignored); the `T-427`
  shell set with terminal transcripts
  `/tmp/opencode/t427-report/001-2026-12-15-t427-shell-db706f6` (scratch); the `T-426`
  verification kit with its Docker transcript in scratch
  `/tmp/opencode/t426-kit/001-2026-12-14-t426-docker-transcript` — the mailbox's
  next number is left for the final audit.
- **Counts at handoff:** 1037 workspace tests green; `main` == `origin/main` at
  the `T-429` record commit; working tree clean; CI green on every push since the
  Actions allow-list was fixed.
