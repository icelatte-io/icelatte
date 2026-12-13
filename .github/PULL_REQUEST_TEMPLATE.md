## Summary

<!-- Describe what changed and why. -->

## Related issue or discussion

<!-- Cite the accepted issue (e.g., Closes #123) or Discussion link. -->

## Contract impact

<!-- State "None" or cite the specification section and Decision Entry (DEC-NN). -->

## Verification

<!-- List the commands run and the functional tests added or updated. -->

## AI assistance disclosure

<!-- State "None", or name the tools used and describe how the output was reviewed and tested. -->

## Checklist

- [ ] Linked to an accepted issue (or scoped to a bug or documentation fix)
- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` passes, including functional tests covering the change
- [ ] `python3 tools/docs/docs.py check` passes (and `docs/` updated if user-visible behavior changed)
- [ ] `CHANGELOG.md` updated under *Unreleased* if the change is user-visible
- [ ] Every changed line is understood, verified, and disclosed above if AI-assisted (see `GOVERNANCE.md`)
