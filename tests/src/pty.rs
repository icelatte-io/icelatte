//! A pseudo-terminal for a test: what a terminal would show (TASKS.md T-427).
//!
//! [`Pty::open`] makes a terminal of 24 rows and 80 columns and gives its
//! slave side for a process's stdin, stdout and stderr. Whatever the process
//! writes is read on a thread of its own and applied to a [`Screen`] — a
//! model of the terminal that understands what a line editor writes
//! (printable text, carriage returns, the ANSI moves and erases) — so a test
//! reads what a user would see, not the bytes that drew it. What a test
//! writes with [`Pty::press`] reaches the process as its keys.

use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const ROWS: u16 = 24;
pub const COLUMNS: usize = 80;

/// How long a test waits for something to come up on the screen.
pub const STEP: Duration = Duration::from_secs(8);

/// The keys a test presses, as the terminal sends them.
pub const ENTER: &str = "\r";
pub const TAB: &str = "\t";
pub const BACKSPACE: &str = "\x7f";
pub const DELETE: &str = "\x1b[3~";
pub const UP: &str = "\x1b[A";
pub const DOWN: &str = "\x1b[B";
pub const LEFT: &str = "\x1b[D";
pub const RIGHT: &str = "\x1b[C";
pub const HOME: &str = "\x1b[H";
pub const END: &str = "\x1b[F";

/// Ctrl and a letter, as the terminal sends it (`control('d')` is Ctrl-D).
pub fn control(letter: char) -> String {
    ((letter.to_ascii_uppercase() as u8 - b'A' + 1) as char).to_string()
}

/// A test's terminal.
pub struct Pty {
    write: File,
    screen: Arc<Mutex<Screen>>,
    /// How many bytes the process wrote so far.
    seen: Arc<Mutex<u64>>,
    stop: Arc<AtomicBool>,
    reader: Option<thread::JoinHandle<()>>,
    /// Every byte the process wrote, as it wrote it — before the screen
    /// model folds a long line at the terminal's edge.
    raw: Arc<Mutex<Vec<u8>>>,
    /// The process's side of the terminal, kept for a resize.
    slave: OwnedFd,
}

impl Pty {
    /// The terminal, and its slave side for a process's three standard streams.
    pub fn open() -> io::Result<(Self, OwnedFd)> {
        Self::open_with(COLUMNS, ROWS)
    }

    /// The terminal of a given width, in columns, and height, in rows — a
    /// test of a layout reads the same answer at several widths.
    pub fn open_with(columns: usize, rows: u16) -> io::Result<(Self, OwnedFd)> {
        let mut master: RawFd = 0;
        let mut slave: RawFd = 0;
        // SAFETY: `openpty` fills the two descriptors given and reads no
        // pointer but a null one.
        if unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `openpty` gave the descriptor, and nothing else owns it.
        let slave = unsafe { OwnedFd::from_raw_fd(slave) };
        let kept = slave.try_clone()?;
        let size = libc::winsize {
            ws_row: rows,
            ws_col: columns as u16,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: `TIOCSWINSZ` sets the terminal's size from the struct given.
        unsafe {
            libc::ioctl(slave.as_raw_fd(), libc::TIOCSWINSZ, &size);
        }
        // SAFETY: `openpty` gave the descriptor, and nothing else owns it.
        let write = File::from(unsafe { OwnedFd::from_raw_fd(master) });
        let read = write.try_clone()?;
        let screen = Arc::new(Mutex::new(Screen::new(columns)));
        let seen = Arc::new(Mutex::new(0u64));
        let stop = Arc::new(AtomicBool::new(false));
        let raw = Arc::new(Mutex::new(Vec::new()));
        let reader = {
            let (screen, seen, stop, raw) = (
                Arc::clone(&screen),
                Arc::clone(&seen),
                Arc::clone(&stop),
                Arc::clone(&raw),
            );
            thread::spawn(move || watch(read, screen, seen, stop, raw))
        };
        Ok((
            Self {
                write,
                screen,
                seen,
                stop,
                reader: Some(reader),
                raw,
                slave: kept,
            },
            slave,
        ))
    }

    /// How many bytes the process wrote so far.
    pub fn written(&self) -> u64 {
        self.seen()
    }

    /// Every byte the process wrote so far, as text.
    pub fn raw(&self) -> String {
        String::from_utf8_lossy(
            &self
                .raw
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
        .into_owned()
    }

    /// Resize the terminal: the size is set and the process is told, as a
    /// real terminal tells it (the signal of a resize).
    pub fn resize(&self, columns: usize, rows: u16) {
        let size = libc::winsize {
            ws_row: rows,
            ws_col: columns as u16,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: `TIOCSWINSZ` sets the terminal's size from the struct given.
        unsafe {
            libc::ioctl(self.slave.as_raw_fd(), libc::TIOCSWINSZ, &size);
        }
        self.screen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .resize(columns);
    }

    /// Send keys to the process.
    pub fn press(&self, keys: &str) {
        let bytes = keys.as_bytes();
        let mut sent = 0;
        while sent < bytes.len() {
            // SAFETY: the descriptor is this test's side of the terminal, open
            // for writing, and the slice is as long as said.
            let written = unsafe {
                libc::write(
                    self.write.as_raw_fd(),
                    bytes[sent..].as_ptr().cast(),
                    bytes.len() - sent,
                )
            };
            assert!(
                written > 0,
                "write to the terminal: {}",
                io::Error::last_os_error()
            );
            sent += written as usize;
        }
    }

    /// Send text as typed.
    pub fn type_text(&self, text: &str) {
        self.press(text);
    }

    /// Everything on the screen: the lines that scrolled up, then the row
    /// under the cursor.
    pub fn screen(&self) -> String {
        self.model().text()
    }

    /// The terminal's cursor: its row (0 is the row under the cursor) and
    /// its column, in characters from the row's start.
    pub fn column(&self) -> usize {
        self.model().col
    }

    /// The row under the cursor as it stands, trailing spaces kept.
    pub fn row(&self) -> String {
        self.model().row_text()
    }

    /// The lines that ended — what scrolled up, and what was printed whole.
    pub fn lines(&self) -> Vec<String> {
        self.model().lines.clone()
    }

    /// The session as a reader sees it: every line that ended.
    pub fn transcript(&self) -> String {
        let mut text = String::new();
        for line in self.lines() {
            text.push_str(&line);
            text.push('\n');
        }
        text
    }

    /// Wait until `text` is on the screen; the test fails with the screen
    /// when it does not come up in time.
    /// Wait until `text` is on the screen; the test fails with the screen
    /// when it does not come up in time.
    pub fn expect(&self, text: &str) {
        self.wait_for(|text_shown| text_shown.contains(text), text);
    }

    /// Wait until a line that ended holds `text`.
    pub fn expect_line(&self, text: &str) {
        self.wait_for(
            |shown| shown.split('\n').any(|line| line.contains(text)),
            text,
        );
    }

    /// Wait until the screen, read whole and let go, satisfies `shown`.
    fn wait_for(&self, shown: impl Fn(&str) -> bool, text: &str) {
        let by = Instant::now() + STEP;
        loop {
            let screen = self.screen();
            if shown(&screen) {
                return;
            }
            assert!(
                Instant::now() < by,
                "`{text}` did not come up within {STEP:?}; the screen:\n{screen}"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Wait until nothing has come for `quiet`, within [`STEP`]: `false` when
    /// it kept coming.
    pub fn quiet(&self, quiet: Duration) -> bool {
        let by = Instant::now() + STEP;
        loop {
            let before = self.seen();
            thread::sleep(quiet);
            if self.seen() == before {
                return true;
            }
            if Instant::now() >= by {
                return false;
            }
        }
    }

    /// Wait until nothing more comes for a moment.
    pub fn settle(&self) {
        assert!(
            self.quiet(Duration::from_millis(150)),
            "the screen kept changing"
        );
    }

    fn seen(&self) -> u64 {
        *self
            .seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn model(&self) -> std::sync::MutexGuard<'_, Screen> {
        self.screen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Drop for Pty {
    /// The terminal goes with its reader: the process sees its input end.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// Read the terminal's other side until told to stop, applying what comes.
fn watch(
    mut read: File,
    screen: Arc<Mutex<Screen>>,
    seen: Arc<Mutex<u64>>,
    stop: Arc<AtomicBool>,
    raw: Arc<Mutex<Vec<u8>>>,
) {
    let mut bytes = [0u8; 4096];
    while !stop.load(Ordering::Acquire) {
        if !readable(read.as_raw_fd()) {
            continue;
        }
        let taken = match read.read(&mut bytes) {
            Ok(0) | Err(_) => break,
            Ok(taken) => taken,
        };
        *seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) += taken as u64;
        raw.lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .extend_from_slice(&bytes[..taken]);
        screen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .feed(&bytes[..taken]);
    }
}

/// Whether the terminal wrote something in the last 20 ms.
fn readable(fd: RawFd) -> bool {
    let mut descriptor = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: `poll` reads the one descriptor record given.
    let ready = unsafe { libc::poll(&mut descriptor, 1, 20) };
    ready > 0
}

/// A terminal's screen: the lines that ended, and the row under the cursor.
#[derive(Debug)]
pub struct Screen {
    columns: usize,
    lines: Vec<String>,
    row: Vec<char>,
    col: usize,
    escape: Escape,
    /// The bytes of a character not yet whole.
    pending: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
enum Escape {
    None,
    /// Escape alone, waiting for what follows.
    Started,
    /// A CSI sequence: its bytes so far, after `ESC [`.
    Csi(Vec<u8>),
    /// Escape and a byte that is not `[`: that byte is dropped with it.
    Other,
}

impl Screen {
    pub fn new(columns: usize) -> Self {
        Self {
            columns,
            lines: Vec::new(),
            row: Vec::new(),
            col: 0,
            escape: Escape::None,
            pending: Vec::new(),
        }
    }

    /// The terminal was resized: the model folds at the new width.
    pub fn resize(&mut self, columns: usize) {
        self.columns = columns;
    }

    /// Apply what the terminal wrote.
    pub fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.byte(byte);
        }
    }

    fn byte(&mut self, byte: u8) {
        match std::mem::replace(&mut self.escape, Escape::None) {
            Escape::Started => {
                self.escape = if byte == b'[' {
                    Escape::Csi(Vec::new())
                } else {
                    Escape::Other
                };
            }
            Escape::Csi(mut parameters) => {
                if (0x40..=0x7E).contains(&byte) {
                    self.control_sequence(&parameters, byte);
                } else {
                    parameters.push(byte);
                    self.escape = Escape::Csi(parameters);
                }
            }
            Escape::Other => {}
            Escape::None => match byte {
                0x1B => self.escape = Escape::Started,
                b'\r' => self.col = 0,
                b'\n' => self.end_line(),
                0x08 => self.col = self.col.saturating_sub(1),
                b'\t' => self.col = (self.col / 8 + 1) * 8,
                0x07 | 0x00 => {}
                0x20..=0x7E => self.put(char::from(byte)),
                _ => self.character(byte),
            },
        }
    }

    fn character(&mut self, byte: u8) {
        self.pending.push(byte);
        match std::str::from_utf8(&self.pending) {
            Ok(text) => {
                if let Some(ch) = text.chars().next() {
                    self.put(ch);
                }
                self.pending.clear();
            }
            Err(_) if self.pending.len() >= 4 => self.pending.clear(),
            Err(_) => {}
        }
    }

    /// `ESC [ parameters final`: the moves and erases a line editor makes.
    fn control_sequence(&mut self, parameters: &[u8], final_byte: u8) {
        let count = |default: usize| -> usize {
            let text = String::from_utf8_lossy(parameters);
            match text
                .split(';')
                .next()
                .and_then(|first| first.parse::<usize>().ok())
            {
                Some(0) | None => default,
                Some(n) => n,
            }
        };
        match final_byte {
            // Erase from the cursor: to the end of the row, or the whole screen.
            b'J' if parameters == b"2" => {
                self.lines.clear();
                self.row.clear();
                self.col = 0;
            }
            b'J' => {
                self.row.truncate(self.col);
            }
            // Erase the row: from the cursor to its end, its whole length, or
            // from its start to the cursor (in blanks).
            b'K' if parameters == b"2" => {
                self.row.clear();
            }
            b'K' if parameters == b"1" => {
                for at in 0..self.col.min(self.row.len()) {
                    self.row[at] = ' ';
                }
            }
            b'K' => {
                self.row.truncate(self.col);
            }
            b'C' => self.col += count(1),
            b'D' => self.col = self.col.saturating_sub(count(1)),
            b'G' => self.col = count(1) - 1,
            // A row up or down, home: the model has one row under the cursor.
            b'A' | b'B' | b'H' | b'm' => {}
            _ => {}
        }
    }

    fn put(&mut self, ch: char) {
        if self.col >= self.columns {
            self.end_line();
        }
        while self.row.len() < self.col {
            self.row.push(' ');
        }
        if self.col < self.row.len() {
            self.row[self.col] = ch;
        } else {
            self.row.push(ch);
        }
        self.col += 1;
    }

    fn end_line(&mut self) {
        let row = std::mem::take(&mut self.row);
        self.lines
            .push(row.iter().collect::<String>().trim_end().to_string());
        self.col = 0;
    }

    /// The row under the cursor, its trailing spaces kept — a prompt ends
    /// in one.
    fn row_text(&self) -> String {
        self.row.iter().collect()
    }

    /// The whole screen.
    pub fn text(&self) -> String {
        format!("{}\n{}", self.lines.join("\n"), self.row_text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_shows_what_a_line_editor_drew() {
        let mut screen = Screen::new(80);
        screen.feed(b"icelatte(pm)> sta\x1b[4Gx");
        assert_eq!(
            screen.text(),
            "\nicexatte(pm)> sta",
            "a move to the fourth column, then an overwrite"
        );
        screen.feed(b"\r\x1b[Jicelatte(pm)> status\r\nkey  pm\r\nicelatte(pm)> ");
        assert_eq!(screen.lines, ["icelatte(pm)> status", "key  pm"]);
        assert_eq!(
            screen.text(),
            "icelatte(pm)> status\nkey  pm\nicelatte(pm)> "
        );
        assert_eq!(
            screen.row_text(),
            "icelatte(pm)> ",
            "a prompt's last space is kept"
        );
        screen.feed(b"\r\x1b[Jicelatte(pm)> status\r\nkey  pm  \r\n");
        assert_eq!(screen.lines[..1], ["icelatte(pm)> status"]);
        assert_eq!(
            screen.lines[1], "key  pm",
            "a line that ended loses its trailing spaces"
        );
    }

    #[test]
    fn a_screen_keeps_its_characters_and_erases_its_rows() {
        let mut screen = Screen::new(80);
        screen.feed("…> title\r\n".as_bytes());
        assert_eq!(
            screen.lines,
            ["…> title"],
            "a character of three bytes is one"
        );
        screen.feed(b"abc\r\x1b[K");
        assert_eq!(
            screen.text(),
            "…> title\n",
            "erased from the cursor to the row's end"
        );
        screen.feed(b"one\x08\x08x");
        assert_eq!(
            screen.row_text(),
            "oxe",
            "two backspaces, then an overwrite"
        );
        screen.feed(b"\x1b[1mbold\x1b[0m\x07");
        assert_eq!(
            screen.row_text(),
            "oxbold",
            "written over what was there; colour and a bell draw nothing"
        );
        screen.feed(b"\r\x1b[3C\x1b[1K");
        assert_eq!(
            screen.row_text(),
            "   old",
            "erased in blanks from the row's start to the cursor"
        );
        screen.feed(b"\x1b[2Kz");
        assert_eq!(
            screen.row_text(),
            "   z",
            "the whole row erased, the cursor where it was"
        );
        screen.feed(b"\rz\x1bOA\x1b[2Jafter");
        assert_eq!(
            screen.lines,
            Vec::<String>::new(),
            "the whole screen erased"
        );
        assert_eq!(screen.text(), "\nafter");
        assert_eq!(screen.col, 5);
        screen.feed(b"\r\x1b[3D\x1b[CG");
        assert_eq!(screen.row_text(), "aGter", "a column move is absolute");
        screen.feed(b"\r\x1b[2C\x1b[1D-");
        assert_eq!(
            screen.row_text(),
            "a-ter",
            "and the others count from the cursor"
        );
    }

    #[test]
    fn a_row_wraps_at_the_columns() {
        let mut screen = Screen::new(10);
        screen.feed(b"0123456789abc");
        assert_eq!(screen.lines, ["0123456789"]);
        assert_eq!(screen.row_text(), "abc");
        screen.feed(b"\r\x1b[K");
        assert_eq!(screen.row_text(), "", "erased from the row's start");
    }

    #[test]
    fn control_keys_are_the_terminal_s_bytes() {
        assert_eq!(control('d'), "\u{4}");
        assert_eq!(control('a'), "\u{1}");
        assert_eq!(control('L'), "\u{c}");
        assert_eq!(
            (UP, DOWN, LEFT, RIGHT),
            ("\x1b[A", "\x1b[B", "\x1b[D", "\x1b[C")
        );
        assert_eq!(
            (ENTER, TAB, BACKSPACE, DELETE),
            ("\r", "\t", "\x7f", "\x1b[3~")
        );
    }
}
