---
title: The admin plane
description: The admin listener — a separate gRPC endpoint behind mandatory mutual TLS — its four services, what each call does, and the Prometheus endpoint.
slug: reference/admin-grpc
category: reference
---

# The admin plane

Beside the data plane — where clients connect, write and read — a Host can serve an **admin plane**: one TCP listener that speaks gRPC over HTTP/2, behind mutual TLS, for health checks, metrics, schema dry runs and the storage trigger. It reads and dry-runs; no data-plane write is exposed on it.

## The listener

| Configuration key | Meaning |
|---|---|
| `network.listen_admin` | The listener's `ip:port`; empty — the default of every profile — means no admin listener |
| `resources.admin_threads` | Runtime threads of the admin plane, disjoint from the kernel's pools |
| `auth.tls_cert_file`, `auth.tls_key_file`, `auth.tls_ca_file` | The TLS material — the data plane's own files, all three required |

Its TLS is TLS at origin: no plaintext is spoken, and a **client certificate is mandatory**, verified against `auth.tls_ca_file`. A missing file is an error naming its key, and the Host does not start.

## Who may call

Only a subject admitted by a **rule on listener `admin`** reaches the plane. Such a rule names `database = "any"` — a connection there is not yet about a database — and one method, `client_cert`; the certificate's name is mapped to a subject by the identity map, and the rule's `scope` bound travels with the connection. A rule on listener `any` never reaches the admin plane.

```toml
[[rules]]
listener = "admin"
database = "any"
subject  = "*"
source   = "any"
tls      = "verify_full"
method   = "client_cert"
scope    = ["all"]
```

A call names the database it is about by the key a client would use. The two control calls need the `administer` right — in the admin rule's bound *and* in the database's grants; a dry run needs the catalog's grant of `administer` too.

A data-plane client that connects to the admin listener, or an HTTP/2 request on a data-plane listener, is refused `WRONG_PLANE`.

## Services

| Service | Call | Does |
|---|---|---|
| `Health` | `Liveness` | An answer is the proof: the admin plane's own threads run |
| | `Readiness(DatabaseRequest)` | Whether the database is served and its kernel thread answers; `ready`, and `reason` when not |
| | `Status(DatabaseRequest)` | The database's standing: its last log sequence number and its compaction state |
| `Metrics` | `Scrape(DatabaseRequest)` | The Prometheus exposition of the database, as text |
| `SchemaAdmin` | `PlanSchemaTxn(PlanSchemaTxnRequest)` | The dry run of a schema transaction — one verdict per operation, with the rule and the live reference's path where a removal is refused; the schema epoch is unchanged |
| | `ReloadPolicyTable` | Re-reads `auth.policy_table_path` together with any configured `auth.verifier_path` and `auth.identity_map_path`; a file that does not load leaves the running auth configuration in force, and loaded changes apply to new connections only |
| | `ListSubjects` | The subjects the Host can authenticate — listed, never changed here |
| `Storage` | `TriggerCompaction(DatabaseRequest)` | The explicit checkpoint; answered with what it left — generation, snapshot, parts and the last log sequence number it folded in |

`PlanSchemaTxnRequest` carries the schema operations in the encoding the data plane's `SCHEMA_TXN` frame uses, so a client that can commit a schema transaction over the data plane can dry-run the same bytes here.

## Metrics

`GET /metrics` on the listener's own address serves the same exposition a scraper expects — every served database, each sample labelled `database="<key>"` — under the same mutual TLS. Every metric, its type and labels is in [Metrics](metrics.md).

## Compaction state

`Health.Status` reports what a recovery would replay: the last checkpoint's generation, snapshot and part counts, the journal bytes and log sequence numbers appended since it, and how many automatic checkpoints ran, and failed to run, since the Host opened the database. A checkpoint is triggered by `TriggerCompaction` or by `storage.checkpoint_journal_bytes`; see [Storage and durability](../concepts/storage-and-durability.md).

## The schema of the service

The protocol is defined by one file in the repository, `crates/icelatte-admin/proto/admin.proto`, package `icelatte.admin.v1`; a client of any language generates its stubs from it.
