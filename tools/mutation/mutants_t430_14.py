"""T-430.14 mutants: the terminal presentation — `cli/src/present.rs` (the
width, the columns, the wrapper, the layouts, the card), `cli/src/output.rs`
(the width of a process's stream, the layouts of a table, the empty list, the
wrapped note), `cli/src/planner.rs` (the plan as cards) and `cli/src/shell.rs`
(the width read again before each answer). The oracles are the unit tests of
the three modules and the tests of the terminal (`presentation`, `shell`).

Not mutated, and why:
  - `take`'s edge (a wide character never cut in half): held by the wrapper's
    own test through `wrap`, which is the only caller;
  - the words of the messages and of `no rows`: held as they are by the tests.
"""

ORACLE = [
    "sh",
    "-c",
    "cargo test -p icelatte-cli --lib && cargo test -p icelatte-cli --test presentation && cargo test -p icelatte-cli --test shell on_a_terminal_the_shell_lays",
]
PRESENT = "cli/src/present.rs"
OUTPUT = "cli/src/output.rs"
PLANNER = "cli/src/planner.rs"
SHELL = "cli/src/shell.rs"

MUTANTS = [
    # The wrapper.
    ("P01", PRESENT, "            if size < room {", "            if true {", ORACLE),
    ("P02", PRESENT, "        while columns(rest) > room {", "        while false {", ORACLE),
    ("P03", PRESENT, "    if wide {", "    if false {", ORACLE),
    ("P04", PRESENT, "    if code < 0x20 || (0x7F..0xA0).contains(&code) || (0x0300..=0x036F).contains(&code) {", "    if false {", ORACLE),
    # The width.
    ("P05", PRESENT, "        && number > 0\n    {", "        && false\n    {", ORACLE),
    ("P06", PRESENT, "    (ok && size.ws_col > 0).then_some(size.ws_col as usize)", "    (ok).then_some(size.ws_col as usize)", ORACLE),
    # The layouts by fit.
    ("P07", PRESENT, "    if natural.iter().sum::<usize>() + gaps <= width {", "    if true {", ORACLE),
    ("P08", PRESENT, "    if floor + gaps > width {", "    if false {", ORACLE),
    ("P09", PRESENT, "        if asks[col] <= room {", "        if true {", ORACLE),
    # The card.
    ("P10", PRESENT, "    let status_fits = wrapped.len() == 1 && columns(&first) + 2 + columns(status) <= width;", "    let status_fits = true;", ORACLE),
    ("P11", PRESENT, "        let after = room.saturating_sub(lead).max(1);", "        let after = room;", ORACLE),
    # The stream.
    ("O01", OUTPUT, "            width: terminal\n                .then(|| crate::present::width(libc::STDOUT_FILENO))\n                .flatten(),", "            width: None,", ORACLE),
    ("O02", OUTPUT, "            if !self.is_json() && self.terminal && self.headers {", "            if false {", ORACLE),
    ("O03", OUTPUT, "                    (crate::present::Layout::Wrapped(_), Some(_)) => {", "                    (crate::present::Layout::Wrapped(_), None) => {", ORACLE),
    ("O04", OUTPUT, "                    (crate::present::Layout::Cards, Some(width)) => {", "                    (crate::present::Layout::Cards, Some(width)) if width == 0 => {", ORACLE),
    ("O05", OUTPUT, "        let Some(width) = self.width else {\n            self.note(text);", "        let Some(width) = None::<usize>.or(self.width).filter(|_| false) else {\n            self.note(text);", ORACLE),
    ("O06", OUTPUT, "                            let apart = width.saturating_sub(lead) < 8;", "                            let apart = false;", ORACLE),
    # The plan as cards, and the shell's reading of the width.
    ("L01", PLANNER, "            if let (Some(width), false) = (out.width(), layout == crate::present::Layout::Aligned) {", "            if let (Some(width), false) = (out.width(), layout != crate::present::Layout::Aligned) {", ORACLE),
    ("S01", SHELL, "        out.set_width(width);", "        out.set_width(None);", ORACLE),
]
