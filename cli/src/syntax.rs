//! The one textual grammar of the CLI (SPEC-02 §12.16; BACKLOG SQ-55):
//! words separated by whitespace, `"…"` with backslash escapes, `'…'`
//! literal, `#` starting a comment where a word would start. A script line
//! is tokenized here; a command line arrives already split and takes its
//! words as they are — so a script and a shell spell a command the same way
//! once the words are given.
//!
//! A string is one word in single quotes, and it keeps them (SPEC-02 §12.67
//! (6); DEC-70 (6)): `'…'` from its first character to its last is a
//! string token — [`is_string`] —, `''` inside it is a quote, and the
//! sentence reads it as a value whatever it says ([`string`]). Double
//! quotes group and escape, and leave nothing. A schema file reads its
//! words plain ([`split_plain`]).
//!
//! The grammar is code-owned: this module is its only implementation, and
//! `tests/grammar_golden.rs` pins it.

use std::fmt;

/// A line that does not tokenize.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyntaxError {
    /// A quote was opened and never closed.
    UnterminatedQuote {
        line: usize,
        column: usize,
        quote: char,
    },
    /// A backslash escape the grammar does not define.
    UnknownEscape {
        line: usize,
        column: usize,
        escape: char,
    },
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnterminatedQuote {
                line,
                column,
                quote,
            } => write!(f, "line {line}, column {column}: {quote} is never closed"),
            Self::UnknownEscape {
                line,
                column,
                escape,
            } => write!(
                f,
                "line {line}, column {column}: unknown escape \\{escape} (defined: \\\" \\\\ \\n \\t \\r)"
            ),
        }
    }
}

impl std::error::Error for SyntaxError {}

/// Split one line into words. `line_no` is 1-based, for messages.
pub fn split_line(line_no: usize, text: &str) -> Result<Vec<String>, SyntaxError> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = text.char_indices().peekable();
    while let Some((at, ch)) = chars.next() {
        let column = at + 1;
        if ch == '#' && !in_word {
            break;
        }
        match ch {
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        None => {
                            return Err(SyntaxError::UnterminatedQuote {
                                line: line_no,
                                column,
                                quote: '"',
                            });
                        }
                        Some((_, '"')) => break,
                        Some((escape_at, '\\')) => match chars.next() {
                            Some((_, '"')) => word.push('"'),
                            Some((_, '\\')) => word.push('\\'),
                            Some((_, 'n')) => word.push('\n'),
                            Some((_, 't')) => word.push('\t'),
                            Some((_, 'r')) => word.push('\r'),
                            Some((_, other)) => {
                                return Err(SyntaxError::UnknownEscape {
                                    line: line_no,
                                    column: escape_at + 1,
                                    escape: other,
                                });
                            }
                            None => {
                                return Err(SyntaxError::UnterminatedQuote {
                                    line: line_no,
                                    column,
                                    quote: '"',
                                });
                            }
                        },
                        Some((_, plain)) => word.push(plain),
                    }
                }
                if matches!(chars.peek(), Some((_, ',' | '(' | ')'))) {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            '\'' if !in_word => {
                // A string token: it opens where the word begins and keeps
                // its quotes; `''` inside is a quote (SPEC-02 §12.67 (6)).
                in_word = true;
                word.push('\'');
                loop {
                    match chars.next() {
                        None => {
                            return Err(SyntaxError::UnterminatedQuote {
                                line: line_no,
                                column,
                                quote: '\'',
                            });
                        }
                        Some((_, '\'')) => match chars.peek() {
                            Some((_, '\'')) => {
                                chars.next();
                                word.push('\'');
                            }
                            _ => break,
                        },
                        Some((_, plain)) => word.push(plain),
                    }
                }
                // A comma or a bracket after a string is not the string's:
                // the word ends there (SPEC-02 §12.67 (5)).
                if matches!(chars.peek(), Some((_, ',' | '(' | ')'))) {
                    word.push('\'');
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                } else if chars.peek().is_some_and(|(_, next)| !next.is_whitespace()) {
                    // A character follows the string: the quotes grouped a
                    // bare word, and the word goes on without them.
                    word.remove(0);
                } else {
                    word.push('\'');
                }
            }
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        None => {
                            return Err(SyntaxError::UnterminatedQuote {
                                line: line_no,
                                column,
                                quote: '\'',
                            });
                        }
                        Some((_, '\'')) => break,
                        Some((_, plain)) => word.push(plain),
                    }
                }
            }
            ch if ch.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            plain => {
                in_word = true;
                word.push(plain);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    Ok(words)
}

/// Whether a word is a string token: one single-quoted string, from its
/// first character to its last.
pub fn is_string(word: &str) -> bool {
    word.len() >= 2 && word.starts_with('\'') && word.ends_with('\'')
}

/// The text of a string token — its quotes off, every `'` inside a quote —;
/// any other word is itself.
pub fn string(word: &str) -> std::borrow::Cow<'_, str> {
    if is_string(word) {
        std::borrow::Cow::Owned(word[1..word.len() - 1].to_string())
    } else {
        std::borrow::Cow::Borrowed(word)
    }
}

/// Every non-empty, non-comment line of a text, tokenized, with its number.
pub fn split_script(text: &str) -> Result<Vec<(usize, Vec<String>)>, SyntaxError> {
    let mut out = Vec::new();
    for (offset, line) in text.lines().enumerate() {
        let words = split_line(offset + 1, line)?;
        if !words.is_empty() {
            out.push((offset + 1, words));
        }
    }
    Ok(out)
}

/// As [`split_script`], a string token read plain: its quotes off — the
/// words of a file's grammar, a schema file's, which knows no sentence.
pub fn split_plain(text: &str) -> Result<Vec<(usize, Vec<String>)>, SyntaxError> {
    Ok(split_script(text)?
        .into_iter()
        .map(|(number, words)| {
            (
                number,
                words
                    .into_iter()
                    .map(|word| string(&word).into_owned())
                    .collect(),
            )
        })
        .collect())
}
