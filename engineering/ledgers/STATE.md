# STATE — Current Session Handoff (Volatile)

> Updated: 2026-12-13 · Concise volatile handoff state only (durable rules live in `AGENTS.md`,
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
- **Aligned execution sequence (AGENTS rule 16):**
  `M0–M3 (complete, in review) → M4.1 (complete) → M4.2 (T-420..T-425 in review; T-426..T-430) → M4.3 (T-431..T-439, SDKs & gateways) → M5 (T-500, T-500.1, T-501..T-504.3, T-505, hardening & V1.0.0 Supervisor gate) → M6 (T-601..T-606, sharding, post-V1)`.

## Immediate Next Actions

1. Submit the IANA User Port application (`icelatte` / `24042/tcp`) following
   `engineering/IANA-PORT-REGISTRATION.md` (filled local copy in `.local-research/iana/`;
   1–2 month Expert Review lead time).
2. Continue `M4.2` in strict ascending order: `T-426 → T-427 → T-428 → T-429` (after `SQ-88` DEC) `→ T-430`.
3. Review `T-420` (Supervisor); owner decides on a task tag and on the open `T-420` items
   (`SQ-87`, `ED-105`–`ED-114` in `engineering/ledgers/BACKLOG.md`).
4. The first `v…` tag cut after `T-420` is the first release with a documentation bundle:
   the documentation site's first end-to-end fetch is against it.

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
