# STATE — Current Session Handoff (Volatile)

> Updated: 2026-12-15 (evening) · Concise volatile handoff state only (durable rules live in `AGENTS.md`,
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
- **Aligned execution sequence (AGENTS rule 16):**
  `M0–M3 (complete, in review) → M4.1 (complete) → M4.2 (T-420..T-429 in review; T-430) → M4.3 (T-431..T-439, SDKs & gateways) → M5 (T-500, T-500.1, T-501..T-504.3, T-505, hardening & V1.0.0 Supervisor gate) → M6 (T-601..T-606, sharding, post-V1)`.

## Immediate Next Actions

1. **Resume `M4.2` at `T-430`** (the last task of the stage; nothing of it is
   started): `icelatte service install|status|print-connection|uninstall`
   (`--user` and `--system`), hardened systemd units, the `install.sh`
   bootstrap, the default port per `DEC-59` (`engineering/IANA-PORT-REGISTRATION.md`;
   the IANA application is still the owner's to submit — until the port is
   assigned, the server's default stays where `DEC-59` and the guide put it).
   Every task: contract review first, mutants, full workspace, docs gate,
   `examples/run.sh`, ledgers, CHANGELOG.
2. **Owner:** submit the IANA User Port application (`icelatte` / `24042/tcp`) —
   the filled copy is gitignored in `.local-research/iana/application-2026-12-14.md`;
   one identity throughout (`Emergenta` + `iana@emergenta.dev`, or `IcelatteDB` +
   `iana@icelatte.io`); the form has no phone field; 1–2 month Expert Review.
3. **Supervisor review** of `T-420`..`T-429` (all pushed; `main` is the
   `T-429` record commit).
   Owner decides on task tags and on the open `T-420` items (`SQ-87`,
   `ED-105`–`ED-114` in `engineering/ledgers/BACKLOG.md`).
4. The first `v…` tag cut after `T-420` is the first release with a documentation
   bundle: the documentation site's (under development, `icelatte.io`) first
   end-to-end fetch is against it.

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
