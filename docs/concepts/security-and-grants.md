---
title: Security and grants
description: How a connection is authenticated — the policy table and its methods — and what a subject may do: roles, the five scopes and grants over the tree.
slug: concepts/security-and-grants
category: concepts
features: security-and-grants
---

# Security and grants

Two questions are asked of every network connection, in order: *who is this* — authentication, decided by the Host's **policy table** — and *what may they do here* — authorization, decided by **grants** inside each database.

## Subjects

A subject is a name in the key grammar — a lowercase letter, then lowercase letters, digits and underscores, up to 64 characters. Subjects are created out of band, on the Host's files, never over a connection:

```sh
icelatte-cli --dir ./my-host user create alice        # asks for the password twice
printf '%s\n' "$PASSWORD" | icelatte-cli --dir ./my-host user create alice --password-stdin
icelatte-cli --dir ./my-host user list
icelatte-cli --dir ./my-host user passwd alice
icelatte-cli --dir ./my-host --db demo user drop alice
```

The password is never an argument. Each subject's verifier is stored in the secrets file (`auth.verifier_path`), mode 0600, in the form PostgreSQL and libpq exchange; every change is one event of the security audit log, naming the subject and never a verifier. A missing secrets file named by `auth.verifier_path` is refused by both `icelatte serve` and `icelatte-cli user` — only `icelatte init` or `user create --secrets <file>` initializes a new secrets file. A subject that holds a grant cannot be dropped (`HAS_DEPENDENTS`) — revoke first; and because the check opens the database, it cannot run while a Host serves it.

A running Host reloads `secrets.toml` and `identity.toml` dynamically when either file changes on disk (and on an admin `ReloadPolicyTable` call): a subject created, updated, or dropped takes effect for subsequent connections without a restart. A malformed, unreadable, or missing replacement leaves the previous verifiers and identity map in force and records a warning on the security audit channel.

<!-- feature: security-and-grants -->

## The policy table

The policy table decides how a connection may authenticate. It is an ordered list of rules, and **the first rule that matches a connection wins**:

```toml
[[rules]]
listener = "uds"          # uds | tcp | admin | any
database = "any"          # a database key, or any
subject  = "*"            # a subject, or * for every subject
source   = "any"          # an address, or any
tls      = "any"          # any | none | require | verify_ca | verify_full
method   = "scram_sha_256"   # one method, or a list of them
scope    = ["all"]        # the ceiling of what the session may ever hold
```

| Match | Meaning |
|---|---|
| `listener` | Which listener the connection arrived on. |
| `tls` | The least a connection must carry: `none` asks for plaintext, `require` for TLS, `verify_ca` and `verify_full` for a verified client certificate. A connection that carries more than a rule asks satisfies it. |
| `method` | How the connection authenticates — one method, or several, of which the connection may use any. |
| `scope` | The **ceiling**: the most a session of this rule may hold, whatever its grants say. |

`icelatte init` writes a table with one rule per enabled listener. The admin listener admits one method only, `client_cert`, and only by a rule of its own.

## Authentication methods

| Method | How it proves the subject |
|---|---|
| `scram_sha_256` | A password exchange in which the password never crosses the connection. |
| `scram_sha_256_plus` | The same, bound to the TLS connection: an exchange recorded on one connection cannot be replayed on another. Offered automatically by a client under TLS. |
| `client_cert` | An X.509 client certificate, verified against `auth.tls_ca_file`; its name is mapped to a subject by the identity map. |
| `uds_peer` | The kernel credentials of the process at the other end of the Unix socket, mapped to a subject by the identity map — by user id, or by user id and process id. |
| `pooler_token` | The sidecar pooler's own credential on a resumed connection. See [The pooler](../guides/pooler.md). |

Every failure is the same answer — `AUTH_FAILED` — whether the subject does not exist, the password is wrong or the policy does not admit the method: a caller learns nothing from a refusal. Repeated failures from one address start a cooldown (`auth.failure_threshold`, `auth.failure_cooldown_ms`).

A connection to TCP starts in plaintext and upgrades with `STARTTLS`; a client that asked for the upgrade and was not granted it closes rather than authenticate in the clear.

## Scopes

A right is one of five scopes:

| Scope | It allows, on a covered node |
|---|---|
| `read_subtree` | To read: the node and everything below it |
| `write_structure` | To create and delete nodes, to link and unlink |
| `write_attribute` | To write cells |
| `invoke_action` | To fire transitions |
| `administer` | To change the schema and the grants of the database — granted on the database only |

A **role** is a named set of scopes, and a **grant** gives a role to a subject on a target:

```text
role create writer invoke-action write-attribute
```

```sh
icelatte-cli grant  --role writer --subject alice --target graph:pm
icelatte-cli grant  --role writer --subject alice --target node:42
icelatte-cli grant  --role owner  --subject alice --target database
icelatte-cli revoke --role writer --subject alice --target graph:pm
```

A grant is journaled with the schema of its database. Changing schemas and grants needs `administer` itself; the first subject `init` creates holds it on the first database, and every later subject starts with no right at all.

## A grant covers everything below its target

The containment tree is the whole of the model: a grant on a node covers the node and every descendant, a grant on a graph every node of the graph and the right to create roots in it, a grant on the database everything in it.

A session may do something when **two** conditions hold: its policy rule's ceiling contains the scope, *and* a grant covering the node carries it. Everything else is refused by default — there is no explicit deny, and roles simply add up.

What a refusal names:

```text
icelatte-cli: FORBIDDEN: subject `bob` may not `write_attribute`: node 1 — no grant covering node 1 with `write_attribute`
icelatte-cli: FORBIDDEN: subject `bob` may not `administer`: the database — no grant covering the database with `administer`
```

A subject with no grant at all sees nothing — not even the schema. A read is refused by name when it names an uncovered node, graph or scope; a watch delivers only what the subject is allowed to read. Every decision on a command, allowed or refused, is written to the database's journal; so is a refused read — in this version all but one: the refusal of the schema to a subject that holds no grant at all leaves no record. An allowed read leaves none either. The records stay through a checkpoint, and in this version no command of the tool lists them. The [embedded mode](#the-embedded-mode) checks no grant and records no decision. A revoke applies to the next command a session sends.

## The embedded mode

`icelatte-cli` can also work on a data directory directly, without a server. Then there is no authentication and no grant check: the tool does what the operating-system user that runs it may do to the files. `--subject` only names the author recorded with an action. Authentication and grants act on the sessions of `icelatte serve` — keep the data directory away from those who should not change it.

## Next

- [Configuration keys](../reference/config-keys.md) — the `auth.*` keys and the cooldown.
- [Audit logging](../guides/audit-logging.md) — the security events and their export.
- [The admin plane](../reference/admin-grpc.md) — the listener with mandatory mutual TLS.
