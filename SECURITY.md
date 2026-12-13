# Security policy

## Supported versions

IcelatteDB is in its alpha stage. Only the most recent tagged release receives security fixes; an earlier alpha is not patched. A fix ships in the next release and is named in the [changelog](CHANGELOG.md).

## What is in scope

The components this repository ships: the server (`icelatte`), the command-line tool (`icelatte-cli`), the Rust client library (`icelatte-client`), the pooler (`icelatte-pooler`), the admin plane, and the Docker image under `docker/`.

In scope are, among others: an authentication or authorization bypass; a way to read or write outside what a subject's grants allow; a denial of service reachable from the network; a crash that corrupts a database, or a recovery that loses or alters committed data; an injection into a generated file or a log; a secret written where it must not be.

Out of scope: changes of the on-disk format between alpha versions (announced as `BREAKING` lines in the changelog); a deployment that runs the server as root, exposes a data directory to untrusted users, or uses the self-signed development certificate on a network; vulnerabilities in third-party dependencies with no reachable path through IcelatteDB (report those to the dependency's maintainers).

## Reporting a vulnerability

**Do not open a public issue for a security problem.**

Report it privately, through GitHub's private vulnerability reporting: the repository's *Security* tab, then *Report a vulnerability*. If that route is unavailable, open an issue that says only that a private report is wanted, and a maintainer replies with a channel.

A useful report states:

- the version (`icelatte --version`) and the platform;
- the component and the configuration — listener, policy table, TLS mode — needed to reach the problem;
- the steps that reproduce it, or a proof of concept;
- the impact as it is understood: what an attacker gains, and what they need to start with.

### What happens next

1. The report is acknowledged and confirmed, and a maintainer keeps the reporter informed.
2. A fix is prepared on a private branch and released; the reporter is told ahead of the release so that a coordinated announcement is possible.
3. The release notes describe the problem and credit the reporter, unless the reporter asks not to be named.

Reports are handled in the order of their severity and the number of deployments they affect; there is no fixed time in which a fix is promised.

## Hardening a deployment

The documentation describes what a deployment is responsible for: [Security and grants](docs/concepts/security-and-grants.md), [Installation](docs/getting-started/installation.md), and the `auth.*` keys in [Configuration keys](docs/reference/config-keys.md).
