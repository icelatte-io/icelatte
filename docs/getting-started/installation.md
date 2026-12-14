---
title: Installation
description: What IcelatteDB needs, how it is built or run in Docker, the three layouts a Host lives in, and where every file goes.
slug: getting-started/installation
category: getting-started
---

# Installation

IcelatteDB ships as two binaries and a Docker image. There is no installer and no system package in this version: the binaries are built from the source, and a Host is initialized by one command that writes every file it needs.

## Requirements

| | |
|---|---|
| Platform | Linux on x86-64 |
| From source | a Rust toolchain — `rustup` with the stable channel; a C compiler for the TLS library's primitives |
| Docker | Docker with the Compose plugin |
| At run time | nothing else: a Host is one process with no external services |

A Host does not run as root. In the system layout an administrator creates its directories and gives the data directory to a service user, which runs the Host.

## Build from source

```sh
git clone https://github.com/icelatte-io/icelatte.git
cd icelatte
cargo build --release -p icelatte -p icelatte-cli
```

The result is `target/release/icelatte` and `target/release/icelatte-cli`. Both answer `--version`; put them on the `PATH`, or name them where they are.

## Docker

`docker/` holds the image definition and the Compose stack. The image is a minimal Debian that carries the two binaries, a non-root service user and the three directories of the system layout; its entrypoint initializes an empty volume and then runs the server as the first process. `docker/up.sh` builds it from the release binaries of a checkout and runs `docker compose`:

```sh
cargo build --release -p icelatte -p icelatte-cli
export ICELATTE_INIT_PASSWORD=change-me
docker/up.sh up -d --wait
```

There is no default password: an empty volume without `ICELATTE_INIT_PASSWORD` (or `ICELATTE_INIT_PASSWORD_FILE`) refuses to start. The password variable is removed from the server's environment once the Host is initialized.

| What | How |
|---|---|
| The first database, the first subject | `ICELATTE_DATABASE` (`demo`), `ICELATTE_SUBJECT` (`admin`) |
| The profile | `ICELATTE_PROFILE` (`dev`) |
| The TCP port, published on `127.0.0.1` | `ICELATTE_TCP_PORT` (`7432`) |
| Connect from a separate container | `docker/up.sh run --rm client status` |
| An interactive session | `docker/up.sh run --rm client shell` |
| Stop, keeping the data | `docker/up.sh down` |
| Stop and delete the data | `docker/up.sh down -v` |

The client container has no access to the server's data, configuration or socket; it connects over TCP with STARTTLS. The guide's schema and tour are mounted at `/work`.

## The three layouts

A Host has three roots — a data directory, a configuration directory and a runtime directory — and `icelatte init` writes them in one of three layouts:

| Form | Configuration | Data | The socket |
|---|---|---|---|
| `icelatte init` — the system layout | `/etc/icelatte/` | `/var/lib/icelatte/` | `/run/icelatte/icelatte.sock` |
| `icelatte init --user` — the user's layout | `~/.config/icelatte/` | `~/.local/share/icelatte/` | `$XDG_RUNTIME_DIR/icelatte/icelatte.sock` |
| `icelatte init --dir <dir>` — the portable layout | `<dir>/` | `<dir>/` | a socket under the user's runtime directory, named after `<dir>` |

```text
/etc/icelatte/                  configuration — the administrator's
├── config.toml                  names its data: [host] data_dir = "/var/lib/icelatte"
├── policies.toml                the policy table
└── identity.toml                the identity map
/var/lib/icelatte/              data — the service user's, 0700
├── databases.toml              the registry: next_database_id, key → {database_id, path}
├── HOST.lock                   serializes registry mutations across processes
├── secrets.toml                the password verifiers, 0600
├── tls/                        the certificate and key, with TCP
└── demo/                       one database
/run/icelatte/                  runtime — gone at boot
├── icelatte.sock
└── icelatte.pid
```

Each directory `init` writes into must be absent or empty; anything else there is refused and touched by nothing. The data directory holds only Host data — keep user examples, schema files, and scripts outside it (for example under `~/.local/share/doc/icelatte/examples/`). The data directory is created at mode 0700 and owned by the user that runs `init`; the configuration directory at 0755 — it holds no secret.

### The system layout

The system layout is prepared once, by an administrator; the service user then runs `init` itself, as `initdb` is run as the `postgres` user:

```sh
sudo useradd --system --home-dir /var/lib/icelatte --shell /usr/sbin/nologin icelatte
sudo mkdir -p /etc/icelatte /var/lib/icelatte /run/icelatte
sudo chown icelatte:icelatte /etc/icelatte /var/lib/icelatte /run/icelatte
sudo -u icelatte icelatte init
```

`init` asks for the password of the first subject twice on the terminal; a script supplies one line of standard input with `--password-stdin`. `--config-dir`, `--data-dir` and `--socket` move a root of the system or user layout — the data onto another volume, the socket elsewhere; they are refused together with `--dir`.

### The portable layout

`icelatte init --dir <dir>` puts the configuration beside the data — a Host that is a directory, moved or removed as one. `icelatte serve --dir <dir>` then needs no profile and no search: the configuration is the file beside the data.

```sh
printf '%s\n' "$ICELATTE_PASSWORD" | icelatte init --dir ./my-host --profile dev --password-stdin
icelatte serve --dir ./my-host
```

## Start

```sh
icelatte serve                      # the system or the user's layout: the configuration is found by the search order
icelatte serve --dir <dir>          # the portable layout
icelatte serve --config host.toml   # a configuration file of the administrator's own
```

The configuration is the first found of: `--config <file>`; `ICELATTE_CONFIG=<file>`; `/etc/icelatte/config.toml`; `~/.config/icelatte/config.toml`; with `--dir <dir>` alone, the one beside the data when it is there. Nothing is merged, and no profile is the default: when nothing is found, every place tried is named.

A service manager starts `icelatte serve` as the service user with the environment of the layout, and stops it with `SIGTERM`. No unit file ships with this version.

## TCP and TLS

By default a Host listens on its Unix socket only. `--tcp <ip:port>` at `init` adds a TCP listener with STARTTLS and writes a self-signed certificate for development — no port is invented, and the address is one to listen on: `0.0.0.0`, `::`, multicast and broadcast are refused. A Host on a network brings its own certificate and key, named by `auth.tls_cert_file` and `auth.tls_key_file` in the configuration; client certificates are verified against `auth.tls_ca_file` when a policy rule asks for it.

## What a Host refuses

- A data directory with files and no registry is not a Host's; it is refused, never adopted. Schema files and scripts stay beside a data directory, never inside it.
- The socket is refused inside the data directory, and directly in `/tmp` or `/var/tmp`.
- A database that another process holds — a running Host, or a command working on the directory — is refused by name; there is one writer per database.
- A profile whose session target is above 4096 is refused at start.

## Upgrading

IcelatteDB is in its alpha stage: a database written by one alpha may not open in the next. Before an upgrade, export every database (see [Backup and restore](../guides/backup-and-restore.md)) and read the `BREAKING` lines of the version's release notes. Removing a Host is removing its three directories — the data directory holds everything that was ever committed to it.
