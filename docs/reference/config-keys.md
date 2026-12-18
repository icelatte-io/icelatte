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

## The four profiles

A profile is a complete configuration for a layout — every key below has a value in it — and a starting point: `icelatte init` writes it as a file, `config.toml` in the layout's configuration directory, and from then on that file is the configuration. It may be changed; `icelatte config validate <file>` checks it.

| Profile | For | Where it differs most |
---|---|---|
| `dev` (default) | One laptop and a fast inner loop: a first database, a tutorial, a test | 64 sessions; 2 worker threads; a 10 ms timer tick; a `text` log at `info` |
| `laptop` | A developer's machine that serves a few clients at once | 256 sessions; 8 worker threads; a 5 ms timer tick; a `json` log at `info` |
| `server` | A production host behind a pooler | 2048 sessions; 32 worker threads; a 1 ms timer tick; a `json` log at `warn` |
| `analytics` | Vector-heavy analytics: long series read through wide cursors | 512 sessions; 64 worker threads; a 1 ms timer tick; a `json` log at `warn` |

Which one an installation gets: `icelatte init` writes `dev` when no `--profile` is named, and the Docker image does the same (`ICELATTE_PROFILE` is `dev` when it is not set). Another one is named at `init` — `icelatte init --profile <profile>`.

Why a running Host then has no profile: a profile is complete, so nothing is defaulted inside the file it became; and `icelatte serve` takes no profile by default — it reads the file, and every key it applies is a value written there. That a configuration has no default profile is said of `serve`, and not of `init`.

| Key | Values | Reload | Status | Profile `dev` (default) | Profile `laptop` | Profile `server` | Profile `analytics` | What it does |
|---|---|---|---|---|---|---|---|---|
| `host.data_dir` | a path; not empty | restart | active | `/var/lib/icelatte` | `/var/lib/icelatte` | `/var/lib/icelatte` | `/var/lib/icelatte` | The directory of the Host's data: the database registry, one directory per database, the secrets file and the TLS files. |
| `network.max_frame_bytes` | 1024 – 67108864 bytes | restart | active | `1048576` | `8388608` | `16777216` | `16777216` | Largest frame payload the listener accepts. |
| `network.credit_frames` | 1 – 1048576 frames | live | active | `16` | `64` | `64` | `128` | Flow-control window a session is granted, in frames. |
| `network.credit_bytes` | 4096 – 1073741824 bytes | live | active | `4194304` | `16777216` | `67108864` | `268435456` | Flow-control window a session is granted, in bytes. |
| `network.keepalive_interval_ms` | 100 – 3600000 ms | live | active | `10000` | `30000` | `30000` | `30000` | Time a session may stay silent before the Host sends it a keepalive ping. |
| `network.keepalive_misses` | 1 – 100 misses | live | active | `3` | `3` | `3` | `3` | Keepalive pings a session may leave unanswered before it is closed. |
| `network.resume_ttl_s` | 1 – 86400 s | restart | active | `60` | `300` | `300` | `300` | How long a closed session may be resumed with its token. |
| `network.cursor_idle_ttl_s` | 1 – 86400 s | restart | active | `30` | `60` | `60` | `600` | How long an idle cursor stays open before the Host closes it. |
| `network.session_cap_per_subject` | 1 – 65535 sessions | restart | active | `8` | `32` | `256` | `128` | Sessions one subject may hold at once. |
| `network.listen_backlog` | 1 – 32767 connections | restart | active | `64` | `256` | `4096` | `4096` | Connections that may wait before the listener accepts them. |
| `network.cursor_window_rows` | 0 – 16777216 rows | restart | active | `65536` | `262144` | `1048576` | `4194304` | Largest page a cursor returns, in rows; 0 leaves the page bounded by bytes only. |
| `network.cursor_window_bytes` | 4096 – 1073741824 bytes | restart | active | `8388608` | `8388608` | `8388608` | `67108864` | Largest page a cursor returns, in bytes. |
| `network.listen_uds` | a path; not empty | restart | active | `/run/icelatte/icelatte.sock` | `/run/icelatte/icelatte.sock` | `/run/icelatte/icelatte.sock` | `/run/icelatte/icelatte.sock` | Path of the Unix socket the data plane listens on. |
| `network.listen_tcp` | empty, or `ip:port` | restart | active | ``""`` | ``""`` | ``""`` | ``""`` | TCP address of the data plane; empty means no TCP listener. |
| `network.listen_admin` | empty, or `ip:port` | restart | active | ``""`` | ``""`` | ``""`` | ``""`` | TCP address of the admin plane; empty means no admin listener. |
| `network.session_target` | 1 – 1048576 sessions | restart | active | `64` | `256` | `2048` | `512` | Sessions this profile is tuned to serve on one Host; above 4096 the Host refuses to start. |
| `network.kernel_queue_bound` | 1 – 1048576 requests | restart | active | `64` | `128` | `1024` | `512` | Requests of one database that may wait for its kernel thread at once. |
| `network.proxy_protocol` | `true` or `false` | restart | active | `false` | `false` | `false` | `false` | `true` when a load balancer in front of the TCP listener sends a PROXY v2 header with each connection. |
| `auth.policy_table_path` | a path; not empty | restart | active | `/etc/icelatte/policies.toml` | `/etc/icelatte/policies.toml` | `/etc/icelatte/policies.toml` | `/etc/icelatte/policies.toml` | The policy table: which listener, database, subject, source address and TLS state admits which authentication method. |
| `auth.verifier_path` | a path; not empty | restart | active | `/var/lib/icelatte/secrets.toml` | `/var/lib/icelatte/secrets.toml` | `/var/lib/icelatte/secrets.toml` | `/var/lib/icelatte/secrets.toml` | The secrets file: the password verifiers of the subjects, mode 0600. |
| `auth.failure_cooldown_ms` | 0 – 3600000 ms | live | active | `5000` | `10000` | `10000` | `10000` | How long a source address is refused after repeated authentication failures. |
| `auth.failure_threshold` | 1 – 1000 failures | restart | active | `5` | `5` | `5` | `5` | Consecutive authentication failures from one source address before its cooldown starts. |
| `auth.identity_map_path` | a path; not empty | restart | active | `/etc/icelatte/identity.toml` | `/etc/icelatte/identity.toml` | `/etc/icelatte/identity.toml` | `/etc/icelatte/identity.toml` | The identity map: a Unix-socket peer credential, or a client certificate's name, to the subject it stands for. |
| `auth.tls_cert_file` | a path, or empty | restart | active | ``""`` | ``""`` | ``""`` | ``""`` | The listener's certificate chain, PEM; empty means the listener carries no TLS. Named together with `auth.tls_key_file`. |
| `auth.tls_key_file` | a path, or empty | restart | active | ``""`` | ``""`` | ``""`` | ``""`` | The key of `auth.tls_cert_file`, PEM; named together with it. |
| `auth.tls_ca_file` | a path, or empty | restart | active | ``""`` | ``""`` | ``""`` | ``""`` | The certificate authorities whose client certificates are verified; empty means none are verified. A policy rule under `verify_ca` or `verify_full` requires it. |
| `engine.worklist_batch_depth` | 1 – 1048576 items | restart | reserved | `256` | `1024` | `4096` | `4096` | How many items one propagation step takes off the worklist. |
| `engine.timer_wheel_tick_ms` | 1 – 1000 ms | restart | active | `10` | `5` | `1` | `1` | Granularity of the engine's timer wheel: the interval journal time advances by under a served Host. |
| `engine.stall_grace_ms` | 0 – 3600000 ms | restart | reserved | `1000` | `1000` | `500` | `500` | How long a blocked node is left alone before the stall detector reports it. |
| `engine.propagation_queue_cap` | 1 – 16777216 items | restart | reserved | `4096` | `16384` | `65536` | `65536` | Largest number of items that may wait for derived state to be recomputed. |
| `engine.watch_buffer_events` | 16 – 16777216 events | restart | active | `4096` | `16384` | `262144` | `262144` | Events kept for watchers that read later; the oldest are dropped first and counted. |
| `engine.node_read_preview_cells` | 1 – 1024 cells | restart | active | `16` | `16` | `16` | `16` | How many cells at the head, and at the tail, of a vector a node read shows. |
| `storage.group_commit_window_ms` | 0 – 1000 ms | restart | reserved | `5` | `2` | `1` | `1` | Time the journal writer waits to group commits into one sync; 0 syncs every commit. |
| `storage.sync_method` | `fdatasync`, `fsync`, `opendatasync`, `opensync` | restart | reserved | `fdatasync` | `fdatasync` | `fdatasync` | `fdatasync` | How the journal is synced. |
| `storage.crc_block_bytes` | 4096 – 1048576 bytes | restart | reserved | `65536` | `65536` | `65536` | `65536` | Block size of the checksum tables of a snapshot and of a part; a power of two. |
| `storage.part_target_bytes` | 1048576 – 17179869184 bytes | restart | reserved | `16777216` | `134217728` | `2147483648` | `4294967296` | Target size of one immutable columnar part. |
| `storage.merge_max_parts` | 2 – 10000 parts | restart | reserved | `8` | `12` | `16` | `32` | Parts of one attribute that trigger a merge. |
| `storage.merge_staging_bytes` | 1048576 – 274877906944 bytes | restart | reserved | `134217728` | `1073741824` | `34359738368` | `68719476736` | Staged bytes that force a merge. |
| `storage.arena_structure_bytes` | 1048576 – 1099511627776 bytes | restart | reserved | `33554432` | `134217728` | `1073741824` | `2147483648` | Memory budget of the structural arrays. |
| `storage.arena_parts_bytes` | 1048576 – 1099511627776 bytes | restart | reserved | `134217728` | `1073741824` | `17179869184` | `68719476736` | Memory budget of the columnar parts. |
| `storage.arena_sessions_bytes` | 1048576 – 1099511627776 bytes | restart | reserved | `8388608` | `33554432` | `268435456` | `536870912` | Memory budget of the sessions. |
| `storage.journal_max_segment_bytes` | 1048576 – 68719476736 bytes | restart | active | `16777216` | `67108864` | `268435456` | `268435456` | Size at which the journal starts a new segment. |
| `storage.journal_max_record_bytes` | 65536 – 67108864 bytes | restart | active | `67108864` | `67108864` | `67108864` | `67108864` | Largest journal record the kernel admits; never above the format's own limit. |
| `storage.checkpoint_journal_bytes` | 0 – 1099511627776 bytes | restart | active | `67108864` | `268435456` | `1073741824` | `4294967296` | Journal bytes appended since the last checkpoint that trigger the next one; 0 means explicit checkpoints only. |
| `storage.reader_grace_s` | 0 – 86400 s | restart | active | `0` | `30` | `60` | `60` | How long a superseded snapshot or part stays on disk for readers that still hold it. |
| `storage.zstd_level` | 1 – 19 level | restart | active | `3` | `3` | `3` | `3` | Compression level of a part's zstd frame. |
| `storage.zstd_min_part_bytes` | 0 – 1073741824 bytes | restart | active | `4096` | `4096` | `4096` | `4096` | Value-stage bytes above which a part is compressed; 0 compresses every part. |
| `resources.worker_threads` | 1 – 1024 threads | restart | reserved | `2` | `8` | `32` | `64` | Threads of the kernel's writer pool. |
| `resources.admin_threads` | 1 – 1024 threads | restart | active | `1` | `2` | `4` | `2` | Runtime threads of the admin plane; disjoint from the kernel's pools. |
| `resources.sequencer_queue_depth` | 16 – 16777216 items | restart | reserved | `128` | `4096` | `65536` | `65536` | Depth of the queue in front of a database's sequencer. |
| `resources.merge_pool_threads` | 0 – 256 threads | restart | reserved | `1` | `2` | `4` | `8` | Threads of the background merge pool; 0 merges inline. |
| `resources.memory_budget_shares.structure` | 1 – 1000000 share | restart | reserved | `1` | `1` | `1` | `1` | The structural arrays' share of the memory budget. |
| `resources.memory_budget_shares.parts` | 1 – 1000000 share | restart | reserved | `4` | `8` | `16` | `32` | The columnar parts' share of the memory budget. |
| `resources.memory_budget_shares.sessions` | 1 – 1000000 share | restart | reserved | `1` | `1` | `1` | `1` | The sessions' share of the memory budget. |
| `resources.allocator.backend` | `mimalloc`, `system` | restart | reserved | `mimalloc` | `mimalloc` | `mimalloc` | `mimalloc` | The global allocator. |
| `resources.allocator.purge_delay_ms` | 0 – 60000 ms | restart | reserved | `1000` | `1000` | `1000` | `5000` | How long the allocator keeps freed memory before returning it to the operating system; 0 returns it at once. |
| `resources.allocator.allow_thp` | `off`, `on`, `full` | restart | reserved | `off` | `off` | `on` | `full` | Transparent huge pages. |
| `resources.allocator.huge_pages_gib` | 0 – 1024 GiB | restart | reserved | `0` | `0` | `0` | `8` | Gibibytes of 1-GiB huge pages reserved at startup. |
| `resources.allocator.eager_commit` | `true` or `false` | restart | reserved | `false` | `false` | `true` | `true` | `true` to commit the allocator's arenas eagerly. |
| `observability.metrics_interval_ms` | 100 – 3600000 ms | live | reserved | `1000` | `1000` | `1000` | `1000` | Interval of the metrics exposition. |
| `observability.log_level` | `trace`, `debug`, `info`, `warn`, `error` | live | active | `info` | `info` | `warn` | `warn` | The level of the Host's log. |
| `observability.slow_cursor_trace_ms` | 0 – 3600000 ms | live | reserved | `100` | `250` | `500` | `1000` | A cursor fetch slower than this is traced. |
| `observability.log_dest` | `stderr`, or a path | restart | active | `stderr` | `stderr` | `stderr` | `stderr` | `stderr`, or the file the log is written to. |
| `observability.log_format` | `json`, `text` | restart | active | `text` | `json` | `json` | `json` | The log's format: JSON Lines, or aligned text. |
| `observability.log_rotation` | `hourly`, `daily` | restart | active | `daily` | `daily` | `daily` | `daily` | When a file destination starts a new file. |

The file of a rotated log destination is `<log_dest>.<date>`.
