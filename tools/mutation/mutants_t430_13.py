"""T-430.13 mutants: `History::forward` in `cli/src/lineedit.rs` — Down walks the
history toward the newer entry and gives the draft back at the newest (the third
audit's human gate, H2). The oracle is the unit test of the walk and the test of
the terminal that replays the audit's probe (seven entries, Up five times, then
Down): both fail under each mutant.

Not mutated, and why:
  - `History::back` (Up): unchanged by the task, and covered by the same tests.
"""

WALK = [
    "sh",
    "-c",
    "cargo test -p icelatte-cli --lib history_ && cargo test -p icelatte-cli --test shell the_history_walks_forward",
]
LINEEDIT = "cli/src/lineedit.rs"

MUTANTS = [
    # The old defect: Down steps to the older entry.
    ("L01", LINEEDIT, "        let next = at + 1;", "        let next = at - 1;", WALK),
    # The draft at every press: no entry is ever shown.
    ("L02", LINEEDIT, "        if next < self.entries.len() {", "        if false {", WALK),
    # Never the draft: past the newest the walk reads out of bounds.
    ("L03", LINEEDIT, "        if next < self.entries.len() {", "        if true {", WALK),
    # Down at a fresh prompt clears the line.
    ("L04", LINEEDIT, "            None => return false,\n            Some(at) => at,", "            None => {\n                line.replace(\"\");\n                return true;\n            }\n            Some(at) => at,", WALK),
    # The draft is not given back.
    ("L05", LINEEDIT, "            self.view = None;\n            line.replace(&std::mem::take(&mut self.draft));", "            self.view = None;\n            line.replace(\"\");", WALK),
    # The same entry again.
    ("L06", LINEEDIT, "            line.replace(&self.entries[next]);", "            line.replace(&self.entries[at]);", WALK),
    # The view does not move: the walk never advances.
    ("L07", LINEEDIT, "            self.view = Some(next);\n            line.replace(&self.entries[next]);", "            line.replace(&self.entries[next]);", WALK),
]
