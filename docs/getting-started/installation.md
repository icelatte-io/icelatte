---
title: Installation
description: What IcelatteDB needs, how it is installed, run as a service or in Docker, the three layouts a Host lives in, and where every file goes.
slug: getting-started/installation
category: getting-started
features: installation service
---

# Installation

IcelatteDB ships as three binaries — a server, a command-line tool and a pooler — and a Docker image. One script installs the binaries onto the `PATH`, and one command runs a Host as a service of a user or of the system. A release carries the binaries built static, for every Linux distribution; there is no system package in this version. A Host is initialized by one command that writes every file it needs.

## Requirements

| | |
|---|---|
| Platform | Linux on x86-64 or ARM64 |
| To install | `curl` or `wget`, and a POSIX shell — nothing else: no toolchain, no checkout |
| From source | a Rust toolchain — `rustup` with the stable channel; a C compiler for the TLS library's primitives |
| Docker | Docker with the Compose plugin |
| As a service | systemd: a user manager for a user's service (`systemctl --user` answers), root for the system's |
| At run time | nothing else: a Host is one process with no external services, and a static binary takes nothing from the system |

A Host does not run as root. In the system layout an administrator creates its directories and gives the data directory to a service user, which runs the Host.

## Install

One command, naming the version. The script is the release's own copy: it carries the release's version, downloads that release's archive for this platform, checks it against the checksum beside it, installs into `~/.local/bin` (`/usr/local/bin` when run as root) and ends by asking each binary its version: what is installed is what runs.

```sh
curl -fsSL https://github.com/icelatte-io/icelatte/releases/download/v0.1.0-alpha.2/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
```

The second line is needed only when the script says the directory is not on the `PATH`; it gives that very line then. IcelatteDB is before its first stable release: every release is a pre-release that names its version, and nothing is published under `latest` — the [releases page](https://github.com/icelatte-io/icelatte/releases) lists them. `--prefix <dir>` — or `PREFIX=<dir>` — names another place, an absolute path; `--dry-run` prints every step and does nothing.

### Another version

The same command with another version in its place installs that release.

### An archive by hand

An archive can be installed from a file or from a URL:

```sh
sh install.sh --archive icelatte-v<version>-x86_64-unknown-linux-musl.tar.gz
sh install.sh --archive https://example.org/icelatte-v0.1.0-alpha.2-x86_64-unknown-linux-musl.tar.gz
```

The archive's name carries the target triple: the libc and the ABI it was built for. Linux is built on musl, static, so that one archive runs on every distribution — `x86_64-unknown-linux-musl` on x86-64, `aarch64-unknown-linux-musl` on ARM64.

### What is refused

The script refuses what it cannot trust or do, and says the way out: an archive without its checksum, one that is not what the checksum names, one that holds a file outside its tree, an address that names nothing, and a platform the release has no archive for — the last naming those it has.

`--service` installs the Host as a service once the binaries are in place: the same command, with `--service --user` after `sh`. [Run as a service](#run-as-a-service) describes what it runs.

### Removing the binaries

The bootstrap puts three files on the `PATH` — `icelatte`, `icelatte-cli` and `icelatte-pooler` — and nothing else: removing them is removing the three files. The configuration and the data stay where they are, and a service is removed by its own `uninstall` ([Run as a service](#run-as-a-service)).

```sh
rm -f "$HOME/.local/bin/icelatte" "$HOME/.local/bin/icelatte-cli" "$HOME/.local/bin/icelatte-pooler"
```

When the script ran as root the three stand in `/usr/local/bin`; with `--prefix`, under that directory's `bin`.

### From the source

For development, in a checkout and with a Rust toolchain: the same script, run there, builds the release binaries (`cargo build --release`) and installs them.

## Docker

The image carries the two binaries on Alpine, a non-root service user and the three directories of the system layout. Its entrypoint initializes an empty volume with the password from the environment and then runs the server as the first process. One command starts a release — nothing is built and no checkout is needed:

```sh
docker run -d --name icelatte \
  -e ICELATTE_INIT_PASSWORD=change-me \
  -v icelatte-data:/var/lib/icelatte \
  -v icelatte-config:/etc/icelatte \
  icelattedb/icelatte:0.1.0-alpha.2
docker exec -e ICELATTE_PASSWORD=change-me -e ICELATTE_URL="icelatte://admin@/demo?host=/run/icelatte/icelatte.sock" icelatte icelatte-cli status
```

There is no default password: an empty volume without `ICELATTE_INIT_PASSWORD` (or `ICELATTE_INIT_PASSWORD_FILE`) refuses to start. The password variable is removed from the server's environment once the Host is initialized. The data stays in the named volumes `icelatte-data` and `icelatte-config` across `docker stop`, `docker rm` and the next `docker run`.

The image is named by its version, as `icelattedb/icelatte:0.1.0-alpha.2`, and answers to the tag's own name as well, `v0.1.0-alpha.2`; the same image is on GitHub as `ghcr.io/icelatte-io/icelatte`, under the same tags. Every push to `main` publishes two unreleased tags — `edge`, replaced at each push, and `sha-<commit>`, the first seven characters of the commit — for trying a fix before a release; neither is for a database that is kept. There is no `latest` tag before the first stable release: a command names the version. A debugging variant with `curl` carries the suffix `-dev`.

### Over TCP

A tool outside the container connects over TCP with STARTTLS. The port is published on `127.0.0.1`:

```sh
docker run -d --name icelatte \
  -e ICELATTE_INIT_PASSWORD=change-me \
  -e ICELATTE_TCP_PORT=7432 \
  -p 127.0.0.1:7432:7432 \
  -v icelatte-data:/var/lib/icelatte \
  -v icelatte-config:/etc/icelatte \
  icelattedb/icelatte:0.1.0-alpha.2
```

The client that matches the server runs in a second container of the same image; the Compose file `docker/compose.yaml` in the repository holds the two services, the volumes and the port:

```sh
export ICELATTE_VERSION=0.1.0-alpha.2
export ICELATTE_INIT_PASSWORD=change-me
docker compose -f docker/compose.yaml up -d --wait
docker compose -f docker/compose.yaml run --rm client status
docker compose -f docker/compose.yaml run --rm client shell
docker compose -f docker/compose.yaml down
```

| What | How |
|---|---|
| The first database, the first subject | `ICELATTE_DATABASE` (`demo`), `ICELATTE_SUBJECT` (`admin`) |
| The profile | `ICELATTE_PROFILE` (`dev`) |
| The TCP port, published on `127.0.0.1` | `ICELATTE_TCP_PORT` (`7432`) |
| The image | `ICELATTE_IMAGE` (`icelattedb/icelatte`), `ICELATTE_VERSION` (none: name a release's version) |
| Stop and delete the data | `docker compose -f docker/compose.yaml down -v` |

The client container has no access to the server's data, configuration or socket; it connects over TCP with STARTTLS. `docker compose down` keeps the volumes, so the data is there at the next `up`.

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

<!-- feature: service -->

## Run as a service

```sh
icelatte service install --user             # a service of this user, in the user's layout
sudo icelatte service install --system      # the system's service, in the system layout
```

One command makes what `init` makes when the layout holds no Host yet — the password of the first subject is typed twice on the terminal, or is one line of standard input with `--password-stdin` — writes a systemd unit, enables and starts it, waits for the listener, and prints the connection string with the commands that keep the service:

```text
installed: icelatte.service — a service of this user (`systemctl --user`)
service        icelatte.service — a service of this user (`systemctl --user`)
host           /home/alice/.local/share/icelatte
config         /home/alice/.config/icelatte/config.toml
socket         /run/user/1000/icelatte/icelatte.sock
connect        icelatte://admin@/demo?host=/run/user/1000/icelatte/icelatte.sock
the password the one given to the install — `icelatte-cli set password for user "admin`" changes it
logs           journalctl --user -u icelatte.service -f
stop | start   systemctl --user stop | start icelatte.service
uninstall      icelatte service uninstall --user — the configuration and the data stay
at every boot  `loginctl enable-linger` — a user's service runs once it lingers
```

| Command | What it does |
|---|---|
| `icelatte service install (--user \| --system)` | installs; `--dry-run` prints every step, what it would print and the unit, and writes nothing |
| `icelatte service status (--user \| --system)` | the unit, whether it is enabled and active; the Host, its databases, whether the listener answers, the connection string |
| `icelatte service print-connection (--user \| --system)` | the connection string, as a URL and as an export |
| `icelatte service uninstall (--user \| --system)` | stops the service and removes the unit; the configuration and the data stay, and their paths are said |

`install` takes `--tcp <ip:port>`, `--database`, `--subject` and `--profile` with the meaning they have at `init`, for the Host it makes; a layout that holds a Host already is served as it is.

- **One service per layout.** Over an installed unit, or over a Host that answers on the layout's socket — one served by hand — nothing is installed: the command says which, and what to do first.
- **The same Host, another start.** The service is `icelatte serve` started by the service manager with the layout's configuration named to it: a Host served by hand and a Host served as a service read and write the same files. `uninstall` stops the service and removes the unit, nothing else.
- **Kept running.** The unit restarts the Host when it fails, logs to the journal, and is hardened — no new privileges, a read-only system, a private `/tmp`. The service writes its data directory and the directory of its socket, and nothing else: the configuration is read to it, never written by it.
- **The system layout is root's to install.** The service user `icelatte` is created when the system lacks it, the three directories are made that user's, `init` runs as that user, and the service runs as that user — neither `init` nor `serve` ever runs as root. `uninstall --system` is root's too.
- **A user's service runs while the user is logged in.** `loginctl enable-linger` keeps a user's service running at every boot.

## Start by hand

```sh
icelatte serve                      # the system or the user's layout: the configuration is found by the search order
icelatte serve --dir <dir>          # the portable layout
icelatte serve --config host.toml   # a configuration file of the administrator's own
```

The configuration is the first found of: `--config <file>`; `ICELATTE_CONFIG=<file>`; `/etc/icelatte/config.toml`; `~/.config/icelatte/config.toml`; with `--dir <dir>` alone, the one beside the data when it is there. Nothing is merged, and no profile is read in place of a file — `serve` takes no profile by default: when nothing is found, every place tried is named. `SIGINT` or `SIGTERM` stops a Host cleanly.

A Host served by hand is the developer's mode — the same binaries and the same files, a terminal instead of a service manager. A Host that a service runs is not served by hand at the same time: one writer per layout.

## TCP and TLS

By default a Host listens on its Unix socket only. `--tcp <ip:port>` at `init` adds a TCP listener with STARTTLS and writes a self-signed certificate for development — no port is invented, and the address is one to listen on: `0.0.0.0`, `::`, multicast and broadcast are refused. A Host on a network brings its own certificate and key, named by `auth.tls_cert_file` and `auth.tls_key_file` in the configuration; client certificates are verified against `auth.tls_ca_file` when a policy rule asks for it.

## What a Host refuses

- A data directory with files and no registry is not a Host's; it is refused, never adopted. Schema files and scripts stay beside a data directory, never inside it.
- The socket is refused inside the data directory, and directly in `/tmp` or `/var/tmp`.
- A database that another process holds — a running Host, or a command working on the directory — is refused by name; there is one writer per database.
- A profile whose session target is above 4096 is refused at start.

## Upgrading

IcelatteDB is in its alpha stage: a database written by one alpha may not open in the next. Before an upgrade, export every database (see [Backup and restore](../guides/backup-and-restore.md)) and read the `BREAKING` lines of the version's release notes. Removing a Host is removing its three directories — the data directory holds everything that was ever committed to it.

A Host made under the former name of the product keeps its databases: the files of a database carry no name, and this version serves, verifies, exports and imports them. Two things are not carried over. The directories of a layout are no longer looked for at their former paths: move them to the paths of this page, or name them with `--dir` or `--config`. An export made under the former name is refused by `import database`: import it with the former tool into a Host, serve that Host with this version, and export it again.
