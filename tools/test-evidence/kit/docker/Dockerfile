# IcelatteDB server and client image, {{VERSION}} (ARCHITECTURE §2; DEC-49;
# docs/INSTALLATION.md §5.5).
#
# Layout inside the container (FHS / DEC-49):
#   /usr/bin/icelatte       the Host server binary
#   /usr/bin/icelatte-cli   the client and embedded CLI tool
#   /etc/icelatte           host configuration (config.toml, policies.toml, identity.toml)
#   /var/lib/icelatte       persistent data (databases, registry, secrets.toml, tls/)
#   /run/icelatte           runtime files (icelatte.sock, icelatte.pid)
#
# Build from the package root:
#   docker build -f docker/Dockerfile -t icelatte:{{VERSION}} .
FROM debian:trixie-slim

RUN useradd --system --home-dir /var/lib/icelatte --shell /usr/sbin/nologin icelatte \
    && mkdir -p /etc/icelatte /var/lib/icelatte /run/icelatte /work \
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
