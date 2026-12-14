//! A process the test drives through a pipe, and its transcript (TASKS.md
//! T-426).
//!
//! [`Session`] is a product process started through the evidence recorder
//! with every pipe piped — `shell`, `script -`, a running `icelatte serve`:
//! the test writes to its stdin and reads its stdout line by line, as each
//! line arrives. Two things hold when it ends ([`Session::finish`]), and the
//! test ends there if either does not:
//!
//! - **the transcript is whole** — the process's stdout, byte for byte, read
//!   back as lines, is exactly the lines handed to the test: those it read
//!   and those it left unread, in the order it wrote them;
//! - **the recorder kept both pipes** — in a report run the application's
//!   log (stderr) and the answers (stdout) are each the bytes handed over
//!   ([`evidence::Spawned::settle_both`]); in an ordinary run nothing is
//!   written, and nothing is compared.
//!
//! A session dropped without `finish` — the test failed first — is killed,
//! and what its pipes carried is handed over all the same: a failed test
//! keeps its evidence.

use crate::evidence::{self, Spawned};
use std::cell::RefCell;
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

/// How long a killed process is given to go before its session reports it.
const KILLED_WAIT: Duration = Duration::from_secs(5);

/// How a session ended.
#[derive(Debug)]
pub struct Ended {
    /// How the process exited.
    pub status: ExitStatus,
    /// The process's stderr, whole: the application's log.
    pub log: Vec<u8>,
    /// The process's stdout, whole: its answers.
    pub transcript: Vec<u8>,
}

/// A product process the test talks to through a pipe, recorded whole.
pub struct Session {
    process: Option<Spawned>,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    /// Every line handed to the test, in the order it arrived.
    handed: RefCell<Vec<String>>,
    /// The process's stdout, whole, once its pipe ends.
    stdout: Option<thread::JoinHandle<Vec<u8>>>,
    stderr: Option<thread::JoinHandle<Vec<u8>>>,
}

impl Session {
    /// Start the process — `argv[0]` is the program — with every pipe piped,
    /// and record it. `prepare` gets the command as the recorder made it
    /// (TEST-EVIDENCE: a hermetic environment) and spawns it.
    pub fn start<S: AsRef<OsStr>, F>(argv: &[S], prepare: F) -> io::Result<Self>
    where
        F: FnOnce(&mut Command) -> io::Result<Child>,
    {
        let mut process = evidence::start(argv, |command| {
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            prepare(command)
        })?;
        // A preparer that gave the process no stdin (`Stdio::null()`) leaves
        // none to write to; stdout and stderr are asked for above and stay.
        let stdin = process.stdin.take();
        let stdout = process
            .stdout
            .take()
            .unwrap_or_else(|| unreachable!("stdout was piped"));
        let stderr = process
            .stderr
            .take()
            .unwrap_or_else(|| unreachable!("stderr was piped"));
        let (tx, rx) = mpsc::channel();
        let stdout = evidence::read_lines(stdout, move |line| {
            let _ = tx.send(line);
        });
        let stderr = thread::spawn(move || {
            let mut bytes = Vec::new();
            let mut pipe = stderr;
            let _ = pipe.read_to_end(&mut bytes);
            bytes
        });
        Ok(Self {
            process: Some(process),
            stdin,
            lines: rx,
            handed: RefCell::new(Vec::new()),
            stdout: Some(stdout),
            stderr: Some(stderr),
        })
    }

    /// The process's id, for a signal.
    pub fn id(&self) -> u32 {
        Child::id(
            self.process
                .as_ref()
                .unwrap_or_else(|| unreachable!("a session holds its process until it ends")),
        )
    }

    /// The status, if the process has ended.
    pub fn exited(&mut self) -> io::Result<Option<ExitStatus>> {
        Child::try_wait(
            self.process
                .as_mut()
                .unwrap_or_else(|| unreachable!("a session holds its process until it ends")),
        )
    }

    /// Write to the process's stdin and flush it.
    pub fn send(&mut self, text: &str) -> io::Result<()> {
        self.send_bytes(text.as_bytes())
    }

    /// Write bytes to the process's stdin and flush it.
    pub fn send_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| io::Error::other("this session's stdin is not a pipe"))?;
        stdin.write_all(bytes)?;
        stdin.flush()
    }

    /// End the process's input: it reads its stdin to the end from here on.
    pub fn close_stdin(&mut self) {
        self.stdin.take();
    }

    /// The next line the process wrote, if one arrived within `wait`:
    /// recorded as handed over.
    pub fn next_line(&self, wait: Duration) -> Option<String> {
        let line = self.lines.recv_timeout(wait).ok()?;
        self.handed.borrow_mut().push(line.clone());
        Some(line)
    }

    /// Wait for the end — at most `within`, then the process is killed — and
    /// keep the evidence. `close_stdin` ends the process's input first.
    /// `Err` names a process that did not end in time (its evidence is kept
    /// all the same) or one that could not be waited for.
    pub fn finish(self, close_stdin: bool, within: Duration) -> io::Result<Ended> {
        self.finish_with(close_stdin, within, Vec::new)
    }

    /// [`Self::finish`], with the log completed by `logged_elsewhere`: a
    /// product that writes its log to a file — a server configured to — has
    /// it read there once the process has ended and its pipe is drained, and
    /// what it logged is the pipe's bytes then those.
    pub fn finish_with(
        mut self,
        close_stdin: bool,
        within: Duration,
        logged_elsewhere: impl FnOnce() -> Vec<u8>,
    ) -> io::Result<Ended> {
        if close_stdin {
            self.stdin.take();
        }
        let deadline = Instant::now() + within;
        let over = loop {
            if self.exited()?.is_some() {
                break false;
            }
            if Instant::now() >= deadline {
                break true;
            }
            thread::sleep(Duration::from_millis(10));
        };
        if over {
            // It may have ended in the instant since it was asked: a kill
            // that finds nothing to kill is right too.
            let _ = Child::kill(
                self.process
                    .as_mut()
                    .unwrap_or_else(|| unreachable!("a session holds its process until it ends")),
            );
        }
        let mut process = self
            .process
            .take()
            .unwrap_or_else(|| unreachable!("a session holds its process until it ends"));
        let status = if over {
            // Killed: it is given a moment to go, and no longer — a process
            // that will not end is reported, never waited for.
            let by = Instant::now() + KILLED_WAIT;
            loop {
                if let Some(status) = Child::try_wait(&mut process)? {
                    break status;
                }
                if Instant::now() >= by {
                    drop(self.stdin.take());
                    return Err(io::Error::other(
                        "the process did not end in time and did not go when killed",
                    ));
                }
                thread::sleep(Duration::from_millis(10));
            }
        } else {
            Child::wait(&mut process)?
        };
        drop(self.stdin.take());
        let log = self
            .stderr
            .take()
            .unwrap_or_else(|| unreachable!("the stderr thread stays until the session ends"))
            .join()
            .unwrap_or_else(|e| panic!("the stderr reader: {e:?}"));
        let transcript = self
            .stdout
            .take()
            .unwrap_or_else(|| unreachable!("the stdout thread stays until the session ends"))
            .join()
            .unwrap_or_else(|e| panic!("the stdout reader: {e:?}"));
        let mut log = log;
        log.extend_from_slice(&logged_elsewhere());
        self.hand_over(process, status, &log, &transcript);
        if over {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("the process did not end within {within:?} and was killed"),
            ));
        }
        Ok(Ended {
            status,
            log,
            transcript,
        })
    }

    /// The two things that hold of an ended session, then the record: the
    /// transcript is the lines handed over, and the recorder kept both pipes.
    fn hand_over(&self, process: Spawned, status: ExitStatus, log: &[u8], transcript: &[u8]) {
        // What the test did not read is still the process's: every line it
        // wrote is one of these.
        let mut handed = self.handed.borrow_mut();
        handed.extend(self.lines.try_iter());
        assert_eq!(
            evidence::transcript_lines(transcript),
            handed.as_slice(),
            "the transcript is the whole of what the process wrote, as the lines handed over"
        );
        assert_eq!(
            process.settle_both(Some(status), log, transcript),
            evidence::handed(log, transcript),
            "the recorder kept the log and the transcript as they were handed over"
        );
    }
}

impl Drop for Session {
    /// A session the test never finished (it failed first): the process is
    /// killed, and what its pipes carried is handed over — without the two
    /// checks, which a killed process may not owe.
    fn drop(&mut self) {
        self.stdin.take();
        let Some(mut process) = self.process.take() else {
            return;
        };
        let _ = Child::kill(&mut process);
        let status = Child::wait(&mut process).ok();
        let log = self
            .stderr
            .take()
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default();
        let transcript = self
            .stdout
            .take()
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default();
        process.settle_both(status, &log, &transcript);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How long a test waits for a line it knows is coming.
    const SOON: Duration = Duration::from_secs(5);

    #[test]
    fn a_session_hands_over_its_lines_and_keeps_its_whole_output() {
        let mut session = Session::start(
            &[
                "sh",
                "-c",
                "read line; printf 'got %s\\n' \"$line\"; printf 'log line\\n' >&2; \
                 printf 'unread\\n'; exit 7",
            ],
            |command| command.spawn(),
        )
        .expect("it starts");
        session.send("hello\n").expect("the stdin");
        assert_eq!(
            session.next_line(SOON).as_deref(),
            Some("got hello"),
            "the answer as it arrives"
        );
        let ended = session.finish(false, SOON).expect("it ends");
        assert_eq!(ended.status.code(), Some(7));
        assert_eq!(ended.log, b"log line\n", "the log is stderr, whole");
        assert_eq!(
            ended.transcript, b"got hello\nunread\n",
            "the transcript is stdout, whole — the unread line too"
        );
    }

    #[test]
    fn closing_stdin_ends_a_process_that_reads_to_its_end() {
        let mut session = Session::start(
            &[
                "sh",
                "-c",
                "read line; printf 'saw %s\\n' \"$line\"; read rest; true",
            ],
            |command| command.spawn(),
        )
        .expect("it starts");
        session.send("one\n").expect("the stdin");
        assert_eq!(session.next_line(SOON).as_deref(), Some("saw one"));
        assert!(
            session.exited().expect("asked").is_none(),
            "its stdin still open, it waits"
        );
        let ended = session
            .finish(true, SOON)
            .expect("it ends once its stdin closed");
        assert_eq!(ended.status.code(), Some(0));
        assert_eq!(ended.transcript, b"saw one\n");
    }

    #[test]
    fn a_log_written_elsewhere_completes_the_log_of_an_ended_session() {
        let session = Session::start(
            &[
                "sh",
                "-c",
                "printf 'answer\\n'; printf 'on the pipe\\n' >&2",
            ],
            |command| command.spawn(),
        )
        .expect("it starts");
        let ended = session
            .finish_with(false, SOON, || b"and in the file\n".to_vec())
            .expect("it ends");
        assert_eq!(ended.log, b"on the pipe\nand in the file\n");
        assert_eq!(ended.transcript, b"answer\n");
    }

    #[test]
    fn closed_stdin_ends_the_input_and_the_session_goes_on() {
        let mut session = Session::start(
            &[
                "sh",
                "-c",
                "read line; printf 'saw %s\\n' \"$line\"; read rest; true",
            ],
            |command| command.spawn(),
        )
        .expect("it starts");
        session.send("one\n").expect("the stdin");
        assert_eq!(session.next_line(SOON).as_deref(), Some("saw one"));
        session.close_stdin();
        assert!(
            session.send("two\n").is_err(),
            "there is nothing to write to once the input is closed"
        );
        let ended = session
            .finish(false, SOON)
            .expect("its input ended, so it ends");
        assert_eq!(ended.status.code(), Some(0));
        assert_eq!(
            ended.transcript, b"saw one\n",
            "nothing after the close was written"
        );
    }

    #[test]
    fn a_process_that_does_not_end_in_time_is_killed() {
        let mut session = Session::start(
            &[
                "sh",
                "-c",
                "read line; printf 'saw %s\\n' \"$line\"; printf 'log\\n' >&2; read rest",
            ],
            |command| command.spawn(),
        )
        .expect("it starts");
        session.send("one\n").expect("the stdin");
        assert_eq!(session.next_line(SOON).as_deref(), Some("saw one"));
        let pid = session.id();
        let error = session
            .finish(false, Duration::from_millis(300))
            .expect_err("it does not end while its stdin stays open");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut, "{error}");
        // SAFETY: `kill` with signal 0 only asks whether the pid is there.
        let gone = unsafe { libc::kill(i32::try_from(pid).expect("a pid"), 0) } == -1;
        assert!(gone, "the process was killed, not left behind");
    }

    #[test]
    fn a_dropped_session_takes_its_process_with_it() {
        // `sleep` reads no input and ends only when it is killed (or in a
        // minute, should a session ever leave it behind).
        let session = Session::start(&["sh", "-c", "exec sleep 60"], |command| command.spawn())
            .expect("it starts");
        let pid = session.id();
        let dropped = Instant::now();
        drop(session);
        assert!(
            dropped.elapsed() < SOON,
            "a session that is dropped does not wait for its process to end by itself: {:?}",
            dropped.elapsed()
        );
        // SAFETY: `kill` with signal 0 only asks whether the pid is there.
        let gone = unsafe { libc::kill(i32::try_from(pid).expect("a pid"), 0) } == -1;
        assert!(gone, "a session that was never finished kills its process");
    }

    #[test]
    fn a_process_that_ends_early_is_seen_ended() {
        let mut session = Session::start(&["sh", "-c", "printf 'bye\\n'; exit 3"], |command| {
            command.spawn()
        })
        .expect("it starts");
        assert_eq!(session.next_line(SOON).as_deref(), Some("bye"));
        let by = Instant::now() + SOON;
        let status = loop {
            if let Some(status) = session.exited().expect("asked") {
                break status;
            }
            assert!(Instant::now() < by, "it ends on its own");
            thread::sleep(Duration::from_millis(10));
        };
        let ended = session.finish(false, SOON).expect("it ended");
        assert_eq!(ended.status, status);
        assert_eq!(ended.status.code(), Some(3));
        assert!(ended.log.is_empty() && ended.transcript == b"bye\n");
    }
}
