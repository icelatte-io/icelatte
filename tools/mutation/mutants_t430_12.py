"""T-430.12 mutants: the refusal of the catalog is journaled —
`Kernel::authorize_schema_read` in `crates/icelatte-tx/src/kernel.rs` (ED-140;
SPEC-01 §14 P9, SPEC-03 §9.12a). The oracle is `kernel_authz`, whose two tests of
T-430.12 hold the record — committed, a unit of one, a deny, the read, the
subject, no scope, the catalog — and the journal across a checkpoint and a
reopen.

Not mutated, and why:
  - the conflict clock over a unit of decisions alone (DEC-55): `commit_unit`
    and the replay's count, mutated in T-528 (`mutants_t528.py`);
  - the words of the refusal: the tests hold them by the code and a fragment.
"""

TX = ["cargo", "test", "-p", "icelatte-tx", "--test", "kernel_authz"]
KERNEL = "crates/icelatte-tx/src/kernel.rs"

MUTANTS = [
    # The record is built and dropped: the refusal leaves nothing in the journal.
    ("K01", KERNEL, '                None,\n            );\n            self.commit_unit(vec![record])\n                .map_err(|e| KernelError::new(codes::INTERNAL, "", e.to_string()))?;', '                None,\n            );\n            drop(record);', TX),
    # The decision says allow.
    ("K02", KERNEL, '                subject,\n                false,\n                &crate::authz::Checked {\n                    command: "SCHEMA_READ",', '                subject,\n                true,\n                &crate::authz::Checked {\n                    command: "SCHEMA_READ",', TX),
    # The record names another read.
    ("K03", KERNEL, 'command: "SCHEMA_READ",', 'command: "NODE_READ",', TX),
    # The record names the trusted host, not the subject refused.
    ("K04", KERNEL, '                subject,\n                false,\n                &crate::authz::Checked {\n                    command: "SCHEMA_READ",', '                &Subject::trusted("host"),\n                false,\n                &crate::authz::Checked {\n                    command: "SCHEMA_READ",', TX),
    # A scope the catalog never asked for.
    ("K05", KERNEL, '                    scopes: Vec::new(),\n                    targets: vec![String::from("the catalog")],', '                    scopes: vec!["read_subtree"],\n                    targets: vec![String::from("the catalog")],', TX),
    # The catalog is never refused.
    ("K06", KERNEL, "        if graphs.as_ref().is_some_and(BTreeSet::is_empty) {", "        if false {", TX),
    # The refusal carries another code.
    ("K07", KERNEL, '            return Err(KernelError::new(\n                codes::FORBIDDEN,\n                "the catalog is read by a subject with a grant",', '            return Err(KernelError::new(\n                codes::NOT_FOUND,\n                "the catalog is read by a subject with a grant",', TX),
    # The catalog instead of the graphs: what the subject was refused is lost.
    ("K08", KERNEL, '                    targets: vec![String::from("the catalog")],', '                    targets: Vec::new(),', TX),
]
