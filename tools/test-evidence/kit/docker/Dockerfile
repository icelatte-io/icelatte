# IcelatteDB command-line tool, {{VERSION}} — the whole product in one file.
# A database is a directory: keep it on a volume (/data) and it persists.
# Build from the package root:  docker build -f docker/Dockerfile -t icelatte-cli:{{VERSION}} .
FROM debian:bookworm-slim

COPY icelatte-cli /usr/local/bin/icelatte-cli
COPY docker/entrypoint.sh /usr/local/bin/icelatte-entry
RUN chmod +x /usr/local/bin/icelatte-entry && mkdir -p /data /work

# The database lives here.
VOLUME /data
# Mount this package's examples/ at /work (read-only) to run them.
WORKDIR /work

# /data and the dev profile are given for you; everything else is the command.
ENTRYPOINT ["/usr/local/bin/icelatte-entry"]
CMD ["--help"]
