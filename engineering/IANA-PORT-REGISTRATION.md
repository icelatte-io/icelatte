# IANA Service Name and User Port Registration Guide

> **Status:** Active operational guide (2026-12-13; `DEC-59`, `SPEC-02 §12.60`).
> **Target assignment:** Service name `icelatte`, transport `TCP`, desired User Port `24042`.
> **Governing RFCs:** [RFC 6335](https://www.iana.org/go/rfc6335) (assignment procedures),
> [RFC 7605](https://www.iana.org/go/rfc7605) (port assignment guidance),
> [RFC 8126](https://www.iana.org/go/rfc8126) (Expert Review).

---

## 1. Registry Verification and Eligibility

Verified against the official IANA CSV registry
(`https://www.iana.org/assignments/service-names-port-numbers/service-names-port-numbers.csv`,
14,548 rows, checked 2026-12-13; the service name read again 2026-12-19 under the name of `DEC-67`):

- **Service name `icelatte`:** unassigned (0 matches; 8 characters, within the 15-character RFC 6335 §5.1 limit; lowercase ASCII alphanumeric; contains no forbidden terms such as `service`, `protocol`, or version numbers).
- **Port `24042/tcp`:** unassigned (falls inside unassigned block `24007–24241`, User Port range `1024–49151`, and strictly below the Linux default ephemeral-port floor `32768`).
- **Transport:** `TCP` only (single transport; avoids multi-transport justification overhead).
- **Single-port multiplexing:** IcelatteDB negotiates TLS 1.3 in-band via `STARTTLS` on the same TCP port (`SPEC-02 §3–§4`), satisfying RFC 7605 §7.4 without requesting a separate TLS port.

### Mandatory RFC 6335 / RFC 7605 Compliance Rules

1. **Do not advertise or hardcode `24042` as an assigned port before IANA approval.** RFC 6335 §8.1.1 explicitly states that unassigned port numbers must not be deployed or claimed prior to assignment. Treat `24042` strictly as a *desired* port in the application, and adopt whichever User Port IANA assigns.
2. **Expect 1–2 months for Expert Review.** Submit early so the assignment completes prior to the `1.0.0` release cut.
3. **Avoid version numbers and generic words** ("service", "protocol") in both the Service Name and Description fields.
4. **Respond promptly to Expert Reviewer emails.** Reviewers commonly follow up on protocol framing, TLS enforcement, or whether HTTP/ALPN could be used instead.

---

## 2. Official IANA URLs

| Purpose | URL |
|---|---|
| New assignment application form | `https://www.iana.org/form/ports-services` |
| Modify an existing assignment | `https://www.iana.org/form/port-modification` |
| Service Name and Port Number Registry | `https://www.iana.org/assignments/service-names-port-numbers/service-names-port-numbers.xhtml` |
| Machine-readable CSV registry | `https://www.iana.org/assignments/service-names-port-numbers/service-names-port-numbers.csv` |

---

## 3. Field-by-Field Application Template

Open `https://www.iana.org/form/ports-services` and enter the following values.

### Assignee and Contact Person

The two roles differ (RFC 6335 §8.1.1). The **Assignee** is the organization responsible
for the assignment for its whole life — the registry publishes it as a handle, and an
organization's outlives a person's role in the project. The **Contact** is the person the
Internet community writes to with questions, and the one authorized to submit changes on
the Assignee's behalf; where the two disagree, the Assignee decides. Both are published
in the public registry.

| Field | Value to enter |
|---|---|
| Assignee Name | `Emergenta` — the organization behind IcelatteDB (or `IcelatteDB` if the project domain is used; keep Assignee Name and Assignee E-mail on the same brand/domain) |
| Assignee E-mail | Role mailbox matching the Assignee's domain: `iana@emergenta.dev` for `Emergenta` (or `iana@icelatte.io` if Assignee Name is `IcelatteDB`). It must exist and be read before submission: IANA writes to it for the life of the assignment, including reports of unauthorized use |
| Contact Name | The project maintainer's full name (as `GOVERNANCE.md` names the maintainer) |
| Contact E-mail | The same role mailbox (`iana@emergenta.dev` or `iana@icelatte.io`), so Expert Review correspondence reaches the project and not one person's inbox |

The form asks for **no telephone number** and has no field for one; nothing of the kind
is entered or sent.

If the role mailbox cannot be created before the submission, a personal address is
accepted — the record is then corrected through the *Modify a Port Number Assignment*
form (`https://www.iana.org/form/port-modification`) once the mailbox exists. Creating
the mailbox first is the shorter path: it is one modification fewer on a permanent record.

**Personal data never enters this repository.** The repository is public: the filled-in
form, with its names and addresses, is kept outside the tracked files, and this guide
names no address or telephone number.

### Resource Request

| Field | Value to enter |
|---|---|
| Resources required | `Port number and service name` |
| Transport Protocols | Tick `TCP` only (leave UDP, SCTP, DCCP unticked) |
| Service Code | *(leave blank — DCCP only)* |
| Service Name | `icelatte` |
| Desired Port Number | `24042` |
| Description *(max 40 chars)* | `IcelatteDB native client database` *(32 characters)* |
| Defined TXT keys | *(leave blank, or enter `None defined` — required only for DNS-SD service-name-only requests)* |

### Reference (Protocol Technical Description)

Paste into the **Reference** field:

```text
IcelatteDB native binary client/server database wire protocol.
Public specification (the normative document, in the project's public repository):
https://github.com/icelatte-io/icelatte/blob/main/engineering/specs/SPEC-02-wire-protocol.md

Framing: every message is one frame: [u8 type][u32 length][payload], integers
little-endian; the payload is a sequence of typed fields ([u16 tag][u32 length][value])
or, for bulk reads, Apache Arrow IPC record batches. A closed registry of frame types
covers control (handshake, authentication, flow control, keepalive), transactions,
writes, reads, results, and server-pushed change notifications.

Session lifecycle:
1. The client sends HELLO carrying the protocol version (major and minor packed in one
   32-bit integer), capability flags, and a random value.
2. The server answers PARAMS: its protocol version, the capabilities it supports, the
   lifetime of a resumption token, and the largest frame it accepts.
3. On TCP, when PARAMS granted the STARTTLS capability, the client sends STARTTLS and
   the same connection becomes a TLS connection (TLS 1.3 preferred, TLS 1.2 accepted)
   before anything is authenticated.
4. The client authenticates in AUTH frames: SCRAM-SHA-256 (RFC 7677), or
   SCRAM-SHA-256-PLUS with the tls-server-end-point channel binding (RFC 5929) under
   TLS, or a client certificate verified against the host's certificate authority and
   mapped to a subject. No cleartext-password method exists on TCP. The server answers
   READY with a session identifier, an optional resumption token, and a random value.
5. The authenticated session sends typed database commands (node and edge creation,
   deletion and linking; attribute writes; state-machine actions; schema dry runs and
   schema transactions; explicit multi-command transactions; windowed cursor reads) and
   receives acknowledgements and Arrow batches, with explicit credit-based flow control
   (WINDOW_UPDATE) in both directions, bidirectional PING/PONG keepalives, and
   server-pushed change notifications (watches) over the same session. A connection
   that was lost resumes its session with the token, after authenticating again.
```

The URL names the specification on the `main` branch. Once a release tag exists, pin it
to the tag (`.../blob/v<X.Y.Z>/engineering/specs/SPEC-02-wire-protocol.md`) — a reference
a reviewer reads should not move.

---

## 4. Usage Questions (1–11) — Ready-to-Paste Answers

### 1) If broadcast/multicast is used, how and what for?

```text
Broadcast and multicast are not used. All communication is unicast TCP point-to-point
between a database client (or connection pooler) and an IcelatteDB host server.
```

### 2) If UDP is requested, please explain how traffic is limited, and whether the protocol reacts to congestion.

```text
Not applicable. UDP is not requested; only TCP is requested.
```

### 3) If UDP is requested, please indicate whether the service is solely for the discovery of hosts supporting this protocol.

```text
Not applicable. UDP is not requested; only TCP is requested.
```

### 4) Please explain how your protocol supports versioning.

```text
Every session begins with an explicit HELLO / PARAMS handshake carrying a structured
major.minor protocol version and a capability bitmask (SPEC-02 section 3 and section
12.54). The server accepts clients with a matching major version and an equal or lower
minor version, negotiates the active minor version and capability set in PARAMS, and
returns a structured VERSION_MISMATCH error frame on incompatible versions. Additive
frame types and TLV tags are gated on negotiated minor versions, allowing forward- and
backward-compatible evolution over the same TCP port without requiring new port
assignments.
```

### 5) If your request is for more than one transport, please explain in detail how the protocol differs over each transport.

```text
Not applicable. Only TCP is requested.
```

### 6) Please describe how your protocol supports security. Note that new services are expected to support security capabilities and to avoid insecure variants.

```text
Security is enforced at the protocol layer (SPEC-02 sections 3 and 4):
- Transport confidentiality and server authentication: in-band STARTTLS upgrading the
  TCP connection to TLS on the same port before anything is authenticated (TLS 1.3
  preferred, TLS 1.2 accepted). The reference client refuses a TCP connection whose
  string names no TLS policy, and supports verification of the server certificate
  against a CA with and without hostname checking (verify_ca, verify_full).
- Client authentication: SCRAM-SHA-256 (RFC 7677), or SCRAM-SHA-256-PLUS with the
  tls-server-end-point channel binding (RFC 5929) under TLS to prevent credential
  relay, plus mutual-TLS client certificates mapped to database subjects. A cleartext
  password never crosses the wire: no such method exists on TCP.
- Authorization and audit: every command is checked against host policy rules and
  per-database containment-tree grants in the kernel, with allow/deny decisions
  recorded in a tamper-evident security audit log.
- Protocol hardening: strict frame-size caps, pre-authentication handshake timeouts,
  failed-authentication cooldowns, and credit-based backpressure.
```

### 7) Please explain why a unique port assignment is necessary as opposed to a port in range (49152-65535) or existing port.

```text
IcelatteDB is a standalone client-server database management system using a custom
length-prefixed binary wire protocol carrying stateful transactions, Apache Arrow IPC
cursor streams, and bidirectional server-pushed watches (not HTTP or gRPC). Like other
dedicated database servers (e.g., PostgreSQL on 5432, Redis on 6379), clients, SDKs,
connection poolers, container stacks, and network firewall policies require a single
well-known User Port rather than ephemeral ports (49152-65535), which collide with
OS-allocated client sockets and cannot be stably configured in firewall rules or
managed host services. Because TLS is negotiated in-band via STARTTLS on the same
port, only one TCP port assignment is needed.
```

### 8) Please explain the state of development of your protocol.

```text
The wire protocol specification (version 1.0) is frozen and published in the project's
public open-source repository (https://github.com/icelatte-io/icelatte, Apache-2.0
license). A reference server (icelatte), a command-line client with an interactive
shell (icelatte-cli), a Rust client library (icelatte-client), a connection pooler
(icelatte-pooler) and a Docker Compose stack are implemented and tested at version
0.1.0-alpha.2, with conformance tests over live connections and golden tests that pin
every frame type, tag and error code of the specification.
```

### 9) If SCTP is requested, is there an existing TCP and/or UDP service name or port number assignment?

```text
Not applicable. SCTP is not requested.
```

### 10) What specific SCTP capability is used by the application...

```text
Not applicable. SCTP is not requested.
```

### 11) Please provide any other information that would be helpful in understanding how this protocol differs from existing assigned services.

```text
IcelatteDB is a multi-graph, schema-typed, stateful graph database with scalar and
vector (time-series) attributes and deterministic derived state. Its wire protocol
directly exposes state-machine transitions, dependency guards, schema dry-run
transactions, Arrow IPC vectorized cursors, and resumable epoch-ordered watches, which
have no equivalent in SQL or key-value wire protocols.

Port 24042/tcp is listed as a preference because it falls in the unassigned User Port
range (24007-24241) and below the Linux ephemeral floor (32768). It has not been
shipped as a hardcoded default prior to IANA approval; IcelatteDB will adopt whichever
User Port IANA approves for assignment.
```

---

## 5. Tracking and Post-Approval Checklist

1. **Before submission:** confirm the Assignee and Contact email addresses accept external mail and have an owner monitoring them.
2. **At submission:** record the IANA ticket identifier and submission date in `engineering/ledgers/STATE.md` (or `DEC-59`).
3. **During Expert Review:** answer any reviewer questions promptly and record any clarifications made.
4. **Upon IANA approval:**
   - Record the final assigned port number and registration date in `DEC-59` (`SPEC-02 §12.60`).
   - Update server-side defaults in `icelatte init --tcp`, `icelatte service install`, `docker/docker-compose.yml`, `examples/`, and `docs/` (replacing `7432`) as part of `T-430` / `T-504.3`.
   - Keep `BL-12` (client-side default port via `DEC-43` amendment) for v1.x evaluation once the server-side default is stable.
