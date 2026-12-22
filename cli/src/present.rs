//! The terminal presentation (`engineering/TERMINAL-PRESENTATION.md`): the
//! width, the wrapper, the layouts of a record list and the card. Only a
//! person at a terminal comes here: a pipe, a file and JSON are laid out as
//! ever, and nothing in this module changes a byte of them.
//!
//! - **W1** the width is `COLUMNS` when it names a positive whole number, else
//!   the terminal's own size; without a terminal there is none, and none means
//!   never wrap (W2).
//! - **L1–L3** a record list is aligned when it fits, wrapped when the headers
//!   fit and a cell does not, and cards when even the headers do not fit.
//! - **The card** has four parts: the artifact, the status, the description
//!   and the way out. A card that fits on one line is a row.

/// The width of a terminal, as the design reads it (W1): `COLUMNS` when it is
/// set to a positive whole number, else the size of the descriptor's terminal;
/// none when the descriptor is not a terminal or says no size (W2).
pub fn width(descriptor: i32) -> Option<usize> {
    if let Some(columns) = std::env::var_os("COLUMNS")
        && let Ok(number) = columns.to_string_lossy().trim().parse::<usize>()
        && number > 0
    {
        return Some(number);
    }
    terminal_columns(descriptor)
}

#[cfg(unix)]
fn terminal_columns(descriptor: i32) -> Option<usize> {
    // SAFETY: `TIOCGWINSZ` fills the struct given and reads nothing else.
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let ok = unsafe { libc::ioctl(descriptor, libc::TIOCGWINSZ, &mut size) } == 0;
    (ok && size.ws_col > 0).then_some(size.ws_col as usize)
}

#[cfg(not(unix))]
fn terminal_columns(_descriptor: i32) -> Option<usize> {
    None
}

#[cfg(not(unix))]
pub fn stderr_width() -> Option<usize> {
    None
}

/// The width of the terminal on the standard error, when the error stream is
/// read on a terminal; none otherwise — a refusal printed to a pipe is one
/// line, as ever.
pub fn stderr_width() -> Option<usize> {
    // SAFETY: `isatty` takes a plain descriptor and has no side effect.
    let terminal = unsafe { libc::isatty(libc::STDERR_FILENO) != 0 };
    terminal.then(|| width(libc::STDERR_FILENO)).flatten()
}

/// The columns a character takes on a terminal, as Unicode's width tables say
/// it in short (UAX #11): none for a control character or a combining mark,
/// two for a wide character — the CJK scripts, the full-width forms, the
/// emoji — and one for everything else.
fn char_width(ch: char) -> usize {
    let code = ch as u32;
    if code < 0x20 || (0x7F..0xA0).contains(&code) || (0x0300..=0x036F).contains(&code) {
        return 0;
    }
    let wide = (0x1100..=0x115F).contains(&code)
        || (0x2E80..=0x303E).contains(&code)
        || (0x3041..=0x33FF).contains(&code)
        || (0x3400..=0x4DBF).contains(&code)
        || (0x4E00..=0x9FFF).contains(&code)
        || (0xA000..=0xA4CF).contains(&code)
        || (0xAC00..=0xD7A3).contains(&code)
        || (0xF900..=0xFAFF).contains(&code)
        || (0xFE30..=0xFE4F).contains(&code)
        || (0xFF00..=0xFF60).contains(&code)
        || (0xFFE0..=0xFFE6).contains(&code)
        || (0x1F300..=0x1F64F).contains(&code)
        || (0x1F900..=0x1F9FF).contains(&code)
        || (0x20000..=0x3FFFD).contains(&code);
    if wide { 2 } else { 1 }
}

/// The columns a text takes on a terminal (rule 7: padding counts columns).
pub fn columns(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

/// The longest start of `text` that fits `limit` columns, and how many columns
/// it takes: a character that would cross the limit is left out whole.
fn take(text: &str, limit: usize) -> (&str, usize) {
    let mut used = 0;
    for (at, ch) in text.char_indices() {
        let width = char_width(ch);
        if used + width > limit {
            return (&text[..at], used);
        }
        used += width;
    }
    (text, used)
}

/// `text` broken into lines of at most `width` columns, at its spaces; a word
/// longer than the width is broken at the edge (§3 L2, §4). Every line after
/// the first begins with `indent` spaces, which count towards the width —
/// a continuation is indented under what it continues (rule 4).
pub fn wrap(text: &str, width: usize, indent: usize) -> Vec<String> {
    let pad = " ".repeat(indent);
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut room = width;
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        let size = columns(word);
        if !line.is_empty() {
            if size < room {
                line.push(' ');
                line.push_str(word);
                room -= size + 1;
                continue;
            }
            lines.push(std::mem::take(&mut line));
            line.push_str(&pad);
            room = width - indent;
        }
        // A word alone on the line: broken at the edge while it is too long.
        let mut rest = word;
        while columns(rest) > room {
            let (head, _) = take(rest, room);
            if head.is_empty() {
                break;
            }
            line.push_str(head);
            lines.push(std::mem::take(&mut line));
            line.push_str(&pad);
            rest = &rest[head.len()..];
            room = width - indent;
        }
        line.push_str(rest);
        room = room.saturating_sub(columns(rest));
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// The layout of a record list (§3), chosen by fit and by nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    /// L1: one line per row, every column at its widest cell.
    Aligned,
    /// L2: the headers fit; these are the columns' widths — never narrower
    /// than a header, never wider than the cell that fits its share.
    Wrapped(Vec<usize>),
    /// L3: even the headers do not fit: one block per record.
    Cards,
}

/// Which layout a record list takes at a width (§3): aligned when the natural
/// width fits or when there is no width; cards when the headers alone do not
/// fit; wrapped between them — the room left of the headers goes first to the
/// columns that ask for little, whole, and then to the others in proportion to
/// what each still asks. A column never exceeds the width it was given.
pub fn fit(headers: &[&str], cells: &[Vec<String>], width: Option<usize>) -> (Layout, Vec<usize>) {
    let count = headers.len();
    let mut natural: Vec<usize> = headers.iter().map(|h| columns(h)).collect();
    for row in cells {
        for (col, cell) in row.iter().enumerate().take(count) {
            natural[col] = natural[col].max(columns(cell));
        }
    }
    let gaps = 2 * count.saturating_sub(1);
    let Some(width) = width else {
        return (Layout::Aligned, natural);
    };
    if natural.iter().sum::<usize>() + gaps <= width {
        return (Layout::Aligned, natural);
    }
    let minimum: Vec<usize> = headers.iter().map(|h| columns(h)).collect();
    let floor: usize = minimum.iter().sum();
    if floor + gaps > width {
        return (Layout::Cards, natural);
    }
    let mut room = width - gaps - floor;
    let asks: Vec<usize> = natural.iter().zip(&minimum).map(|(n, m)| n - m).collect();
    let mut widths = minimum.clone();
    // The small asks first, whole, the smallest to the largest: a column that
    // asks for two columns gets them, and is not broken for a fraction.
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by_key(|col| (asks[*col], *col));
    for col in order {
        if asks[col] <= room {
            widths[col] += asks[col];
            room -= asks[col];
        }
    }
    // What is left, to the columns still asking, in proportion.
    let rest: Vec<usize> = (0..count)
        .filter(|col| widths[*col] < natural[*col])
        .collect();
    let asked: usize = rest.iter().map(|col| natural[*col] - widths[*col]).sum();
    let mut given = 0;
    for col in &rest {
        let ask = natural[*col] - widths[*col];
        let share = ask * room / asked.max(1);
        widths[*col] += share;
        given += share;
    }
    let mut left = room.saturating_sub(given);
    while left > 0 {
        let Some(col) = rest
            .iter()
            .copied()
            .filter(|col| widths[*col] < natural[*col])
            .max_by_key(|col| (natural[*col] - widths[*col], usize::MAX - *col))
        else {
            break;
        };
        widths[col] += 1;
        left -= 1;
    }
    (Layout::Wrapped(widths), natural)
}

/// A card (§4): the first line begins at the first column with the ordinal
/// and the artifact; the status stands at the end of the first line when it
/// fits after the artifact, else on its own line at the artifact's column;
/// a description line and a continuation of the artifact begin at the
/// artifact's column, a continuation of a description line or of the way out
/// two columns further in; the way out begins with `→`. `number_width` is the
/// width the ordinal is padded to, so that a list of cards lines up.
pub fn card(
    number: &str,
    number_width: usize,
    artifact: &str,
    status: &str,
    description: &[(&str, String)],
    way_out: Option<&str>,
    width: usize,
) -> Vec<String> {
    let indent = number_width + 2;
    let room = width.saturating_sub(indent).max(1);
    let pad = |at: usize| " ".repeat(indent + at);
    let mut lines = Vec::new();
    let wrapped = wrap(artifact, room, 0);
    let first = format!("{number:>number_width$}  {}", wrapped[0]);
    let status_fits = wrapped.len() == 1 && columns(&first) + 2 + columns(status) <= width;
    if status_fits {
        lines.push(format!("{first}  {status}"));
    } else {
        lines.push(first);
    }
    for more in &wrapped[1..] {
        lines.push(format!("{}{more}", pad(0)));
    }
    if !status_fits {
        // A status that carries its reason may be long: it wraps like the rest.
        let after = room.saturating_sub(2).max(1);
        for (n, line) in wrap(status, after, 0).into_iter().enumerate() {
            lines.push(if n == 0 {
                format!("{}{line}", pad(0))
            } else {
                format!("{}{line}", pad(2))
            });
        }
    }
    for (label, text) in description {
        let lead = columns(label) + 2;
        let after = room.saturating_sub(lead).max(1);
        for (n, line) in wrap(text, after, 0).into_iter().enumerate() {
            lines.push(if n == 0 {
                format!("{}{label}: {line}", pad(0))
            } else {
                format!("{}{line}", pad(2))
            });
        }
    }
    if let Some(way) = way_out {
        let after = room.saturating_sub(2).max(1);
        for (n, line) in wrap(way, after, 0).into_iter().enumerate() {
            lines.push(if n == 0 {
                format!("{}→ {line}", pad(0))
            } else {
                format!("{}{line}", pad(2))
            });
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_counted_as_a_terminal_does() {
        assert_eq!(columns("abc"), 3);
        assert_eq!(columns("café"), 4, "a Latin letter with its mark is one");
        assert_eq!(columns("日本語"), 6, "a CJK character is two");
        assert_eq!(columns("a\u{301}b"), 2, "a combining mark is none");
        assert_eq!(columns("a\u{7f}"), 1, "a control character is none");
    }

    #[test]
    fn wrap_breaks_at_spaces_hangs_and_breaks_a_long_word() {
        assert_eq!(wrap("one two three", 20, 0), vec!["one two three"]);
        assert_eq!(
            wrap("create the graph `pm` of projects", 18, 4),
            vec!["create the graph", "    `pm` of", "    projects"],
            "a continuation is indented under what it continues"
        );
        assert_eq!(
            wrap("abcdefghijklmnopqrst", 8, 2),
            vec!["abcdefgh", "  ijklmn", "  opqrst"],
            "a word longer than the width is broken at the edge — the indent counts"
        );
        assert_eq!(wrap("", 10, 0), vec![""], "an empty text is one empty line");
        assert_eq!(
            wrap("日本語のテキストは広い", 6, 2),
            vec!["日本語", "  のテ", "  キス", "  トは", "  広い"],
            "a wide character is two columns and is never cut in half"
        );
    }

    #[test]
    fn fit_chooses_by_fit_alone() {
        let headers = ["op", "what", "verdict"];
        let rows = vec![
            vec![
                "1".to_string(),
                "create the graph".to_string(),
                "accepted".to_string(),
            ],
            vec!["2".to_string(), "x".to_string(), "refused".to_string()],
        ];
        assert_eq!(
            fit(&headers, &rows, None).0,
            Layout::Aligned,
            "no width: never wrapped"
        );
        assert_eq!(fit(&headers, &rows, Some(40)).0, Layout::Aligned, "it fits");
        assert_eq!(
            fit(&headers, &rows, Some(32)).0,
            Layout::Aligned,
            "exactly the width fits"
        );
        assert_eq!(
            fit(&headers, &rows, Some(28)).0,
            Layout::Wrapped(vec![2, 14, 8]),
            "the headers fit and a cell does not: the small ask whole, then the room to the asking column"
        );
        assert_eq!(
            fit(&headers, &rows, Some(20)).0,
            Layout::Wrapped(vec![2, 6, 8])
        );
        assert_eq!(
            fit(&headers, &rows, Some(16)).0,
            Layout::Cards,
            "even the headers do not fit"
        );
        let wide = vec!["列".to_string(), "accepted".to_string()];
        assert_eq!(
            fit(&["k", "v"], &[wide], Some(12)).0,
            Layout::Aligned,
            "a wide character is two: 2 + 2 + 8"
        );
        assert_eq!(
            fit(
                &["k", "v"],
                &[vec!["列".into(), "accepted".into()]],
                Some(11)
            )
            .0,
            Layout::Wrapped(vec![2, 7]),
            "one column short: the small ask is kept whole and the other is broken at its edge"
        );
    }

    #[test]
    fn a_card_is_four_parts_and_no_more() {
        let lines = card(
            "7",
            2,
            "create the transition `start` in the model `task_flow`",
            "accepted",
            &[(
                "uses",
                "state model `task_flow` (op 6), state `open` (op 6)".to_string(),
            )],
            None,
            44,
        );
        assert_eq!(
            lines,
            vec![
                " 7  create the transition `start` in the",
                "    model `task_flow`",
                "    accepted",
                "    uses: state model `task_flow` (op 6),",
                "      state `open` (op 6)",
            ]
        );
        let one = card("1", 2, "create the graph `pm`", "accepted", &[], None, 60);
        assert_eq!(
            one,
            vec![" 1  create the graph `pm`  accepted"],
            "a card that fits is a row"
        );
        let refused = card(
            "3",
            2,
            "create the attribute `title`",
            "refused",
            &[],
            Some("drop it from the file, or alter it"),
            30,
        );
        assert_eq!(
            refused,
            vec![
                " 3  create the attribute",
                "    `title`",
                "    refused",
                "    → drop it from the file,",
                "      or alter it",
            ],
            "the way out begins with the arrow at the artifact's column"
        );
        for line in refused.iter().chain(lines.iter()) {
            assert!(columns(line) <= 44, "{line}");
        }
    }
}

#[cfg(test)]
mod plan_tests {
    #[test]
    fn a_card_of_the_short_plan_at_sixty() {
        let lines = super::card(
            "1",
            1,
            "create the graph `pm` — \"Project management\"",
            "accepted",
            &[],
            None,
            60,
        );
        assert_eq!(
            lines,
            vec!["1  create the graph `pm` — \"Project management\"  accepted"]
        );
    }
}
