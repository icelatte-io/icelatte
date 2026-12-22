"""T-430.21 mutants: the service test's guard — one run at a time over the
user's manager, and the lock file gone with the guard (`take_lock`,
`release_lock` of `crates/icelatte/tests/service.rs`; the third audit's F6).
The oracle is the guard's own test, which runs wherever the suite runs.
"""

GUARD = ["cargo", "test", "-p", "icelatte", "--test", "service", "the_guards_lock"]
SERVICE = "crates/icelatte/tests/service.rs"

MUTANTS = [
    # A second run is never refused.
    ("G01", SERVICE, "    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {", "    if false {", GUARD),
    # The file stays in the runtime directory, as it did.
    ("G02", SERVICE, "        let _ = fs::remove_file(&self.lock_path);\n    }\n}", "        let _ = &self.lock_path;\n    }\n}", GUARD),
]
