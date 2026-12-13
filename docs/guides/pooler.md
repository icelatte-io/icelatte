---
title: The pooler
description: icelatte-pooler, the first-party sidecar that absorbs connection churn — what it does to the wire, its configuration file, the Host's policy for it, and what a client can count on.
slug: guides/pooler
category: guides
---

# The pooler — `icelatte-pooler`

`icelatte-pooler` is the first-party sidecar that sits between clients and a Host and **absorbs connection churn**. Each client is bound to one upstream connection of its own subject; nothing is pooled across subjects, and no client credential lives in the pooler. It terminates its clients' TLS, forwards the handshake and the authentication exchange, and when the upstream connection is lost it resumes the session on a fresh one — authenticated by a Host-issued resumption credential, bound to the pooler's certificate — so the client never learns.

```sh
icelatte-pooler --config pooler.toml      # serves until SIGINT or SIGTERM
```

## What it does to the wire

Every frame is forwarded as it is, with four edits the protocol asks of a proxy that terminates TLS:

| Frame | Way | The edit |
|---|---|---|
| `PARAMS` | upstream → client | The `STARTTLS` capability is dropped: the pooler's TLS listener is the TLS path |
| `AUTH` | client → upstream | `scram_sha_256` crosses; `uds_peer`, `client_cert`, `scram_sha_256_plus`, `pooler_token` and `trust` are refused by name |
| `READY` | upstream → client | The pooler's resumption credential (`pooler_token`) is kept, never forwarded; the token and the session secret are remembered |
| `RESUME`, `CANCEL` | client → upstream | After a replaced upstream the Host holds a newer token and secret than the client does; both frames are rewritten to the Host's |

The upstream leg speaks the protocol as a client does: `HELLO` in plaintext, `PARAMS`, then `STARTTLS` — the Host's TCP listener carries no implicit TLS. A replaced upstream repeats that, then resumes by the Host's token and authenticates with `pooler_token`.

## The configuration file

Every tunable is the file's; each has a documented default.

```toml
# Where clients connect. At least one listener; both may be set.
[listen]
# uds = "/run/icelatte/pooler.sock"
tcp = "127.0.0.1:7100"
# TLS on the TCP listener (the two come together); absent: plaintext there.
# tls_cert_file = "/etc/icelatte/pooler.crt"
# tls_key_file = "/etc/icelatte/pooler.key"

[upstream]
address = "db.internal:5432"          # the Host, or the balancer in front of it
server_name = "db.internal"           # who the upstream's certificate must name
ca_file = "/etc/icelatte/ca.crt"     # the CA the upstream's certificate is verified against (required)
cert_file = "/etc/icelatte/pooler.crt" # the pooler's certificate (required): its credentials are bound to it
key_file = "/etc/icelatte/pooler.key"  # its key (required)
# local_address = "10.0.0.5"            # the address connections to the upstream are made from
# resume_local_address = "10.0.0.6"     # the address the pooler's own connections are made from

[limits]
# handshake_ms = 30000        # a handshake's budget, either way
# reconnect_ms = 100          # between attempts to reach the upstream
# resume_wait_ms = 0          # how long to keep trying after the upstream is lost; 0: the session's resume TTL
# max_clients = 1024          # served at once; one more is closed at once, by name in the log
# max_frame_bytes = 16777216  # the largest frame forwarded, either way
```

A key the file does not know, a limit out of range, a certificate that does not read: each is refused when the pooler starts, by key and by file, never at the first connection.

## The Host's policy: one address, two methods

The Host's policy table takes the first rule matching a connection — listener, database, subject, source, TLS state — and, within a method, that rule's scope bound applies. A pooler's upstream connection authenticates two ways: with the **client's own password exchange** on a first connect, and with the **pooler's own credential** on a resume. So the rule for the pooler's address admits both:

```toml
[[rules]]
listener = "tcp"
source = "10.0.0.5"        # the pooler's address
tls = "verify_ca"           # the pooler presents its certificate on every connection
method = ["scram_sha_256", "pooler_token"]
scope = ["all"]

[[rules]]
listener = "tcp"
tls = "require"
method = "scram_sha_256"
scope = ["all"]
```

The list is taken within a method: a client's exchange and the pooler's credential are both admitted by the one rule, each by its own proof. A rule that names `pooler_token` must ask for `verify_ca` or `verify_full`, because the credential is bound to a verified certificate.

`upstream.resume_local_address` is optional and usually left out. It exists for a Host whose policy must give a rule a single method: the pooler then makes its own resume connections from that second address, and the Host's policy names it for `pooler_token` alone. Behind a load balancer that works only when the balancer passes the client's address on (PROXY v2, which the Host carries).

## What a client can count on

- **A lost upstream is invisible.** The pooler replaces it at once and the client's connection stays; its next request is answered on it.
- **Its watch is the Host's.** Every unit since the subscription, in order, none twice — as a client of the Host itself sees them. One limit is the protocol's own: the resume rewinds to what the Host *sent* — written to the pooler's connection, never received by the client — so frames still in the upstream's socket when it breaks are gone, as they are for a direct client.
- **A client that comes back resumes by its own token** after a replaced upstream, and a cancellation it sends proves with the secret it holds: the pooler translates both.
- **A client that stopped answering the keepalive is not resumed**: the Host closed the upstream because of it, and its connection ends. One keepalive in flight is not silence.
- **A resume the Host refuses, or a Host that stays away**, ends the client's connection: it reconnects and resumes, or starts fresh, by its own authentication.

## Running it

What it logs goes to standard error, filtered by `RUST_LOG` (default `info`), under the target `icelatte::pooler`: `pooler.listening`, `pooler.session_ready`, `pooler.upstream_resumed`, `pooler.upstream_lost`, `pooler.client_refused`. `SIGINT` or `SIGTERM` stops it: no connection is accepted, every connection ends without a resume, the socket file goes.

## Next

- [Security and grants](../concepts/security-and-grants.md) — the policy table and the methods.
- [Connection string](../reference/connection-string.md) — how a client names the pooler.
