"""T-429 (the declarative reconciler, DEC-62) mutants:
`crates/icelatte-schema/src/reconcile.rs` and `cli/src/schema.rs`.

Two commands: the library's tests (`LR`: catalogs built by hand, every
compiled op held to the validator), and the command's (`LI`: through the
binary, embedded). Both modes of the command are `client_mode`'s parity
test's.

Not mutated, and why:
  - the text of each refusal (the `why` strings): asserted by a needle per
    field in `LR`, so a rewording is a failed needle — the ones listed are
    the conditions, not the words;
  - `creates` (the namespace a create op is listed under): every entry is
    asserted by name in `LR`'s `added` lists.

Survivors of the first run, and what closed them: the `lag` flag read as
named whatever the line says (R17), a refusal that did not clear the ops
compiled before it (R24), and a transition declared under another model
(R26) — none had a case; `LR` has the three now.
"""

LR = ["cargo", "test", "-p", "icelatte-schema", "--lib", "reconcile"]
LI = ["cargo", "test", "-p", "icelatte-cli", "--test", "reconcile"]

RE = "crates/icelatte-schema/src/reconcile.rs"
SC = "cli/src/schema.rs"

MUTANTS = [
    ("R01", RE, "                    Some(held) if held.display_name != g.display_name => self.refuse(",
     "                    Some(held) if false => self.refuse(", LI),
    ("R02", RE, "                    None => self.add(declared),\n                    Some(held) if held.density != k.density || held.axis != k.axis => self.refuse(",
     "                    None => self.add(declared),\n                    Some(held) if false => self.refuse(", LR),
    ("R03", RE, "                        if !held.values.contains(value) {", "                        if false {", LI),
    ("R04", RE, "                    let continued = held.fields.len() <= record.fields.len()",
     "                    let continued = held.fields.len() < record.fields.len()", LR),
    ("R05", RE, "        if held.attr_type != declared.attr_type {", "        if false {", LR),
    ("R06", RE, '        if given("required") && held.required != declared.required {',
     '        if given("required") {', LR),
    ("R07", RE, '        if given("monotonicity") && held.monotonicity != declared.monotonicity {',
     '        if false {', LR),
    ("R08", RE, "            && held.codec_override.as_deref() != Some(codec)", "            && false", LR),
    ("R09", RE, "                    } else if !missing.is_empty() {", "                    } else if false {", LR),
    ("R10", RE, "                    if held.kind != set.kind {", "                    if false {", LR),
    ("R11", RE, "        if held.class != declared.class {", "        if false {", LR),
    ("R12", RE, "        } else if held.initial != declared.initial {", "        } else if false {", LR),
    ("R13", RE, "                            if held_state.success_terminal != state.success_terminal",
     "                            if false", LR),
    ("R14", RE, "        if held.from != declared.from || held.to != declared.to {", "        if false {", LR),
    ("R15", RE, "        if !same_set(&held.requirements, &declared.requirements) {", "        if false {", LR),
    ("R16", RE, "        if !same_set(&held.actors, &declared.actors) {", "        if false {", LR),
    ("R17", RE, '        if given("lag") {', '        if true {', LR),
    ("R18", RE, '        if given("deadline") {', '        if true {', LR),
    ("R19", RE, "        if held.state_model != declared.state_model {", "        if false {", LR),
    ("R20", RE, "        if held.display_name != declared.display_name {", "        if false {", LR),
    ("R21", RE, "            .filter(|s| !held.attribute_sets.contains(s))", "            .filter(|_| false)", LI),
    ("R22", RE, "                    if required_by.is_empty() {", "                    if true {", LR),
    ("R23", RE, "                .filter(|key| names.is_none_or(|names| !names.contains(key)))",
     "                .filter(|_| true)", LR),
    ("R24", RE, "    if !out.incompatible.is_empty() {\n        // An incompatible edit refuses the spec as a whole.\n        out.ops.clear();",
     "    if false {\n        // An incompatible edit refuses the spec as a whole.\n        out.ops.clear();", LR),
    ("R25", RE, "    a.sort();\n    b.sort();\n    a == b", "    a.sort();\n    b.sort();\n    false", LR),
    ("R26", RE, '        if held.model != declared.model {', '        if false {', LR),
    ("S01", SC, "        if !DECLARATIONS.contains(&(entity.as_str(), verb.as_str())) {", "        if false {", LI),
    ("S02", SC, '            .filter_map(|word| word.strip_prefix("--"))', '            .filter_map(|word| word.strip_prefix("--").map(|_| "nothing"))', LI),
    ("S03", SC, '            ("in_sync", Json::Bool(in_sync)),', '            ("in_sync", Json::Bool(false)),', LI),
    ("S04", SC, "    if !found.incompatible.is_empty() {\n        said_incompatible(&found.incompatible, out);",
     "    if false {\n        said_incompatible(&found.incompatible, out);", LI),
    ("S05", SC, "        let in_sync = found.in_sync();\n        let epoch = if in_sync {",
     "        let in_sync = found.in_sync();\n        let epoch = if false {", LI),
]
