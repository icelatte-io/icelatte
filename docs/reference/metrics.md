---
title: Metrics
description: Every metric the admin plane exposes — its type, its labels and what it measures.
slug: reference/metrics
category: reference
generated: true
---

# Metrics

The admin plane exposes every database's metrics in the Prometheus text format: `Metrics.Scrape` over gRPC returns the text for the database a call names, and `GET /metrics` on the admin listener's own address serves the same text for every served database, each sample labelled `database="<key>"`. Both sit behind the admin listener's mutual TLS.

Every attempted operation ends in exactly one of three counts — committed, refused or rolled back — so the three add up to what was attempted. Counters grow since the Host opened the database; gauges read the kernel's state when the text was written.

This page is generated from the exposition itself.

| Metric | Type | Labels | What it measures |
|---|---|---|---|
| `icelatte_ops_committed` | counter | `op`: `create_node`, `delete_node`, `link`, `unlink`, `attr_set`, `cells_append`, `row_append`, `action`, `rename_node`, `move_node`, `set_alias`, `schema_txn`, `grant`, `revoke`, `advance_time`, `txn_begin`, `txn_commit`, `txn_rollback` | Operations committed to the journal, by kind. |
| `icelatte_ops_refused` | counter | `op`: `create_node`, `delete_node`, `link`, `unlink`, `attr_set`, `cells_append`, `row_append`, `action`, `rename_node`, `move_node`, `set_alias`, `schema_txn`, `grant`, `revoke`, `advance_time`, `txn_begin`, `txn_commit`, `txn_rollback` | Operations refused, by kind. |
| `icelatte_ops_rolled_back` | counter | `op`: `create_node`, `delete_node`, `link`, `unlink`, `attr_set`, `cells_append`, `row_append`, `action`, `rename_node`, `move_node`, `set_alias`, `schema_txn`, `grant`, `revoke`, `advance_time`, `txn_begin`, `txn_commit`, `txn_rollback` | Operations rolled back with their explicit txn, by kind. |
| `icelatte_reads_served` | counter | `read`: `snapshot`, `node_read`, `cursor_open`, `cursor_fetch`, `cursor_close`, `blockers`, `history`, `schema_read`, `alias_of` | Reads answered, by kind. |
| `icelatte_reads_refused` | counter | `read`: `snapshot`, `node_read`, `cursor_open`, `cursor_fetch`, `cursor_close`, `blockers`, `history`, `schema_read`, `alias_of` | Reads refused, by kind. |
| `icelatte_units_committed_total` | counter | — | Journal units committed since open. |
| `icelatte_records_committed_total` | counter | — | Records in the committed units since open. |
| `icelatte_journal_bytes_appended_total` | counter | — | Journal bytes appended since open. |
| `icelatte_lsn_last` | gauge | — | The last committed unit's LSN. |
| `icelatte_lsn_rate_per_second` | gauge | — | Committed LSNs a second, from the first unit's landing to the last's. |
| `icelatte_worklist_depth_max` | gauge | — | The deepest the propagation worklist was when a unit's quiesce began. |
| `icelatte_worklist_depth_last` | gauge | — | The worklist's depth when the last unit's quiesce began. |
| `icelatte_propagation_steps_total` | counter | — | Propagation steps taken in all quiesces. |
| `icelatte_lock_acquisitions_total` | counter | — | Subtree lock keys acquired. |
| `icelatte_lock_contentions_total` | counter | — | Acquires that found a key held and waited. |
| `icelatte_lock_max_held_keys` | gauge | — | The most lock keys held at once. |
| `icelatte_parts` | gauge | — | Parts on disk. |
| `icelatte_staging_cells` | gauge | — | Cells staged since the last checkpoint. |
| `icelatte_cursors_open` | gauge | — | Cursors open. |
| `icelatte_watch_buffer_events` | gauge | — | Events held in the watch buffer. |
| `icelatte_watch_events_dropped_total` | counter | — | Events dropped from the watch buffer since open. |
| `icelatte_journal_bytes_since_checkpoint` | gauge | — | Journal bytes appended since the last checkpoint. |
| `icelatte_checkpoints_total` | counter | `result`: `auto`, `failed` | Checkpoints since open, by how they ended. |
| `icelatte_reader_seeks_total` | counter | — | Seeks readers made into parts. |
| `icelatte_reader_resumes_total` | counter | — | Reads resumed from an interrupted fetch. |
| `icelatte_poisoned` | gauge | — | Units the journal took and the state could not apply. |
