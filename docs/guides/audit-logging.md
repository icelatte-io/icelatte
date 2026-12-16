---
title: Audit logging
description: Where a Host writes its log, the security channel and its events, and how the security events of a log become one export that can be verified.
slug: guides/audit-logging
category: guides
features: audit-logging
---

# Audit logging

A Host writes one structured log. Most of it is operational — a database opened, a checkpoint taken, a part rebuilt — and one channel of it is the **security** audit: every authentication, every subject created, changed or dropped. The security channel can be exported into a single file whose integrity anyone can check afterwards.

## The log

Three keys of the configuration say where the log goes and how it looks:

| Key | Values |
|---|---|
| `observability.log_dest` | `stderr`, or the path of a file |
| `observability.log_format` | `json` — one JSON object per line — or `text` |
| `observability.log_rotation` | With a file: `hourly` or `daily`; a rotated file is `<log_dest>.<date>` |

A file destination in the JSON format is what the audit export reads:

```toml
[observability]
log_dest = "/var/log/icelatte/server.log"
log_format = "json"
log_rotation = "daily"
```

`examples/audit-log.toml`, in the repository and in a release package, is a complete configuration with exactly these three lines changed from the `dev` profile. The Host flushes its log before it ends, and `icelatte-cli` flushes its own after every command: the last lines of a one-shot command reach the file.

## The security channel

| Event | When |
|---|---|
| `security.auth_succeeded` | A connection authenticated |
| `security.auth_failed` | A connection did not |
| `security.cooldown_active` · `security.auth_refused_cooldown` | A source address is in cooldown after repeated failures, and is refused without an exchange |
| `security.tls_handshake_failed` | A `STARTTLS` handshake failed |
| `security.client_certificate_unreadable` | A presented client certificate could not be read for a name |
| `security.subject_created` · `security.subject_password_changed` · `security.subject_dropped` | A subject was made, changed or removed — naming the subject and the file, never a verifier |
| `security.resume_refused` | A session was to be resumed by another subject, or from another listener, than the one that opened it |
| `security.cancel_secret_mismatch` | A cancellation did not prove itself with the session's secret |

An event carries a timestamp, a level, its name and its fields. Nothing secret is ever written: no password, no verifier, no session secret.

<!-- feature: audit-logging -->

## Export and verify

`audit export` reads one or more JSON log files and writes the security channel's events as one JSON Lines file:

```sh
icelatte-cli audit export --log server.log.2026-12-12 --log server.log.2026-12-13 --to audit.jsonl
icelatte-cli audit verify audit.jsonl
```

```sh
icelatte-cli audit export --log server.log.2026-12-13 --to audit.jsonl
```

```text
records  15
digest   sha256:44937d855f1ee881d6cde3e1b3fc2409c419cc9b1306b90b5db9b0eba86b5e0e
first    2026-12-13T13:47:48.082117296Z
last     2026-12-13T13:47:49.355479867Z
logs     1
lines    22
skipped  7
path     /home/alex/audit.jsonl
```

```sh
icelatte-cli audit verify audit.jsonl
```

```text
records   15
digest    sha256:44937d855f1ee881d6cde3e1b3fc2409c419cc9b1306b90b5db9b0eba86b5e0e
first     2026-12-13T13:47:48.082117296Z
last     2026-12-13T13:47:49.355479867Z
path      /home/alex/audit.jsonl
verified  true
```

`--log` is repeatable; for a rotated log the files go oldest first. `lines` counts every line the files held and `skipped` those of other channels, which are passed over and counted — nothing is dropped without being counted.

Neither command needs a Host, a database or a configuration: an export is a file made from files, and making one is not itself an audit event.

## The export's form

- The first line is the header: the channel, the digest, the first and the last timestamp, the number of records and the format version.
- Then one line per event: the log line's `timestamp`, `level`, `event` and the event's fields, keys sorted, no whitespace.
- `digest` is `sha256:<hex>` over the record lines in order.

`audit verify` reads an export back and checks the record count, the digest, the form of every line and the bounds. It answers `verified: true`, or exits 1 naming what failed.

## What is refused

- **An export never overwrites.** `--to` must not exist.
- **A line that is not a JSON object refuses the whole export**, by file and line; nothing is skipped as unreadable.
- **The no-secrets law is structural.** An event with a field whose name marks it as a secret refuses the export and the verification alike, by event and by field: it is never carried and never silently dropped.

## Next

- [Configuration keys](../reference/config-keys.md) — the `observability.*` keys.
- [Security and grants](../concepts/security-and-grants.md) — what the events record.
