# IcelatteDB

A multi-graph, schema-typed, stateful graph database with scalar and vector
attributes and deterministic derived state, by Emergenta.

IcelatteDB keeps things that have a state (tasks, orders, servers, documents
under review) in typed graphs and moves that state only through declared
transitions. Everything else is derived. A database is one journal, and
replaying it rebuilds the same state every time.

**Stage: alpha.** A database written by one version may not open in the next.
Read the release notes before upgrading.

## Start a Host

One command, with a password for the first user. An empty volume is
initialized on the first start:

```sh
docker run -d --name icelatte \
  -e ICELATTE_INIT_PASSWORD=change-me \
  -v icelatte-data:/var/lib/icelatte \
  -v icelatte-config:/etc/icelatte \
  icelattedb/icelatte:0.1.0-alpha.3
```

Run the command-line tool inside the container:

```sh
docker exec -e ICELATTE_PASSWORD=change-me \
  -e ICELATTE_URL="icelatte://admin@/demo?host=/run/icelatte/icelatte.sock" \
  icelatte icelatte-cli status
```

## Over TCP

A tool outside the container connects over TCP with STARTTLS. Publish the port
and set it for the image:

```sh
docker run -d --name icelatte \
  -e ICELATTE_INIT_PASSWORD=change-me \
  -e ICELATTE_TCP_PORT=7432 \
  -p 127.0.0.1:7432:7432 \
  -v icelatte-data:/var/lib/icelatte \
  -v icelatte-config:/etc/icelatte \
  icelattedb/icelatte:0.1.0-alpha.3
```

For a server and a client container in one stack, use the Compose file in the
repository: [`docker/compose.yaml`](https://github.com/icelatte-io/icelatte/blob/main/docker/compose.yaml).

## Tags

| Tag | What it is |
|---|---|
| `0.1.0-alpha.3`, `v0.1.0-alpha.3` | That release |
| `0.1.0-alpha.3-dev` | The same image with `curl`, for debugging |
| `edge` | The newest build of the main branch. Not a release |

There is no `latest` tag before the first stable release: name the version in
every command.

The same image is on GitHub, under the same tags:
`ghcr.io/icelatte-io/icelatte`.

## Settings

| Variable | Meaning |
|---|---|
| `ICELATTE_INIT_PASSWORD` | Required on an empty volume: the password of the first user. Removed from the server's environment after the initialization |
| `ICELATTE_INIT_PASSWORD_FILE` | A file that holds that password, instead of the variable |
| `ICELATTE_DATABASE` | The first database. `demo` by default |
| `ICELATTE_SUBJECT` | The first user. `admin` by default |
| `ICELATTE_PROFILE` | The configuration profile. `dev` by default |
| `ICELATTE_TCP_PORT` | The TCP port to listen on. Without it the Host listens on its Unix socket only |

| Volume | What it holds |
|---|---|
| `/var/lib/icelatte` | The data: the databases, the users, the TLS certificate |
| `/etc/icelatte` | The configuration |
| `/run/icelatte` | Runtime files: the socket and the pid file |

The server runs as the user `icelatte`, never as root. There is no shell in
the default image except for the entrypoint's; the `-dev` tags add `curl`.
The image is built on Alpine for `linux/amd64` and `linux/arm64`.

## Documentation

- [Installation](https://github.com/icelatte-io/icelatte/blob/main/docs/getting-started/installation.md)
- [Quickstart](https://github.com/icelatte-io/icelatte/blob/main/docs/getting-started/quickstart.md)
- [Releases](https://github.com/icelatte-io/icelatte/releases)

## License

Apache-2.0
