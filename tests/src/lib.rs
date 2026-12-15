//! Workspace-level integration tests: skeleton invariants (T-000,
//! ARCHITECTURE §3, SPEC-02 §12.8). Property tests (algebra confluence,
//! replay identity) land here from M2 per TASKS.md.

/// Test evidence — what a test launched and what the product logged (TASKS.md T-509).
pub mod alone;
pub mod evidence;
/// How a test launches a process that must not reach a terminal (TASKS.md T-430).
pub mod launch;
/// A process the test drives through a pipe — its lines, and its transcript (TASKS.md T-426).
pub mod piped;
/// A test's terminal: what a process shows on it (TASKS.md T-427).
pub mod pty;
/// A test's scratch directory (TASKS.md T-525).
pub mod scratch;
