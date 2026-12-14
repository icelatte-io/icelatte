"""T-423 mutants (BACKLOG ED-101; S3 + S10): engine-only and actor-mismatch
refusal hints, and init --help / NotEmpty data-dir separation guidance.
"""

ENGINE_TEST = ["cargo", "test", "-p", "icelatte-engine", "--test", "dispatch_sgt9"]
AUDIT_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte-cli",
    "--test",
    "audit_findings",
    "t423_timer_deadline_lag_and_engine_only_hint_e2e",
]
INIT_TEST = [
    "cargo",
    "test",
    "-p",
    "icelatte",
    "--test",
    "init_serve",
    "t423_init_help_and_non_empty_dir_guidance",
]

DISPATCH = "crates/icelatte-engine/src/dispatch.rs"
STATE = "crates/icelatte-tx/src/state.rs"
INIT = "crates/icelatte/src/init.rs"

MUTANTS = [
    (
        "M01",
        DISPATCH,
        "        if !t.actors.contains(&actor) {\n"
        "            return Err(DispatchError::NotInvokable {\n"
        "                transition: transition_key.clone(),\n"
        "                actor,\n"
        "                allowed: t.actors.clone(),\n"
        "            });\n"
        "        }",
        "        if !t.actors.contains(&actor) {\n"
        "            return Err(DispatchError::NotInvokable {\n"
        "                transition: transition_key.clone(),\n"
        "                actor,\n"
        "                allowed: Vec::new(),\n"
        "            });\n"
        "        }",
        ENGINE_TEST,
    ),
    (
        "M02",
        STATE,
        '                    "engine-only transition: fired by a guard edge or a deadline timer, never by a direct action".to_string()',
        "                    String::new()",
        AUDIT_TEST,
    ),
    (
        "M03",
        STATE,
        '                    format!("allowed actors: {list}")',
        "                    { let _ = list; String::new() }",
        AUDIT_TEST,
    ),
    (
        "M04",
        INIT,
        "  Each directory init writes into (config and data) must be absent or empty — keep\n"
        "  examples, scripts, and other files outside the Host data directory (for example under\n"
        "  ~/.local/share/doc/icelatte/examples/).\n",
        "",
        INIT_TEST,
    ),
    (
        "M05",
        INIT,
        "                 empty directory — a Host that holds anything is not initialized over; \\\n"
        "                 keep examples and scripts outside the Host data directory\",",
        "                 empty directory — a Host that holds anything is not initialized over\",",
        INIT_TEST,
    ),
]
