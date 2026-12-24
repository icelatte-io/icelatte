//! The grammar and output of `icelatte-cli` as a library — so the textual
//! grammar can be golden-tested (SPEC-02 §12.16; BACKLOG SQ-55: code-owned,
//! one implementation).
//!
//! - [`syntax`] — words of a script line.
//! - [`sentence`] — the grammar of a command line: a verb and its slots.
//! - [`args`] — flags of one command, as the handlers of the frames read them.
//! - [`output`] — aligned text and JSON Lines.
//! - [`lineedit`] — line editing on a terminal.
//! - [`planner`] — what a schema plan does, and the way out of a refusal.
//! - [`value`] — type-directed value literals and their rendering.

pub mod args;
pub mod lineedit;
pub mod output;
pub mod planner;
pub mod present;
pub mod sentence;
pub mod syntax;
pub mod value;
