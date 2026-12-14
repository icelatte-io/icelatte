"""T-424 mutants (BACKLOG ED-102; DEC-57, SPEC-03 §9.16; S6 + S8):
demand-driven journal clock (0 idle LSNs, due wheel timers, lazy sync before
time-sensitive writes and TXN_BEGIN, operator ADVANCE_TIME re-anchor) and init
`schema bundle list` onboarding hint.
"""

IDLE_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte",
    "--test",
    "host_serve",
    "t424_idle_server_commits_zero_lsns_under_dev_and_server_profiles",
]
DEMAND_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte",
    "--test",
    "host_serve",
    "t424_demand_driven_clock_preserves_deadlines_lags_written_us_and_epoch_gte",
]
OP_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte",
    "--test",
    "host_serve",
    "t424_operator_advance_time_re_anchors_clock_for_already_armed_deadline",
]
TXN_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte",
    "--test",
    "host_serve",
    "dec_56_explicit_txn_commits_without_retry_under_server_1ms_clock",
]
INIT_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte",
    "--test",
    "init_serve",
    "t424_init_report_includes_schema_bundle_list_hint",
]

TIMER = "crates/icelatte-engine/src/timer.rs"
HOST_SERVE = "crates/icelatte/src/host_serve.rs"
SERVE = "crates/icelatte/src/serve.rs"
INIT = "crates/icelatte/src/init.rs"

MUTANTS = [
    (
        "M01",
        TIMER,
        "    pub fn next_due_us(&self) -> Option<u64> {\n"
        "        self.heap.keys().next().copied()\n"
        "    }",
        "    pub fn next_due_us(&self) -> Option<u64> {\n"
        "        None\n"
        "    }",
        DEMAND_TEST,
    ),
    (
        "M02",
        HOST_SERVE,
        "        if let Some(to_us) = tick\n"
        "            && let Some(due_us) = live.next_due_us(&key)\n"
        "            && to_us >= due_us\n"
        "        {",
        "        if let Some(to_us) = tick {\n"
        "            let _ = live.advance_time(&key, to_us);\n"
        "        }\n"
        "        if false && let Some(to_us) = tick {",
        IDLE_TEST,
    ),
    (
        "M03",
        HOST_SERVE,
        "        live.bind_clock(key, Arc::clone(&clock));",
        "        let _ = live;",
        DEMAND_TEST,
    ),
    (
        "M04",
        SERVE,
        "                    if is_time_sensitive_write(frame_type) && !kernel.in_txn(session) {\n"
        "                        sync_clock_if_needed(&db, &mut kernel, &mut sessions);\n"
        "                    }",
        "                    let _ = is_time_sensitive_write(frame_type);",
        DEMAND_TEST,
    ),
    (
        "M05",
        SERVE,
        "                } else if kernel.next_due_us().is_some_and(|due| due <= to_us) {",
        "                } else if false && kernel.next_due_us().is_some_and(|due| due <= to_us) {",
        DEMAND_TEST,
    ),
    (
        "M06",
        SERVE,
        "                    if frame_type == FrameType::AdvanceTime {\n"
        "                        re_anchor_host_clock(&db, kernel.logical_us());\n"
        "                    }",
        "                    let _ = frame_type == FrameType::AdvanceTime;",
        OP_TEST,
    ),
    (
        "M07",
        SERVE,
        "                        if kernel.ended_refusal(session).is_none() && !kernel.in_txn(session) {\n"
        "                            sync_clock_if_needed(&db, &mut kernel, &mut sessions);\n"
        "                        }",
        "                        let _ = kernel.ended_refusal(session);",
        TXN_TEST,
    ),
    (
        "M08",
        SERVE,
        "fn update_next_due(db: &Db, kernel: &Kernel) {\n"
        "    db.next_due_us.store(\n"
        "        kernel.next_due_us().unwrap_or(NO_DUE_TIMER),\n"
        "        Ordering::Release,\n"
        "    );\n"
        "}",
        "fn update_next_due(_db: &Db, _kernel: &Kernel) {}",
        DEMAND_TEST,
    ),
    (
        "M09",
        INIT,
        '                "starter schemas:  icelatte-cli --dir {} --db {} schema bundle list",',
        '                "starter schemas:  none ({} {})",',
        INIT_TEST,
    ),
    (
        "M10",
        INIT,
        '                "starter schemas:  icelatte-cli --db {} schema bundle list",',
        '                "starter schemas:  none ({})",',
        INIT_TEST,
    ),
]
