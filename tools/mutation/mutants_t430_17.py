"""T-430.17 mutants: `--version` of the server and the pooler — one line, the
name and the number, exit 0 (`crates/icelatte/src/main.rs`,
`crates/icelatte-pooler/src/main.rs`; the third audit's F2). The oracle is the
test that asks the three binaries and holds the Host binary's usage.

Not mutated, and why:
  - the tool's `--version` (unchanged by the task) and the bootstrap's and
    the archive check's reading of it (the first two words): held by
    `install_sh` and `release_check`, not touched here.
"""

VERSION = [
    "sh",
    "-c",
    "cargo build -p icelatte-pooler && cargo test -p icelatte --test version",
]
HOST = "crates/icelatte/src/main.rs"
POOLER = "crates/icelatte-pooler/src/main.rs"

MUTANTS = [
    # The server falls through to its usage.
    ("V01", HOST, '        ["--version"] | ["-V"] => {', '        ["--no-such-flag"] | ["-V"] => {', VERSION),
    # The server says more than the version.
    ("V02", HOST, '            println!("icelatte {}", env!("CARGO_PKG_VERSION"));', '            println!("icelatte {} — usage:", env!("CARGO_PKG_VERSION"));', VERSION),
    # The pooler does not know the flag.
    ("V03", POOLER, '        (Some("--version") | Some("-V"), None) => {', '        (Some("--no-such-flag") | Some("-V"), None) => {', VERSION),
    # The pooler refuses instead of answering.
    ("V04", POOLER, '            println!("icelatte-pooler {}", env!("CARGO_PKG_VERSION"));\n            return Ok(());', '            return Err(PoolerError::Config(String::new()));', VERSION),
]
