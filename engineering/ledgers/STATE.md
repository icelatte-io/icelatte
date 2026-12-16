# STATE — Current Session Handoff (Volatile)

> Updated: 2026-12-16 (afternoon) · Concise volatile handoff state only (durable rules live in `AGENTS.md`,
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
- **Aligned execution sequence (AGENTS rule 16):**
  `M0–M3 (complete, in review) → M4.1 (complete) → M4.2 (T-420..T-430 complete, in review) → M4.3 (T-431..T-439, SDKs & gateways — not started; waits for the owner) → M5 (T-500, T-500.1, T-501..T-504.3, T-505, hardening & V1.0.0 Supervisor gate) → M6 (T-601..T-606, sharding, post-V1)`.

## Immediate Next Actions

1. **The public-site documentation session — waiting for the site's
   architect to finish their current step (Step 4), then a relay through the
   owner.** Done 2026-12-16: the brief read, every claim verified, reported;
   the release pages of twenty projects read for the archive's name; the
   first letter written (`.local-research/site-architect/01-first-letter.md`,
   ignored by git: the ten points answered, seven questions). **The owner's
   decisions:** `v0.1.0-alpha.2` is cut after the third audit approves and
   before the first SDK, with release binaries ready for it; change notices
   (`DEC-22` of the site) are specified now; `IANA` stays deferred. **The
   proposals of the letter, not yet agreed:** the archive
   `icelatte-<tag>-<target triple>.tar.gz` + `.sha256`; six fence tags
   (`sh`, `text`, `toml`, `json`, `icelatte-schema`, `icelatte-script`) and
   five gate rules; `since: next` resolved by the builder, `features`
   derived into the packed manifest; the site researches the comparison
   page's ground and this side verifies and writes it; the content of a
   diagram is specified here, its visual form and production are the site's.
   **Proposed schedule (no row exists yet; nothing is implemented before the
   rows do):** `T-430.1` sync and gate fixes, `T-430.2` the bundle's
   contract incl. change notices, `T-430.3` the pages, `T-430.4` the release
   binaries — all before the audit; then the tag, then `M4.3`.
2. **IANA User Port application — remind the owner in every report** (the
   owner's direction: track it; it is submitted once the public sites are
   ready). `icelatte` / `24042/tcp` per `DEC-59`; the filled copy is
   gitignored in `.local-research/iana/application-2026-12-14.md`; one
   identity throughout (`Emergenta` + `iana@emergenta.dev`, or `IcelatteDB` +
   `iana@icelatte.io`); the form has no phone field; 1–2 month Expert
   Review. Until the port is assigned, no port is defaulted.
3. **CI is green and warning-free (run #205, 2026-12-16).** Runs #203–#205
   pass; #205 is the first read from here: `gh` is authenticated now
   (`gh run view <databaseId> --json jobs`, then `--job <id> --log` — the
   run's id, not its number) and its log holds no cargo warning. Four
   defects were found with the owner's pasted logs before that. (a) `ED-119`: a unit test asserted silence on a released
   port (runs #196–#198). (b) `ED-120`: `sibling_binary` guessed the
   binaries' directory from the test executable's path. (c) `ED-121`: the
   real test's socket path sat on the Unix-socket limit. (d) `ED-122`, a
   defect of the product: the user unit carried `CapabilityBoundingSet=`,
   which a user manager cannot apply — systemd 255 refuses the start with
   `218/CAPABILITIES` (a hosted runner; systemd 259 here tolerates it); the
   six lines are the system's unit's alone now — the two capability sets
   and the four options that imply the same drop (`PrivateDevices=`,
   `ProtectKernelModules=`, `ProtectKernelLogs=`, `ProtectClock=`; the
   manual, `systemd.exec(5)`, names them). The matcher experiment is
   withdrawn (two runs lost to its file format); `--no-fail-fast` stays.
   **What the five hours cost and taught:** seven runs failed because I
   worked without the logs — this environment has no authenticated `gh` —
   and chose reproduction over asking; each paste from the owner settled in
   a minute what an hour of reproduction had not. Ask for the log (or a
   login) after the first failed reproduction, not the fifth. (b)–(d) are in
   `crates/icelatte/tests/service.rs` and `crates/icelatte/src/service.rs`;
   (b)–(d) were hidden behind (a) until CI ran every binary
   (`--no-fail-fast`). The logs need an authenticated client, which this
   environment does not have. **Failures are readable from here now:** CI
   names each failing test and each panic's first line as annotations
   (`.github/matchers/rust-test-{failed,panicked}.json` — one matcher a
   file, each `{"problemMatcher": {"owner", "severity", "pattern": […]}}`),
   and `GET /check-runs/<job id>/annotations` is public. The real flow runs
   on GitHub's runners (their user manager answers); when the service does
   not come up, the failure carries the manager's status and the Host's last
   journal lines. Also closed: the workspace's `license` was inherited by no
   package (a warning on the runner's newer cargo) — all 13 inherit it now.
   Found and fixed on the way (`ED-116`, `ED-117`); seen once locally and
   open (`ED-118`). Run #193 (`T-427`) failed before any of this and its
   test is not known. A lesson kept: a step's duration says nothing about
   where in the suite it failed — `cargo test` compiles the test binaries
   inside that step.

4. **This machine hosts no production instance** (the owner, 2026-12-15):
   every IcelatteDB layout on it is a test's and may be cleaned freely; the
   owner asks explicitly when a layout is wanted.
5. **Supervisor review:** the owner asks the auditor for a third pre-release
   session once the documentation work is done; the kit folder for the third
   stage is prepared then. `T-420`..`T-430` are pushed and wait for it.

## Session Notes (2026-12-13 → 2026-12-14)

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
