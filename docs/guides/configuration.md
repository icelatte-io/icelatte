---
title: Configuration
description: Profiles and configuration files — how a Host finds its configuration, what a file must hold, how a file is written and checked, and how a change is applied.
slug: guides/configuration
category: guides
---

# Configuration

A Host is configured by one TOML file with seven sections and sixty-five keys. **Nothing has a default inside a file**: a file holds every key, and a missing or misspelled one is refused by name when the file is read. What differs between a laptop and a server is which *profile* a file starts from.

## Profiles

Four profiles ship, each a complete configuration of the system layout:

| Profile | For |
|---|---|
| `dev` (default) | One laptop and a fast inner loop |
| `laptop` | A developer's machine |
| `server` | A production host behind a pooler |
| `analytics` | Vector-heavy analytics |

A profile names its data directory — `--dir <dir>` overrides it. Every command takes one with `--profile <name>`. `icelatte init` writes `dev` when no `--profile` is named, and the Docker image does the same; the file it writes is the configuration from then on — a running Host has no profile, it has the file.

```sh
icelatte config show laptop        # the profile as a TOML file
icelatte config autodetect         # a configuration tuned to the machine it runs on
icelatte config validate host.toml # the strict check
```

## A configuration file

To write a file, print a profile and change what is needed:

```sh
icelatte config show server > host.toml
icelatte config validate host.toml
icelatte serve --config host.toml
icelatte-cli --config host.toml --db demo status
```

`config validate` answers in one line for a file it can read, and names the key for one it cannot:

```sh
icelatte config validate host.toml
```

```text
config OK: host.toml
```

```sh
icelatte config validate host.toml
```

```text
config INVALID: host.toml
parameter `network.keepalive_interval_ms` = 5 ms outside safety clamp [100, 3600000] ms
```

```sh
icelatte config validate host.toml
```

```text
config INVALID: host.toml
unknown field `keepalive_missis`, expected one of `max_frame_bytes`, `credit_frames`, … (in section `[network]`)
```

A value outside its range is never corrected silently. `examples/audit-log.toml`, in the repository and in a release package, is an annotated file to start from: the `dev` profile with its log written as JSON to a file. Every key, its range and what it does is in [Configuration keys](../reference/config-keys.md).

## Where the configuration is found

With neither `--profile` nor `--config`, the configuration is the first found of:

1. `--config <file>`
2. `ICELATTE_CONFIG=<file>`
3. `/etc/icelatte/config.toml`
4. `~/.config/icelatte/config.toml`

Nothing is merged, and no profile is read in place of a file — `serve` takes no profile by default: when nothing is found, every place tried is named. With `--dir <dir>` alone — the portable layout — the file beside the data (`<dir>/config.toml`) is taken when it is there. The Host's log says which configuration it took (`host.config`).

## Paths

**A relative path in a configuration file is relative to the directory of that file** — for `icelatte serve` and for `icelatte-cli`, from any working directory. The files of the data directory are named absolutely, except in the portable layout, where the data sits beside the file.

## Applying a change

`icelatte serve` reads its configuration once, at start. After a change to any key, restart the Host; `icelatte-cli` reads the configuration on every run.

A few keys belong to a class a *running listener* may take from a reload without a restart — the keepalive, the credit windows, the authentication cooldown, the metrics interval, the log level and the slow-cursor threshold. The reference marks them `live`.

The three `auth` files below are different: their paths are fixed at start, but their **content is read again when the file changes** — a subject created with `icelatte-cli create user` while the Host runs authenticates on the next connection. A replacement that does not load (malformed, or readable by other users) changes nothing: the previous content stays in force and a warning names the file. The admin plane's `ReloadPolicyTable` re-reads all three together; see [Security and grants](../concepts/security-and-grants.md).

## What the `auth` files are

Three keys name files the policy depends on: `auth.policy_table_path` (who may authenticate, and how), `auth.verifier_path` (the subjects' password verifiers) and `auth.identity_map_path` (peer credentials and certificate names to subjects). Their forms are described in [Security and grants](../concepts/security-and-grants.md). The TLS material is named by `auth.tls_cert_file`, `auth.tls_key_file` and `auth.tls_ca_file`.
