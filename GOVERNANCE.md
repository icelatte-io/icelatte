# Governance

IcelatteDB follows a maintainer-gated, contract-driven governance model.
Every change to the codebase, the roadmap, and the written contract passes
through a single decision gate so the architecture stays coherent across
releases.

## Authority and roles

- **Maintainer (project owner):** `@SergioKondratti` — the sole decision gate
  for `main`, releases, milestones, and amendments to the written contract.
- **Contributors:** anyone submitting defect reports, documentation
  corrections, design proposals, or pull requests.
- **Committers:** commit access is not granted by default. The maintainer may
  grant write access to contributors with a sustained record of high-quality
  pull requests and alignment with the contract. Commit access is personal and
  is revoked after 24 months of inactivity (or earlier at the maintainer's
  discretion).
- **Automated tools and coding agents:** agents and automated tools act only
  as implementation delegates operating under a human account. The human
  contributor or maintainer is fully accountable for every submitted commit.

## The contract

IcelatteDB is developed against a frozen written contract indexed in
[DEVELOPMENT.md](DEVELOPMENT.md):

- the constitution (`engineering/MANIFEST.md`),
- the architecture (`engineering/ARCHITECTURE.md`), and
- the four specifications (`SPEC-01` through `SPEC-04`).

Any change that alters database behavior, the wire protocol, the storage
format, or the tool surface requires a formal Decision Entry (`DEC-NN`) in
the owning specification or manifest before or alongside implementation.

The project non-goals ([README.md](README.md#status),
`engineering/MANIFEST.md`) are settled. Proposals that introduce SQL, a query
planner, a JSON type, a document store, a state-write API, arbitrary user code
inside the database, or multi-master distribution are declined.

## Intake and decision flow

- **Bug reports and documentation errors** are opened through GitHub Issues
  using the structured issue forms. Triage follows one pipeline:
  `status:triage` → `status:confirmed` (with severity) → assigned to a
  release milestone → implemented or labelled `help wanted`.
- **Feature ideas and design proposals** start in GitHub Discussions (*Ideas*
  category) rather than as unscheduled issues or pull requests. Each proposal
  receives an explicit decision from the maintainer:
  - **Accepted:** promoted to a tracked issue and assigned to a milestone
    (plus a Decision Entry if the contract changes).
  - **Parked:** recorded visibly as deferred (`status:parked`) without
    blocking the active milestone.
  - **Declined:** closed with a brief rationale.
- **Usage and contribution questions** belong in GitHub Discussions (*Q&A*
  category).
- **Security vulnerabilities** are reported privately; see
  [SECURITY.md](SECURITY.md).

## Roadmap and releases

- Each target release has a dedicated GitHub Milestone following
  [engineering/VERSIONING.md](engineering/VERSIONING.md).
- A public *Roadmap* board tracks scheduled work across *Planned*,
  *In progress*, *Done*, and *Parked*.
- Issues labelled `help wanted` or `good first issue` carry explicit
  acceptance criteria and contract references.
- Release tags (`v*`) are annotated, verified in CI, and immutable once
  pushed.

## Pull requests and merging

- External changes arrive via pull requests from forks targeting `main`.
- Unscheduled feature pull requests are not merged without prior acceptance.
- Merging into `main` requires:
  - passing CI checks (`fmt`, `clippy-test`, `docs`) on an up-to-date branch,
  - linear commit history (no merge commits, no force pushes),
  - resolved review conversations, and
  - maintainer approval (enforced through `.github/CODEOWNERS` and branch
    rulesets).

## AI-assisted contributions

AI-assisted code, tests, and documentation are permitted under four binding
conditions:

1. **Understanding:** the contributor understands every changed line and can
   explain and defend it during review.
2. **Verification:** the contributor has personally built, executed, and
   functionally tested the change.
3. **Accountability:** the contributor assumes full responsibility for
   correctness, licensing, and adherence to the contract.
4. **Disclosure:** AI assistance is disclosed in the pull request description.

Pull requests submitting unreviewed or unverified generated output may be
closed without review.

## Conduct and amendments

All community spaces are governed by [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
This governance policy may be amended by the maintainer through commits to
`main`.
