"""T-427 (the shell on a terminal, and the theme of a terminal) mutants:
`cli/src/lineedit.rs`, `cli/src/output.rs`, `cli/src/shell.rs`.

Two commands: `L` runs the unit tests of the library and the binary (the
decoder, the line, the history, the table, the completion's pure parts); `S`
runs the shell's integration tests — the piped ones and the ones that drive a
pseudo-terminal and read what it shows.

Not mutated, and why:
  - `hide` writing `ESC [ J` (erase to the end of the screen) for `ESC [ K`
    (to the end of the row): the same on a line that fits one row, which is
    every line the tests draw — equivalent there, and a wrapped line is no
    test's (gaps.toml says so);
  - `RawMode` leaving `ECHO` on: the kernel's echo is overwritten by the
    redraw that follows every key — the screen is the same;
  - `readable` answering true unconditionally: caught by the pushed-watch test
    (the wire is never polled while a key is waited for), but as a hang of the
    test's eight seconds rather than an assertion — left out.
  - `draw` forgetting how much it drew (`drawn`, `drawn_at`): on a line that
    fits one row the prompt's row is the cursor's whatever the cursor's
    column — the fields matter only to a wrapped line;

Survivors of the first run, and what closed them: a cursor drawn one
column off (L21) was nothing's — the line edited right whatever the screen's
cursor said — until the test read the cursor's column; and `--kinds` (H11)
ran under the unit tests, which cannot reach the routing: it runs with the
shell's tests now.
"""

L = ["cargo", "test", "-p", "icelatte-cli", "--lib", "--bin", "icelatte-cli"]
S = ["cargo", "test", "-p", "icelatte-cli", "--test", "shell"]

LE = "cli/src/lineedit.rs"
OU = "cli/src/output.rs"
SH = "cli/src/shell.rs"

MUTANTS = [
    # The decoder.
    ("L01", LE, "            0x0D | 0x0A => Some(Key::Enter),\n",
     "            0x0D => Some(Key::Enter),\n            0x0A => Some(Key::Unknown),\n", L),
    ("L02", LE, "            0xC2..=0xDF => self.character_start(byte, 2),\n",
     "            0xC2..=0xDF => self.character_start(byte, 1),\n", L),
    ("L03", LE, "                if !(0x40..=0x7E).contains(&last) {\n",
     "                if !(0x40..=0x7A).contains(&last) {\n", L),
    ("L04", LE, "            0x08 | 0x7F => Some(Key::Backspace),\n",
     "            0x08 | 0x7F => Some(Key::Delete),\n", L),
    # The line.
    ("L05", LE, "            self.at -= 1;\n            self.text.remove(self.at);\n",
     "            self.text.remove(self.at.saturating_sub(1));\n", L),
    ("L06", LE, "        while start > 0 && !self.text[start - 1].is_whitespace() {\n",
     "        while false && start > 0 && !self.text[start - 1].is_whitespace() {\n", L),
    ("L07", LE, "    pub fn kill_to_end(&mut self) {\n        self.text.truncate(self.at);\n",
     "    pub fn kill_to_end(&mut self) {\n        self.text.clear();\n", L),
    # The history.
    ("L08", LE, "                line.replace(&std::mem::take(&mut self.draft));\n",
     "                line.replace(\"\");\n", L),
    ("L09", LE, "        if entry.is_empty() || self.entries.last().is_some_and(|last| last == entry) {\n",
     "        if entry.is_empty() {\n", L),
    ("L10", LE, "        None => home()?.join(\".local/state\"),\n",
     "        None => home()?.join(\".local/share\"),\n", S),
    ("L11", LE, "        if !self.fresh {\n            return Ok(());\n        }\n        self.fresh = false;\n",
     "        self.fresh = false;\n", S),
    # Completion's pure parts.
    ("L12", LE, "            if !other[at..].starts_with(ch) {\n",
     "            if false && !other[at..].starts_with(ch) {\n", L),
    ("L13", LE, "            lines.push_str(\"  \");\n", "            lines.push_str(\" \");\n", L),
    # The keys as the editor applies them.
    ("L14", LE, "            Key::Backspace => {\n                self.line.backspace();\n",
     "            Key::Backspace => {\n                self.line.delete();\n", S),
    ("L15", LE, "            Key::Up if self.committed.is_empty() => {\n                self.history.back(&mut self.line);\n",
     "            Key::Up if self.committed.is_empty() => {\n                self.history.forward(&mut self.line);\n", S),
    ("L16", LE, "            Key::Eof if self.line.is_empty() && self.committed.is_empty() => Action::Eof,\n",
     "            Key::Eof if false => Action::Eof,\n", S),
    ("L17", LE, "        if let Some(without) = typed.strip_suffix('\\\\')\n",
     "        if let Some(without) = typed.strip_suffix('/')\n", S),
    ("L18", LE, "            && split_line(1, &format!(\"{}{without}\", self.committed)).is_ok()\n",
     "            && true\n", S),
    ("L19", LE, "                // Nothing completes it: the word stands as it was typed.\n                self.put(&word);\n",
     "                // Nothing completes it: the word stands as it was typed.\n", S),
    ("L20", LE, "                if !in_list && !one.ends_with('=') {\n",
     "                if false && !in_list && !one.ends_with('=') {\n", S),
    ("L21", LE, "        let _ = write!(shown, \"\\x1b[{}G\", col + 1);\n",
     "        let _ = write!(shown, \"\\x1b[{}G\", col);\n", S),
    # The theme and the table.
    ("O01", OU, "        if terminal && !no_color && std::env::var_os(\"NO_COLOR\").is_none() {\n",
     "        if terminal && !no_color {\n", S),
    ("O02", OU, "        if terminal && !no_color && std::env::var_os(\"NO_COLOR\").is_none() {\n",
     "        if terminal && std::env::var_os(\"NO_COLOR\").is_none() {\n", S),
    ("O03", OU, "        self.theme = if self.colour_allowed {\n            theme\n        } else {\n            Theme::Plain\n        };\n",
     "        self.theme = theme;\n", L),
    ("O04", OU, "                let names = rows.next().filter(|_| self.headers);\n",
     "                let names = rows.next();\n", L),
    ("O05", OU, "                    if named {\n                        line = self.theme.bold(&line);\n                    }\n",
     "                    if false {\n                        line = self.theme.bold(&line);\n                    }\n", L),
    ("O06", OU, "                    if named && let Some(rule) = self.theme.rule(&widths) {\n",
     "                    if false && let Some(rule) = self.theme.rule(&widths) {\n", L),
    ("O07", OU, "                    .join(\"  \"),\n", "                    .join(\" \"),\n", L),
    ("O08", OU, "            Self::Colour => format!(\"\\x1b[2m{text}\\x1b[0m\"),\n",
     "            Self::Colour => format!(\"\\x1b[1m{text}\\x1b[0m\"),\n", L),
    # The shell.
    ("H01", SH, "        TxnPrompt::Open => \" (txn)\",\n", "        TxnPrompt::Open => \" *\",\n", S),
    ("H02", SH, "    let (events, notices) = session.poll_live(POLL_PUSH)?;\n",
     "    let (events, notices) = session.poll_live(Duration::ZERO)?;\n", S),
    ("H03", SH, "            if settings.timing {\n", "            if false {\n", S),
    ("H04", SH, "            if !settings.terminal {\n", "            if false {\n", S),
    ("H05", SH, "            if theme == Some(Theme::Colour) && !out.colour_allowed() {\n",
     "            if false {\n", S),
    ("H06", SH, "            \"on\" => *value = true,\n", "            \"on\" => *value = false,\n", S),
    ("H07", SH, "        .find(|word| word.starts_with(\"--\"))\n",
     "        .find(|word| word.starts_with(\"--nothing\"))\n", S),
    ("H08", SH, "        .filter(|value| value.starts_with(last))\n",
     "        .filter(|_| true)\n", L),
    ("H09", SH, "    if micros < 1_000 {\n", "    if micros < 100 {\n", L),
    ("H10", SH, "    let mut all: Vec<String> = command::VERBS.iter().map(|v| v.to_string()).collect();\n",
     "    let mut all: Vec<String> = Vec::new();\n", L),
    ("H11", SH, "        Some(\"--kinds\") => return list_values(word, &EVENT_KINDS),\n",
     "        Some(\"--kinds\") => return Vec::new(),\n", S),
]
