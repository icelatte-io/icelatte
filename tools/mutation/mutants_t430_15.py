"""T-430.15 mutants: in a session, help is a word and the refusals speak of
the session — `cli/src/command.rs` (`<command> --help` as the usage, a line
that begins with a dash, the verbs of the Host's files, the nearest command)
and `cli/src/shell.rs` (`help`, `exit` and `quit` as words, the completion).
The oracles are the unit tests of the two modules and the test of a session
that replays the audit's probes (`in_the_shell_help…`).
"""

ORACLE = [
    "sh",
    "-c",
    "cargo test -p icelatte-cli --bin icelatte-cli && cargo test -p icelatte-cli --test shell in_the_shell_help",
]
COMMAND = "cli/src/command.rs"
SHELL = "cli/src/shell.rs"

MUTANTS = [
    # `<command> --help` is not the usage.
    ("H01", COMMAND, "    if rest.iter().any(|word| word == \"--help\" || word == \"-h\")", "    if false && rest.iter().any(|word| word == \"--help\" || word == \"-h\")", ORACLE),
    # A line that begins with a dash is not the session's refusal.
    ("H02", COMMAND, "        if verb.starts_with('-') {", "        if verb.starts_with(\"--no-such-flag\") {", ORACLE),
    # `user` is not known as a verb of the Host's files.
    ("H03", COMMAND, "        \"user\" => Some(", "        \"no-such-verb\" => Some(", ORACLE),
    # Nothing is near.
    ("H04", COMMAND, "        let near = distance <= candidate.len().clamp(1, 3);", "        let near = false;", ORACLE),
    # The distance counts a match as a step.
    ("H05", COMMAND, "            row[j + 1] = (row[j] + 1).min(kept + 1).min(previous + cost);", "            row[j + 1] = (row[j] + 1).min(kept + 1).min(previous + 1);", ORACLE),
    # A script's line keeps the one-shot's phrase for an unknown command.
    ("H06", COMMAND, "                \"unknown command `{other}`; `icelatte-cli --help` lists the commands\"", "                \"unknown command `{other}`; try --help\"", ORACLE),
    # `exit` and `quit` are not words.
    ("H07", SHELL, "        \"exit\" | \"quit\" if words.len() == 1 => return Ok(Control::Quit),", "        \"no-exit\" | \"no-quit\" if words.len() == 1 => return Ok(Control::Quit),", ORACLE),
    # `help` is not a word.
    ("H08", SHELL, "        \"help\" | \"?\" | \"-h\" | \"--help\" => {", "        \"no-help\" | \"?\" | \"-h\" | \"--help\" => {", ORACLE),
    # The completion keeps the session's words apart.
    ("H09", SHELL, "    all.extend(command::SESSION_WORDS.iter().map(|w| w.to_string()));", "    all.extend(Vec::<String>::new());", ORACLE),
    # `.help <command>` is not the usage.
    ("H10", SHELL, "            [verb] => help_of(verb, out, sink),", "            [verb] => Ok(Control::Continue),", ORACLE),
]
