//! Line editing on a terminal (TASKS.md T-427): the shell's input backend
//! where there is a terminal to edit on. Piped input is unchanged — lines
//! read as they come, no prompt, nothing echoed. On a terminal the terminal
//! is put into raw mode and [`LineEditor`] edits one line: the arrows, Home
//! and End, Backspace and Delete, the Ctrl keys a shell user expects, a
//! history that outlives the session, completion, and a line that ends in a
//! backslash continued on the next line. Whatever arrives while a line is
//! being edited — a watch event the server pushes — is printed above the
//! prompt by [`ExternalPrinter`], and the line is drawn again under it.
//!
//! No line-editing crate is taken (MANIFEST P11): the sequences are the
//! terminal's own — CSI and SS3 arrows, the xterm `~` keys — and every
//! write of this module goes to stderr, so stdout keeps carrying the data
//! alone.

use crate::syntax::split_line;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The prompt of a line that continues the one before it.
pub const CONTINUATION: &str = "…> ";

/// A history file is trimmed to this many lines once it grows past it,
/// keeping the newest [`HISTORY_KEPT`].
pub const HISTORY_LIMIT: usize = 10_000;

/// The lines a trimmed history keeps.
pub const HISTORY_KEPT: usize = 5_000;

/// One key press, decoded from the terminal's bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Tab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    /// Ctrl-C: the line in progress is dropped.
    Interrupt,
    /// Ctrl-D on an empty line: the input ends.
    Eof,
    /// Ctrl-L.
    ClearScreen,
    /// Ctrl-K.
    KillToEnd,
    /// Ctrl-U.
    KillBefore,
    /// Ctrl-W.
    KillWordBefore,
    /// Ctrl-P.
    HistoryBack,
    /// Ctrl-N.
    HistoryForward,
    /// A sequence this editor does not read.
    Unknown,
}

/// The terminal's bytes, decoded into keys one at a time: a UTF-8 character
/// over its two to four bytes, and an escape sequence over its two to six.
#[derive(Debug, Default)]
pub struct Decoder {
    character: Vec<u8>,
    needed: usize,
    escape: Vec<u8>,
}

impl Decoder {
    /// Feed one byte; the key it completes, if it completes one.
    pub fn push(&mut self, byte: u8) -> Option<Key> {
        // A sequence closes in a final byte; one that has not closed in eight
        // bytes is not a sequence, and the byte starts a key of its own.
        if !self.escape.is_empty() && self.escape.len() >= 8 {
            self.escape.clear();
        }
        if !self.escape.is_empty() {
            self.escape.push(byte);
            return self.escaped();
        }
        if self.needed > 0 {
            self.character.push(byte);
            self.needed -= 1;
            return (self.needed == 0).then(|| {
                // Every byte of a character arrived, each a continuation byte:
                // the lead byte said how many, and a stray one is not pushed
                // here (it starts a character of its own below).
                let text = String::from_utf8_lossy(&self.character).into_owned();
                self.character.clear();
                text.chars().next().map_or(Key::Unknown, Key::Char)
            });
        }
        match byte {
            0x1B => {
                self.escape.push(byte);
                None
            }
            0x0D | 0x0A => Some(Key::Enter),
            0x09 => Some(Key::Tab),
            0x08 | 0x7F => Some(Key::Backspace),
            0x01 => Some(Key::Home),
            0x05 => Some(Key::End),
            0x02 => Some(Key::Left),
            0x06 => Some(Key::Right),
            0x03 => Some(Key::Interrupt),
            0x04 => Some(Key::Eof),
            0x0C => Some(Key::ClearScreen),
            0x0B => Some(Key::KillToEnd),
            0x15 => Some(Key::KillBefore),
            0x17 => Some(Key::KillWordBefore),
            0x10 => Some(Key::HistoryBack),
            0x0E => Some(Key::HistoryForward),
            0x20..=0x7E => Some(Key::Char(char::from(byte))),
            0xC2..=0xDF => self.character_start(byte, 2),
            0xE0..=0xEF => self.character_start(byte, 3),
            0xF0..=0xF7 => self.character_start(byte, 4),
            _ => Some(Key::Unknown),
        }
    }

    fn character_start(&mut self, lead: u8, length: usize) -> Option<Key> {
        self.character.push(lead);
        self.needed = length - 1;
        None
    }

    /// The escape sequence in progress, once it names a key. An escape
    /// followed by anything but `[` or `O` is a key this editor does not
    /// read (Alt and a key).
    fn escaped(&mut self) -> Option<Key> {
        let [0x1B, kind, ref rest @ ..] = self.escape[..] else {
            return None;
        };
        if !matches!(kind, b'[' | b'O') {
            self.escape.clear();
            return Some(Key::Unknown);
        }
        let [third, ..] = rest else {
            return None;
        };
        let (key, whole) = match (kind, third) {
            (b'[' | b'O', b'A') => (Key::Up, true),
            (b'[' | b'O', b'B') => (Key::Down, true),
            (b'[' | b'O', b'C') => (Key::Right, true),
            (b'[' | b'O', b'D') => (Key::Left, true),
            (b'[' | b'O', b'H') => (Key::Home, true),
            (b'[' | b'O', b'F') => (Key::End, true),
            (b'[', b'0'..=b'9' | b';') => {
                // A parameter follows; its last byte (0x40..=0x7E) ends it.
                let last = self.escape[self.escape.len() - 1];
                if !(0x40..=0x7E).contains(&last) {
                    (Key::Unknown, false)
                } else {
                    let key = match &self.escape[2..self.escape.len() - 1] {
                        b"3" if last == b'~' => Key::Delete,
                        b"1" | b"7" if last == b'~' => Key::Home,
                        b"4" | b"8" if last == b'~' => Key::End,
                        _ => Key::Unknown,
                    };
                    (key, true)
                }
            }
            _ => (Key::Unknown, true),
        };
        if whole {
            self.escape.clear();
            Some(key)
        } else {
            None
        }
    }
}

/// One line being edited: its characters and the cursor's place among them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Line {
    text: Vec<char>,
    at: usize,
}

impl Line {
    pub fn insert(&mut self, ch: char) {
        self.text.insert(self.at, ch);
        self.at += 1;
    }

    pub fn backspace(&mut self) {
        if self.at > 0 {
            self.at -= 1;
            self.text.remove(self.at);
        }
    }

    pub fn delete(&mut self) {
        if self.at < self.text.len() {
            self.text.remove(self.at);
        }
    }

    pub fn left(&mut self) {
        self.at = self.at.saturating_sub(1);
    }

    pub fn right(&mut self) {
        if self.at < self.text.len() {
            self.at += 1;
        }
    }

    pub fn home(&mut self) {
        self.at = 0;
    }

    pub fn end(&mut self) {
        self.at = self.text.len();
    }

    pub fn kill_to_end(&mut self) {
        self.text.truncate(self.at);
    }

    pub fn kill_before(&mut self) {
        self.text.drain(..self.at);
        self.at = 0;
    }

    /// The word before the cursor, and the space before it.
    pub fn kill_word_before(&mut self) {
        let mut start = self.at;
        while start > 0 && self.text[start - 1].is_whitespace() {
            start -= 1;
        }
        while start > 0 && !self.text[start - 1].is_whitespace() {
            start -= 1;
        }
        self.text.drain(start..self.at);
        self.at = start;
    }

    pub fn replace(&mut self, text: &str) {
        self.text = text.chars().collect();
        self.at = self.text.len();
    }

    /// The characters before the cursor.
    pub fn before(&self) -> String {
        self.text[..self.at].iter().collect()
    }

    /// The whole line.
    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    /// The cursor's place, in characters.
    pub fn cursor(&self) -> usize {
        self.at
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Take the word being typed off the line: the characters from the last
    /// whitespace before the cursor up to the cursor.
    fn take_word(&mut self) -> String {
        let length = self.text[..self.at]
            .iter()
            .rev()
            .take_while(|ch| !ch.is_whitespace())
            .count();
        let word: String = self.text[self.at - length..self.at].iter().collect();
        self.text.drain(self.at - length..self.at);
        self.at -= length;
        word
    }
}

/// The lines entered before this one, newest last, and the place being
/// viewed in them.
#[derive(Debug, Default)]
pub struct History {
    entries: Vec<String>,
    view: Option<usize>,
    draft: String,
}

impl History {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// An earlier line, written into `line`; `false` at the oldest.
    pub fn back(&mut self, line: &mut Line) -> bool {
        let at = match self.view {
            None => {
                let Some(last) = self.entries.len().checked_sub(1) else {
                    return false;
                };
                self.draft = line.text();
                last
            }
            Some(0) => return false,
            Some(at) => at - 1,
        };
        self.view = Some(at);
        line.replace(&self.entries[at]);
        true
    }

    /// A later line, or the draft once the newest is passed; `false` when
    /// nothing newer is being viewed — at a fresh prompt nothing is cleared.
    /// The entries are kept oldest first, and `view` is the one being shown.
    pub fn forward(&mut self, line: &mut Line) -> bool {
        let at = match self.view {
            None => return false,
            Some(at) => at,
        };
        let next = at + 1;
        if next < self.entries.len() {
            self.view = Some(next);
            line.replace(&self.entries[next]);
        } else {
            self.view = None;
            line.replace(&std::mem::take(&mut self.draft));
        }
        true
    }

    /// A line as it was entered; `false` when it is empty or the same as
    /// the line before it — not kept twice in a row.
    pub fn push(&mut self, entry: &str) -> bool {
        self.view = None;
        self.draft.clear();
        if entry.is_empty() || self.entries.last().is_some_and(|last| last == entry) {
            return false;
        }
        self.entries.push(entry.to_string());
        true
    }
}

/// Where the shell's history lives: `$XDG_STATE_HOME/icelatte/shell_history`
/// — under `~/.local/state` when the variable is not set or is not an
/// absolute path, and nowhere when neither it nor `HOME` names a directory.
pub fn history_path() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute());
    let base = match state {
        Some(dir) => dir,
        None => home()?.join(".local/state"),
    };
    Some(base.join("icelatte").join("shell_history"))
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
}

/// The history as a file holds it — one line per entry, empty lines and a
/// line that repeats the one before skipped — and the lines that were read.
fn history_from(text: &str) -> (History, Vec<String>) {
    let mut history = History::default();
    let mut lines = Vec::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        lines.push(line.to_string());
        history.push(line);
    }
    (history, lines)
}

/// Read the history file; one that does not exist is an empty history, one
/// past [`HISTORY_LIMIT`] lines is cut to the newest [`HISTORY_KEPT`].
pub fn load_history(path: &Path) -> io::Result<History> {
    let (history, lines) = match std::fs::read_to_string(path) {
        Ok(text) => history_from(&text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(History::default()),
        Err(e) => return Err(e),
    };
    if lines.len() > HISTORY_LIMIT {
        std::fs::write(path, take_last(&lines, HISTORY_KEPT).join("\n") + "\n")?;
    }
    Ok(history)
}

fn take_last(lines: &[String], kept: usize) -> &[String] {
    let from = lines.len().saturating_sub(kept);
    &lines[from..]
}

/// Append one entry to the history file, making the directory it lives in.
pub fn append_history(path: &Path, entry: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{entry}")
}

/// The start every candidate shares.
pub fn common_prefix(candidates: &[String]) -> String {
    let mut shared = String::new();
    let Some(first) = candidates.first() else {
        return shared;
    };
    'next: for (at, ch) in first.char_indices() {
        for other in &candidates[1..] {
            if !other[at..].starts_with(ch) {
                break 'next;
            }
        }
        shared.push(ch);
    }
    shared
}

/// Candidates as a reader sees them: across the width, two spaces apart.
pub fn listing(candidates: &[String], width: usize) -> String {
    let mut lines = String::new();
    let mut used = 0usize;
    for candidate in candidates {
        let length = candidate.chars().count();
        if used > 0 && used + 2 + length > width {
            lines.push_str("\r\n");
            used = 0;
        } else if used > 0 {
            lines.push_str("  ");
            used += 2;
        }
        lines.push_str(candidate);
        used += length;
    }
    lines
}

/// The terminal's attributes as they were, put back when this is dropped.
pub struct RawMode {
    saved: libc::termios,
}

impl RawMode {
    /// No canonical line, no echo, no signals: every byte is read here.
    pub fn enter() -> io::Result<Self> {
        // SAFETY: `tcgetattr` fills the struct given from the terminal's
        // attributes; an all-zero struct is a valid one to fill.
        let mut saved: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: the descriptor is this process's stdin.
        if unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut saved) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let mut raw = saved;
        raw.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG | libc::IEXTEN);
        raw.c_iflag &=
            !(libc::IXON | libc::ICRNL | libc::INLCR | libc::IGNCR | libc::BRKINT | libc::ISTRIP);
        raw.c_cc[libc::VMIN] = 1;
        raw.c_cc[libc::VTIME] = 0;
        // SAFETY: the descriptor is this process's stdin.
        if unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { saved })
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        // SAFETY: the descriptor is this process's stdin, and the attributes
        // are the ones it had.
        unsafe {
            libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &self.saved);
        }
    }
}

/// What became of a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The line is still being edited.
    Editing,
    /// Enter: the logical line, earlier continuation lines included.
    Submit(String),
    /// The input ended (Ctrl-D on an empty line, or the terminal closed).
    Eof,
}

/// The line editor of one terminal: reads keys from stdin, writes the line
/// to stderr.
pub struct LineEditor {
    stdin: io::StdinLock<'static>,
    stderr: io::Stderr,
    decoder: Decoder,
    pending: VecDeque<u8>,
    line: Line,
    history: History,
    file: Option<PathBuf>,
    /// The prompt a line starts with, and the one in force: the continuation's.
    main_prompt: String,
    prompt: String,
    /// The lines before the one being edited, ended by a space where each
    /// line's backslash was.
    committed: String,
    /// What the screen holds of the line: how many characters were drawn,
    /// and where its cursor was drawn.
    drawn: usize,
    drawn_at: usize,
    /// The terminal's width the last drawing was made at.
    drawn_columns: usize,
    /// Whether the input ended: nothing more will be read.
    ended: bool,
    /// Whether the line submitted last was new to the history — and so is
    /// one for the history file.
    fresh: bool,
}

impl LineEditor {
    /// The editor over this process's terminal; the history is kept in `file`.
    pub fn new(file: Option<PathBuf>, history: History) -> Self {
        Self {
            stdin: io::stdin().lock(),
            stderr: io::stderr(),
            decoder: Decoder::default(),
            pending: VecDeque::new(),
            line: Line::default(),
            history,
            file,
            main_prompt: String::new(),
            prompt: String::new(),
            committed: String::new(),
            drawn: 0,
            drawn_at: 0,
            drawn_columns: columns(),
            ended: false,
            fresh: false,
        }
    }

    /// Draw the line again if the terminal was resized since it was drawn:
    /// whether it was. The drawing is taken off the screen at the width it
    /// was made at, and made again at the new one.
    pub fn redraw_resized(&mut self) -> io::Result<bool> {
        if !RESIZED.swap(false, std::sync::atomic::Ordering::Relaxed) {
            return Ok(false);
        }
        self.draw()?;
        Ok(true)
    }

    /// Begin a line under `prompt` and draw it.
    pub fn start(&mut self, prompt: &str) -> io::Result<()> {
        self.main_prompt = prompt.to_string();
        self.prompt = prompt.to_string();
        self.committed.clear();
        self.line = Line::default();
        self.draw()
    }

    /// The next key, if one arrived within `wait`.
    pub fn next_key(&mut self, wait: Duration) -> io::Result<Option<Key>> {
        loop {
            while let Some(byte) = self.pending.pop_front() {
                if let Some(key) = self.decoder.push(byte) {
                    return Ok(Some(key));
                }
            }
            if self.ended {
                return Ok(Some(Key::Eof));
            }
            if !readable(wait)? {
                return Ok(None);
            }
            let mut bytes = [0u8; 256];
            let read = self.stdin.read(&mut bytes)?;
            if read == 0 {
                self.ended = true;
                return Ok(Some(Key::Eof));
            }
            self.pending.extend(&bytes[..read]);
        }
    }

    /// Apply a key and redraw; `complete` names what a Tab may complete: the
    /// word being typed and the words before it.
    pub fn apply(
        &mut self,
        key: Key,
        complete: &dyn Fn(&str, &[String]) -> Vec<String>,
    ) -> io::Result<Action> {
        let action = match key {
            Key::Char(ch) => {
                self.line.insert(ch);
                Action::Editing
            }
            Key::Enter => return self.enter(),
            Key::Tab => return self.complete(complete),
            Key::Backspace => {
                self.line.backspace();
                Action::Editing
            }
            Key::Delete => {
                self.line.delete();
                Action::Editing
            }
            Key::Left => {
                self.line.left();
                Action::Editing
            }
            Key::Right => {
                self.line.right();
                Action::Editing
            }
            Key::Home => {
                self.line.home();
                Action::Editing
            }
            Key::End => {
                self.line.end();
                Action::Editing
            }
            // Inside a continued line the arrows are the line's, not the history's.
            Key::Up if self.committed.is_empty() => {
                self.history.back(&mut self.line);
                Action::Editing
            }
            Key::Down if self.committed.is_empty() => {
                self.history.forward(&mut self.line);
                Action::Editing
            }
            Key::HistoryBack if self.committed.is_empty() => {
                self.history.back(&mut self.line);
                Action::Editing
            }
            Key::HistoryForward if self.committed.is_empty() => {
                self.history.forward(&mut self.line);
                Action::Editing
            }
            Key::Interrupt => return self.interrupt(),
            Key::Eof if self.line.is_empty() && self.committed.is_empty() => Action::Eof,
            Key::Eof => {
                self.line.delete();
                Action::Editing
            }
            Key::ClearScreen => {
                self.write("\x1b[H\x1b[2J".to_string())?;
                return self.draw().map(|()| Action::Editing);
            }
            Key::KillToEnd => {
                self.line.kill_to_end();
                Action::Editing
            }
            Key::KillBefore => {
                self.line.kill_before();
                Action::Editing
            }
            Key::KillWordBefore => {
                self.line.kill_word_before();
                Action::Editing
            }
            Key::Up | Key::Down | Key::HistoryBack | Key::HistoryForward | Key::Unknown => {
                self.bell()?;
                return Ok(Action::Editing);
            }
        };
        self.draw()?;
        Ok(action)
    }

    /// Enter. A line ending in a backslash outside any quote continues on
    /// the next line, under [`CONTINUATION`]; any other is submitted, and
    /// goes down in the history.
    fn enter(&mut self) -> io::Result<Action> {
        let typed = self.line.text();
        if let Some(without) = typed.strip_suffix('\\')
            && split_line(1, &format!("{}{without}", self.committed)).is_ok()
        {
            self.hide()?;
            self.committed.push_str(without);
            if !self.committed.ends_with(char::is_whitespace) {
                self.committed.push(' ');
            }
            // The line as it stands — without the backslash — then the
            // continuation's prompt under it.
            self.draw()?;
            let mut shown = String::from("\r\n");
            shown.push_str(CONTINUATION);
            self.write(shown)?;
            self.drawn = 0;
            self.drawn_at = 0;
            self.prompt = CONTINUATION.to_string();
            self.line = Line::default();
            return Ok(Action::Editing);
        }
        self.line.end();
        self.draw()?;
        self.write("\r\n".to_string())?;
        let text = format!("{}{typed}", self.committed);
        self.committed.clear();
        self.line = Line::default();
        self.fresh = self.history.push(&text);
        Ok(Action::Submit(text))
    }

    /// Ctrl-C: the line in progress is dropped, a fresh one starts.
    fn interrupt(&mut self) -> io::Result<Action> {
        self.hide()?;
        self.committed.clear();
        self.prompt = self.main_prompt.clone();
        self.line = Line::default();
        self.write("^C\r\n".to_string())?;
        self.draw()?;
        Ok(Action::Editing)
    }

    /// Tab: the word before the cursor is completed — replaced by the one
    /// candidate, by the start the candidates share, and with the candidates
    /// listed above the line when there are several. A completed word takes a
    /// space after it, unless it is a value in a comma-separated list.
    fn complete(
        &mut self,
        complete: &dyn Fn(&str, &[String]) -> Vec<String>,
    ) -> io::Result<Action> {
        let word = self.line.take_word();
        let before = self.line.before();
        let token = before
            .rsplit_once(char::is_whitespace)
            .map_or(before.as_str(), |(_, tail)| tail);
        let in_list = token.contains(',');
        let found = complete(&word, &words_before(&before));
        match found.as_slice() {
            [] => {
                // Nothing completes it: the word stands as it was typed.
                self.put(&word);
                self.bell()?;
            }
            [one] => {
                self.put(one);
                if !in_list && !one.ends_with('=') {
                    self.line.insert(' ');
                }
            }
            many => {
                let shared = common_prefix(many);
                if shared.chars().count() > word.chars().count() {
                    self.put(&shared);
                } else {
                    self.put(&word);
                }
                let list = listing(many, columns());
                self.external()
                    .above_prompt(|editor| editor.write(format!("{list}\r\n")))?;
            }
        }
        self.draw()?;
        Ok(Action::Editing)
    }

    fn put(&mut self, text: &str) {
        for ch in text.chars() {
            self.line.insert(ch);
        }
    }

    /// The prompt and the line in progress, hidden: taken off the screen,
    /// from the row it was drawn on — the one it had when it was drawn.
    fn hide(&mut self) -> io::Result<()> {
        // At the width it was drawn at: a resize since then moves the rows.
        let (row, _) = self.place_at(self.drawn_at, self.drawn_columns);
        let mut text = String::from("\r");
        if row > 0 {
            let _ = write!(text, "\x1b[{row}A");
        }
        text.push_str("\x1b[J");
        self.drawn = 0;
        self.drawn_at = 0;
        self.write(text)
    }

    /// The prompt and the line in progress, drawn again; the cursor where the
    /// edit left it.
    fn draw(&mut self) -> io::Result<()> {
        self.hide()?;
        let text = self.line.text();
        let (end_row, _) = self.place(text.chars().count());
        let (row, col) = self.place(self.line.cursor());
        let mut shown = self.prompt.clone();
        shown.push_str(&text);
        if end_row > row {
            let _ = write!(shown, "\x1b[{}A", end_row - row);
        }
        let _ = write!(shown, "\x1b[{}G", col + 1);
        self.drawn = text.chars().count();
        self.drawn_at = self.line.cursor();
        self.drawn_columns = columns();
        self.write(shown)
    }

    /// The cursor's row (from the prompt's) and column for `chars`
    /// characters of line: the prompt's width counted in.
    fn place(&self, chars: usize) -> (usize, usize) {
        self.place_at(chars, columns())
    }

    /// `place` at a given width — the width a drawing was made at.
    fn place_at(&self, chars: usize, columns: usize) -> (usize, usize) {
        let width = self.prompt.chars().count() + chars;
        (width / columns, width % columns)
    }

    fn bell(&mut self) -> io::Result<()> {
        self.write("\x07".to_string())
    }

    fn write(&mut self, text: String) -> io::Result<()> {
        self.stderr.write_all(text.as_bytes())?;
        self.stderr.flush()
    }

    /// The lines entered before, newest last.
    pub fn history(&self) -> &History {
        &self.history
    }

    /// Keep an entered line for the next session, in the history file.
    pub fn remember(&mut self, entry: &str) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        if !self.fresh {
            return Ok(());
        }
        self.fresh = false;
        append_history(file, entry)
    }

    /// The line being edited.
    pub fn line(&self) -> &Line {
        &self.line
    }

    /// Whatever arrives while a line is being edited.
    pub fn external(&mut self) -> ExternalPrinter<'_> {
        ExternalPrinter { editor: self }
    }
}

/// Prints what arrived while a line was being edited — a watch event the
/// server pushed — above the prompt: the line is taken off the screen, the
/// text is written, and the line is drawn again under it.
pub struct ExternalPrinter<'a> {
    editor: &'a mut LineEditor,
}

impl ExternalPrinter<'_> {
    /// Take the line off the screen, write with `print`, draw the line again.
    pub fn above_prompt<R>(
        &mut self,
        print: impl FnOnce(&mut LineEditor) -> io::Result<R>,
    ) -> io::Result<R> {
        self.editor.hide()?;
        let written = print(self.editor)?;
        self.editor.draw()?;
        Ok(written)
    }
}

/// The words before the one being typed.
pub fn words_before(before: &str) -> Vec<String> {
    before.split_whitespace().map(str::to_string).collect()
}

/// The terminal was resized: set by the handler of the signal, read by the
/// editor, which draws the line again at the new width (W3 of
/// `engineering/TERMINAL-PRESENTATION.md`). Nothing is written from the
/// handler — it only marks the drawing stale.
static RESIZED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

extern "C" fn on_resize(_signal: libc::c_int) {
    RESIZED.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Watch the terminal's resizes: the signal of a resize interrupts the wait
/// for a key, and the editor draws the line again. Once for a process — the
/// handler stays until it ends.
pub fn watch_resize() -> io::Result<()> {
    // SAFETY: `sigaction` reads the action given; no SA_RESTART, so the wait
    // for a key is interrupted and the loop sees the flag.
    let action = libc::sigaction {
        sa_sigaction: on_resize as *const () as usize,
        sa_mask: unsafe { std::mem::zeroed() },
        sa_flags: 0,
        sa_restorer: None,
    };
    // SAFETY: as above; the former action is not asked for.
    if unsafe { libc::sigaction(libc::SIGWINCH, &action, std::ptr::null_mut()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The terminal's columns, from the terminal itself; none means no wrapping.
fn columns() -> usize {
    // SAFETY: `TIOCGWINSZ` fills the struct given with the terminal's size.
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let known = unsafe { libc::ioctl(libc::STDERR_FILENO, libc::TIOCGWINSZ, &mut size) } == 0
        && size.ws_col > 0;
    if known {
        usize::from(size.ws_col)
    } else {
        usize::MAX
    }
}

/// Whether stdin has a byte within `wait`.
fn readable(wait: Duration) -> io::Result<bool> {
    let mut descriptor = libc::pollfd {
        fd: libc::STDIN_FILENO,
        events: libc::POLLIN,
        revents: 0,
    };
    let milliseconds = i32::try_from(wait.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: `poll` reads one descriptor record, the one given.
    let ready = unsafe { libc::poll(&mut descriptor, 1, milliseconds) };
    if ready < 0 {
        let error = io::Error::last_os_error();
        return match error.kind() {
            io::ErrorKind::Interrupted => Ok(false),
            _ => Err(error),
        };
    }
    Ok(ready > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(bytes: &[u8]) -> Vec<Key> {
        let mut decoder = Decoder::default();
        let mut found = Vec::new();
        for &byte in bytes {
            found.extend(decoder.push(byte));
        }
        found
    }

    #[test]
    fn a_character_is_one_key_over_its_bytes() {
        assert_eq!(keys(b"ab"), [Key::Char('a'), Key::Char('b')]);
        assert_eq!(keys("é".as_bytes()), [Key::Char('é')]);
        assert_eq!(keys("€".as_bytes()), [Key::Char('€')]);
        assert_eq!(keys("𝄞".as_bytes()), [Key::Char('𝄞')]);
        assert_eq!(
            keys("é".as_bytes()).len(),
            1,
            "a key waits for the character's last byte"
        );
        assert_eq!(
            keys(b"a\xCC\x81b"),
            [Key::Char('a'), Key::Char('\u{301}'), Key::Char('b')]
        );
        assert_eq!(
            keys(b"a\xCC"),
            [Key::Char('a')],
            "a lead byte waits for the rest"
        );
        assert_eq!(
            keys(b"a\x81b"),
            [Key::Char('a'), Key::Unknown, Key::Char('b')],
            "a stray continuation byte"
        );
    }

    #[test]
    fn the_terminal_s_keys_are_named() {
        assert_eq!(
            keys(b"\x1b[D\x1b[D\x1b[D\x7ft\x1b[F"),
            [
                Key::Left,
                Key::Left,
                Key::Left,
                Key::Backspace,
                Key::Char('t'),
                Key::End
            ],
            "keys that arrive together are keys one by one"
        );
        assert_eq!(
            keys(b"\x1b[D\x1b[D\x1b[D"),
            [Key::Left, Key::Left, Key::Left]
        );
        assert_eq!(keys(b"\x1b[A"), [Key::Up]);
        assert_eq!(keys(b"\x1b[B"), [Key::Down]);
        assert_eq!(keys(b"\x1b[C"), [Key::Right]);
        assert_eq!(keys(b"\x1b[D"), [Key::Left]);
        assert_eq!(keys(b"\x1bOA"), [Key::Up]);
        assert_eq!(keys(b"\x1b[H"), [Key::Home]);
        assert_eq!(keys(b"\x1b[F"), [Key::End]);
        assert_eq!(keys(b"\x1b[1~"), [Key::Home]);
        assert_eq!(keys(b"\x1b[7~"), [Key::Home]);
        assert_eq!(keys(b"\x1b[4~"), [Key::End]);
        assert_eq!(keys(b"\x1b[8~"), [Key::End]);
        assert_eq!(keys(b"\x1b[3~"), [Key::Delete]);
        assert_eq!(
            keys(b"\x1b[5~"),
            [Key::Unknown],
            "a key the editor does not read"
        );
        assert_eq!(
            keys(b"\x1b[1;5C"),
            [Key::Unknown],
            "a modified arrow is not read either"
        );
        assert_eq!(
            keys(b"\x1bx"),
            [Key::Unknown],
            "escape and a key is not read"
        );
        assert_eq!(
            keys(b"\x1b[123456789"),
            [Key::Char('7'), Key::Char('8'), Key::Char('9')],
            "a sequence that never closes is dropped, and its bytes go on as keys"
        );
        assert_eq!(keys(b"\x1b[A\x1b[D"), [Key::Up, Key::Left]);
        assert_eq!(keys(b"a\x1b"), [Key::Char('a')], "an escape alone waits");
        assert_eq!(
            keys(b"a\x1b["),
            [Key::Char('a')],
            "and so does the start of a sequence"
        );
    }

    #[test]
    fn the_control_keys_are_named() {
        assert_eq!(keys(b"\r"), [Key::Enter]);
        assert_eq!(keys(b"\n"), [Key::Enter]);
        assert_eq!(keys(b"\t"), [Key::Tab]);
        assert_eq!(keys(b"\x7f"), [Key::Backspace]);
        assert_eq!(keys(b"\x08"), [Key::Backspace]);
        assert_eq!(keys(b"\x01"), [Key::Home]);
        assert_eq!(keys(b"\x05"), [Key::End]);
        assert_eq!(keys(b"\x02"), [Key::Left]);
        assert_eq!(keys(b"\x06"), [Key::Right]);
        assert_eq!(keys(b"\x03"), [Key::Interrupt]);
        assert_eq!(keys(b"\x04"), [Key::Eof]);
        assert_eq!(keys(b"\x0c"), [Key::ClearScreen]);
        assert_eq!(keys(b"\x0b"), [Key::KillToEnd]);
        assert_eq!(keys(b"\x15"), [Key::KillBefore]);
        assert_eq!(keys(b"\x17"), [Key::KillWordBefore]);
        assert_eq!(keys(b"\x10"), [Key::HistoryBack]);
        assert_eq!(keys(b"\x0e"), [Key::HistoryForward]);
        assert_eq!(keys(b"\x00\x1f"), [Key::Unknown, Key::Unknown]);
    }

    fn edited(text: &str, at: usize) -> Line {
        let mut line = Line::default();
        line.replace(text);
        for _ in at..text.chars().count() {
            line.left();
        }
        line
    }

    #[test]
    fn a_line_edits_where_the_cursor_is() {
        let mut line = Line::default();
        for ch in "status".chars() {
            line.insert(ch);
        }
        assert_eq!((line.text().as_str(), line.cursor()), ("status", 6));
        line.right();
        assert_eq!(line.cursor(), 6, "right stops at the end");
        line.left();
        line.left();
        assert_eq!(line.cursor(), 4);
        line.backspace();
        assert_eq!((line.text().as_str(), line.cursor()), ("staus", 3));
        line.insert('t');
        assert_eq!((line.text().as_str(), line.cursor()), ("status", 4));
        line.delete();
        assert_eq!(line.text(), "stats", "the character under the cursor");
        line.insert('u');
        assert_eq!(line.text(), "status");
        line.end();
        line.delete();
        assert_eq!(line.text(), "status", "nothing after the cursor to delete");
        line.left();
        line.delete();
        assert_eq!(line.text(), "statu");
        line.home();
        assert_eq!(line.cursor(), 0);
        line.left();
        assert_eq!(line.cursor(), 0, "left stops at the start");
        line.backspace();
        assert_eq!(line.text(), "statu", "nothing before the cursor to delete");
        line.kill_word_before();
        assert_eq!(line.text(), "statu");
        line.right();
        line.kill_to_end();
        assert_eq!(line.text(), "s", "from the cursor to the end");
        line.end();
        line.kill_to_end();
        assert_eq!(line.text(), "s", "nothing after the cursor to kill");
        line.replace("set-attr 0 title x");
        assert_eq!(edited("set-attr 0 title x", 0).cursor(), 0);
        let mut word = edited("create-node --graph ", 20);
        word.kill_word_before();
        assert_eq!(
            (word.text().as_str(), word.cursor()),
            ("create-node ", 12),
            "the spaces before the word go with it"
        );
        let mut word = edited("create-node --graph ", 19);
        word.kill_word_before();
        assert_eq!(
            (word.text().as_str(), word.cursor()),
            ("create-node  ", 12),
            "and the space after it stays"
        );
        let mut whole = edited("one two", 7);
        whole.kill_before();
        assert_eq!(whole.text(), "");
        assert_eq!(edited("read-node 7", 11).take_word(), "7");
        assert_eq!(edited("read-node ", 11).take_word(), "");
        assert_eq!(edited("", 0).take_word(), "");
        let mut letters = edited("café", 4);
        letters.backspace();
        assert_eq!(
            (letters.text().as_str(), letters.cursor()),
            ("caf", 3),
            "a character is one, whatever its bytes"
        );
    }

    #[test]
    fn the_history_walks_back_and_forward_and_keeps_the_draft() {
        let mut history = History::default();
        let mut line = Line::default();
        assert!(!history.back(&mut line), "nothing entered yet");
        assert!(!history.forward(&mut line));
        for entry in ["status", "read-node 1", "read-node 1", "status"] {
            line.replace(entry);
            history.push(entry);
        }
        assert_eq!(
            history.len(),
            3,
            "a line that repeats the one before is not kept twice"
        );
        assert_eq!(history.entries, ["status", "read-node 1", "status"]);
        history.push("");
        assert_eq!(history.len(), 3, "an empty line is not kept");
        line.replace("dra");
        assert!(history.back(&mut line));
        assert_eq!(line.text(), "status");
        assert!(history.back(&mut line));
        assert_eq!(line.text(), "read-node 1");
        assert!(history.back(&mut line));
        assert_eq!(line.text(), "status", "the oldest");
        assert!(!history.back(&mut line));
        assert_eq!(line.text(), "status");
        // From the oldest, forward is the next newer entry — the draft only
        // past the newest (T-430.13: the test once said the draft came at once).
        assert!(history.forward(&mut line));
        assert_eq!(
            line.text(),
            "read-node 1",
            "from the oldest, forward is newer"
        );
        assert!(history.forward(&mut line));
        assert_eq!(line.text(), "status", "the newest");
        assert!(history.forward(&mut line));
        assert_eq!(line.text(), "dra", "past the newest, the draft");
        assert!(!history.forward(&mut line));
        assert!(history.back(&mut line));
        assert_eq!(line.text(), "status", "from the draft, back is the newest");
    }

    #[test]
    fn a_history_file_reads_back_and_a_long_one_is_cut() {
        let (history, lines) = history_from("status\n\nread-node 1\nread-node 1\n");
        assert_eq!(lines.len(), 3, "empty lines are not entries");
        assert_eq!(
            history.entries,
            ["status", "read-node 1"],
            "a line that repeats the one before is not kept twice"
        );
        let (history, lines) = history_from("");
        assert!(history.is_empty() && lines.is_empty());
        let many: Vec<String> = (0..(HISTORY_LIMIT + 1))
            .map(|n| format!("read-node {n}"))
            .collect();
        let kept = take_last(&many, HISTORY_KEPT);
        assert_eq!(kept.len(), HISTORY_KEPT);
        assert_eq!(kept[0], format!("read-node {}", many.len() - HISTORY_KEPT));
        assert_eq!(
            take_last(&lines, 10).len(),
            lines.len(),
            "a short list is kept whole"
        );
    }

    /// T-430.13 (the third audit's human gate, H2): Down walks toward the newer
    /// entry and gives the draft back at the newest; it never walks older and
    /// never clears a line at a fresh prompt.
    #[test]
    fn history_walks_back_and_forward_and_gives_the_draft_back() {
        let entries = [
            "status",
            "schema bundle list",
            "schema plan /tmp/schema.txt",
        ];
        let mut history = History::default();
        for entry in entries {
            history.push(entry);
        }
        let mut line = Line::default();

        // Down with nothing being viewed changes nothing.
        line.replace("dra");
        assert!(!history.forward(&mut line), "nothing is being viewed");
        assert_eq!(line.text(), "dra");

        // Up to the oldest, then Down: each entry in turn, the draft at the end.
        assert!(history.back(&mut line), "the first Up takes the draft");
        assert_eq!(line.text(), "schema plan /tmp/schema.txt");
        assert!(history.back(&mut line));
        assert_eq!(line.text(), "schema bundle list");
        assert!(history.back(&mut line));
        assert_eq!(line.text(), "status");
        assert!(!history.back(&mut line), "the oldest is the end");
        assert!(history.forward(&mut line));
        assert_eq!(line.text(), "schema bundle list", "newer, not older");
        assert!(history.forward(&mut line));
        assert_eq!(line.text(), "schema plan /tmp/schema.txt");
        assert!(history.forward(&mut line));
        assert_eq!(line.text(), "dra", "the draft written before the first Up");
        assert!(
            !history.forward(&mut line),
            "past the newest nothing is viewed"
        );
        assert_eq!(line.text(), "dra", "and nothing is cleared");

        // From the newest, one Down gives the draft straight back.
        assert!(history.back(&mut line));
        assert_eq!(line.text(), "schema plan /tmp/schema.txt");
        assert!(history.forward(&mut line));
        assert_eq!(line.text(), "dra");

        // A new entry resets the view, and the walk is whole again.
        history.push("status --help");
        assert!(!history.forward(&mut line));
        assert!(history.back(&mut line));
        assert_eq!(line.text(), "status --help");

        // An empty history: neither key does anything.
        let mut empty = History::default();
        let mut line = Line::default();
        line.replace("kept");
        assert!(!empty.back(&mut line));
        assert!(!empty.forward(&mut line));
        assert_eq!(line.text(), "kept");
    }

    #[test]
    fn candidates_share_a_start_and_are_listed_across_the_width() {
        let candidates = ["status", "statue", "stash"].map(String::from);
        assert_eq!(common_prefix(&candidates), "sta");
        assert_eq!(common_prefix(&["status".to_string()]), "status");
        assert_eq!(common_prefix(&[]), "");
        assert_eq!(common_prefix(&["ab".to_string(), "".to_string()]), "");
        let listed = listing(
            &["alpha".to_string(), "beta".to_string(), "gamma".to_string()],
            14,
        );
        assert_eq!(
            listed, "alpha  beta\r\ngamma",
            "two spaces apart, wrapped at the width"
        );
        assert_eq!(
            listing(&["one".to_string(), "two".to_string()], usize::MAX),
            "one  two"
        );
        assert_eq!(
            listing(&["one".to_string()], 1),
            "one",
            "a candidate longer than the width is shown all the same"
        );
        assert_eq!(listing(&[], 80), "");
        assert_eq!(
            words_before("watch sub --kinds "),
            ["watch", "sub", "--kinds"]
        );
        assert!(words_before("").is_empty());
    }
}
