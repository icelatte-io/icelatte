---
title: Error codes
description: Every code a refusal carries — its number on the wire, its name on the command line, and what it means.
slug: reference/error-codes
category: reference
generated: true
---

# Error codes

A refused command answers with one code. On the command line it prints as `NAME: detail (hint: …)` on standard error and the exit status is 1; over the network the reply carries the code's number. A code names one kind of failure; the detail and the hint say what was refused and, where alternatives exist, what would be accepted.

This page is generated from the kernel's own registry of codes.

| Code | Name | Meaning |
|---|---|---|
| `0x0301` | `AUTH_FAILED` | Authentication did not succeed — the same answer for an unknown subject, a wrong password and a method the policy does not admit. |
| `0x0302` | `FORBIDDEN` | The subject holds no grant for what the command needs, or a state lock refuses the write. |
| `0x0303` | `NOT_FOUND` | Nothing by that name: a node, an edge, a graph, an attribute, a database, a cursor or a watch — or an epoch older than the oldest readable one. |
| `0x0304` | `ALREADY_EXISTS` | A key, or a directory, that would be created is already taken — or a value declared unique, which another node already holds in the same scope. |
| `0x0305` | `INVALID_KEY` | A name or a value outside its grammar: a key, an epoch ahead of the current one, malformed cursor parameters. |
| `0x0306` | `SCHEMA` | A schema operation, or a schema file, that does not hold: an unresolved reference, a type mismatch, a malformed rule. |
| `0x0307` | `INVALID_KIND_PARAMS` | Parameters that the edge kind, or the command, does not take. |
| `0x0308` | `CYCLE` | A dependency edge that would close a cycle. |
| `0x0309` | `MULTI_PARENT` | A node cannot be created under a second parent. |
| `0x030A` | `CONTAINMENT` | A child of a type the parent's type does not declare as its child type, or a child in another graph. |
| `0x030B` | `HAS_DEPENDENTS` | Something live depends on what would be removed: a node with children or dependency edges, a node that a reference of another node names, a subject with a grant. |
| `0x030C` | `REQUIREMENTS_UNMET` | A transition whose requirement rules do not all hold; the hint lists the rules that fail. |
| `0x030D` | `TERMINAL` | An action on a node in a terminal state. |
| `0x030E` | `NOT_APPENDABLE` | An append at a key that is not past the vector's last cell. |
| `0x030F` | `NOT_MONOTONE` | A write, or a time advance, that would go backwards: a decreasing value on an increasing attribute, time at or before now. |
| `0x0310` | `R13_IN_USE` | A schema removal while live data still holds what it would remove. |
| `0x0311` | `BACKWARD_RANK` | A transition, in a finalizing state model, to a state of equal or lower rank: state moves forward only — what needs to go back is a new instance. |
| `0x0312` | `ORDER_CONFLICT` | An explicit transaction whose commit found that the journal had advanced since it began. |
| `0x0313` | `TXN_NESTED` | A transaction begun while the session already holds one. |
| `0x0314` | `RESUME_EXPIRED` | A session, or a watch, to resume that is no longer held: its token's life ended, or the event buffer moved past its place. |
| `0x0315` | `VERSION_MISMATCH` | A protocol version the host does not speak. |
| `0x0316` | `CAPABILITY_MISMATCH` | A capability used that the handshake did not grant. |
| `0x0317` | `FRAME_TOO_LARGE` | A frame above the largest the listener accepts. |
| `0x0318` | `CANCELLED` | The request was cancelled from the session's control connection. |
| `0x0319` | `LIMIT_EXCEEDED` | A size limit of a command or of a reply: a record, a snapshot, a sum that does not fit. |
| `0x031A` | `NO_OPEN_TXN` | A commit, or a rollback, with no open transaction — or a command sent while a failed transaction waits to be ended. |
| `0x031B` | `WRONG_PLANE` | The data plane's protocol on the admin listener, or HTTP/2 on a data-plane listener. |
| `0x031C` | `IN_USE` | A removal refused because something live holds what it would remove: a database open in another writer, or with a session open on it. |
| `0x03FF` | `INTERNAL` | A failure inside the kernel; the database may have stopped serving. |

A code a later version adds keeps every number above; a client that meets a number it does not know reports it as an unknown code, never as a success.
