---
title: Storage and durability
description: The journal as the only authority, checkpoints and the columnar parts they write, a restart, time travel and its bound, replay identity, a backup.
slug: concepts/storage-and-durability
category: concepts
---

# Storage and durability

Everything IcelatteDB knows about a database is rebuilt from one sequence of records: the **journal**. Every committed command appends to it; nothing else is the authority. Snapshots, parts and indices are derived — written to make opening and reading fast, checked against the journal, and rebuilt whenever they are missing or damaged.

That single rule is what makes the database verifiable: two copies fed the same journal end in the same state, byte for byte.

## The journal

- Each committed unit — a command, a transaction, a timer's firing, a schema change — is a framed sequence of records in a segment file under `journal/`, protected by checksums.
- The journal is append-only, and every commit is **synced** before it is answered.
- At open, an unfinished record at the tail of the last segment — the trace of a crash mid-write — is dropped. A damaged record *inside* committed data is never skipped: the database refuses to start rather than guess.

## Checkpoints

A checkpoint folds what the journal holds into the derived files: a snapshot of the structure, columnar parts for the attributes, and a new generation of the `MANIFEST` that names them.

A checkpoint is taken **explicitly** — `icelatte-cli checkpoint` — or **when the journal has grown by `storage.checkpoint_journal_bytes` since the last one**. It is never taken on a timer: the same workload checkpoints at the same points, whatever the machine's speed. The size at which the journal starts a new segment is its own key, `storage.journal_max_segment_bytes`.

The journal is not shortened by a checkpoint: every segment stays, and the whole history remains readable.

![The path from the journal through a checkpoint to the columnar parts](../assets/journal-checkpoint-parts.svg)

## Parts

Attribute cells are stored in immutable **columnar parts**, one per graph and attribute, sorted by node and key and compressed with a codec chain chosen for the attribute's type. Cells written since the last checkpoint wait in a staging tail; a read sees parts and staging tail as one. At a checkpoint the tail is merged into the attribute's part. A part is never edited in place.

A damaged part is rebuilt from the journal when the database opens; the rebuild is logged and every read stays correct.

## At a restart

Opening a database reads the last snapshot, then replays the journal from the checkpoint that wrote it. The result is checked against what the journal says: the state that comes out is a function of the records that went in.

Timers survive a restart. A checkpoint writes the database's machine facts beside the snapshot — journal time, every armed guard and its arming moment, the timer wheel's entries — so a deadline armed before a restart fires after it at the moment it would have fired without it.

There is **one writer per database**. A database is opened by one process at a time — a running Host, or a command working on the directory — and a second open is refused by name, naming the process that holds it.

## Time travel and its bound

A read sees the database as of one moment: the last commit it looked at. `snapshot --at-epoch <lsn>` reads an earlier moment.

**The oldest readable epoch is the last checkpoint's.** A checkpoint is a fold of everything before it into files that hold the present, not the past; an epoch older than it is refused, and the message names the oldest readable one. Without a checkpoint, every epoch of the journal is readable. A workload that needs a long reach into the past takes its checkpoints deliberately.

## Replay identity

`icelatte-cli verify` is the check the whole design rests on: two fresh copies of the database are opened from its files, each replays the journal, and both must produce the same digest of state. A database that passes it is one whose stored files and its journal agree.

## A backup

A backup is a consistent copy of the files, not a logical dump:

```sh
icelatte-cli --dir ./my-host database export demo --to ./backup
icelatte-cli --dir ./restore --profile dev database import demo --from ./backup
```

`export` takes one checkpoint, then copies the database's live file set — the manifest, the snapshot, every part and every journal segment — beside a list of those files with their lengths and checksums. `import` verifies the list whole, copies, opens the copy and finds it to be what the list says, registers the database — and then verifies the restored database the way `verify` does. A restore never replaces an existing database.

[Backup and restore](../guides/backup-and-restore.md) takes both commands further, with the rebuild from a snapshot that recovers a database whose journal is damaged.
