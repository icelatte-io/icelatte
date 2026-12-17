# syntax=docker/dockerfile:1
# IcelatteDB server and client image, {{VERSION}}.
#
# Layout inside the container:
#   /usr/bin/icelatte       the Host server binary
#   /usr/bin/icelatte-cli   the client and embedded CLI tool
#   /etc/icelatte           host configuration (config.toml, policies.toml, identity.toml)
#   /var/lib/icelatte       persistent data (databases, registry, secrets.toml, tls/)
#   /run/icelatte           runtime files (icelatte.sock, icelatte.pid)
#
# The binaries are the release's — static, built for the image's platform —
# and are copied in by the build's context: nothing is compiled here. The
# default stage is the image a release publishes; the stage `dev` adds the
# tools of a debugging session.
#
# Build from a directory that holds the two binaries beside docker/:
#   docker build -f docker/Dockerfile -t icelatte:{{VERSION}} .
ARG ALPINE=3.25

FROM alpine:${ALPINE} AS runtime

RUN mkdir -p /etc/icelatte /var/lib/icelatte /run/icelatte /work \
    && addgroup -S icelatte \
    && adduser -S -D -H -h /var/lib/icelatte -s /sbin/nologin -G icelatte icelatte \
    && chown icelatte:icelatte /etc/icelatte /var/lib/icelatte /run/icelatte \
    && chmod 0755 /etc/icelatte /run/icelatte \
    && chmod 0700 /var/lib/icelatte

COPY icelatte /usr/bin/icelatte
COPY icelatte-cli /usr/bin/icelatte-cli
COPY docker/entrypoint.sh /usr/local/bin/icelatte-entrypoint
RUN chmod 0755 /usr/bin/icelatte /usr/bin/icelatte-cli /usr/local/bin/icelatte-entrypoint

VOLUME ["/var/lib/icelatte", "/etc/icelatte"]
WORKDIR /work
USER icelatte

HEALTHCHECK --interval=2s --timeout=2s --start-period=5s --retries=15 \
    CMD test -S /run/icelatte/icelatte.sock && kill -0 "$(cat /run/icelatte/icelatte.pid)"

ENTRYPOINT ["/usr/local/bin/icelatte-entrypoint"]
CMD ["serve"]

# The debugging image: the release's, and a shell's tools (`--target dev`).
FROM runtime AS dev
USER root
RUN apk add --no-cache curl ca-certificates
USER icelatte

# The default stage, last: the image a release publishes.
FROM runtime
