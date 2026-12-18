"""T-430.8 (the profiles of the configuration keys, REC-12) mutants:
`crates/icelatte/src/config/reference.rs` (R), run by the page's own tests
(`LR`: the committed page equals what the module prints, and the page says
what the profiles are).

Not mutated, and why:
  - `value`'s refusal of a key a profile lacks: every profile is complete,
    so no test reaches it without a profile that is not;
  - the words of the section: the test holds its sentences by needle —
    a rewording is a failed needle, not a mutant.
"""

LR = ["cargo", "test", "-p", "icelatte", "--test", "config_reference"]
RE = "crates/icelatte/src/config/reference.rs"

HEAD = """                if *n == DEFAULT_PROFILE {
                    " (default)"
                } else {
                    ""
                }
"""

MUTANTS = [
    # --- the one `init` writes is marked: in the table of the section, and in the columns.
    ('R01', RE, '        let default = if *name == DEFAULT_PROFILE {', '        let default = if false {', LR),
    ('R02', RE, '        let default = if *name == DEFAULT_PROFILE {', '        let default = if *name == "laptop" {', LR),
    ('R03', RE, HEAD, HEAD.replace('*n == DEFAULT_PROFILE', 'false'), LR),
    ('R04', RE, HEAD, HEAD.replace('*n == DEFAULT_PROFILE', '*n != DEFAULT_PROFILE'), LR),
    # --- what differs most is the profile's own value.
    ('R05', RE, '            value(table, "network.session_target")?,', '            value(table, "network.session_cap_per_subject")?,', LR),
    ('R06', RE, '            value(table, "resources.worker_threads")?,', '            value(table, "resources.admin_threads")?,', LR),
    ('R07', RE, '            value(table, "engine.timer_wheel_tick_ms")?,', '            value(table, "engine.stall_grace_ms")?,', LR),
    ('R08', RE, '            value(table, "observability.log_format")?,', '            value(table, "observability.log_level")?,', LR),
    ('R09', RE, '            value(table, "observability.log_level")?,', '            value(table, "observability.log_format")?,', LR),
    ('R10', RE, '        toml::Value::String(word) => word.clone(),\n        other => other.to_string(),', '        _ => current.to_string(),', LR),
    # --- the two moments: `init` writes one, `serve` defaults none.
    ('R11', RE, '`icelatte init` writes `{DEFAULT_PROFILE}` when no `--profile` is named', '`icelatte init` writes `laptop` when no `--profile` is named', LR),
    ('R12', RE, '`icelatte serve` takes no profile by default', '`icelatte init` takes no profile by default', LR),
    ('R13', RE, '"\\n## The four profiles\\n\\n\\', '"\\n## Profiles\\n\\n\\', LR),
]
