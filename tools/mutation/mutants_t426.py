"""T-426 (transcripts kept whole, and two databases under two writers) mutants:
`tests/src/evidence.rs`, `tests/src/piped.rs`, and the two places that keep
databases apart in a running Host (`crates/icelatte/src/serve.rs`,
`host_serve.rs` — run against the two-database e2e test alone, to show what
that test alone sees).

The recorder's checks are the tests': a mutant is KILLED by the test that
holds what was kept against what was handed over. Two of them can only be
seen in a report run, and their command sets the evidence directory.

Not mutated, and why:
  - `settle_both` returning the bytes handed instead of the files read back:
    equivalent where the files hold those bytes — which every other mutant
    here is killed for; a file that cannot be read is `kept`'s own error,
    and E18 is that path;
  - `send`'s `flush`: a pipe's handle writes at once, so the flush is a no-op
    there — equivalent;
  - `Session::drop`'s hand-over of a killed session's pipes: seen in a
    report run of a test that failed first, and no test makes one;
  - `finish_with` never timing out (`if Instant::now() >= deadline`): nothing
    ends the run — a TIMEOUT, never a kill; P07 is the other half of the same
    path, and is killed by the bounded wait after the kill.
"""

L = ["cargo", "test", "-p", "icelatte-tests", "--lib"]
# A report run of the same tests: the recorder writes, and its checks compare.
LR = [
    "env",
    "ICELATTE_EVIDENCE_DIR=/tmp/opencode/mut-evidence",
    *L,
]
# The server binary first: the test runs `target/debug/icelatte`, which a
# test of `icelatte-cli` alone does not rebuild — an unmutated one would
# answer for the mutated crate.
E2E = [
    "sh",
    "-c",
    "cargo build -p icelatte && cargo test -p icelatte-cli --test client_server_e2e two_databases",
]

EV = "tests/src/evidence.rs"
PI = "tests/src/piped.rs"
SE = "crates/icelatte/src/serve.rs"
HS = "crates/icelatte/src/host_serve.rs"

BOTH = (
    "            status.as_ref(),\n"
    "            answers,\n"
    "            drained,\n"
    "            Source::Test,\n"
    "            Source::Test,\n"
)


def both(answers="answers", drained="drained", log_source="Source::Test", answers_source="Source::Test"):
    return BOTH.replace("            answers,\n", f"            {answers},\n").replace(
        "            drained,\n", f"            {drained},\n"
    ).replace("            Source::Test,\n            Source::Test,\n", f"            {log_source},\n            {answers_source},\n")


MUTANTS = [
    ("E01", EV, BOTH, both(answers="drained", drained="answers"), L),
    ("E02", EV, BOTH, both(answers="&[]"), L),
    ("E03", EV, BOTH, both(drained="&[]"), L),
    ("E04", EV, BOTH, both(answers_source="Source::None"), L),
    ("E05", EV, BOTH, both(log_source="Source::Pipe"), L),
    ("E06", EV,
     "                drained,\n                Source::Test,\n                Source::None,\n",
     "                drained,\n                Source::Test,\n                Source::Test,\n", L),
    ("E07", EV,
     "            end(pending, Some(&status), &[], &[], Source::None, Source::None);\n",
     "            end(pending, Some(&status), &[], &[], Source::Pipe, Source::None);\n", L),
    ("E08", EV,
     "            end(pending, Some(&status), &[], &[], Source::None, Source::None);\n",
     "            end(pending, Some(&status), &[], &[], Source::None, Source::Pipe);\n", L),
    ("E09", EV,
     "                &output.stderr,\n                Source::Pipe,\n                Source::Pipe,\n            );\n",
     "                &output.stderr,\n                Source::Pipe,\n                Source::None,\n            );\n", L),
    ("E10", EV,
     "        &output.stderr,\n        Source::Pipe,\n        Source::Pipe,\n    );\n",
     "        &output.stderr,\n        Source::Pipe,\n        Source::None,\n    );\n", L),
    ("E11", EV, "    if transcript.last() == Some(&b'\\n') {\n", "    if false {\n", L),
    ("E12", EV, "    if transcript.is_empty() {\n", "    if false {\n", L),
    ("E13", EV, "        .trim_end_matches(['\\r', '\\n'])\n", "        .trim_end_matches('\\n')\n", L),
    ("E14", EV, "            transcript.extend_from_slice(&raw);\n", "            let _ = &raw;\n", L),
    ("E15", EV, "            transcript.extend_from_slice(&raw);\n",
     "            transcript.extend_from_slice(line_of(&raw).as_bytes());\n", L),
    ("E16", EV, "            to(line_of(&raw));\n", "            let _ = line_of(&raw);\n", L),
    ("E17", EV, "    recording().then(|| Kept {\n", "    Some(Kept {\n", L),
    ("E18", EV,
     "    fs::read(path).map_err(|e| format!(\"{}: {e}\", path.display()))\n",
     "    fs::read(path).map(|_| Vec::new()).map_err(|e| format!(\"{}: {e}\", path.display()))\n", L),
    ("P01", PI, "        self.handed.borrow_mut().push(line.clone());\n", "        let _ = &line;\n", L),
    ("P02", PI, "        handed.extend(self.lines.try_iter());\n", "        let _ = &self.lines;\n", L),
    ("P03", PI, "            process.settle_both(Some(status), log, transcript),\n",
     "            process.settle_both(Some(status), log, &[]),\n", LR),
    ("P04", PI, "            process.settle_both(Some(status), log, transcript),\n",
     "            process.settle_both(Some(status), transcript, log),\n", LR),
    ("P05", PI, "        if close_stdin {\n            self.stdin.take();\n        }\n",
     "        if close_stdin {\n            let _ = &self.stdin;\n        }\n", L),
    ("P06", PI, "        log.extend_from_slice(&logged_elsewhere());\n",
     "        let _ = &logged_elsewhere();\n", L),
    ("P07", PI, "            let _ = Child::kill(\n", "            let _ = Child::id(\n", L),
    ("P08", PI, "    pub fn close_stdin(&mut self) {\n        self.stdin.take();\n    }\n",
     "    pub fn close_stdin(&mut self) {\n        let _ = &self.stdin;\n    }\n", L),
    ("P09", PI, "        Child::try_wait(\n            self.process\n",
     "        return Ok(None);\n        Child::try_wait(\n            self.process\n", L),
    ("P10", PI, "        let _ = Child::kill(&mut process);\n", "        let _ = Child::id(&process);\n", L),
    ("S01", SE, "        shared(&self.databases).get(key).cloned()\n",
     "        shared(&self.databases).values().next().cloned()\n", E2E),
    ("S02", SE, "            map.insert(key.clone(), Arc::clone(&db));\n",
     "            map.insert(String::new(), Arc::clone(&db));\n", E2E),
    ("S03", HS, "        let (kernel, _report) = host.open_database(key, options.clone())?;\n",
     "        let (kernel, _report) = host.open_database(&keys[0], options.clone())?;\n", E2E),
]
