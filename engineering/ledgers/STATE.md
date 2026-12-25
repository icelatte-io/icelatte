# STATE — Current Session Handoff (Volatile)

> Updated: 2026-12-26 · Concise volatile handoff state only (durable rules live in `AGENTS.md`,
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
  the tag job's bundle. Pushed to `origin/main`, CI green.
- **Completed — repository governance and GitHub hardening (2026-12-13):**
  added `GOVERNANCE.md`, `.github/CODEOWNERS`, `.github/PULL_REQUEST_TEMPLATE.md`, and
  structured issue forms under `.github/ISSUE_TEMPLATE/`; updated `CONTRIBUTING.md` and
  `DEVELOPMENT.md` (pushed to `origin/main`). Configured on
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
  `origin/main` (the IANA guide refined after it).
- **In review — `T-422`, refuse missing `secrets.toml` and uniform `AUTH_FAILED` hint
  (2026-12-14, `DEC-61`):** pushed to `origin/main`.
- **In review — `T-423`, timer/lag docs, engine-only actor hint, CLI deadline/lag e2e,
  and `init --user` data-dir guidance (2026-12-14, ED-101, S10):** pushed to `origin/main`.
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
  closed.
- **In review — `T-430.6`, the published image (2026-12-17, `DEC-65`):** `alpine:3.25`, the
  release's binaries by byte; GHCR the source of truth, Docker Hub the mirror
  by digest; `edge` and `sha-<7>` on every push to `main`, a release by its
  version and as `latest`; `docker/compose.yaml` pulls; the two checks ran by
  hand here against `icelattedb/icelatte:edge`. CI #225 green in every job.
  Open: `ED-125` (the kit's Docker stage needs static binaries), `ED-126`
  (two actions not pinned), `ED-127` (run #221's one failure, log missing).
- **In review — the site's three letters (2026-12-18; the replies in
  `.local-research/site-architect/06-diagrams-profiles-and-when-to-use.md`,
  never tracked):** `T-430.7` the three diagrams under `docs/assets/` and
  shown in three pages; `T-430.8` the profiles of the configuration keys
  (`REC-12`; in the generator; 13 of 13 mutants); `T-430.9`
  `concepts/when-to-use.md` (classes and no product; section 9 of the
  ground answered in the task's row). Pushed, in three commits;
  workspace 1073 green after them; CI #243, #244 green.
- **Reported, not begun (2026-12-18, the owner's four questions):** the profile
  wording (`ED-131`); the installer's `PATH` and the image's defaults (`BL-17`);
  the package sources (`BL-16`, research
  `engineering/research/package-distribution-survey.md`); and the third audit's
  kit redefined — **no binaries: the test logs and the repository's link; the
  auditor installs from the public sources by the documentation alone**
  (`ED-132`, replacing `ED-125`). Each is scheduled by the owner after the
  report; nothing was changed in the product or its documentation.
- **Cut — `v0.1.0-alpha.2` (2026-12-17; withdrawn by `DEC-67`):** the first release with
  binaries for two platforms, a bootstrap that needs no version, and an image
  on both registries; a draft until the owner publishes it. `main` carries
  `0.1.0-alpha.3`.
- **Decided — the rename to IcelatteDB (2026-12-19, `DEC-67`); `T-430.10`
  scheduled, not begun:** an earlier project of the same category holds the former
  name, and a package under it drew that project's users; the owner removed the
  former GitHub organization (repository, releases, packages) and the former Docker
  Hub repository. **`origin` is `icelatte-io/icelatte` since 2026-12-19** (retargeted
  by this session): `main` with its 287 commits and 48 tags are pushed; the two
  withdrawn `v0.1.0-alpha.*` tags stay in this clone and in
  `/tmp/opencode/icelatte-backup-20261219.bundle` alone (the bundle holds all 50
  and `/tmp` loses it at boot). CI's first two runs on the new repository
  (#50485766708, #50485853681): `fmt`, `clippy-test`, `docs` green;
  `release-binaries` red — it pushes the image by digest to
  `ghcr.io/icelatte-io/icelatte`, the former name — and `release-image` skipped
  after it; the rename closes it.
  `icelatte.io` is registered by the owner. **The owner's choice (2026-12-19): the
  organization `icelatte-io`, the repository `icelatte`** — `icelatte-io` is free on
  GitHub and on every package registry (the bare `icelatte` is
  another's on GitHub and on Docker Hub; a Docker ID cannot carry the hyphen);
  `icelatte.dev`, `icelattedb.com` are free.
  The forms are in `DEC-67`. Step by step, as the owner directs, and **replicating the
  former configuration — nothing added**: (1) the organization (done); (2) the
  repository `icelatte-io/icelatte`, public, created by the owner (SHA-1, empty,
  the description pasted); its history pushed by this session; (3) `gh auth refresh
  -h github.com -s admin:org,project` (done); (4) the configuration pass by API
  (done 2026-12-19): website, Discussions, no merge commits, private vulnerability
  reporting, 9 topics, 17 labels, milestone `v0.1.0-alpha.3`, the public *Roadmap*
  project (`orgs/icelatte-io/projects/1`, Status = Planned / In progress / Done /
  Parked, linked to the repository), the organization's allow-list of the
  workflow's 8 actions — **each entry carrying the action's reference**: GitHub
  matches the whole `owner/action@ref`, and a bare `owner/action` matches
  nothing, so the first push after the pass (#50486742904) failed at startup
  until the list carried the references; proven by a probe run, since deleted —
  and the three rulesets — of the repository, the free plan
  having none at the organization's level (`main history`: no deletion, no force
  push, linear history; `main contributions`: a pull request, one approval, the
  code owner's, threads resolved, `fmt`/`clippy-test`/`docs` strict, bypassed by
  the organization admin; `release tags` on `v*`: no deletion, no force push);
  (5) Docker Hub (**done 2026-12-19**): **a Docker ID takes letters and digits
  only**, so `icelatte-io` is not one (this session's mistake, corrected by the
  owner) and `icelatte` is another's; the owner took `icelattedb` and made the
  public repository `icelatte` under it — the image `icelattedb/icelatte`, so
  the image's last name is `icelatte` on both registries; the access token is
  in the repository's secrets `DOCKERHUB_USERNAME` and `DOCKERHUB_TOKEN` (set
  2026-12-19; no expiry, the owner's choice). The browser's switches,
  the API having no word for them, set by the owner 2026-12-19 as reported:
  fork approval for external contributors (the repository's Actions page),
  immutable releases, and
  under Moderation settings the interaction limits — existing users, to
  2027-06-19 (read back by API; **to be enabled again then**) — and the pull
  request limits — one open pull request per user without write access, drafts
  not counted, exempt whoever had one merged (not readable by API). The workflow
  permissions — read, no approving — are read back by API. The wiki
  was never written down and stays as GitHub's default, on. The owner's direction
  of 2026-12-19: invent nothing —
  the former settings are replicated as they were. What the records do not hold —
  the 17 labels' names, the 9 topics, the allow-list's entries, the values of the
  limits — could not be read back, the former organization being deleted: the
  labels and the topics are this session's lists (replaceable in one command), the
   allow-list is the workflow's own. The former configuration is the list in the
   bullet *repository governance and GitHub hardening* above, under the new names.
- **In review — `T-430.11`, the site's letters `07` and `08`, and the site told the
  new name (2026-12-20):** the four files of `07` under `docs/assets/` — the SVG
  as sent, the sources with `icelatte.io` in `about`; the ruling of `07` §3, read
  in the kernel and probed on a scratch Host: true of every session that holds a
  grant, with what the page did not say and says now — the catalog's refusal to
  a subject with no grant left no record (`ED-140`, closed the same day by
  `T-430.12`), the
  embedded mode records no decision, and no command lists the records
  (`BL-18`); `architecture.md` corrected (the decisions are in the journal, not
  in the security log); the row of `when-to-use.md` written from the two pages;
  `08`: the `/docs/search.json` row and the fifth rule of `docs-delivery.md` §8,
  the gate refusing the site's own file names and the slug `search` (selftest
  71; 9 of 9 mutants). The reply is the letter `09`, for the owner to relay.
- **In review — `T-430.12`, the refusal of the catalog is journaled (`ED-140`,
  2026-12-20, on the owner's go):** `authorize_schema_read` commits its
  refusal as a refused read does — one `AUTHZ {deny, SCHEMA_READ}`, a unit of
  its own; two tests of `kernel_authz`, one of `schema_plane`, the oracle's
  stranger asking for the catalog; 8 of 8 mutants; the workspace 1077 green in
  180 s; the page lost *in this version all but one*. Found on the way:
  `ED-141` (the conflict clock is not carried by a checkpoint — harmless,
  recorded).
- **Decided — `DEC-69` (2026-12-20, `SQ-92`; SPEC-02 §12.63):** `HISTORY` and
  `BLOCKERS` of a node that is not there are `NOT_FOUND`, as `NODE_READ`'s are;
  `T-430.16` implements it.
- **The owner's direction on the shell (2026-12-20):** the native shell is the simple
  tool at the Host — a basic interface, reading, writing, recovery; a fully featured
  TUI is an *external* solution connecting by the connection string, remote as well
  (`BL-08`); a switch may keep the native shell to the Host itself (`BL-20`). The
  design took three additions: the resize signal is handled (`T-430.14.1`), a long
  description is several lines by design (R13), and the commands of a session are
  words, no dashes (R14 — proposed, for the owner's word). **`T-430.13` waits:** the
  owner discusses features and concerns first; the grammar of a session is settled
  there, and `T-430.15` is re-worded after it.
- **Decided and scheduled — node addressing (`DEC-70`, `BL-21`, `M4.2.1`;
  2026-12-20):** the owner approved all eleven questions of
  `engineering/NODE-ADDRESSING.md` §9: a node is identified by a 128-bit UUID (random,
  version 4's layout; the slot stays inside; the kernel draws it through an option); a
  name, an alias and a path are an address book — resolved to the reference at the
  boundary of every command, stored nowhere; the *session context* holds the base of
  relative paths and is changed by `context` alone; the commands read as sentences with
  every word required; `unique` on attributes (`parent | graph`, `node | shared_key`);
  a node others reference is not deleted and `none` clears a reference; no
  `vector<node_ref>` in v1; a reference shown with its path and alias on a terminal.
  Two surveys under `engineering/research/`. Scheduled `T-430.23`–`T-430.27`, all
  before `M4.3`: the contract and the research on references, the reference, the names
  and the context, the sentence, the unique values and `none`.
  **Amended the same day:** a reference is written bare — no `#`; its UUID's shape tells
  it. **Proposed, waiting for the owner's go:** the inventory of indices
  (`engineering/INDICES.md`) and the select sentence with the first SDK's query as an
  object (`engineering/QUERYING.md`; the survey
  `engineering/research/query-surface-survey.md`) — `BL-22`, `BL-23`, `SQ-98`–`SQ-100`,
  `T-430.28`–`T-430.29`, after `T-430.27` and before `M4.3`. **The owner's direction:**
  the first SDK begins when at least 80 per cent of the features exist, and node
  addressing, the indices and the select are of them; the cut after the audit's fixes is
  `0.1.0-alpha.3`. **Decided — `DEC-71` (the same day):** the `context` command by the
  rule of every session setting (`context`, `context <key> <value>`, `context <key>`;
  the base's key is `root`); the select sentence as a first edition with pagination
  (`offset`, `with ties`); a checkpoint may carry an index; and scheduled after the
  unique values and `none` and before `M4.3`: the indices of the first SDK
  (`T-430.28`) and the select with its wire (`T-430.29`). **For the owner's
  confirmation:** the SDK's unit of work — fetch, change, commit, `@Transactional` as an
  integration (`engineering/QUERYING.md` §2.1) — and the exact set of the indices.
  **Decided since — `DEC-72` (2026-12-20, evening):** the unit of work adopted; Spring
  is the target framework of the first SDK (a starter, `@Transactional`, a transaction
  manager, repositories per graph); `on conflict` deferred to the next alpha (`BL-24`);
  *v1* is the 1.0.0 scope — a ranked full-text index is of it (`BL-25`; the non-goal
  amended), its slot the owner's; the ruling on the site's letter `10` is the second
  way, the address the owner's (`SQ-101`).
- **The site's letter `10` (2026-12-21) and the reply `11`:** a `next` taken from the
  archive declares no files — the site answers `404` for the three diagrams of `next`;
  ruled: a bundle of `main` at a stable address (`T-430.12.1`, first of the queue);
  recommended the orphan branch `docs-next` (needs `contents: write` for the
  documentation job — the owner's word), else the artifact through the API. The site
  took the new name (its `DEC-28`); the three sources and the ground's row are aligned.
- **Scheduled — the third audit's fixes, `T-430.13`–`T-430.22` (2026-12-20,
  `DEC-68`: every finding of both reports fixed in `0.1.0-alpha.3`, before the
  SDK stage):** H2 the shell's history; H1 the terminal presentation — the
  research `engineering/research/terminal-presentation-survey.md` (fourteen
  public sources, read on the day) and the design
  `engineering/TERMINAL-PRESENTATION.md` (proposed; *In force* at the review
  of `T-430.14`); H3 and H4 the shell's help and refusal prose; H4-d a read of
  a node that is not there (`SQ-92` open — the owner's); F2 `--version` of the
  server and the pooler; F3 the removal of the binaries; F4 the image's tags;
  F1 the kit's counts; F6 a test's lock file; F5 the next kit's evidence (moved
  2026-12-21 to `T-430.30`, behind `M4.2.1` — `DEC-73`: the audit is the gate of the SDK).
  F7 (the legacy commit Status is `pending` with no statuses): nothing to do —
  the repository reports through check-runs.
- **Aligned execution sequence (AGENTS rule 16):**
   `M0–M3 (complete, in review) → M4.1 (complete) → M4.2 (T-420..T-430, T-430.1..T-430.12 complete, in review) → T-430.13..T-430.21 (the third audit's fixes, for `0.1.0-alpha.3` — complete, in review) → the cut of `v0.1.0-alpha.3` (on the owner's word; holds nothing back) → M4.2.1 (T-430.23..T-430.29 — node addressing, the indices and the select, `DEC-70`, `DEC-71`) → M4.2.2 (T-430.30 — the kit of the audit that gates the SDK, `DEC-73`; its cut on the owner's word) → the audit → M4.3 (T-431..T-439, SDKs & gateways — not started; waits for the owner) → M5 (T-500, T-500.1, T-501..T-504.3, T-505, hardening & V1.0.0 Supervisor gate) → M6 (T-601..T-606, sharding, post-V1)`.

## Immediate Next Actions

0. **The queue (2026-12-21).** Done, in order: `T-430.13` (the shell's history walks
   forward), `T-430.12.1` (the bundle of `main` on `docs-next`), `T-430.14` (the terminal
   presentation layer; the design *In force*), `T-430.14.1` (the resize), `T-430.15` (the
   session's words and its refusals), `T-430.16` (`HISTORY` of a node that is not there is
   `NOT_FOUND`), `T-430.17` (`--version` of the server and the pooler), `T-430.18`
   (removing the binaries, documented), `T-430.19` (the image's tags), `T-430.20` (the
   kit's counts, one written rule), `T-430.21` (the lock file goes with its guard).
   Workspace 1104 green; CI green on `d962f4e`. `T-430.23` (the contract of node
   addressing — `DEC-70` in the four specifications, `MODEL.md` §1a, the survey on
   references between nodes) is written and awaits its reviewer. **Next: `T-430.24` — the
   reference in the kernel, the records, the wire and the files**, then
   `T-430.25`–`T-430.29` (`M4.2.1`). **Moved — `DEC-73`, the owner's direction of
   2026-12-21:** the kit, scheduled as `T-430.22`, is `T-430.30` — the last task before
   `M4.3`, after `M4.2.1`; the audit gates the SDK. The cut of `v0.1.0-alpha.3` stays the
   owner's word and holds nothing back. The owner's direction of 2026-12-21: work through
   the queue on my own, decide the minor on the fly, defer the major decisions to the end,
   and stop only for a major reason.
   **2026-12-23:** `T-430.23` pushed (`5345c61`); `T-430.24` — the reference in
   the kernel, the records, the wire and the files — in review: the workspace 1124
   green, 18 of 18 mutants killed, the documentation gate and `examples/run.sh`
   green; protocol 2.0, the files of format 2. **Next: `T-430.25` — the names, the
   alias, the path and the context**, then `T-430.26`–`T-430.29`, then `T-430.30`
   (the kit, the gate of the SDK).
   **2026-12-24:** `T-430.24` closed on `main` — the image, Compose and
   Docker-kit checks name the tour's node by its reference (`3e0b932`, CI
   green). `T-430.25` — the names, the alias, the path and the context — in
   review (`fb9acd0`, CI green): the workspace 1137 green, 18 of 18 mutants
   killed. **Next: `T-430.26` — the sentence: one parser for the verb set and
   the grammar, the pages, the guides, the tutorials and `examples/`
   rewritten once**, then `T-430.27`–`T-430.29`, then `T-430.30` (the kit,
   the gate of the SDK).
   **2026-12-24, the evening — the owner's directions:** (1) `SQ-105` decided:
   `NODE_READ` carries the path (the name is its last segment) and a command
   of its own reads a node's alias — `T-430.25.2`, the contract as `DEC-74`;
   (2) go ahead with `T-430.26` and all that follows; (3) go ahead with the
   deferred decisions — the unit of work, the first SDK's index set, the
   ranked FTS/ANN slot, ANN confirmation, the cut of `v0.1.0-alpha.3` —
   applying the minor ones and deferring the major ones to the end; (4) read
   and answer the Site Architect's two letters (`12`, `13`) — answered by
   `14` in `T-430.25.1`. **The cut of `v0.1.0-alpha.3` sits between
   `T-430.29` and `T-430.30`**, as the kit's row reads it.
   **2026-12-24, the night:** `T-430.25.1` pushed (`82bc776`). `T-430.25.2` —
   a node's path and its alias, read by reference — in review: `ALIAS_OF`, the
   path on `NODE_READ`, `alias-of`, a terminal's annotation in both modes; the
   workspace 1141 green, 18 of 18 mutants killed; the metrics page carries
   `alias_of` (entry 69 (d); the row's "unchanged" corrected). The CI of
   `82bc776` is red on two tests that race a clock — `wpt_5_8` shuts the Host
   down before it has dropped the session, and `t424` starts a node 40 ms
   after its creation on a loaded runner: `T-430.25.3`, before `T-430.26`.
   `T-430.25.2` pushed (`1ee2590`). `T-430.25.3` — the two races — in review
   (`8e0fac8`): the context's test waits for the host's end of both connections
   to close before the shutdown; the clock's test has budgets of a second and
   more (`1_000 ms`, `1_500 ms`) and waits for the two timers `stale_node` arms
   to elapse before its idle window; `stress.sh 2` green (1141, 1141); test
   code alone. **Next: `T-430.26` — the sentence.**
   **2026-12-24, the night — `T-430.26` — the sentence — in review:** one table
   (`cli/src/sentence.rs`) of 58 sentences reads a one-shot command, a script line and
   the shell's line; a sentence compiles to the frames of today (`cli/src/compile.rs`);
   `help <command>`, the usage of a refusal and Tab's offers come from the table; the
   pages, the guides, the tutorials, `examples/` and the tool's tests are rewritten
   once; the workspace 1148 green; 34 of 34 mutants killed; `docs/grammar.json`
   holds two-word commands and the new `introducer` list; `DEC-76` (`reconcile schema`'s
   two slots of a plan); `SQ-106` (the published reserved list is not the table's
   introducers alone), `SQ-107` (`in state` with several states against a one-state
   selector) are the owner's; the site told by the letter `15`; the `M4.4` bullet of the
   manifest corrected to `M4.2.1`/`M4.2.2`. **Next: `T-430.27` — unique values, `none`,
   and the refusal that names the holders**, then `T-430.28`, `T-430.29`, the cut of
   `v0.1.0-alpha.3`, `T-430.30`.
   **2026-12-25 — `DEC-77`, the owner's decision:** a reference is the kernel's alone to
   draw — no surface takes one for a new node, no test-only field stays, and the tests
   test the generator first of all. **`T-430.26.1` — in review:** the sentence without
   `with reference`, `CREATE_NODE` without `0x01C1` (refused by name), the library's
   command and the client's request without the field; the kernel draws again past a
   reference a node holds, a deleted node's too; nine tests of the sources and of the
   kernel's creations; every CLI test names a node by a path or an alias or reads the
   reference from the reply — the twins of a lab compare their answers with each
   reference read by its first appearance; the pages, the tutorials, `examples/` and the
   Docker checks name no reference; two defects of the reference's migration fixed on
   the way (a snapshot's `scalars` order, a `node_ref`'s value by address — MODEL §11);
   15 of 15 mutants killed; the site told by the letter `17`. **`T-430.27`'s work in
   progress is in the stash** (`T-430.27 WIP: unique values`, a patch beside it in
   `/tmp/opencode/wip/`): the stash's `icelatte-tx` does not compile until
   `Command::ClearAttr` and the two `match` arms are added. The pages already promise
   `none` for a `node_ref` (written in `T-430.26`): `T-430.27` lands it and comes
   first. **Path rule (the owner, after a stall):** the `workdir` parameter alone, no
   `cd` to a typed path, nothing touched outside the workspace and `/tmp/opencode`.
   **2026-12-26 — `T-430.26.1` closed on `main`** (`3861a80`, CI green; the workspace
   1152). **`T-430.27` — unique values, `none`, and the holders — in review** (`5242d4f`,
   CI green; the workspace 1166): the stash
   resumed; `unique` by a scan of the cells with the batch's own writes compared, a
   duplicate refused by name, the tightening refused with the count by the plan and by the
   commit, `vector<node_ref>` refused; `none` by a journaled `ClearAttr` record and a
   tombstone in the staging tail; `DELETE_NODE` of a referenced node refused with the
   count, five holders and the clearing command; the wire, the client, the sentence,
   `dump schema` and `reconcile schema`; nine kernel tests, WPT-7.8, WPT-7.9, two of the
   binary; 17 of 17 mutants — the first run left the tombstone alive: a checkpoint cleared
   the staging and the next clear wrote no tombstone, so a part's cell stood; fixed and
   pinned. **`T-430.28` — the indices of the first SDK — its contract review, begun:** the
   frozen specs do not yet carry the four kinds — SPEC-01 §12 names `by_state |
   attr_presence | set_presence` alone; no `attr_value`, `attr_order`, name or trigram
   index in SPEC-01, SPEC-02 or SPEC-03; `DEC-71` (3) lets a checkpoint carry a view and
   `DEC-75` fixes the set, and SPEC-03 §7 has no view file yet. As `T-430.23` wrote
   `DEC-70` into the four specs before `T-430.24`, `T-430.28` writes `DEC-71`/`DEC-75`
   first: the kinds and their params, the wire's op kinds and the indices table, the view
   a checkpoint carries, `explain`'s words — then the views. **Next: `T-430.28`**, then
   `T-430.29`, the cut of `v0.1.0-alpha.3`, `T-430.30`.
1. **`T-430.10` — the rename to IcelatteDB (`DEC-67`): the tree and the
   history are done (2026-12-19); the clean-up and the cut remain.** The owner's direction:
   the former name in no tracked file at all, and none in the history; the
   spelling `IcelatteDB`. *Done:* the tree — 381 files, 7,064 occurrences, by
   nine ordered rules and the corrections by hand (`/tmp/opencode/rename/`:
   `apply.py`, `hand.py`, `ids.py`, `rules.txt`); the eleven crate directories
   moved; the guard `ci_workflow` `the_former_name_is_in_no_tracked_file`, 7
   mutants of 7 killed (`mutants_t430_10`); `fmt`, `clippy -D warnings`, 1074
   tests green (145 binaries), the documentation gate, the sync selftest,
   `examples/run.sh`; what a Host made before keeps — the task's row. **The
   release is `0.1.0-alpha.2` again** (the owner, 2026-12-19: the version that
   was cut as a pre-release and vanished with the organization): the version is
   `.2` in `Cargo.toml`, the README, the Installation page, the overview and the
   fixtures; the changelog's *Unreleased* holds that release's notes with the
   rename first; the tag `v0.1.0-alpha.1` is back on the rewritten history, a tag
   and no release page, so the release check derives `.2`. The suite green again
   on it (1074).
   *Also done (2026-12-19):* CI green on the renamed tree in every job — the
   image is published under the new names on both registries (`edge`,
   `sha-…` and `-dev`), the GHCR package public from its creation; one
   timing-dependent test failed once on a runner and was green on the rerun
   (`ED-137`). *The history:* rewritten — a fresh clone, the same rules as
   `--replace-text` and `--replace-message`, the crate paths renamed, the two
   withdrawn `v0.1.0-alpha.*` tags left out (they live in the backup bundle
   alone); 297 commits and 48 tags, none naming it in a message, a tag, a path
   or a tree; one force-push, `main history`'s bypass lent for that minute and
   taken back; this clone is on the new history and holds none of the old
   objects. The ledgers cite no commit id since. **The old commits stay
   reachable on GitHub by their old ids until it collects them** — a request to
   Support can purge them. *The clean-up, done by this session (2026-12-19):* the build files
   (`cargo clean`), the product's docker images, the tests' scratch under
   `/tmp`, this session's own; the workspace's folder is
   `/home/sergey/dev/icelatte` since 2026-12-19. **The owner's remain:** the
   bundle of the old history, `/tmp/opencode/former-history-backup-20261219.bundle`
   (delete or keep — the only copy); `.reports/` (the reports of the withdrawn
   releases); the owner's folders and files that carry the former name — found
   by `find ~ -iname` with it, to the depth of four: under `~/dev` the site,
   the audit mailbox, a backup of 2026-12-12 and a sandbox checkout; a brand
   folder under `~/Documents`; the three XDG places of the home directory; a
   recovery log there; the site's docker image of its gate; the Docker Hub
   profile's full name; this session's mapping scripts under
   `/tmp/opencode/rename/`, on the owner's word. *The cut (2026-12-19, on the owner's word):* `v0.1.0-alpha.2` tagged by `icelatte release
   --cut --push` at the commit of the version and pushed; CI's run builds the archives
   and the image and attaches them to a draft GitHub Release. **The owner's:** publish
   the draft as a Pre-release and paste the overview (`docker/hub-overview.md`,
   `ED-130`); the trademark search (`ED-133`) before it. `main` carries `0.1.0-alpha.3`
   again, with an empty *Unreleased*. **Published 2026-12-19 14:46 UTC by the
   owner as a Pre-release**; the README's command answers 200 to an anonymous
   client, so the auditor installs by it. The draft held the eight assets, the
   pre-release flag set and the notes written by this session (the commands of
   the README, what the release holds, what to read before upgrading). Read by
   hand from the draft's assets, as a user: `SHA256SUMS` matches; the bootstrap
   with the archive named installs three static binaries that answer
   `0.1.0-alpha.2`; a Host initialized from them answers the released tool over
    its socket; a write commits; `verify` passes. The images of the version are
    on both registries, and no tag is `latest`. The third audit's kit (`ED-132`) follows the
    published release: the auditor installs by the README's command. The site's
    letters `07` and `08` are answered by `T-430.11`; its reply `09`
    (`.local-research/site-architect/`) is the owner's to relay.
    The former domain is `ED-134`.
2. **The third audit — the report is in the mailbox (2026-12-20):** the kit
    `~/dev/isolated/icelatte-reports/001-2026-12-19-first-audit-kit/` (a new
    mailbox, numbered from 001 on the owner's word; the guide and the logs: no
    binary, no Docker file, no example — the auditor installs by the README's
    command) was handed to the audit session by the owner. Its report:
    `~/dev/isolated/icelatte-reports/002-2026-12-20-end-user-audit-kit/AUDIT-REPORT.md`
    with `evidence/` and `SHA256SUMS`, sealed 16:25 MSK. Verdict: ready for the
    SDK stage — every installation path of the documentation reproduced
    anonymously; the kit's counts verified to the byte except one. **F1**
    (medium): the kit's guide and `tests/SUMMARY.md` say 55 `shell`/`script -`
    sessions; the package holds 34. **F2**: `icelatte --version` prints the
    usage block beside the version. **F3**: no documented way to remove the
    three binaries. **F4**: `edge`, `sha-*` and `v`-prefixed tags on Docker Hub
    that the documentation does not name. F5–F7 informational (`--version`
    between two releases and the migration of the former name untested, a
    littered lock file of a test, the legacy commit Status is `pending`).
    **Not triaged** — with the plan, by the owner's word. The kit's own report
    of the release's tree is `.reports/008-2026-12-19-release-of-v0.1.0-alpha.2-2baa219`
    (1074 of 1074; 110 tests, 991 paired launches); `ED-138` fixed, `ED-139`
    open. A container `icelatte` of `icelattedb/icelatte:0.1.0-alpha.2` runs on
    this machine since 16:29 MSK — not this session's, left alone.
    **The human gate's report** (the audit's second stage, UI/UX, hands-on
    with the owner): `HUMAN-GATE-REPORT-2026-12-20.md` in the same folder,
    sealed 17:11 MSK, its evidence under `evidence/human-gate/` (two
    screenshots, five pty probes). H1 (high): the worded `schema plan` is
    unreadable on a narrow terminal — the table is never narrower than its
    widest cell and the terminal breaks it; the gate asks for a designed
    presentation layer, not a width patch. H2 (high): Down in the shell walks
    the history backwards and clears the line — `History::forward`
    (`cli/src/lineedit.rs`) steps to the older entry; no test ever pressed
    `DOWN`. H3 (high): `help`, `--help` and `status --help` are dead ends in a
    session; nothing names `.help`. H4: the session drops the trust-boundary
    prose the one-shot has (`user`, `audit`); two help vocabularies; one-shot
    concepts in a session's refusals; `history 999` prints nothing; no help
    per verb; `exit`/`quit` unknown. **Every finding verified against the
    tree and the evidence the same day; triaged as `DEC-68`, scheduled
    `T-430.13`–`T-430.22`.** The auditor's session is closed for the day.
3. **`DEC-66` (2026-12-18): pre-releases are labelled and nothing is `latest`
   before `1.0.0`.** **Withdrawn by `DEC-67` (2026-12-19):** the release of `0.1.0-alpha.2`, its
   images and its organization no longer exist; what follows is the record of
   how it was published, and the next cut repeats it under the new names. The README and the Installation page name `0.1.0-alpha.2`
   in every command; `docker/compose.yaml` requires `ICELATTE_VERSION`;
   `push-image.sh` tags `latest` only for a version without a pre-release
   label; `VERSIONING.md` §5–§6 and the survey carry the amendment; `ci_workflow`
   holds README = Installation page = one version, and no `latest`. On GHCR the `latest` versions are gone; on Docker
   Hub `latest` and `latest-dev` remain — `ED-129`. **Published 2026-12-18 12:02 UTC as a Pre-release** (by the owner;
   `latest` answers 404, as DEC-66 means), with its discussion
   `orgs/icelatte-io/discussions/1` (Announcements). Checked the same day
   from here, on the published names: the README's command installed the
   three binaries into a scratch HOME (checksum matched, `0.1.0-alpha.2`,
   static); `SHA256SUMS` over the eight assets; a Host from what was
   installed answered the tool over TCP with STARTTLS and stopped clean; a
   wrong version is refused in so many words; `icelattedb/icelatte:0.1.0-alpha.2`
   pulled by name passed `check-image.sh` (binaries = the archive's) and
   `check-compose.sh`; the Compose file refuses without the version. The GHCR package is public since 2026-12-18 (the owner enabled public
   packages under the organization's Settings → Packages → Package creation,
   then changed the package's visibility): an anonymous pull of
   `ghcr.io/icelatte-io/icelatte:0.1.0-alpha.2` works, the same digest as on
   Docker Hub (`sha256:5aba054d…`). Docker Hub's `latest` and `latest-dev` are gone too (the
   owner, 2026-12-18; `ED-129` closed). The Docker Hub overview was empty —
   never handed over when the repository was made; its source is
   `docker/hub-overview.md` (names the version; the owner pastes it — `ED-130`).
   The auditor's kit waits on `ED-125`. At the next cut the README and the Installation page move to the
   version being cut (`VERSIONING.md` §6 step 2); the owner's fixes come
   first. `v0.1.0-alpha.2` is cut (run #229 green); `main`
   carries `0.1.0-alpha.3`.
4. **IANA User Port application — remind the owner in every report** (the
   owner's direction: track it; submitted once the public sites are ready).
   `icelatte` / `24042/tcp` per `DEC-59`, the service name amended by `DEC-67`
   (the filled copy under `.local-research/iana/` still carries the former name
   until `T-430.10`); until the port is
   assigned, no port is defaulted.
5. **This machine hosts no production instance** (the owner, 2026-12-15):
   every IcelatteDB layout on it is a test's and may be cleaned freely.
6. **What the owner owes the site, later:** a webhook on the repository once
   the site's receiver is deployed, and the publishing of each release after
   its draft is reviewed.
7. **The mailbox of the service accounts** (the owner's choice, 2026-12-17):
   REG.RU's mail hosting carries the former domain — and is to carry `icelatte.io`
   the same way — MX `mxs1.reg.ru` (5),
   `mxs2.reg.ru` (10), SPF, DKIM (`dkim._domainkey`) and DMARC (`p=none`);
   the present Docker ID's address is not recorded here (the former ID's was
   under the former domain). Google Workspace cannot
   be bought from this network (its sign-up answers 404); Zoho's page showed
   the owner sign-in only. One provider holds a domain's MX records at a
   time.

## Session Notes (2026-12-13 → 2026-12-24)

- **2026-12-24, `T-430.24` closed and `T-430.25` built.** The release legs of
  CI found three checks still naming a node by a number — the image's, the
  Compose stack's and the Docker kit's —; they read the tour's node by its
  reference now. In `T-430.25` a test found a real fault before a reviewer
  did: a move indexed the node's name under the new parent before taking it
  out of the old group, so a move back was refused as a taken name. The
  address is resolved by the kernel in the session's context — not on the
  listener thread, as `T-430.24` had left it —; the client crate names a node
  by `Node` (a reference or an address) in every request. Working-tree
  backups: `/tmp/opencode/wip/t43025_wip{1..9}.patch`. A full-suite run made
  while `cargo fmt` or `cargo clippy` ran in the same target directory
  fails its doc tests with `can't find crate` — an artifact of the race, not
  of the tree: run the gates one after another.
- **2026-12-24, the evening — the Site Architect's letters `12` and `13`
  answered (`14`).** The gate reads the included files now, and found nine
  names of `engineering/` in the changelog beyond the one link the site
  walked to. `notices.json` is the site's own file in the contract and in
  the gate; section 8 has the addresses of Markdown and of the `llms` texts.
  Emergenta is an independent research group in the manifest (the site's
  `DEC-29`). Ten embedded blocks on four pages are under the two tags. The
  ruling on a keyword as a name is the site's first way — a sentence: the
  lists are words and not places; a node's name and an alias never equal a
  keyword, a catalog key may. The site was warned that `T-430.26` changes
  the script's lists (verbs in their sentence form, and a class of
  introducers); the core owes it a letter the day they move.

- **2026-12-23, `T-430.23` and `T-430.24`.** The contract of node addressing is in the
  four specifications (`5345c61`). The reference is implemented end to end; three
  readings were decided on the way and are recorded in the task's row for the reviewer
  (the records name a node by its reference; the unnamed node's name is `n` and the
  reference's digits; a request carries a handle). A seeded source of references answers
  from the seed and the position, never below the floor it is asked with — the first
  design, a counter per source, drew a held reference again after a reopen, and a
  position from the slot watermark drew one again after a rollback; both were found by
  the suite. A mechanical rewrite of the CLI's tests by a pattern left half of them
  wrong (a reference given twice, a parent that was not there); `grammar_golden.rs`,
  `shell.rs` and `client_mode.rs` were taken back from `main` and migrated by hand.
  The pages and `examples/` name nodes by the references they give — a fuller prose,
  with paths and aliases, is `T-430.26`'s. The address book's four frame types are of
  the registry and refused by name until `T-430.25` serves them. Working-tree
  backups of the task as it went: `/tmp/opencode/wip/t43024_wip{1,2,3}.patch`.

- **2026-12-20, the session restarted after the workspace folder took the new
  name:** nothing was lost — tree clean at `4964161`, `main` == `origin/main`,
  CI green. A renamed folder ends a session's binding to it: the session is
  opened in the new path. The rename of `T-430.10` had rewritten one sentence
  of this file that spoke *about* the former name into a tautology (item 7);
  repaired — a mechanical rename does not know which sentences mean the name
  and which mention it. The probes of `T-430.11` ran under scratch bases from
  a script whose `trap` stops the Host and removes the scratch
  (`/tmp/opencode/t43011-probe*.sh`); the Auditor's container was left alone.
  The workspace suite runs detached by `tools/mutation/stress.sh 1` (180 s
  here, 145 test binaries) and is polled by `wait_on.sh stress 60`; a kernel
  change gets the local run as well as CI's.
- **2026-12-17, a power break, and the resume:** nothing tracked was lost — tree
  clean, `main` == `origin/main`, CI #213 green, no Host or unit left
  running. `/tmp/opencode` was wiped: the mutation copy, the CI repro scripts and
  the scratch reports of `T-426`/`T-427` are gone and are rebuilt by their own
  tools (`mutsync.sh` first). `.reports/` and the mailbox are intact. The local
  `target/` was not re-verified after the cut.

- **The owner's direction of 2026-12-20 on reports:** every task number in a report
  carries a few words of what the task is — never a naked `T-NNN`; the owner reads the
  report as a human, not as the ledger.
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
  (another checkout of the former name on this machine) was running throughout; it holds that checkout's databases.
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
