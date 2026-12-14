# Mutation and Stress Test Runners

Repository-tracked test tooling supporting `AGENTS.md` Rule 15. Scratch artifacts (isolated
source copy, Cargo target directory, status files, and logs) are stored under `/tmp` and
never touch the working tree.

| Script | Purpose |
|---|---|
| `mutsync.sh` | Syncs the repository into `/tmp/opencode/mutcopy` by checksum without preserving mtimes, ensuring Cargo rebuilds modified files |
| `mutate2.py <mutants.py>` | Applies one mutant at a time in the isolated copy, runs its targeted test binary, and classifies outcomes as `KILLED`, `SURVIVED`, `BROKEN` (compile failure — never counted as a kill), `TIMEOUT`, or `SKIP` (`--check` validates patterns only) |
| `wait_on.sh <mutate\|stress> <seconds>` | Polls a detached run in bounded slices using its PID file (`mutate.pid`, `stress.pid`) and prints progress (exit `0` finished, `3` running, `1` terminated unexpectedly) |
| `stress.sh <runs>` | Executes `cargo test --workspace` `N` consecutive times detached, updating `stress.status` every 15 s |
| `mutants_<id>.py` | Per-task mutation specifications: `(id, relative_path, old_snippet, new_snippet, cargo_test_cmd)` |

## Usage

```sh
tools/mutation/mutsync.sh
python3 tools/mutation/mutate2.py tools/mutation/mutants_tNNN.py --check
setsid nohup python3 tools/mutation/mutate2.py tools/mutation/mutants_tNNN.py > /tmp/opencode/mutate.out 2>&1 &
tools/mutation/wait_on.sh mutate 60
```

## Operational Invariants

- Run unmutated baseline tests in the isolated copy before trusting mutation verdicts.
- Tests that spawn their own test binary must guard recursion with a dedicated environment
  variable to prevent fork storms under mutation.
- When stopping a background runner manually, use bracketed process patterns (e.g.,
  `pkill -f '[m]utate2\.py'`) to avoid matching the invoking shell.
- A mutant in a crate whose binary a test launches as a process is seen only when the
  command builds that binary. `cargo test -p <the test's package>` rebuilds the library,
  not the binary under `target/<profile>/` that the test execs: an unmutated binary then
  answers for the mutated crate and the mutant survives. Build it in the command —
  `["sh", "-c", "cargo build -p icelatte && cargo test -p icelatte-cli --test …"]`
  (`mutants_t426.py`: three mutants of the running Host survived until it did).
- A mutant that makes a harness wait forever is a TIMEOUT, never a kill: give the
  harness a bound (`piped::Session::finish_with` waits no longer than `KILLED_WAIT`
  after a kill), so the test fails and names it.
