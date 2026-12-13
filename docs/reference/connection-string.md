---
title: Connection string
description: The URL form and the keyword form of an IcelatteDB connection string — every key, what each means, and every refusal.
slug: reference/connection-string
category: reference
---

# Connection string

A client names a database with a connection string. `icelatte-cli` takes it with `--connect "<string>"`, or from the variable `ICELATTE_URL` when the flag is absent; the Rust client library takes the same string. There are two forms, as in PostgreSQL, and nothing invented:

```text
icelatte://[user@][host][:port][/dbname][?key=value&key=value…]
key=value [key=value …]
```

```sh
icelatte-cli --connect "icelatte://alice@/demo" …                                        # the layout's socket
icelatte-cli --connect "icelatte:///demo?host=/run/icelatte/icelatte.sock" …
icelatte-cli --connect "icelatte://db.example.com:5432/demo?tls=verify_full&tls_ca=/etc/ca.pem" …
icelatte-cli --connect "host=db.example.com port=5432 dbname=demo user=alice tls=verify_full" …
ICELATTE_URL="icelatte:///demo" icelatte-cli …                                           # the variable when the flag is absent
```

## The keys

| Key | Meaning |
|---|---|
| `host` | Where to connect: a Unix socket by its path, or a TCP host by name or address |
| `port` | The TCP port. There is none by default — no number is invented |
| `dbname` | The database. In the URL form it is the path |
| `user` | The subject to authenticate as. In the URL form it is the user info, and the user info is the user alone |
| `tls` | What TLS the connection demands: `disable`, `require`, `verify_ca` or `verify_full` |
| `tls_ca` | The certificate authority a TCP server's certificate is verified against |
| `tls_cert`, `tls_key` | A client certificate and its key, for the `client_cert` method |
| `connect_timeout_ms` | How long a connection may take |
| `password` | The password. The library accepts it; **the tool never takes it from its command line** — see below |

## Rules

- **A password is never on the command line.** A string that carries one — `password=…`, in either form — is refused with exit status 2, and the password itself is not printed. A password goes to a prompt, to `ICELATTE_PASSWORD`, or to a file named with `--password-file` or `ICELATTE_PASSWORD_FILE`.
- **A Unix socket is `host=<path>`**; a host with no `/` in it is TCP. A string that names no host at all means the layout's socket: `/run/icelatte/icelatte.sock`, else `$XDG_RUNTIME_DIR/icelatte/icelatte.sock`. In the URL form the socket goes in the query, and the authority is empty.
- **No port has a default.** Name it, or leave the decision to the listener's configuration.
- **`tls` is a choice, never a fallback.** A TCP host must have its `tls` said — `disable`, `require`, `verify_ca` or `verify_full` — or the string is refused naming the four states. There is no `prefer`. With `require`, a client closes rather than fall back to plaintext when the server offers no TLS; `disable` asks for plaintext. A Unix socket carries no TLS.
- **A malformed string is refused by name** — the key, the value, the escape.

## What the tool does with it

The string is read before any command. In the client mode the tool connects, upgrades to TLS when the string asks for it, and authenticates: by the password with `user` named, by the client certificate when `tls_cert` and `tls_key` are named, or by the peer credentials of the Unix socket when no `user` is named on one.

The embedded-only flags — `--dir`, `--host`, `--profile`, `--config`, `--secrets`, `--subject` — and the file-only verbs are refused together with the client mode, with exit status 2 naming the reason; given both a connection string and a data directory, the tool refuses and names the two.

The four TLS states correspond to the policy table's `tls`: a rule asking `require` is satisfied by a connection that carries more, a rule asking `verify_full` only by a client that presents a certificate.
