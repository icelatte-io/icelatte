//! The key reference of the host configuration: one row per key — its kind,
//! unit and clamp, the class a reload may touch, whether this version reads
//! it, and what it is for — in the order a configuration file is written.
//!
//! The table is the single source of the published reference page
//! `docs/reference/config-keys.md`: a test prints the page from it and
//! compares it with the committed file, and tests drive every clamp, every
//! value set and every reload class through [`super::HostConfig::validate`]
//! and [`super::reload::plan_reload`] — the table says what the code does, or
//! a test fails.

use super::{ConfigError, profiles};
use crate::init::DEFAULT_PROFILE;
use serde::Serialize;
use std::fmt::Write as _;

/// What a key's value is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    /// An integer with a unit and an inclusive range.
    Number {
        unit: &'static str,
        min: u64,
        max: u64,
    },
    /// A file system path; a relative one is relative to the directory of the
    /// configuration file.
    Path,
    /// A path, or empty.
    OptionalPath,
    /// Empty, or a socket address `ip:port`.
    Address,
    /// `true` or `false`.
    Bool,
    /// One of a fixed set of words.
    OneOf { values: &'static [&'static str] },
    /// `stderr`, or the path of a file.
    LogDest,
}

/// How a change of the key reaches a running Host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reload {
    /// The safe class: a listener may take the new value from a reload
    /// (`ServeOptions::reload`).
    Live,
    /// Read when the Host starts or a database opens: a change needs a restart.
    Restart,
}

/// One key of the configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct KeyRef {
    /// The key as a file writes it: `section.key`, a nested section joined
    /// with a dot.
    pub path: &'static str,
    pub kind: Kind,
    pub reload: Reload,
    /// What the key does.
    pub what: &'static str,
}

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;
const TIB: u64 = 1 << 40;
const RECORD: u64 = icelatte_storage::journal::MAX_RECORD_BYTES;

macro_rules! key {
    ($path:literal, $kind:expr, $reload:ident, $what:literal) => {
        KeyRef {
            path: $path,
            kind: $kind,
            reload: Reload::$reload,
            what: $what,
        }
    };
    ($path:literal, num $unit:literal, $min:expr, $max:expr, $reload:ident, $what:literal) => {
        key!(
            $path,
            Kind::Number {
                unit: $unit,
                min: $min,
                max: $max
            },
            $reload,
            $what
        )
    };
}

/// Every key, in the order a configuration file is written.
pub const KEYS: [KeyRef; 65] = [
    key!(
        "host.data_dir",
        Kind::Path,
        Restart,
        "The directory of the Host's data: the database registry, one directory per database, the secrets file and the TLS files."
    ),
    key!("network.max_frame_bytes", num "bytes", 1024, 64 * MIB, Restart,
        "Largest frame payload the listener accepts."),
    key!("network.credit_frames", num "frames", 1, 1_048_576, Live,
        "Flow-control window a session is granted, in frames."),
    key!("network.credit_bytes", num "bytes", 4096, GIB, Live,
        "Flow-control window a session is granted, in bytes."),
    key!("network.keepalive_interval_ms", num "ms", 100, 3_600_000, Live,
        "Time a session may stay silent before the Host sends it a keepalive ping."),
    key!("network.keepalive_misses", num "misses", 1, 100, Live,
        "Keepalive pings a session may leave unanswered before it is closed."),
    key!("network.resume_ttl_s", num "s", 1, 86_400, Restart,
        "How long a closed session may be resumed with its token."),
    key!("network.cursor_idle_ttl_s", num "s", 1, 86_400, Restart,
        "How long an idle cursor stays open before the Host closes it."),
    key!("network.session_cap_per_subject", num "sessions", 1, 65_535, Restart,
        "Sessions one subject may hold at once."),
    key!("network.listen_backlog", num "connections", 1, 32_767, Restart,
        "Connections that may wait before the listener accepts them."),
    key!("network.cursor_window_rows", num "rows", 0, 16_777_216, Restart,
        "Largest page a cursor returns, in rows; 0 leaves the page bounded by bytes only."),
    key!("network.cursor_window_bytes", num "bytes", 4096, GIB, Restart,
        "Largest page a cursor returns, in bytes."),
    key!(
        "network.listen_uds",
        Kind::Path,
        Restart,
        "Path of the Unix socket the data plane listens on."
    ),
    key!(
        "network.listen_tcp",
        Kind::Address,
        Restart,
        "TCP address of the data plane; empty means no TCP listener."
    ),
    key!(
        "network.listen_admin",
        Kind::Address,
        Restart,
        "TCP address of the admin plane; empty means no admin listener."
    ),
    key!("network.session_target", num "sessions", 1, 1_048_576, Restart,
        "Sessions this profile is tuned to serve on one Host; above 4096 the Host refuses to start."),
    key!("network.kernel_queue_bound", num "requests", 1, 1_048_576, Restart,
        "Requests of one database that may wait for its kernel thread at once."),
    key!(
        "network.proxy_protocol",
        Kind::Bool,
        Restart,
        "`true` when a load balancer in front of the TCP listener sends a PROXY v2 header with each connection."
    ),
    key!(
        "auth.policy_table_path",
        Kind::Path,
        Restart,
        "The policy table: which listener, database, subject, source address and TLS state admits which authentication method."
    ),
    key!(
        "auth.verifier_path",
        Kind::Path,
        Restart,
        "The secrets file: the password verifiers of the subjects, mode 0600."
    ),
    key!("auth.failure_cooldown_ms", num "ms", 0, 3_600_000, Live,
        "How long a source address is refused after repeated authentication failures."),
    key!("auth.failure_threshold", num "failures", 1, 1000, Restart,
        "Consecutive authentication failures from one source address before its cooldown starts."),
    key!(
        "auth.identity_map_path",
        Kind::Path,
        Restart,
        "The identity map: a Unix-socket peer credential, or a client certificate's name, to the subject it stands for."
    ),
    key!(
        "auth.tls_cert_file",
        Kind::OptionalPath,
        Restart,
        "The listener's certificate chain, PEM; empty means the listener carries no TLS. Named together with `auth.tls_key_file`."
    ),
    key!(
        "auth.tls_key_file",
        Kind::OptionalPath,
        Restart,
        "The key of `auth.tls_cert_file`, PEM; named together with it."
    ),
    key!(
        "auth.tls_ca_file",
        Kind::OptionalPath,
        Restart,
        "The certificate authorities whose client certificates are verified; empty means none are verified. A policy rule under `verify_ca` or `verify_full` requires it."
    ),
    key!("engine.worklist_batch_depth", num "items", 1, 1_048_576, Restart,
        "How many items one propagation step takes off the worklist."),
    key!("engine.timer_wheel_tick_ms", num "ms", 1, 1000, Restart,
        "Granularity of the engine's timer wheel: the interval journal time advances by under a served Host."),
    key!("engine.stall_grace_ms", num "ms", 0, 3_600_000, Restart,
        "How long a blocked node is left alone before the stall detector reports it."),
    key!("engine.propagation_queue_cap", num "items", 1, 16_777_216, Restart,
        "Largest number of items that may wait for derived state to be recomputed."),
    key!("engine.watch_buffer_events", num "events", 16, 16_777_216, Restart,
        "Events kept for watchers that read later; the oldest are dropped first and counted."),
    key!("engine.node_read_preview_cells", num "cells", 1, 1024, Restart,
        "How many cells at the head, and at the tail, of a vector a node read shows."),
    key!("storage.group_commit_window_ms", num "ms", 0, 1000, Restart,
        "Time the journal writer waits to group commits into one sync; 0 syncs every commit."),
    key!(
        "storage.sync_method",
        Kind::OneOf {
            values: &["fdatasync", "fsync", "opendatasync", "opensync"]
        },
        Restart,
        "How the journal is synced."
    ),
    key!("storage.crc_block_bytes", num "bytes", 4096, MIB, Restart,
        "Block size of the checksum tables of a snapshot and of a part; a power of two."),
    key!("storage.part_target_bytes", num "bytes", MIB, 16 * GIB, Restart,
        "Target size of one immutable columnar part."),
    key!("storage.merge_max_parts", num "parts", 2, 10_000, Restart,
        "Parts of one attribute that trigger a merge."),
    key!("storage.merge_staging_bytes", num "bytes", MIB, 256 * GIB, Restart,
        "Staged bytes that force a merge."),
    key!("storage.arena_structure_bytes", num "bytes", MIB, TIB, Restart,
        "Memory budget of the structural arrays."),
    key!("storage.arena_parts_bytes", num "bytes", MIB, TIB, Restart,
        "Memory budget of the columnar parts."),
    key!("storage.arena_sessions_bytes", num "bytes", MIB, TIB, Restart,
        "Memory budget of the sessions."),
    key!("storage.journal_max_segment_bytes", num "bytes", MIB, 64 * GIB, Restart,
        "Size at which the journal starts a new segment."),
    key!("storage.journal_max_record_bytes", num "bytes", 65_536, RECORD, Restart,
        "Largest journal record the kernel admits; never above the format's own limit."),
    key!("storage.checkpoint_journal_bytes", num "bytes", 0, TIB, Restart,
        "Journal bytes appended since the last checkpoint that trigger the next one; 0 means explicit checkpoints only."),
    key!("storage.reader_grace_s", num "s", 0, 86_400, Restart,
        "How long a superseded snapshot or part stays on disk for readers that still hold it."),
    key!("storage.zstd_level", num "level", 1, 19, Restart,
        "Compression level of a part's zstd frame."),
    key!("storage.zstd_min_part_bytes", num "bytes", 0, GIB, Restart,
        "Value-stage bytes above which a part is compressed; 0 compresses every part."),
    key!("resources.worker_threads", num "threads", 1, 1024, Restart,
        "Threads of the kernel's writer pool."),
    key!("resources.admin_threads", num "threads", 1, 1024, Restart,
        "Runtime threads of the admin plane; disjoint from the kernel's pools."),
    key!("resources.sequencer_queue_depth", num "items", 16, 16_777_216, Restart,
        "Depth of the queue in front of a database's sequencer."),
    key!("resources.merge_pool_threads", num "threads", 0, 256, Restart,
        "Threads of the background merge pool; 0 merges inline."),
    key!("resources.memory_budget_shares.structure", num "share", 1, 1_000_000, Restart,
        "The structural arrays' share of the memory budget."),
    key!("resources.memory_budget_shares.parts", num "share", 1, 1_000_000, Restart,
        "The columnar parts' share of the memory budget."),
    key!("resources.memory_budget_shares.sessions", num "share", 1, 1_000_000, Restart,
        "The sessions' share of the memory budget."),
    key!(
        "resources.allocator.backend",
        Kind::OneOf {
            values: &["mimalloc", "system"]
        },
        Restart,
        "The global allocator."
    ),
    key!("resources.allocator.purge_delay_ms", num "ms", 0, 60_000, Restart,
        "How long the allocator keeps freed memory before returning it to the operating system; 0 returns it at once."),
    key!(
        "resources.allocator.allow_thp",
        Kind::OneOf {
            values: &["off", "on", "full"]
        },
        Restart,
        "Transparent huge pages."
    ),
    key!("resources.allocator.huge_pages_gib", num "GiB", 0, 1024, Restart,
        "Gibibytes of 1-GiB huge pages reserved at startup."),
    key!(
        "resources.allocator.eager_commit",
        Kind::Bool,
        Restart,
        "`true` to commit the allocator's arenas eagerly."
    ),
    key!("observability.metrics_interval_ms", num "ms", 100, 3_600_000, Live,
        "Interval of the metrics exposition."),
    key!(
        "observability.log_level",
        Kind::OneOf {
            values: &["trace", "debug", "info", "warn", "error"]
        },
        Live,
        "The level of the Host's log."
    ),
    key!("observability.slow_cursor_trace_ms", num "ms", 0, 3_600_000, Live,
        "A cursor fetch slower than this is traced."),
    key!(
        "observability.log_dest",
        Kind::LogDest,
        Restart,
        "`stderr`, or the file the log is written to."
    ),
    key!(
        "observability.log_format",
        Kind::OneOf {
            values: &["json", "text"]
        },
        Restart,
        "The log's format: JSON Lines, or aligned text."
    ),
    key!(
        "observability.log_rotation",
        Kind::OneOf {
            values: &["hourly", "daily"]
        },
        Restart,
        "When a file destination starts a new file."
    ),
];

/// The keys this version validates and profiles but no component reads
/// (`BACKLOG` ED-36, ED-70, ED-105): a file may set them today and needs no
/// change when the component that reads them lands. A key leaves this list in
/// the change that gives it a reader.
pub const RESERVED: [&str; 25] = [
    "engine.worklist_batch_depth",
    "engine.stall_grace_ms",
    "engine.propagation_queue_cap",
    "storage.group_commit_window_ms",
    "storage.sync_method",
    "storage.crc_block_bytes",
    "storage.part_target_bytes",
    "storage.merge_max_parts",
    "storage.merge_staging_bytes",
    "storage.arena_structure_bytes",
    "storage.arena_parts_bytes",
    "storage.arena_sessions_bytes",
    "resources.worker_threads",
    "resources.sequencer_queue_depth",
    "resources.merge_pool_threads",
    "resources.memory_budget_shares.structure",
    "resources.memory_budget_shares.parts",
    "resources.memory_budget_shares.sessions",
    "resources.allocator.backend",
    "resources.allocator.purge_delay_ms",
    "resources.allocator.allow_thp",
    "resources.allocator.huge_pages_gib",
    "resources.allocator.eager_commit",
    "observability.metrics_interval_ms",
    "observability.slow_cursor_trace_ms",
];

const PROFILE_NAMES: [&str; 4] = ["dev", "laptop", "server", "analytics"];

/// What a profile is for, in a phrase: the first line of its file says the
/// same. Where it differs most is not typed here — the section reads the
/// profile's own values, so a profile that changes is said truthfully.
const PROFILE_FOR: [(&str, &str); 4] = [
    (
        "dev",
        "One laptop and a fast inner loop: a first database, a tutorial, a test",
    ),
    (
        "laptop",
        "A developer's machine that serves a few clients at once",
    ),
    ("server", "A production host behind a pooler"),
    (
        "analytics",
        "Vector-heavy analytics: long series read through wide cursors",
    ),
];

/// The page as it is published: its front matter, the legend, the section on
/// the four profiles, and one row per key with the four shipped profiles'
/// values.
pub fn markdown() -> Result<String, ConfigError> {
    let mut tables = Vec::with_capacity(PROFILE_NAMES.len());
    for name in PROFILE_NAMES {
        let text = profiles::load_profile(name)?.to_toml()?;
        let value: toml::Value = toml::from_str(&text).map_err(|e| ConfigError {
            message: format!("the `{name}` profile does not read as a table: {e}"),
        })?;
        tables.push(value);
    }
    let mut out = String::new();
    let head = "\
---
title: Configuration keys
description: Every key of the host configuration — its values, its range, how a change is applied, the four shipped profiles' values.
slug: reference/config-keys
category: reference
generated: true
---

# Configuration keys

A host configuration file holds **every** key below: nothing is defaulted inside a file, and a missing or an unknown key is refused by name when the file is read. Print a profile as a file to start from (`icelatte config show <profile>`), change what is needed, and check it with `icelatte config validate <file>`.

This page is generated from the configuration's own table of keys; its ranges are the ones `icelatte config validate` enforces.

- **Values** — the unit and the inclusive range of a number, the words an enumeration takes, or the form of a path. A relative path is relative to the directory of the configuration file.
- **Reload** — `live` marks the keys a running listener may take from a reload without a restart: the keepalive, the credit windows, the authentication cooldown, the metrics interval, the log level and the slow-cursor threshold. Every other key is read when the Host starts or a database opens. `icelatte serve` reads its configuration once, at start: after changing any key, restart the Host.
- **Status** — `reserved` marks a key that is validated and that every profile carries, but that no component of this version reads; a file may set it now and needs no change when its reader lands.
";
    out.push_str(head);
    out.push_str(&profiles_section(&tables)?);
    let _ = writeln!(
        out,
        "\n| Key | Values | Reload | Status | {} | What it does |",
        PROFILE_NAMES
            .iter()
            .map(|n| format!(
                "Profile `{n}`{}",
                if *n == DEFAULT_PROFILE {
                    " (default)"
                } else {
                    ""
                }
            ))
            .collect::<Vec<_>>()
            .join(" | ")
    );
    let _ = writeln!(
        out,
        "|---|---|---|---|{}|---|",
        ["---"; PROFILE_NAMES.len()].join("|")
    );
    for key in KEYS {
        let cells: Vec<String> = tables.iter().map(|t| cell(t, &key)).collect();
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} | {} | {} |",
            key.path,
            values(key.kind),
            match key.reload {
                Reload::Live => "live",
                Reload::Restart => "restart",
            },
            if RESERVED.contains(&key.path) {
                "reserved"
            } else {
                "active"
            },
            cells.join(" | "),
            key.what,
        );
    }
    out.push_str("\nThe file of a rotated log destination is `<log_dest>.<date>`.\n");
    Ok(out)
}

/// The section on the four profiles: what a profile is, what each is for and
/// where it differs most, which one `init` writes when none is named, and why
/// a running Host then has none.
fn profiles_section(tables: &[toml::Value]) -> Result<String, ConfigError> {
    let mut rows = String::new();
    for ((name, purpose), table) in PROFILE_FOR.iter().zip(tables) {
        let default = if *name == DEFAULT_PROFILE {
            " (default)"
        } else {
            ""
        };
        let _ = writeln!(
            rows,
            "| `{name}`{default} | {purpose} | {} sessions; {} worker threads; a {} ms timer tick; a `{}` log at `{}` |",
            value(table, "network.session_target")?,
            value(table, "resources.worker_threads")?,
            value(table, "engine.timer_wheel_tick_ms")?,
            value(table, "observability.log_format")?,
            value(table, "observability.log_level")?,
        );
    }
    Ok(format!(
        "\n## The four profiles\n\n\
         A profile is a complete configuration for a layout — every key below has a value in it — and a starting point: `icelatte init` writes it as a file, `config.toml` in the layout's configuration directory, and from then on that file is the configuration. It may be changed; `icelatte config validate <file>` checks it.\n\n\
         | Profile | For | Where it differs most |\n---|---|---|\n{rows}\n\
         Which one an installation gets: `icelatte init` writes `{DEFAULT_PROFILE}` when no `--profile` is named, and the Docker image does the same (`ICELATTE_PROFILE` is `{DEFAULT_PROFILE}` when it is not set). Another one is named at `init` — `icelatte init --profile <profile>`.\n\n\
         Why a running Host then has no profile: a profile is complete, so nothing is defaulted inside the file it became; and `icelatte serve` takes no profile by default — it reads the file, and every key it applies is a value written there. That a configuration has no default profile is said of `serve`, and not of `init`.\n"
    ))
}

/// A profile's value at a dotted key, as the page prints it: a number or a word.
fn value(table: &toml::Value, path: &str) -> Result<String, ConfigError> {
    let mut current = table;
    for part in path.split('.') {
        current = current.get(part).ok_or_else(|| ConfigError {
            message: format!("no `{part}` at `{path}`: a profile is complete"),
        })?;
    }
    Ok(match current {
        toml::Value::String(word) => word.clone(),
        other => other.to_string(),
    })
}

/// The `Values` cell of a key.
fn values(kind: Kind) -> String {
    match kind {
        Kind::Number { unit, min, max } => format!("{min} – {max} {unit}"),
        Kind::Path => "a path; not empty".to_string(),
        Kind::OptionalPath => "a path, or empty".to_string(),
        Kind::Address => "empty, or `ip:port`".to_string(),
        Kind::Bool => "`true` or `false`".to_string(),
        Kind::OneOf { values } => values
            .iter()
            .map(|v| format!("`{v}`"))
            .collect::<Vec<_>>()
            .join(", "),
        Kind::LogDest => "`stderr`, or a path".to_string(),
    }
}

/// A profile's value of a key, as a file writes it.
fn cell(table: &toml::Value, key: &KeyRef) -> String {
    match key.path.split('.').try_fold(table, |at, part| at.get(part)) {
        Some(toml::Value::String(s)) if s.is_empty() => "``\"\"``".to_string(),
        Some(toml::Value::String(s)) => format!("`{s}`"),
        Some(other) => format!("`{other}`"),
        None => String::new(),
    }
}
