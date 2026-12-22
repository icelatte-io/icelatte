"""T-430.14.1 mutants: the resize of the terminal reaches the editor — the
handler of SIGWINCH, the flag it sets, the drawing made again at the new
width (`cli/src/lineedit.rs`), and the shell's watch (`cli/src/shell.rs`). The
oracle is the test of the terminal that resizes it: a resize alone makes the
tool write one erasure and one drawing of the line, before any key.

Not mutated, and why:
  - `SA_RESTART` left out: with it the drawing waits for the next key or
    the end of the poll's slice, and comes all the same — a delay, not a
    loss, and not one a test of the screen can time;
  - the row of a drawing counted at the width it was made at (`hide`): the
    test's terminal folds a wrapped line on its own, and cannot hold it.
"""

WALK = [
    "sh",
    "-c",
    "cargo test -p icelatte-cli --test shell on_a_terminal_the_line_is_drawn",
]
LINEEDIT = "cli/src/lineedit.rs"
SHELL = "cli/src/shell.rs"

MUTANTS = [
    # The handler says nothing.
    ("R01", LINEEDIT, "    RESIZED.store(true, std::sync::atomic::Ordering::Relaxed);", "    RESIZED.store(false, std::sync::atomic::Ordering::Relaxed);", WALK),
    # The flag is never read.
    ("R02", LINEEDIT, "        if !RESIZED.swap(false, std::sync::atomic::Ordering::Relaxed) {", "        if true {", WALK),
    # The shell does not watch.
    ("R03", SHELL, "        lineedit::watch_resize().map_err(terminal)?;", "        ();", WALK),
    # The shell reads the editor's answer as never.
    ("R04", SHELL, "        if editor.redraw_resized().map_err(terminal)? {", "        if false && editor.redraw_resized().map_err(terminal)? {", WALK),
]
