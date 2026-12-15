"""T-428 (the schema plan worded, and the advisor) mutants:
`crates/icelatte-schema/src/advisor.rs` and `txn.rs` (`plan_staged`),
`cli/src/planner.rs`, `cli/src/schema.rs`.

Three commands: the advisor's unit tests (`LA`), the planner's (`LP`: the
narrations built on real schema states), and the command's integration tests
(`LI`: embedded, through a pipe and on a pseudo-terminal). Both modes of the
worded plan are one parity test's (`client_mode`), not a command here: the
narrations are built from the same local staging in both.

Not mutated, and why:
  - `show`'s JSON and text rendering line by line: each field is asserted
    whole in `LP` and `LI` (a missing or renamed field fails the record
    equality), so a rendering mutant is one of those assertions by another
    name — the ones listed are the ones a field equality does not catch;
Survivor of the first run, and what closed it: the order of two groups of
one id (A10) was no test's — the one group met was already in key order —
until the order test met two groups in path order and read them back in key
order.
  - `advise`'s "no advisories" note and `schema advise`'s argument check:
    asserted in `LI` by whole lines, so a mutant there is a rename.
"""

LA = ["cargo", "test", "-p", "icelatte-schema", "--lib", "advisor"]
LP = ["cargo", "test", "-p", "icelatte-cli", "--lib", "planner"]
LI = ["cargo", "test", "-p", "icelatte-cli", "--test", "planner"]

AD = "crates/icelatte-schema/src/advisor.rs"
TX = "crates/icelatte-schema/src/txn.rs"
PL = "cli/src/planner.rs"
SC = "cli/src/schema.rs"

MUTANTS = [
    ("A01", AD, "        .filter(|attribute| !held.contains(&attribute.key))\n", "        .filter(|_| false)\n", LA),
    ("A02", AD, "        AttrType::Enum(named) => named == key,\n", "        AttrType::Enum(named) => named != key,\n", LA),
    ("A03", AD, "        .filter(|set| !carried.contains(&set.key))\n", "        .filter(|_| false)\n", LA),
    ("A04", AD, "        .filter(|rule| !required.contains(&rule.key))\n", "        .filter(|_| false)\n", LA),
    ("A05", AD, "        .filter(|(_, keys)| keys.len() > 1)\n", "        .filter(|(_, keys)| keys.len() > 2)\n", LA),
    ("A06", AD, "                && !left.contains(&state.key)\n", "                && false\n", LA),
    ("A07", AD, "                && transition.timing.lag_ms.is_some()\n", "                && transition.timing.lag_ms.is_none()\n", LA),
    ("A08", AD, "                && !armed.contains(&transition.key)\n", "                && false\n", LA),
    ("A09", AD, "            Self::EnumUnused | Self::RuleDead | Self::PathDuplicate => Severity::Info,\n", "            Self::EnumUnused | Self::RuleDead | Self::PathDuplicate => Severity::Warn,\n", LA),
    ("A10", AD, "    found.sort_by(|a, b| (a.id, &a.key).cmp(&(b.id, &b.key)));\n", "    found.sort_by(|a, b| a.id.cmp(&b.id));\n", LA),
    ("A11", AD, '            Self::GuardNotArmed => "ADV-GUARD-NOT-ARMED",\n', '            Self::GuardNotArmed => "ADV-GUARD-UNARMED",\n', LA),
    ("A12", TX, "        let outcomes = validate_ops(&mut staged, ops);\n        (outcomes, staged)\n", "        let outcomes = validate_ops(&mut staged, ops);\n        (outcomes, self.clone())\n", LI),
    ("P01", PL, '            Some(by) => format!("op {}", by + 1),\n', '            Some(by) => format!("op {by}"),\n', LP),
    ("P02", PL, "                declared.insert((namespace, key.clone()), at);\n", "", LP),
    ("P03", PL, '            format!("{what} is already there: {namespace} `{key}` exists in the live catalog"),\n', '            format!("{what} is already there"),\n', LP),
    ("P04", PL, '            format!("declare it on a line above — `attr create {attr} <type>` — or fix the name"),\n', '            format!("declare it on a line above — `attr create <attr> <type>` — or fix the name"),\n', LP),
    ("P05", PL, "`attr create {attr} <type> --monotonicity increasing`, or `decreasing` — on the line that creates it, or compare something else", "`attr create <attr> <type>`", LP),
    ("P06", PL, "        accepted += 1;\n", "        accepted += 2;\n", LP),
    ("P07", PL, "    changes.sort_by_key(|(kind, _)| registry_order(kind));\n", "", LP),
    ("P08", PL, '            Verdict::Refused { reason, .. } => format!("Refused: {reason}"),\n', '            Verdict::Refused { reason, .. } => format!("Accepted: {reason}"),\n', LP),
    ("P09", PL, "            None if explain || on_terminal => Self::Verbose,\n", "            None if explain => Self::Verbose,\n", LI),
    ("P10", PL, "        if explain && shape == Self::Compact {\n", "        if false && explain && shape == Self::Compact {\n", LP),
    ("P11", PL, "        let (reason, fix) = match typed(ops.len()).and_then(|result| result.error.as_ref()) {\n", "        let (reason, fix) = match typed(ops.len()).and_then(|result| result.error.as_ref()).filter(|_| false) {\n", LP),
    ("P12", PL, '                ("uses", serde_json::json!(narration.uses)),\n', '                ("uses", serde_json::json!(Vec::<String>::new())),\n', LP),
    ("P13", PL, '        format!("{}s {}", self.verb, self.object)\n', '        format!("{} {}", self.verb, self.object)\n', LP),
    ("P14", PL, "    if delta.abs() == 1 {\n", "    if true {\n", LP),
    ("P15", PL, '.unwrap_or_else(|| "refused by the live catalog".to_string())', ".unwrap_or_default()", LP),
    ("S01", SC, 'args.has("explain"), out.on_terminal())', 'args.has("explain"), false)', LI),
    ("S02", SC, "    if shape == planner::Shape::Compact {\n", "    if false && shape == planner::Shape::Compact {\n", LI),
    ("S03", SC, "        icelatte_schema::advisor::advise(&staged.catalog),\n", "        icelatte_schema::advisor::advise(session.catalog()),\n", LI),
]
