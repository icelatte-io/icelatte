//! Interactive session (`icelatte-cli [GLOBAL] shell`; SPEC-02 §5, §6, §9;
//! TASKS.md T-519, D6; BACKLOG ED-77): holds ONE open session (network client
//! or embedded), executes commands line-by-line, spans transactions across
//! lines, pages cursors by id, receives and prints server-pushed watch events
//! asynchronously while idle, answers server keepalives, and recovers from
//! command errors without terminating the session.
//!
//! Two input backends, one loop (Rule 14 decision; MANIFEST P11 — no external
//! line-editing crate). On a terminal the line is edited
//! ([`crate::lineedit`]): the arrows and the Ctrl keys, a history that
//! outlives the session, completion, a line ending in a backslash continued
//! on the next, and a watch event pushed while a line is being typed printed
//! above it (TASKS.md T-427). The prompt `icelatte(<db>)> ` names the
//! transaction — `(txn)`, `(aborted)` — and goes to stderr with everything
//! else the terminal shows. Piped, lines are read as they come and nothing
//! is written to the prompt: stdout carries the text or the JSON Lines
//! alone, byte for byte as it was.

use crate::app::{CliError, Global};
use crate::command::{self, Mode};
use crate::connect::ClientTarget;
use crate::read;
use crate::session::{LiveEvent, LiveNotice, Session, TxnPrompt};
use icelatte_cli::args::Args;
use icelatte_cli::lineedit::{self, Action, History, LineEditor, RawMode};
use icelatte_cli::output::{Format, FormatError, Out, Theme};
use icelatte_cli::syntax::split_line;
use serde_json::Value as Json;
use std::io::{self, BufRead, Write};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

/// Poll slice for server-pushed watch events and keepalive PINGs while idle.
const POLL_SLICE: Duration = Duration::from_millis(25);

/// How long the wire is asked between two keys on a terminal: a client's poll
/// of no time at all reads nothing.
const POLL_PUSH: Duration = Duration::from_millis(1);

pub const SHELL_HELP: &str = "\
THE SESSION — its commands are words, and no flag carries a dash
    help | ? | --help                        this list
    help <command> | <command> --help        the usage of one command
    exit | quit                             close the session and leave

SHELL COMMANDS — the dotted forms are the same commands
    .help                                   this list; `.help <command>` — the usage of one command
    .format [text|json]                     show or switch output format
    .timing on|off                          show how long each command took
    .headers on|off                         name the columns of the tables
    .theme [plain|color]                    show or switch the terminal theme
    .watches                                list active live watch subscriptions
    .quit | .exit                           close the session and leave

ON A TERMINAL
    arrows · Home/End · Ctrl-A/Ctrl-E       move · Backspace/Delete · Ctrl-W/U/K edit
    Up/Down · Ctrl-P/Ctrl-N                 the history ($XDG_STATE_HOME/icelatte/shell_history)
    Tab                                     verbs, dot-commands, catalog keys
    a line ending in \\ continues · Ctrl-L clears · Ctrl-C drops the line · Ctrl-D leaves

LIVE WATCHES
    watch sub [--since lsn] [--kinds state,attr,struct,action,enabled,timer] [--subtree <address>]
    watch unsub <watch_id>
    watch list
    watch [--since lsn] [--kinds …] [--subtree <address>] [--max n]   one-shot drain

TRANSACTIONS & CURSORS
    txn begin | txn commit | txn rollback
    cursor open <flags> · cursor fetch <id> [--rows n] [--bytes n] · cursor close <id>

WRITES, READS, SCHEMA & OPS
    create-node · delete-node · link · unlink · set-attr · append-rows · append-cells
    action · grant · revoke · advance-time
    snapshot · read-node · cursor · blockers · history
    schema plan <file> · schema apply <file> · schema bundle install|list · schema dump
    checkpoint · reindex · status · database list|status|create|drop (client mode)
";

pub fn run(
    global: &Global,
    words: &[String],
    out: &mut Out,
    sink: &mut dyn Write,
) -> Result<(), CliError> {
    parse_args(words)?;
    let session = Session::open_embedded(global)?;
    run_loop(session, out, sink)
}

pub fn run_client(
    target: &ClientTarget,
    words: &[String],
    out: &mut Out,
    sink: &mut dyn Write,
) -> Result<(), CliError> {
    parse_args(words)?;
    let session = Session::open_client(target)?;
    run_loop(session, out, sink)
}

fn parse_args(words: &[String]) -> Result<(), CliError> {
    Args::parse(words, &[], &[])
        .map_err(|e| CliError::Usage(e.to_string()))?
        .no_positionals()
        .map_err(|e| CliError::Usage(e.to_string()))
}

enum Input {
    Line(String),
    InvalidUtf8,
    Io(io::Error),
    Eof,
}

fn spawn_stdin_reader() -> Receiver<Input> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let stdin = io::stdin();
        let mut reader = stdin.lock();
        let mut buf = String::new();
        loop {
            buf.clear();
            match reader.read_line(&mut buf) {
                Ok(0) => {
                    let _ = tx.send(Input::Eof);
                    break;
                }
                Ok(_) => {
                    if tx.send(Input::Line(std::mem::take(&mut buf))).is_err() {
                        break;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                    if tx.send(Input::InvalidUtf8).is_err() {
                        break;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Input::Io(e));
                    break;
                }
            }
        }
    });
    rx
}

/// Whether the shell edits on a terminal: stdin and stderr are one.
#[cfg(unix)]
fn on_terminal() -> bool {
    // SAFETY: `isatty` takes plain POSIX file descriptors and has no side effects.
    unsafe { libc::isatty(libc::STDIN_FILENO) != 0 && libc::isatty(libc::STDERR_FILENO) != 0 }
}

#[cfg(not(unix))]
fn on_terminal() -> bool {
    false
}

/// The prompt: the database, the base of a relative path when the session's
/// context names one (SPEC-02 §12.66), and a transaction when one is open
/// or aborted.
fn prompt_text(session: &Session) -> String {
    let mark = match session.txn_prompt() {
        TxnPrompt::None => "",
        TxnPrompt::Open => " (txn)",
        TxnPrompt::Aborted => " (aborted)",
    };
    format!(
        "icelatte({}{base}){mark}> ",
        session.database_key(),
        base = session.base_label()
    )
}

/// What the shell's meta commands set while it runs.
#[derive(Debug, Default, Clone, Copy)]
struct Settings {
    /// `Time: …` after each command.
    timing: bool,
    /// The input is a terminal: what only a terminal shows is allowed.
    terminal: bool,
}

enum Control {
    Continue,
    Quit,
}

fn run_loop(mut session: Session, out: &mut Out, sink: &mut dyn Write) -> Result<(), CliError> {
    if on_terminal() {
        return terminal_loop(session, out, sink);
    }
    let rx = spawn_stdin_reader();
    let mut line_no: usize = 0;
    let mut settings = Settings::default();
    let mut fatal: Option<CliError> = None;

    loop {
        let input = match next_input(&mut session, &rx, out, sink) {
            Ok(Some(input)) => input,
            Ok(None) => break,
            Err(err) => {
                fatal = Some(err);
                break;
            }
        };

        match input {
            Input::Eof => break,
            Input::InvalidUtf8 => {
                line_no += 1;
                eprintln!("icelatte-cli: line {line_no}: not UTF-8");
            }
            Input::Io(e) => {
                fatal = Some(CliError::Internal(format!("stdin: {e}")));
                break;
            }
            Input::Line(raw) => {
                line_no += 1;
                let line = raw.strip_suffix('\n').unwrap_or(&raw);
                let line = line.strip_suffix('\r').unwrap_or(line);
                match handle_line(&mut session, line_no, line, out, sink, &mut settings) {
                    Ok(Control::Continue) => {}
                    Ok(Control::Quit) => break,
                    Err(err) => {
                        fatal = Some(err);
                        break;
                    }
                }
            }
        }
    }

    if let Some(err) = fatal {
        // Transport or stdout already failed; best-effort cleanup, return the fatal error.
        let _ = session.close();
        return Err(err);
    }
    session.close()
}

/// The shell on a terminal: every line is edited, and the loop between two
/// lines polls the wire as the piped loop does. The terminal is back to what
/// it was before the session closes and anything is said of how that went.
fn terminal_loop(
    mut session: Session,
    out: &mut Out,
    sink: &mut dyn Write,
) -> Result<(), CliError> {
    let (fatal, on_prompt) = {
        let raw = RawMode::enter().map_err(terminal)?;
        // W3: the terminal's resizes reach the editor.
        lineedit::watch_resize().map_err(terminal)?;
        let (file, history) = load_history();
        let mut editor = LineEditor::new(file, history);
        let mut settings = Settings {
            timing: false,
            terminal: true,
        };
        let mut line_no: usize = 0;
        let mut fatal = None;
        let mut on_prompt = true;
        editor.start(&prompt_text(&session)).map_err(terminal)?;
        while fatal.is_none() {
            let taken = match read_edited(&mut editor, &mut session, out, sink) {
                Ok(taken) => taken,
                Err(err) => {
                    fatal = Some(err);
                    break;
                }
            };
            let line = match taken {
                Input::Line(line) => line,
                Input::Eof => break,
                Input::InvalidUtf8 | Input::Io(_) => unreachable!("an edited line is UTF-8"),
            };
            line_no += 1;
            let started = Instant::now();
            let result = handle_line(&mut session, line_no, &line, out, sink, &mut settings);
            if settings.timing {
                eprintln!("Time: {}", elapsed_text(started.elapsed()));
            }
            match result {
                Ok(Control::Continue) => {}
                Ok(Control::Quit) => {
                    on_prompt = false;
                    break;
                }
                Err(err) => {
                    fatal = Some(err);
                    break;
                }
            }
            if !line.trim().is_empty()
                && let Err(e) = editor.remember(&line)
            {
                eprintln!("icelatte-cli: history: {e}");
            }
            match editor.start(&prompt_text(&session)) {
                Ok(()) => {}
                Err(err) => fatal = Some(terminal(err)),
            }
        }
        drop(editor);
        drop(raw);
        (fatal, on_prompt)
    };
    if on_prompt {
        // The cursor waited at a prompt: give the terminal its line back.
        let _ = writeln!(io::stderr());
    }
    if let Some(err) = fatal {
        let _ = session.close();
        return Err(err);
    }
    session.close()
}

/// The width for the next answer (W1, W3 of the presentation design): read
/// again before each command and after a resize, for a terminal may have
/// changed; nothing is read where nobody reads on a terminal.
fn measure(out: &mut Out) {
    if out.on_terminal() {
        let width = icelatte_cli::present::width(libc::STDOUT_FILENO);
        out.set_width(width);
    }
}

/// One line from the terminal: keys applied until Enter, the wire polled
/// after every key and whenever none arrived.
fn read_edited(
    editor: &mut LineEditor,
    session: &mut Session,
    out: &mut Out,
    sink: &mut dyn Write,
) -> Result<Input, CliError> {
    loop {
        let key = editor.next_key(POLL_SLICE).map_err(terminal)?;
        // W3: the terminal was resized — the line is drawn again at the new
        // width, and the next answer is laid out for it.
        if editor.redraw_resized().map_err(terminal)? {
            measure(out);
        }
        if let Some(key) = key {
            match editor
                .apply(key, &|word, before| completions(session, word, before))
                .map_err(terminal)?
            {
                Action::Editing => {}
                Action::Submit(text) => return Ok(Input::Line(text)),
                Action::Eof => return Ok(Input::Eof),
            }
        }
        pushed(editor, session, out, sink)?;
    }
}

/// What the server pushed while no key arrived, printed above the line.
fn pushed(
    editor: &mut LineEditor,
    session: &mut Session,
    out: &mut Out,
    sink: &mut dyn Write,
) -> Result<(), CliError> {
    let (events, notices) = session.poll_live(POLL_PUSH)?;
    if events.is_empty() && notices.is_empty() {
        return Ok(());
    }
    editor
        .external()
        .above_prompt(|_| {
            render_live(&events, &notices, out);
            out.flush_to(sink)
        })
        .map_err(|e| CliError::Internal(format!("stdout: {e}")))
}

fn terminal(error: io::Error) -> CliError {
    CliError::Internal(format!("terminal: {error}"))
}

/// The history of the sessions before, and the file this one adds to.
fn load_history() -> (Option<std::path::PathBuf>, History) {
    let Some(file) = lineedit::history_path() else {
        return (None, History::default());
    };
    match lineedit::load_history(&file) {
        Ok(history) => (Some(file), history),
        Err(e) => {
            eprintln!("icelatte-cli: history: {}: {e}", file.display());
            (None, History::default())
        }
    }
}

/// A duration as a timing footer reads it.
fn elapsed_text(took: Duration) -> String {
    let micros = took.as_micros();
    if micros < 1_000 {
        format!("{micros} µs")
    } else if micros < 1_000_000 {
        format!("{:.3} ms", micros as f64 / 1_000.0)
    } else {
        format!("{:.3} s", micros as f64 / 1_000_000.0)
    }
}

/// Wait for the next input event while polling the wire socket (in client mode)
/// for live server-pushed watch events, notices, and keepalive PINGs.
fn next_input(
    session: &mut Session,
    rx: &Receiver<Input>,
    out: &mut Out,
    sink: &mut dyn Write,
) -> Result<Option<Input>, CliError> {
    if !session.is_client() {
        return Ok(rx.recv().ok());
    }
    loop {
        match rx.try_recv() {
            Ok(input) => return Ok(Some(input)),
            Err(TryRecvError::Disconnected) => return Ok(None),
            Err(TryRecvError::Empty) => {}
        }
        let (events, notices) = session.poll_live(POLL_SLICE)?;
        if !events.is_empty() || !notices.is_empty() {
            render_live(&events, &notices, out);
            out.flush_to(sink)
                .map_err(|e| CliError::Internal(format!("stdout: {e}")))?;
        }
    }
}

fn handle_line(
    session: &mut Session,
    line_no: usize,
    line: &str,
    out: &mut Out,
    sink: &mut dyn Write,
    settings: &mut Settings,
) -> Result<Control, CliError> {
    let words = match split_line(line_no, line) {
        Ok(words) => words,
        Err(e) => {
            eprintln!("icelatte-cli: {e}");
            return Ok(Control::Continue);
        }
    };
    if words.is_empty() {
        return Ok(Control::Continue);
    }

    // The commands of the session are words (T-430.15; the human gate's H3):
    // `help` is `.help`, and `exit` and `quit` leave — no dead end of one-shot
    // prose inside a session.
    match words[0].as_str() {
        "help" | "?" | "-h" | "--help" => {
            if let [_, verb, extra @ ..] = words.as_slice() {
                if !extra.is_empty() {
                    eprintln!("icelatte-cli: `help` takes one command at most: `help <command>`");
                    return Ok(Control::Continue);
                }
                return help_of(verb, out, sink);
            }
            sink.write_all(SHELL_HELP.as_bytes())
                .and_then(|()| sink.flush())
                .map_err(|e| CliError::Internal(format!("stdout: {e}")))?;
            return Ok(Control::Continue);
        }
        "exit" | "quit" if words.len() == 1 => return Ok(Control::Quit),
        _ => {}
    }

    if words[0].starts_with('.') {
        return handle_dot(session, &words, out, sink, settings);
    }

    if reads_stdin(&words) {
        eprintln!(
            "icelatte-cli: `{} -` cannot read stdin inside `shell`: name a file",
            words[..2].join(" ")
        );
        return Ok(Control::Continue);
    }

    // The width is read again before each answer (W3 of the presentation
    // design): a terminal resized between two commands is laid out for as it is.
    measure(out);
    let outcome = command::dispatch(session, Mode::Shell, &words, out);
    out.flush_to(sink)
        .map_err(|e| CliError::Internal(format!("stdout: {e}")))?;

    match outcome {
        Ok(()) => {}
        Err(err @ CliError::Internal(_)) if session.is_client() => return Err(err),
        Err(err) => {
            eprintln!("icelatte-cli: {err}");
        }
    }

    // Deliver any live events produced by this command (embedded) or received
    // ahead of its reply (client).
    let (events, notices) = session.drain_live()?;
    if !events.is_empty() || !notices.is_empty() {
        render_live(&events, &notices, out);
        out.flush_to(sink)
            .map_err(|e| CliError::Internal(format!("stdout: {e}")))?;
    }
    Ok(Control::Continue)
}

/// The usage of one command — `help <command>` and `.help <command>` — the
/// same lines `<command> --help` prints; a command nobody knows is refused
/// with the nearest, as an unknown line is.
fn help_of(verb: &str, out: &mut Out, sink: &mut dyn Write) -> Result<Control, CliError> {
    if let Some(usage) = command::usage_of(verb) {
        out.note(usage);
        out.flush_to(sink)
            .map_err(|e| CliError::Internal(format!("stdout: {e}")))?;
        return Ok(Control::Continue);
    }
    eprintln!("icelatte-cli: {}", command::unknown_in_session(verb));
    Ok(Control::Continue)
}

fn handle_dot(
    session: &Session,
    words: &[String],
    out: &mut Out,
    sink: &mut dyn Write,
    settings: &mut Settings,
) -> Result<Control, CliError> {
    let cmd = words[0].as_str();
    let rest = &words[1..];
    match cmd {
        ".help" => match rest {
            [] => {
                sink.write_all(SHELL_HELP.as_bytes())
                    .and_then(|()| sink.flush())
                    .map_err(|e| CliError::Internal(format!("stdout: {e}")))?;
                Ok(Control::Continue)
            }
            [verb] => help_of(verb, out, sink),
            _ => {
                eprintln!("icelatte-cli: `.help` takes one command at most: `.help <command>`");
                Ok(Control::Continue)
            }
        },
        ".quit" | ".exit" => {
            if !rest.is_empty() {
                eprintln!("icelatte-cli: `{cmd}` takes no argument");
                return Ok(Control::Continue);
            }
            Ok(Control::Quit)
        }
        ".format" => {
            match rest {
                [] => {}
                [value] => match Format::parse(value) {
                    Some(fmt) => out.set_format(fmt),
                    None => {
                        eprintln!("icelatte-cli: {}", FormatError(value.clone()));
                        return Ok(Control::Continue);
                    }
                },
                _ => {
                    eprintln!("icelatte-cli: `.format` takes: text | json");
                    return Ok(Control::Continue);
                }
            }
            let name = match out.format() {
                Format::Text => "text",
                Format::Json => "json",
            };
            out.record(&[("format", Json::String(name.into()))]);
            out.flush_to(sink)
                .map_err(|e| CliError::Internal(format!("stdout: {e}")))?;
            Ok(Control::Continue)
        }
        ".timing" => {
            if !settings.terminal {
                eprintln!(
                    "icelatte-cli: `.timing` shows on a terminal; this shell's input is not one"
                );
                return Ok(Control::Continue);
            }
            setting(".timing", rest, &mut settings.timing, out, sink)
        }
        ".headers" => {
            let mut headers = out.headers();
            let control = setting(".headers", rest, &mut headers, out, sink)?;
            out.set_headers(headers);
            Ok(control)
        }
        ".theme" => {
            let theme = match rest {
                [] => None,
                [word] => match Theme::parse(word) {
                    Some(theme) => Some(theme),
                    None => {
                        eprintln!("icelatte-cli: `.theme` takes: plain | color (not `{word}`)");
                        return Ok(Control::Continue);
                    }
                },
                _ => {
                    eprintln!("icelatte-cli: `.theme` takes: plain | color");
                    return Ok(Control::Continue);
                }
            };
            if theme == Some(Theme::Colour) && !out.colour_allowed() {
                eprintln!(
                    "icelatte-cli: colour is off for this session — stdout is not a terminal, \
                     or NO_COLOR or --no-color says no; `.theme plain` is in force"
                );
                return Ok(Control::Continue);
            }
            if let Some(theme) = theme {
                out.set_theme(theme);
            }
            out.record(&[("theme", Json::String(out.theme().name().into()))]);
            out.flush_to(sink)
                .map_err(|e| CliError::Internal(format!("stdout: {e}")))?;
            Ok(Control::Continue)
        }
        ".watches" => {
            if !rest.is_empty() {
                eprintln!("icelatte-cli: `.watches` takes no argument");
                return Ok(Control::Continue);
            }
            read::list_watches(session, out);
            out.flush_to(sink)
                .map_err(|e| CliError::Internal(format!("stdout: {e}")))?;
            Ok(Control::Continue)
        }
        other => {
            eprintln!("icelatte-cli: unknown shell command `{other}`; try .help");
            Ok(Control::Continue)
        }
    }
}

/// `.name on` or `.name off`: the switch set, or shown as it stands; a word
/// that is neither is refused by name.
fn setting(
    name: &str,
    rest: &[String],
    value: &mut bool,
    out: &mut Out,
    sink: &mut dyn Write,
) -> Result<Control, CliError> {
    match rest {
        [] => {}
        [word] => match word.as_str() {
            "on" => *value = true,
            "off" => *value = false,
            other => {
                eprintln!("icelatte-cli: `{name}` takes: on | off (not `{other}`)");
                return Ok(Control::Continue);
            }
        },
        _ => {
            eprintln!("icelatte-cli: `{name}` takes: on | off");
            return Ok(Control::Continue);
        }
    }
    out.record(&[(name.trim_start_matches('.'), Json::Bool(*value))]);
    out.flush_to(sink)
        .map_err(|e| CliError::Internal(format!("stdout: {e}")))?;
    Ok(Control::Continue)
}

/// The names a `watch --kinds` takes.
const EVENT_KINDS: [&str; 6] = ["state", "attr", "struct", "action", "enabled", "timer"];

/// What Tab offers for `word` once `before` it: the verbs and the
/// dot-commands first, a flag's catalog keys after it, the transitions for
/// an action's second word, and the event kinds of a watch.
fn completions(session: &Session, word: &str, before: &[String]) -> Vec<String> {
    let catalog = session.catalog();
    let flag = before
        .iter()
        .rev()
        .find(|word| word.starts_with("--"))
        .map(String::as_str);
    let named: Vec<String> = match flag {
        Some("--graph") => catalog
            .graphs
            .keys()
            .map(|k| k.as_str().to_string())
            .collect(),
        Some("--type") => catalog
            .node_types
            .keys()
            .map(|k| k.as_str().to_string())
            .collect(),
        Some("--set") => catalog
            .attr_sets
            .keys()
            .map(|k| k.as_str().to_string())
            .collect(),
        Some("--attr") => catalog
            .attributes
            .keys()
            .map(|k| k.as_str().to_string())
            .collect(),
        Some("--model") => catalog
            .state_models
            .keys()
            .map(|k| k.as_str().to_string())
            .collect(),
        Some("--role") => catalog
            .roles
            .keys()
            .map(|k| k.as_str().to_string())
            .collect(),
        Some("--kinds") => return list_values(word, &EVENT_KINDS),
        Some(_) => Vec::new(),
        None => match before {
            [] => offered_first(),
            // An action's node is an address — a reference by its shape
            // (SPEC-02 §12.66): the transitions are offered after it.
            [verb, node] if verb == "action" && crate::session::parse_node(node).is_ok() => catalog
                .transitions
                .keys()
                .map(|k| k.as_str().to_string())
                .collect(),
            _ => Vec::new(),
        },
    };
    let mut found: Vec<String> = named
        .into_iter()
        .filter(|name| name.starts_with(word))
        .collect();
    found.sort();
    found.dedup();
    found
}

/// What the first word of a line may be: every verb, and the dot-commands.
fn offered_first() -> Vec<String> {
    let mut all: Vec<String> = command::VERBS.iter().map(|v| v.to_string()).collect();
    // The session's own words, offered apart from the verbs of the data.
    all.extend(command::SESSION_WORDS.iter().map(|w| w.to_string()));
    all.extend(
        [
            ".help", ".format", ".timing", ".headers", ".theme", ".watches", ".quit", ".exit",
        ]
        .map(String::from),
    );
    all
}

#[cfg(test)]
mod session_words {
    #[test]
    fn the_first_words_offered_are_the_verbs_and_the_sessions_words() {
        let offered = super::offered_first();
        for word in crate::command::SESSION_WORDS {
            assert!(
                offered.contains(&word.to_string()),
                "{word} is offered: {offered:?}"
            );
        }
        for verb in crate::command::VERBS {
            assert!(offered.contains(&verb.to_string()), "{verb}");
        }
        assert!(offered.contains(&".help".to_string()) && offered.contains(&".quit".to_string()));
        // A verb and the session's words share a start: `he` offers `help`.
        let shared: Vec<&String> = offered.iter().filter(|w| w.starts_with("he")).collect();
        assert_eq!(shared, vec!["help"], "{offered:?}");
    }
}

/// The candidates for the last value of a comma-separated list.
fn list_values(word: &str, values: &[&str]) -> Vec<String> {
    let (head, last) = word
        .rsplit_once(',')
        .map_or((None, word), |(head, last)| (Some(head), last));
    values
        .iter()
        .filter(|value| value.starts_with(last))
        .map(|value| match head {
            Some(head) => format!("{head},{value}"),
            None => (*value).to_string(),
        })
        .collect()
}

fn reads_stdin(words: &[String]) -> bool {
    words.len() >= 3
        && words[0] == "schema"
        && matches!(words[1].as_str(), "plan" | "apply")
        && words[2..].iter().any(|w| w == "-")
}

fn render_live(events: &[LiveEvent], notices: &[LiveNotice], out: &mut Out) {
    for n in notices {
        if out.is_json() {
            out.record(&[
                ("event", Json::String("notice".into())),
                ("notice", Json::String(n.kind.into())),
                ("watch_id", Json::from(n.watch_id)),
            ]);
        } else {
            out.note(&format!("[notice] watch {} {}", n.watch_id, n.kind));
        }
    }
    for e in events {
        if out.is_json() {
            out.record(&[
                ("event", Json::String("watch".into())),
                ("watch_id", Json::from(e.watch_id)),
                ("lsn", Json::from(e.lsn)),
                ("kind", Json::String(e.kind.into())),
                ("node", Json::String(e.node.text())),
                (
                    "transition",
                    e.transition
                        .as_ref()
                        .map_or(Json::Null, |t| Json::String(t.clone())),
                ),
                ("enabled", e.enabled.map_or(Json::Null, Json::Bool)),
            ]);
        } else {
            let mut line = format!(
                "[watch {}] lsn={} kind={} node={}",
                e.watch_id, e.lsn, e.kind, e.node
            );
            if let Some(tr) = &e.transition {
                line.push_str(&format!(" transition={tr}"));
            }
            if let Some(en) = e.enabled {
                line.push_str(&format!(" enabled={en}"));
            }
            out.note(&line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_duration_reads_as_a_timing_footer() {
        assert_eq!(elapsed_text(Duration::from_micros(42)), "42 µs");
        assert_eq!(elapsed_text(Duration::from_micros(999)), "999 µs");
        assert_eq!(elapsed_text(Duration::from_micros(1_000)), "1.000 ms");
        assert_eq!(elapsed_text(Duration::from_micros(12_345)), "12.345 ms");
        assert_eq!(elapsed_text(Duration::from_millis(1500)), "1.500 s");
    }

    #[test]
    fn every_verb_is_offered_and_the_dot_commands_with_them() {
        let mut first = offered_first();
        first.sort();
        for verb in command::VERBS {
            assert!(
                first.iter().any(|found| found == verb),
                "`{verb}` is offered"
            );
        }
        for dot in [
            ".help", ".format", ".timing", ".headers", ".theme", ".watches", ".quit", ".exit",
        ] {
            assert!(first.iter().any(|found| found == dot), "`{dot}` is offered");
        }
        assert_eq!(
            first.iter().filter(|found| found.starts_with('.')).count(),
            8
        );
        assert!(
            first.windows(2).all(|pair| pair[0] < pair[1]),
            "offered in order, once each"
        );
    }

    #[test]
    fn a_kind_list_completes_its_last_value() {
        let kinds = |word: &str| list_values(word, &EVENT_KINDS);
        assert_eq!(kinds("sta"), ["state"]);
        assert_eq!(
            kinds("st"),
            ["state", "struct"],
            "what matches is offered, in order"
        );
        assert_eq!(kinds(""), EVENT_KINDS.map(String::from).to_vec());
        assert_eq!(kinds("state,at"), ["state,attr"]);
        assert_eq!(
            kinds("state,"),
            [
                "state,state",
                "state,attr",
                "state,struct",
                "state,action",
                "state,enabled",
                "state,timer"
            ],
            "after a comma every value is offered, the list kept"
        );
        assert!(kinds("state,zz").is_empty());
        assert!(kinds("zz").is_empty());
        assert_eq!(
            EVENT_KINDS,
            ["state", "attr", "struct", "action", "enabled", "timer"]
        );
    }
}
