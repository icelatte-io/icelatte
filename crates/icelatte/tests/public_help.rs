//! What a client reads of the Host binary carries no internal vocabulary
//! (T-420): the same law the documentation gate holds `README.md` and
//! `docs/` to, on every help text — a specification, decision, task or
//! defect identifier is never a customer's reading.

use std::process::Command;

/// The identifiers of the engineering process, as plain substrings.
const NAMED: [&str; 17] = [
    "SPEC-0",
    "DEC-",
    "TASKS",
    "BACKLOG",
    "ED-",
    "SQ-",
    "SGT-",
    "WPT-",
    "SFT-",
    "MCT-",
    "BL-",
    "ARCHITECTURE",
    "MANIFEST.md",
    "VERSIONING",
    "MODEL.md",
    "AGENTS",
    "exit-criteria",
];

/// Every internal identifier in `text`: the named ones, a task (`T-421`) and a
/// milestone (`M4.2`), each standing as a word.
fn internal(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for named in NAMED {
        if text.contains(named) {
            found.push(named.to_string());
        }
    }
    let bytes = text.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        let before = at == 0
            || !(bytes[at - 1].is_ascii_alphanumeric() || matches!(bytes[at - 1], b'_' | b'-'));
        let starts_task = *byte == b'T'
            && before
            && bytes.get(at + 1) == Some(&b'-')
            && bytes.get(at + 2).is_some_and(u8::is_ascii_digit);
        let starts_milestone =
            *byte == b'M' && before && bytes.get(at + 1).is_some_and(u8::is_ascii_digit);
        if starts_task || starts_milestone {
            let end = bytes[at..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'-' || **b == b'.')
                .count();
            found.push(text[at..at + end].to_string());
        }
    }
    found.sort();
    found.dedup();
    found
}

/// Every help text of the Host binary is a customer's reading.
#[test]
fn the_host_binary_s_help_carries_no_internal_vocabulary() {
    let binary = env!("CARGO_BIN_EXE_icelatte");
    for args in [
        "--help",
        "init --help",
        "serve --help",
        "service --help",
        "release --help",
        "config --help",
    ] {
        let out = Command::new(binary)
            .args(args.split(' '))
            .output()
            .expect("the binary runs");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            out.status.success() && !text.is_empty(),
            "`icelatte {args}` prints its help: {text}"
        );
        assert!(
            internal(&text).is_empty(),
            "`icelatte {args}` carries internal vocabulary {:?}: {text}",
            internal(&text)
        );
    }
}

/// The scanner itself: it finds what it is written to find, and nothing else.
#[test]
fn the_scanner_knows_its_vocabulary() {
    assert_eq!(
        internal("a transition `T-421` and a milestone M4.2 and SPEC-02 §4"),
        ["M4.2", "SPEC-0", "T-421"]
    );
    assert!(
        internal("TEAM-421 ITEM2 ICELATTE-9 stem-M1 T421 ICELATTE_TMP").is_empty(),
        "only whole words"
    );
}
