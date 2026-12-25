//! A reference in what a test reads (SPEC-01 §19 DEC-70 (1), DEC-77;
//! SPEC-02 §12.66). A reference is the kernel's to draw: no surface takes
//! one for a new node, and two copies of one database draw their own. The
#![allow(dead_code)] // the shared module serves several test binaries

//! tests name nodes by their paths and their aliases, read a reference from
//! the answer of its creation — and compare two copies' answers with every
//! reference, and every name made of one, read by its first appearance.

/// The length of the reference that starts at `at`, or of the name a node
/// takes from one — `n` and its 32 digits (DEC-70 (2)); none if neither
/// does. A reference is as an address writes it: 36 characters, five
/// hyphenated groups, version 4's layout. Either stands alone: no letter,
/// digit or hyphen beside it.
fn reference_len(text: &[u8], at: usize) -> Option<usize> {
    let hexes = |from: usize, count: usize| {
        from + count <= text.len()
            && text[from..from + count]
                .iter()
                .all(|b| b.is_ascii_hexdigit())
    };
    let alone = |len: usize| {
        (at == 0 || !(text[at - 1].is_ascii_alphanumeric() || text[at - 1] == b'-'))
            && (at + len == text.len() || !text[at + len].is_ascii_alphanumeric())
    };
    if hexes(at, 8)
        && at + 36 <= text.len()
        && text[at + 8] == b'-'
        && hexes(at + 9, 4)
        && text[at + 13] == b'-'
        && hexes(at + 14, 4)
        && text[at + 14] == b'4'
        && matches!(text[at + 19], b'8' | b'9' | b'a' | b'b')
        && text[at + 18] == b'-'
        && text[at + 23] == b'-'
        && hexes(at + 24, 12)
        && alone(36)
    {
        return Some(36);
    }
    if text[at] == b'n' && hexes(at + 1, 32) && alone(33) {
        return Some(33);
    }
    None
}

/// The reference `token` names: itself, or the one a name is made of.
fn reference_of_token(token: &str) -> String {
    match token.len() {
        33 => {
            let d = &token[1..];
            format!(
                "{}-{}-{}-{}-{}",
                &d[0..8],
                &d[8..12],
                &d[12..16],
                &d[16..20],
                &d[20..32]
            )
        }
        _ => token.to_string(),
    }
}

/// Is `text` a reference, and nothing else?
pub fn is_reference(text: &str) -> bool {
    text.len() == 36 && reference_len(text.as_bytes(), 0) == Some(36)
}

/// The references of `text` in the order of their first appearance.
pub fn references(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match reference_len(bytes, at) {
            Some(len) => {
                let reference = reference_of_token(&text[at..at + len]);
                if !found.contains(&reference) {
                    found.push(reference);
                }
                at += len;
            }
            None => at += text[at..].chars().next().map_or(1, char::len_utf8),
        }
    }
    found
}

/// `text` with every reference — and every name made of one — rewritten by
/// `of`: a reference answers what it stands for, or itself.
fn rewritten(text: &str, of: &dyn Fn(&str) -> String) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < bytes.len() {
        match reference_len(bytes, at) {
            Some(len) => {
                let token = &text[at..at + len];
                let named = of(&reference_of_token(token));
                out.push_str(&if token.len() == 33 {
                    format!("n{}", named.replace('-', ""))
                } else {
                    named
                });
                at += len;
            }
            None => {
                let step = text[at..].chars().next().map_or(1, char::len_utf8);
                out.push_str(&text[at..at + step]);
                at += step;
            }
        }
    }
    out
}

/// `text` with every reference — and every name made of one — replaced by
/// its number of first appearance: two copies' answers are read alike.
pub fn drew(text: &str) -> String {
    let order = references(text);
    rewritten(text, &|reference| {
        let number = order
            .iter()
            .position(|r| r == reference)
            .expect("a reference is in its own order");
        format!("<reference {}>", number + 1)
    })
}

/// `text` with every reference — and every name made of one — replaced by
/// the one it stands for in `table`; one the table does not know stays.
pub fn translate(text: &str, table: &std::collections::BTreeMap<String, String>) -> String {
    rewritten(text, &|reference| {
        table
            .get(reference)
            .cloned()
            .unwrap_or(reference.to_string())
    })
}
