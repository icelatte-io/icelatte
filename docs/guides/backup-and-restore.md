---
title: Backup and restore
description: A consistent backup with database export, a verified restore with database import, the replay-identity check of verify, and the rebuild from a snapshot that recovers a database whose journal is damaged.
slug: guides/backup-and-restore
category: guides
---

# Backup and restore

An IcelatteDB backup is a consistent copy of a database's files, not a logical dump. It is taken with `database export`, restored with `database import`, and it carries the whole history: nothing is left out of it in this version. Both commands work on the Host's files, in the embedded mode.

## Export: take a backup

```sh
icelatte-cli --dir ./my-host database export demo --to ./backup
```

```text
key          demo
database_id  1
generation   2
snapshot_id  2
created_lsn  420
files        7
bytes        18939
list_crc     30f27e43
path         /home/alex/backup
```

`export` first takes one checkpoint — so everything committed is in the snapshot and the parts — and then copies the database's live file set into the destination: the `MANIFEST`, the snapshot it names and its sidecar, every part it lists, and every journal segment. Beside them it writes `EXPORT`, the list of those files with their lengths and checksums. The answer names what the checkpoint folded in (`created_lsn`).

Two rules protect a backup from being mistaken:

- **The database is the export's one writer.** The export is refused while a Host or another command holds the database: stop the Host first, or export a database it does not serve.
- **An export never overwrites.** A destination that holds anything is refused before the checkpoint is taken.

`--to` names a directory that does not exist or is empty. `bytes` is the size of what was copied.

## Verify: the check a database is whole

```sh
icelatte-cli --dir ./my-host --db demo verify
```

```text
key       demo
last_lsn  420
state     4a5dcd8d9aedcaad
copies    2
verified  true
```

`verify` opens two fresh copies of the database, replays each, and requires the same digest of state from both — the replay identity the storage design rests on. It works under the system's temporary directory, never on the live files as a writer. `state` is a tag that is the same for any two databases that hold the same state: compare it between a source and its restore. A verification that fails exits 1.

## Import: restore

```sh
icelatte-cli --dir ./restore --profile dev database import demo --from ./backup
```

The restore does not trust the backup: `import` verifies the export whole — `EXPORT`, every file's length and checksum, and nothing the list does not name — copies it under the database's key, opens it once and finds it to be what `EXPORT` says, and **only then registers it**: a registered database always opens. The command then verifies the restored database the way `verify` does and answers with the state tag, the last committed log sequence number and `verified: true`.

What is restored keeps the export's **own database id** — it is the database that id was issued to — and a following `database create` takes the next id.

Refused by name, with nothing copied or registered:

- an export that does not verify — the file and what differs are named;
- a key registered with another database's id, or an id another key holds;
- a key whose directory is already there. **A restore never replaces a database**, not even by its own backup: remove or rename the directory first, and keep it — it may be the only copy of what was lost.

A database lost after its registration restores under its own key with its own id.

## What an export does not contain

`LOCK`, `MANIFEST.prev`, a superseded snapshot or part, and the journal's quarantine directory stay behind. A directory without a whole `EXPORT` is not an export, whatever else it holds.

## When the journal is damaged

A database whose journal holds a damaged record inside committed data refuses to start: the journal is the authority, and corruption in it is never repaired in silence. The operator's override is a rebuild from the last good snapshot:

```sh
icelatte-cli --dir ./my-host database rebuild-from-snapshot demo --yes
```

It recovers the last good snapshot and its parts, moves the journal segments from that checkpoint's rotation on — intact — to `journal/quarantine/`, and reports the log sequence numbers that were lost: every transaction committed after that snapshot. Nothing is deleted. Without `--yes` it refuses; it also refuses when the snapshot's own parts are damaged, or when the damage lies before the snapshot — then the export of a backup is the way back.

## A routine

1. Export every database before an upgrade, and on whatever schedule the data deserves; keep the exports elsewhere than the data directory.
2. `verify` an export after a restore, and compare the `state` tag with the source's.
3. Read the `BREAKING` lines of the release notes before opening an older database with a newer version: in the alpha stage a database written by one version may not open in the next.

## Next

- [Storage and durability](../concepts/storage-and-durability.md) — what a checkpoint is and why the journal is the authority.
- [Command line](../reference/cli.md) — the four verbs' flags.
