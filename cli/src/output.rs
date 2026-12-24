//! Output (SPEC-02 §12.16): aligned text for humans and JSON Lines for
//! machines — one object per record with the same fields in both. Data is
//! buffered here and written to stdout by `main`; diagnostics never mix in.
//!
//! On a terminal the text takes a theme (TASKS.md T-427): a table's header
//! in bold over a rule. Every other stream — a pipe, a file, a script, JSON
//! Lines — is plain, byte for byte as it was.

use icelatte_core::ids::NodeRef;
use serde_json::Value;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Json,
}

impl Format {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "text" => Some(Self::Text),
            "json" => Some(Self::Json),
            _ => None,
        }
    }
}

/// A bad `--format` value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError(pub String);

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown format `{}`; --format takes text or json",
            self.0
        )
    }
}

impl std::error::Error for FormatError {}

/// How a text stream is presented (TASKS.md T-427). `Plain` is what every
/// pipe, file and JSON consumer gets; `Colour` is for a terminal that did
/// not refuse colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Plain,
    Colour,
}

impl Theme {
    /// The theme a stream starts with: colour where stdout is a terminal
    /// and nothing asked for none — `NO_COLOR` in the environment, or
    /// `--no-color`.
    /// Whether stdout is a terminal: what may be shown richly, and what
    /// asks for a person rather than a script.
    #[cfg(unix)]
    pub fn stdout_is_terminal() -> bool {
        // SAFETY: `isatty` takes a plain descriptor and has no side effect.
        unsafe { libc::isatty(libc::STDOUT_FILENO) != 0 }
    }

    #[cfg(not(unix))]
    pub fn stdout_is_terminal() -> bool {
        false
    }

    pub fn detect(no_color: bool) -> Self {
        if Self::stdout_is_terminal() && !no_color && std::env::var_os("NO_COLOR").is_none() {
            Self::Colour
        } else {
            Self::Plain
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "plain" => Some(Self::Plain),
            "color" => Some(Self::Colour),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Colour => "color",
        }
    }

    /// `text` in bold — on a terminal with colour.
    pub fn bold(self, text: &str) -> String {
        match self {
            Self::Colour => format!("\x1b[1m{text}\x1b[0m"),
            Self::Plain => text.to_string(),
        }
    }

    /// `text` dimmed — on a terminal with colour.
    pub fn dim(self, text: &str) -> String {
        match self {
            Self::Colour => format!("\x1b[2m{text}\x1b[0m"),
            Self::Plain => text.to_string(),
        }
    }

    /// The rule under a table's header, as wide as its columns: on a
    /// terminal with colour.
    fn rule(self, widths: &[usize]) -> Option<String> {
        match self {
            Self::Colour => Some(
                widths
                    .iter()
                    .map(|width| "─".repeat(*width))
                    .collect::<Vec<_>>()
                    .join("  "),
            ),
            Self::Plain => None,
        }
    }
}

/// A table cell with two faces: the value a machine reads and the text a
/// human reads. Built from a JSON value alone (its JSON spelling is its
/// text, a string bare), or from both — a cell's text is the literal that
/// parses back to it.
#[derive(Debug, Clone, PartialEq)]
pub struct Dual(pub Value, pub String);

impl From<Value> for Dual {
    fn from(value: Value) -> Self {
        let text = match &value {
            Value::String(text) => text.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        Dual(value, text)
    }
}

/// A node's reference: its text form, the same in a pipe and in JSON Lines
/// (DEC-70 (11); a terminal shows the path and the alias beside it).
impl From<NodeRef> for Dual {
    fn from(reference: NodeRef) -> Self {
        reference.text().into()
    }
}

impl From<&str> for Dual {
    fn from(text: &str) -> Self {
        Dual(Value::String(text.to_string()), text.to_string())
    }
}

impl From<String> for Dual {
    fn from(text: String) -> Self {
        Dual(Value::String(text.clone()), text)
    }
}

impl From<u64> for Dual {
    fn from(n: u64) -> Self {
        Value::from(n).into()
    }
}

impl From<u32> for Dual {
    fn from(n: u32) -> Self {
        Value::from(n).into()
    }
}

impl From<u8> for Dual {
    fn from(n: u8) -> Self {
        Value::from(n).into()
    }
}

impl From<u16> for Dual {
    fn from(n: u16) -> Self {
        Value::from(n).into()
    }
}

impl From<usize> for Dual {
    fn from(n: usize) -> Self {
        Value::from(n).into()
    }
}

impl From<i64> for Dual {
    fn from(n: i64) -> Self {
        Value::from(n).into()
    }
}

impl From<bool> for Dual {
    fn from(b: bool) -> Self {
        Value::from(b).into()
    }
}

/// A null that reads as an empty cell — an absent cell in a key-aligned row.
pub fn absent() -> Dual {
    Dual(Value::Null, String::new())
}

/// One output stream.
#[derive(Debug)]
pub struct Out {
    pub format: Option<Format>,
    text: String,
    theme: Theme,
    /// Whether a table names its columns.
    headers: bool,
    /// Whether this session may take colour at all: stdout is a terminal,
    /// and neither `NO_COLOR` nor `--no-color` said no.
    colour_allowed: bool,
    /// Whether stdout is a terminal: a person is reading.
    terminal: bool,
    /// The terminal's width, when a person reads on a terminal (W1 of
    /// `engineering/TERMINAL-PRESENTATION.md`); none otherwise — a pipe, a
    /// file and JSON are never wrapped (W2).
    width: Option<usize>,
    /// How a terminal names the nodes of the answer at hand beside their
    /// references — `@alias /path` — by reference text (TERMINAL-PRESENTATION
    /// §9; DEC-74): set for one answer, read by `record` and `table`, and
    /// never in a pipe or in JSON Lines.
    node_labels: std::collections::BTreeMap<String, String>,
}

impl Default for Out {
    fn default() -> Self {
        Self {
            format: None,
            text: String::new(),
            theme: Theme::Plain,
            headers: true,
            colour_allowed: false,
            terminal: false,
            width: None,
            node_labels: std::collections::BTreeMap::new(),
        }
    }
}

impl Out {
    /// A plain stream: what a pipe or a JSON consumer reads.
    pub fn new(format: Format) -> Self {
        Self {
            format: Some(format),
            ..Self::default()
        }
    }

    /// The stream a process starts with: plain, or with colour where stdout
    /// is a terminal and `no_color` did not refuse it.
    pub fn for_process(format: Format, no_color: bool) -> Self {
        let theme = Theme::detect(no_color);
        let terminal = Theme::stdout_is_terminal();
        Self {
            format: Some(format),
            theme,
            colour_allowed: theme == Theme::Colour,
            terminal,
            width: terminal
                .then(|| crate::present::width(libc::STDOUT_FILENO))
                .flatten(),
            ..Self::default()
        }
    }

    /// The terminal's width as this stream reads it: none when nobody reads
    /// on a terminal, and then nothing is wrapped.
    pub fn width(&self) -> Option<usize> {
        self.width
    }

    /// Read the width again — a session does before each answer (W3).
    pub fn set_width(&mut self, width: Option<usize>) {
        self.width = width;
    }

    /// The rule under a table's header, on a terminal — and nowhere else.
    fn push_rule(&mut self, widths: &[usize]) {
        if let Some(rule) = self.theme.rule(widths) {
            self.text.push_str(&self.theme.dim(&rule));
            self.text.push('\n');
        }
    }

    /// Whether a person is reading: stdout is a terminal.
    pub fn on_terminal(&self) -> bool {
        self.terminal
    }

    /// The theme in force.
    pub fn theme(&self) -> Theme {
        self.theme
    }

    /// Whether this session may show colour (stdout is a terminal, and
    /// neither `NO_COLOR` nor `--no-color` said no).
    pub fn colour_allowed(&self) -> bool {
        self.colour_allowed
    }

    /// Take a theme; a plain stream stays plain whatever is asked.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = if self.colour_allowed {
            theme
        } else {
            Theme::Plain
        };
    }

    /// Whether a table names its columns.
    pub fn headers(&self) -> bool {
        self.headers
    }

    /// Show or hide the column names of the tables that follow.
    pub fn set_headers(&mut self, headers: bool) {
        self.headers = headers;
    }

    /// Whether this stream is JSON Lines.
    /// Whether the answer goes to a terminal — where a node's reference has
    /// its path and alias beside it (TERMINAL-PRESENTATION §9).
    pub fn is_terminal(&self) -> bool {
        self.terminal
    }

    /// The nodes of the answer at hand, each by its reference text and what
    /// a terminal shows beside it (`@alias /path`); read until the next call.
    pub fn name_nodes(&mut self, labels: std::collections::BTreeMap<String, String>) {
        self.node_labels = labels;
    }

    /// A cell as a person reads it: a node's reference with what stands
    /// beside it on a terminal; every other cell as it was written.
    fn shown<'a>(&self, cell: &'a Dual) -> std::borrow::Cow<'a, str> {
        if !self.terminal || self.is_json() {
            return std::borrow::Cow::Borrowed(&cell.1);
        }
        match &cell.0 {
            Value::String(reference) => match self.node_labels.get(reference.as_str()) {
                Some(beside) if !beside.is_empty() => {
                    std::borrow::Cow::Owned(format!("{beside} {reference}"))
                }
                _ => std::borrow::Cow::Borrowed(&cell.1),
            },
            _ => std::borrow::Cow::Borrowed(&cell.1),
        }
    }

    pub fn is_json(&self) -> bool {
        self.format == Some(Format::Json)
    }

    /// Current output format.
    pub fn format(&self) -> Format {
        self.format.unwrap_or(Format::Text)
    }

    /// Switch the output format live (used by `.format` in the interactive shell).
    pub fn set_format(&mut self, format: Format) {
        self.format = Some(format);
    }

    /// One record: an object line, or `field  value` lines.
    pub fn record(&mut self, fields: &[(&str, Value)]) {
        match self.format {
            Some(Format::Json) => {
                let object = serde_json::Map::from_iter(
                    fields
                        .iter()
                        .map(|(key, value)| (key.to_string(), value.clone())),
                );
                self.json_object(object);
            }
            _ => {
                let width = fields.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
                for (key, value) in fields {
                    let cell = Dual(value.clone(), cell_text(value));
                    self.text
                        .push_str(&format!("{key:width$}  {}\n", self.shown(&cell)));
                }
            }
        }
    }

    /// Many records of one shape: object lines, or a table. A table is
    /// aligned when it fits the width, wrapped when the headers fit and a cell
    /// does not, and one block per record when even the headers do not fit
    /// (`engineering/TERMINAL-PRESENTATION.md` §3); without a width it is
    /// aligned, as ever. On a terminal an empty list names its columns and
    /// says `no rows`; a pipe prints nothing.
    pub fn table(&mut self, columns: &[&str], rows: &[Vec<Dual>]) {
        if rows.is_empty() {
            if !self.is_json() && self.terminal && self.headers {
                let widths: Vec<usize> = columns
                    .iter()
                    .map(|column| crate::present::columns(column))
                    .collect();
                let text = self.theme.bold(&columns.join("  "));
                self.text.push_str(&text);
                self.text.push('\n');
                self.push_rule(&widths);
                let text = self.theme.dim("no rows");
                self.text.push_str(&text);
                self.text.push('\n');
            }
            return;
        }
        match self.format {
            Some(Format::Json) => {
                for row in rows {
                    let object = serde_json::Map::from_iter(
                        columns
                            .iter()
                            .zip(row)
                            .map(|(key, cell)| (key.to_string(), cell.0.clone())),
                    );
                    self.json_object(object);
                }
            }
            _ => {
                let data: Vec<Vec<String>> = rows
                    .iter()
                    .map(|row| {
                        row.iter()
                            .map(|cell| self.shown(cell).into_owned())
                            .collect()
                    })
                    .collect();
                let (layout, natural) = crate::present::fit(columns, &data, self.width);
                let widths = match &layout {
                    crate::present::Layout::Wrapped(widths) => widths.clone(),
                    _ => natural,
                };
                let names = self.headers.then(|| {
                    columns
                        .iter()
                        .map(|column| column.to_string())
                        .collect::<Vec<_>>()
                });
                let padded = |line: &mut String, text: &str, col: usize, last: bool| {
                    if col > 0 {
                        line.push_str("  ");
                    }
                    line.push_str(text);
                    if !last {
                        let pad = widths[col].saturating_sub(crate::present::columns(text));
                        line.extend(std::iter::repeat_n(' ', pad));
                    }
                };
                match (layout, self.width) {
                    (crate::present::Layout::Wrapped(_), Some(_)) => {
                        if let Some(names) = &names {
                            let mut line = String::new();
                            for (col, text) in names.iter().enumerate() {
                                padded(&mut line, text, col, col + 1 == widths.len());
                            }
                            let text = self.theme.bold(&line);
                            self.text.push_str(&text);
                            self.text.push('\n');
                            self.push_rule(&widths);
                        }
                        for row in &data {
                            let wrapped: Vec<Vec<String>> = row
                                .iter()
                                .enumerate()
                                .map(|(col, cell)| crate::present::wrap(cell, widths[col], 2))
                                .collect();
                            let count = wrapped.iter().map(Vec::len).max().unwrap_or(0);
                            for n in 0..count {
                                let mut line = String::new();
                                for (col, parts) in wrapped.iter().enumerate() {
                                    let text = parts.get(n).map(String::as_str).unwrap_or("");
                                    padded(&mut line, text, col, col + 1 == widths.len());
                                }
                                self.text.push_str(&line);
                                self.text.push('\n');
                            }
                        }
                    }
                    (crate::present::Layout::Cards, Some(width)) => {
                        // The first column names the record, in bold; the others
                        // follow as `name  value`, the value wrapped under itself.
                        let name_width = columns
                            .iter()
                            .skip(1)
                            .map(|column| crate::present::columns(column))
                            .max()
                            .unwrap_or(0);
                        for (n, row) in data.iter().enumerate() {
                            if n > 0 {
                                self.text.push('\n');
                            }
                            let text = self
                                .theme
                                .bold(row.first().map(String::as_str).unwrap_or(""));
                            self.text.push_str(&text);
                            self.text.push('\n');
                            let lead = name_width + 2;
                            // A name that leaves less than eight columns beside it
                            // stands on a line of its own, the value under it.
                            let apart = width.saturating_sub(lead) < 8;
                            for (name, value) in columns.iter().skip(1).zip(row.iter().skip(1)) {
                                if apart {
                                    let text = self.theme.dim(name);
                                    self.text.push_str(&text);
                                    self.text.push('\n');
                                    let room = width.saturating_sub(2).max(1);
                                    for (k, part) in
                                        crate::present::wrap(value, room, 0).into_iter().enumerate()
                                    {
                                        let line = if k == 0 {
                                            format!("  {part}")
                                        } else {
                                            format!("    {part}")
                                        };
                                        self.text.push_str(&line);
                                        self.text.push('\n');
                                    }
                                    continue;
                                }
                                let room = width.saturating_sub(lead).max(1);
                                for (k, part) in
                                    crate::present::wrap(value, room, 0).into_iter().enumerate()
                                {
                                    let line = if k == 0 {
                                        format!("{name:>name_width$}  {part}")
                                    } else {
                                        format!("{}{part}", " ".repeat(lead))
                                    };
                                    self.text.push_str(&line);
                                    self.text.push('\n');
                                }
                            }
                        }
                    }
                    _ => {
                        let mut all: Vec<Vec<String>> = Vec::new();
                        let mut header_at = None;
                        if let Some(names) = &names {
                            header_at = Some(all.len());
                            all.push(names.clone());
                        }
                        all.extend(data.iter().cloned());
                        for (at, row) in all.iter().enumerate() {
                            let header = Some(at) == header_at;
                            let mut line = String::new();
                            for (col, text) in row.iter().enumerate() {
                                padded(&mut line, text, col, col + 1 == widths.len());
                            }
                            let text = if header { self.theme.bold(&line) } else { line };
                            self.text.push_str(&text);
                            self.text.push('\n');
                            if header {
                                self.push_rule(&widths);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Text for humans, wrapped for the width when there is one: a note that
    /// begins `label: …` hangs under its first word after the label (§7);
    /// without a width it is the note as it is.
    pub fn note_wrapped(&mut self, text: &str) {
        let Some(width) = self.width else {
            self.note(text);
            return;
        };
        if self.is_json() {
            return;
        }
        let (lead, rest) = match text.find(": ") {
            Some(at) if at <= 40 => (&text[..at + 2], &text[at + 2..]),
            _ => ("", text),
        };
        let first = rest.split(' ').find(|word| !word.is_empty()).unwrap_or("");
        let hang = crate::present::columns(first) + 1;
        let room = width.saturating_sub(crate::present::columns(lead)).max(1);
        for (n, line) in crate::present::wrap(rest, room, hang)
            .into_iter()
            .enumerate()
        {
            // A wrapped line after the first carries its hanging indent already.
            if n == 0 {
                self.text.push_str(lead);
            } else {
                self.text
                    .extend(std::iter::repeat_n(' ', crate::present::columns(lead)));
            }
            self.text.push_str(&line);
            self.text.push('\n');
        }
    }

    /// Text for humans only — a machine consumer gets nothing for it.
    pub fn note(&mut self, text: &str) {
        if !self.is_json() {
            self.text.push_str(text);
            self.text.push('\n');
        }
    }

    fn json_object(&mut self, object: serde_json::Map<String, Value>) {
        match serde_json::to_string(&Value::Object(object)) {
            Ok(line) => {
                self.text.push_str(&line);
                self.text.push('\n');
            }
            // Maps of strings and finite JSON values always serialize; the
            // one thing that does not is a non-finite f64.
            Err(e) => self.text.push_str(&format!("{{\"error\":\"{e}\"}}\n")),
        }
    }

    /// Drain everything buffered so far into `writer` and flush it.
    pub fn flush_to(&mut self, writer: &mut dyn std::io::Write) -> std::io::Result<()> {
        if !self.text.is_empty() {
            writer.write_all(self.text.as_bytes())?;
            self.text.clear();
            writer.flush()?;
        }
        Ok(())
    }

    /// Everything written so far.
    pub fn finish(self) -> String {
        self.text
    }
}

/// A record's value as a human reads it: a string bare, null empty,
/// anything else in JSON's spelling (`1`, `1.5`, `true`).
fn cell_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_list_names_its_columns_on_a_terminal_and_is_nothing_on_a_pipe() {
        // T-430.14 (the presentation design, §3): an empty list on a terminal
        // says `no rows` under its header; a pipe prints nothing, as ever.
        let mut pipe = Out::new(Format::Text);
        pipe.table(&["node", "title"], &[]);
        assert_eq!(pipe.finish(), "", "a pipe prints nothing for an empty list");

        let mut terminal = Out::new(Format::Text);
        terminal.terminal = true;
        terminal.set_width(Some(40));
        terminal.table(&["node", "title"], &[]);
        assert_eq!(terminal.finish(), "node  title\nno rows\n");

        let mut hidden = Out::new(Format::Text);
        hidden.terminal = true;
        hidden.set_headers(false);
        hidden.table(&["node", "title"], &[]);
        assert_eq!(hidden.finish(), "", "no header asked for: nothing");

        let mut json = Out::new(Format::Json);
        json.terminal = true;
        json.table(&["node", "title"], &[]);
        assert_eq!(json.finish(), "", "JSON Lines: nothing");
    }

    fn themed(mut out: Out) -> String {
        out.table(
            &["node", "title"],
            &[
                vec![Dual::from(1u64), "one".into()],
                vec![Dual::from(22u64), "twenty two".into()],
            ],
        );
        out.finish()
    }

    /// A stream with the theme of a terminal: colour allowed, as a process
    /// whose stdout is a terminal gets it.
    fn terminal(format: Format) -> Out {
        let mut out = Out::new(format);
        out.colour_allowed = true;
        out.set_theme(Theme::Colour);
        out
    }

    #[test]
    fn a_plain_table_is_what_a_pipe_reads() {
        let out = Out::new(Format::Text);
        assert_eq!(out.theme(), Theme::Plain);
        assert_eq!(themed(out), "node  title\n1     one\n22    twenty two\n");
    }

    #[test]
    fn a_table_on_a_terminal_names_its_columns_in_bold_over_a_rule() {
        let out = terminal(Format::Text);
        assert_eq!(out.theme(), Theme::Colour);
        assert_eq!(
            themed(out),
            "\x1b[1mnode  title\x1b[0m\n\x1b[2m────  ──────────\x1b[0m\n1     one\n22    twenty two\n"
        );
    }

    #[test]
    fn without_its_column_names_a_table_has_no_rule() {
        let mut out = terminal(Format::Text);
        out.set_headers(false);
        assert!(!out.headers());
        assert_eq!(themed(out), "1     one\n22    twenty two\n");
        let mut out = Out::new(Format::Text);
        out.set_headers(false);
        assert_eq!(themed(out), "1     one\n22    twenty two\n");
    }

    #[test]
    fn colour_comes_only_where_the_process_was_given_it() {
        let mut out = Out::new(Format::Text);
        out.set_theme(Theme::Colour);
        assert_eq!(
            out.theme(),
            Theme::Plain,
            "a pipe never takes colour, whatever is asked"
        );
        assert!(!out.colour_allowed());
        let plain = Out::for_process(Format::Text, true);
        assert!(!plain.colour_allowed(), "--no-color said no");
        let plain = themed(plain);
        let mut again = Out::new(Format::Text);
        again.set_theme(Theme::Colour);
        assert_eq!(themed(again), plain);
    }

    #[test]
    fn a_json_stream_never_takes_the_theme() {
        let mut out = terminal(Format::Json);
        out.set_headers(false);
        assert_eq!(
            themed(out),
            "{\"node\":1,\"title\":\"one\"}\n{\"node\":22,\"title\":\"twenty two\"}\n"
        );
    }

    #[test]
    fn a_theme_is_named_and_read_back() {
        assert_eq!(Theme::parse("plain"), Some(Theme::Plain));
        assert_eq!(Theme::parse("color"), Some(Theme::Colour));
        assert_eq!(
            Theme::parse("colour"),
            None,
            "the one spelling is the one the meta command takes"
        );
        assert_eq!(Theme::Colour.name(), "color");
        assert_eq!(Theme::Colour.bold("x"), "\x1b[1mx\x1b[0m");
        assert_eq!(Theme::Colour.dim("x"), "\x1b[2mx\x1b[0m");
        assert_eq!(Theme::Plain.bold("x"), "x");
        assert_eq!(Theme::Plain.dim("x"), "x");
    }
}
