"""T-425 mutants (BACKLOG ED-103; DEC-58, SPEC-02 §12.59; S4 + S7 + S15 Stage 0):
derived guard/mirror rows in HISTORY (live == checkpoint + reopen), pre-decode
journal::scan filtering + early stop, bounded HistoryIndex cache + commit
invalidation, and advance-time guard firing reporting.
"""

HIST_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte-tx",
    "--test",
    "kernel_read_path",
    "t425_history_shows_guard_mirror_and_advance_time_guard_firings_live_and_reopened",
]
CACHE_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte-tx",
    "--test",
    "kernel_read_path",
    "t425_bounded_history_index_caps_capacity_and_invalidates",
]
WIRE_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte",
    "--test",
    "operator_block",
    "t425_wire_advance_time_reports_guard_firing_and_history_shows_it",
]

JOURNAL = "crates/icelatte-storage/src/journal.rs"
HISTORY = "crates/icelatte-tx/src/history.rs"
STATE = "crates/icelatte-tx/src/state.rs"
KERNEL = "crates/icelatte-tx/src/kernel.rs"

MUTANTS = [
    (
        "M01",
        JOURNAL,
        "                        if !skip(kind) && range.holds(lsn) {",
        "                        if range.holds(lsn) {",
        HIST_TEST,
    ),
    (
        "M02",
        JOURNAL,
        "                        if !skip(kind) && range.holds(lsn) {",
        "                        if !skip(kind) {",
        HIST_TEST,
    ),
    (
        "M03",
        HISTORY,
        "pub fn is_history_kind(kind: RecordKind) -> bool {\n"
        "    matches!(\n"
        "        kind,\n"
        "        RecordKind::AddVertex\n"
        "            | RecordKind::DelVertex\n"
        "            | RecordKind::AddEdge\n"
        "            | RecordKind::DelEdge\n"
        "            | RecordKind::SetAttr\n"
        "            | RecordKind::AppendCells\n"
        "            | RecordKind::RowAppendBatch\n"
        "            | RecordKind::Action\n"
        "    )\n"
        "}",
        "pub fn is_history_kind(_kind: RecordKind) -> bool {\n    true\n}",
        HIST_TEST,
    ),
    (
        "M04",
        HISTORY,
        "        while self.entries.len() > self.capacity {",
        "        while false && self.entries.len() > self.capacity {",
        CACHE_TEST,
    ),
    (
        "M05",
        HISTORY,
        "    fn invalidate(&mut self) {\n"
        "        self.entries.clear();\n"
        "        self.order.clear();\n"
        "    }",
        "    fn invalidate(&mut self) {}",
        CACHE_TEST,
    ),
    (
        "M06",
        STATE,
        "                self.last_unit_derived.push(motion.clone());\n"
        "                if let Some(lsn) = unit_lsn {\n"
        "                    self.derived.push((lsn, motion));\n"
        "                }\n"
        "                self.touch(target);\n"
        "                let (node_type, _) = self.node_refs(target)?;\n"
        "                self.pending.push(Event {\n"
        "                    kind: EventKind::Action,",
        "                self.last_unit_derived.push(motion.clone());\n"
        "                let _ = unit_lsn;\n"
        "                self.touch(target);\n"
        "                let (node_type, _) = self.node_refs(target)?;\n"
        "                self.pending.push(Event {\n"
        "                    kind: EventKind::Action,",
        HIST_TEST,
    ),
    (
        "M07",
        STATE,
        "                self.last_unit_derived.push(motion.clone());\n"
        "                if let Some(lsn) = unit_lsn {\n"
        "                    self.derived.push((lsn, motion));\n"
        "                }\n"
        "                self.touch(target);\n"
        "                let (node_type, _) = self.node_refs(target)?;\n"
        "                self.pending.push(Event::state(",
        "                self.last_unit_derived.push(motion.clone());\n"
        "                let _ = unit_lsn;\n"
        "                self.touch(target);\n"
        "                let (node_type, _) = self.node_refs(target)?;\n"
        "                self.pending.push(Event::state(",
        HIST_TEST,
    ),
    (
        "M08",
        KERNEL,
        "        if reaches_before && !self.history_prefix_replayed {",
        "        if false && reaches_before && !self.history_prefix_replayed {",
        HIST_TEST,
    ),
    (
        "M09",
        KERNEL,
        "        self.history.invalidate();",
        "        // mutated: skipped cache invalidation",
        HIST_TEST,
    ),
    (
        "M10",
        KERNEL,
        "            if let Reply::Advanced { fired, .. } = &mut reply {\n"
        "                fired.extend(\n"
        "                    self.state\n"
        "                        .take_last_unit_derived()\n"
        "                        .into_iter()\n"
        "                        .filter(|motion| motion.kind == \"guard_fired\")\n"
        "                        .filter_map(|motion| {\n"
        "                            motion.transition.clone().map(|tau| (motion.node, tau))\n"
        "                        }),\n"
        "                );\n"
        "            }",
        "            if let Reply::Advanced { .. } = &mut reply {\n"
        "                self.state.take_last_unit_derived();\n"
        "            }",
        WIRE_TEST,
    ),
]
