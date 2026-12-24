"""T-430.26 mutants: the sentence — the lexer, the fixed order of the slots,
the comma as the one separator, a string as one value, an attribute list read
as pairs to the end of the line, what a sentence says beyond its words, and
what a terminal shows beside a reference (`engineering/ledgers/TASKS.md`
T-430.26; SPEC-02 §12.67). Each oracle is the test that holds the rule the
mutant breaks, and runs wherever the suite runs.
"""

GOLDEN = ["cargo", "test", "-p", "icelatte-cli", "--test", "sentence_golden"]
DUAL = ["cargo", "test", "-p", "icelatte-cli", "--test", "client_mode", "the_path_rides"]
PARITY = ["cargo", "test", "-p", "icelatte-cli", "--test", "client_mode", "both_modes_produce"]
SHELL = ["cargo", "test", "-p", "icelatte-cli", "--test", "shell"]
TERMINAL = [
    "cargo", "test", "-p", "icelatte-cli", "--test", "presentation",
    "on_a_terminal_a_node",
]

SENTENCE = "cli/src/sentence.rs"
COMPILE = "cli/src/compile.rs"
OUTPUT = "cli/src/output.rs"
READ = "cli/src/read.rs"
COMMAND = "cli/src/command.rs"

MUTANTS = [
    # -- the lexer -----------------------------------------------------------
    # A string is split at its edges like a bare word.
    ("L01", SENTENCE,
     "        if crate::syntax::is_string(middle) {\n            out.push(Tok::Str(",
     "        if false {\n            out.push(Tok::Str(",
     GOLDEN),
    # A trailing bracket is not a token of its own.
    ("L02", SENTENCE,
     "        let edge = rest.len() - rest.trim_end_matches([',', ')']).len();",
     "        let edge = rest.len() - rest.trim_end_matches([',']).len();",
     GOLDEN),
    # A leading comma does not open a token.
    ("L03", SENTENCE,
     "        while let Some(after) = rest.strip_prefix('(').or_else(|| rest.strip_prefix(',')) {",
     "        while let Some(after) = rest.strip_prefix('(') {",
     GOLDEN),
    # -- the slots -----------------------------------------------------------
    # A slot that may be absent is read as present when the line ends.
    ("S01", SENTENCE,
     "            if slot.required || !cursor.at_end() {",
     "            if slot.required || cursor.at_end() {",
     GOLDEN),
    # A required slot is not required.
    ("S02", SENTENCE,
     "        if !given {\n            if slot.required {",
     "        if !given {\n            if false {",
     GOLDEN),
    # An introducer is given by its first word alone.
    ("S03", SENTENCE,
     "        let given = rest.len() >= slot.intro.len() && agrees(slot.intro.len());",
     "        let given = !rest.is_empty() && agrees(1);",
     GOLDEN),
    # An optional slot that is not given ends the walk: nothing after it is read.
    ("S04", SENTENCE,
     "            if cursor.at_end() {\n                cursor.next.push(Next::Word(slot.intro[0]));\n            }\n            index += 1;\n            continue;",
     "            return Err(Stop::End(format!(\"`{}` is missing\", said(slot))));",
     GOLDEN),
    # What stands after the last slot is not refused.
    ("S05", SENTENCE,
     "    if cursor.at_end() {\n        Ok(held)\n    } else {\n        Err(Stop::Failed(leftover(verb, cursor, &held)))\n    }",
     "    let _ = cursor;\n    Ok(held)",
     GOLDEN),
    # A slot out of its order is not named.
    ("S06", SENTENCE,
     "    if let Some(slot) = verb.slots.iter().find(|slot| opens(slot)) {",
     "    if let Some(slot) = verb.slots.iter().find(|slot| opens(slot) && false) {",
     GOLDEN),
    # A word the sentence keeps for a later slot is taken as a value.
    ("S07", SENTENCE,
     "            Some(Tok::Word(word)) if guard.contains(&word.as_str()) => {",
     "            Some(Tok::Word(word)) if guard.contains(&word.as_str()) && false => {",
     GOLDEN),
    # -- lists, pairs and rows -----------------------------------------------
    # The comma separates nothing: a list has one item.
    ("P01", SENTENCE,
     "            while cursor.comma() {\n                cursor.take();\n                values.push(cursor.value(slot, &[])?);\n            }\n            Value::List(values)",
     "            while false {\n                cursor.take();\n                values.push(cursor.value(slot, &[])?);\n            }\n            Value::List(values)",
     GOLDEN),
    # A parenthesised list closes without its bracket.
    ("P02", SENTENCE,
     "            cursor.punct(&Tok::Open, slot)?;\n            let mut values = vec![cursor.value(slot, &[])?];\n            while cursor.comma() {",
     "            let mut values = vec![cursor.value(slot, &[])?];\n            while cursor.comma() {",
     GOLDEN),
    # A vector's assignment is read as a scalar's.
    ("P03", SENTENCE,
     "                if matches!(cursor.peek(), Some(Tok::Word(word)) if word == \"for\") {",
     "                if matches!(cursor.peek(), Some(Tok::Word(word)) if word == \"keys\") {",
     GOLDEN),
    # The literal word after `for` is not checked.
    ("P04", SENTENCE,
     "                    cursor.word(\"keys\")?;",
     "                    cursor.take();",
     GOLDEN),
    # The separator of an attribute list is read as an attribute.
    ("P05", SENTENCE,
     "                if !cursor.comma() {\n                    break;\n                }\n                cursor.take();\n                after_comma = true;",
     "                if !cursor.comma() {\n                    break;\n                }\n                after_comma = true;",
     GOLDEN),
    # A row that opens with a bare number skips nothing.
    ("P06", SENTENCE,
     "    Ok(Row { skip, cells })",
     "    Ok(Row { skip: 0, cells })",
     GOLDEN),
    # A row's cells end at the first comma.
    ("P07", SENTENCE,
     "        cells.push((attr, value));\n        if !cursor.comma() {",
     "        cells.push((attr, value));\n        if true {",
     GOLDEN),
    # -- a target, a kernel --------------------------------------------------
    # `graph <key>` is read as a node's address.
    ("K01", SENTENCE,
     "            if first == \"graph\" {",
     "            if first == \"node\" {",
     GOLDEN),
    # A kernel is refused its `latest`.
    ("K02", SENTENCE,
     "            if first == \"latest\" {",
     "            if first == \"first\" {",
     GOLDEN),
    # `top` takes any count.
    ("K03", SENTENCE,
     "                if count.is_empty() || !count.chars().all(|c| c.is_ascii_digit()) {",
     "                if false {",
     GOLDEN),
    # -- what a sentence says beyond its words --------------------------------
    ("C01", SENTENCE,
     "            if held.contains_key(\"state\") && !held.contains_key(\"type\") {",
     "            if false {",
     GOLDEN),
    ("C02", SENTENCE,
     "        \"create-node\" if !held.contains_key(\"parent\") && !held.contains_key(\"graph\") => {",
     "        \"create-node\" if false => {",
     GOLDEN),
    ("C03", SENTENCE,
     "            if held.contains_key(\"of\") && held.contains_key(\"under\") {",
     "            if false {",
     GOLDEN),
    ("C04", SENTENCE,
     "                && keys.len() != values.len()\n            {\n                return Err(refused(format!(\n                    \"`for keys ( … )` and `values ( … )`: {}\",",
     "                && false\n            {\n                return Err(refused(format!(\n                    \"`for keys ( … )` and `values ( … )`: {}\",",
     GOLDEN),
    # -- the usage and the help ----------------------------------------------
    ("U01", SENTENCE,
     "        if !slot.required {\n            said.push('[');\n        }\n        slot_usage(&mut said, slot);",
     "        if false {\n            said.push('[');\n        }\n        slot_usage(&mut said, slot);",
     GOLDEN),
    ("U02", SENTENCE,
     "        if !slot.required {\n            said.push(']');\n        }",
     "        if false {\n            said.push(']');\n        }",
     GOLDEN),
    # -- the compile ---------------------------------------------------------
    # `with cascade` is lost.
    ("M01", COMPILE,
     "            if line.has(\"cascade\") {\n                words.switch(\"cascade\");\n            }",
     "            if false {\n                words.switch(\"cascade\");\n            }",
     PARITY),
    # (A guard's predicate call — `with predicate 'attr_cmp(…)'` — is refused
    # twice: by the compile, and again by the handler of the frame, which
    # names the call the same way; a mutant of either check alone survives,
    # so neither is listed.)
    # A column cursor loses its by_state selector.
    ("M03", COMPILE,
     "            words.flag(\"state\", &format!(\"{node_type},{state}\"));",
     "            let _ = (node_type, state);",
     PARITY),
    # A key-aligned cursor's scope is lost.
    ("M04", COMPILE,
     "        words.flag(\"scope\", &format!(\"node:{node}\"));",
     "        let _ = node;",
     PARITY),
    # `aggregate <fn>` is not the frames' `agg:<fn>`.
    ("M05", COMPILE,
     "                Some(function) => format!(\"agg:{function}\"),",
     "                Some(function) => format!(\"aggregate:{function}\"),",
     PARITY),
    # Cells without keys take the first key, not the next ones.
    ("M06", COMPILE,
     "        .map(|(value, key)| (key.and_then(|k| k.parse().ok()), value.clone()))",
     "        .map(|(value, key)| (key.and_then(|k| k.parse().ok()).or(Some(0)), value.clone()))",
     PARITY),
    # -- what a terminal shows -----------------------------------------------
    ("T02", READ,
     "    if !out.is_terminal() || out.is_json() {",
     "    if true {",
     TERMINAL),
    ("T03", OUTPUT,
     "        Some(beside) if !beside.is_empty() =>",
     "        Some(beside) if beside.is_empty() =>",
     TERMINAL),
    # -- the session's own refusals -------------------------------------------
    ("R01", COMMAND,
     "        CliError::Usage(if mode == Mode::Shell {\n            session_refusal(words, &usage)\n        } else {",
     "        CliError::Usage(if false {\n            session_refusal(words, &usage)\n        } else {",
     SHELL),
]
