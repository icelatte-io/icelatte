---
title: Vector telemetry
description: Samples stored as vectors — rows and single cells, a dense and a temporal key axis, key-aligned cursors, the cursor kernels.
slug: tutorials/vector-telemetry
category: tutorials
features: vector-series
---

# Vector telemetry

A node in IcelatteDB carries scalars — one value each — and vectors: sequences of cells along the node's key axis. This tutorial stores samples on the nodes they belong to and reads them back with cursors: one attribute at a time, several aligned on the key, and folded by a kernel into one value per node.

It continues the [Quickstart](../getting-started/quickstart.md): a Host is running and `ICELATTE_URL` names a database. The files are under `examples/telemetry/` in the repository, and `examples/run.sh` runs the tutorial against a Host and checks its answers.

## The schema

`examples/telemetry/schema.txt`:

<!-- include: examples/telemetry/schema.txt -->
```icelatte-schema
graph create ops "Operations"
key-type create ordinal dense ordinal
key-type create clock sparse temporal
attr create hostname string
attr create cpu vector<f64>
attr create mem_mib vector<i64>
attr create errors vector<i64> --monotonicity increasing
attr create latency_ms vector<i64>
set create host_meta scalar hostname
set create samples table cpu mem_mib errors
set create probes table latency_ms
model create host_flow endless --initial up up
transition add bounce --model host_flow --from up --to up --actor human
node-type create host "Host" --model host_flow --key-type ordinal --set host_meta --set samples
node-type create probe "Probe" --model host_flow --key-type clock --set host_meta --set probes
```

- A vector attribute is declared `vector<T>`; its cells all have type `T`.
- Vector attributes are grouped in a `table` set — `samples` holds the three time series of a host, and `append rows` writes to a whole set at once.
- **Every node type has exactly one key type**, and all the vectors of a node share that axis and line up on it. `Host` uses a dense ordinal axis — a counter that starts at 0 — and `Probe` a sparse temporal axis, where each cell's key is a point in time given explicitly.
- `host_flow` is an `endless` model: a host goes up and down and up again, so its state may cycle.

Apply it to a fresh database:

```sh
icelatte-cli create database telemetry
icelatte-cli --connect "icelatte://admin@127.0.0.1:7432/telemetry?tls=verify_full&tls_ca=./my-host/tls/server-cert.pem" \
    apply schema examples/telemetry/schema.txt
```

Below, `icelatte-cli` stands for the connection to `telemetry`.

## Samples as rows

`examples/telemetry/samples.txt` is the tutorial as one script:

<!-- include: examples/telemetry/samples.txt -->
```icelatte-script
# The hosts are named — `web_1` and `edge_1` — and given the references
# `00000000-0000-4000-8000-000000000001` and `00000000-0000-4000-8000-000000000002`.
create node web_1 of type host in graph ops with reference 00000000-0000-4000-8000-000000000001 set hostname 'web-1'
append rows to /ops/web_1 in samples rows ( ( cpu 0.12, mem_mib 40 ), ( cpu 0.30, mem_mib 44 ), ( cpu 0.05, mem_mib 41, errors 1 ) )
read node /ops/web_1
cursor of column cpu
cursor of key type ordinal showing cpu, mem_mib, errors
cursor of column cpu with kernel latest
cursor of column cpu with kernel top 2 greatest
cursor of column cpu with kernel aggregate avg
cursor of column errors with kernel aggregate sum
append cells to /ops/web_1 cpu values ( 0.9, 0.7 )
cursor of key type ordinal showing cpu, mem_mib where cpu from 0.1 to 0.5
create node edge_1 of type probe in graph ops with reference 00000000-0000-4000-8000-000000000002 set hostname 'edge-1'
append cells to /ops/edge_1 latency_ms for keys ( 1000000, 1500000, 2000000 ) values ( 42, 55, 38 )
cursor of column latency_ms
```

```sh
icelatte-cli apply schema examples/telemetry/schema.txt   # once, as above
icelatte-cli script examples/telemetry/samples.txt
```

The second line appends three rows to the host's `samples`: each row is a parenthesised list of `<scalar> <value>` pairs, the rows separated by commas, and a row may leave attributes out — the third row has no `mem_mib`, and only the third has `errors`. Where a vector has no cell at a row's key, the place is absent.

`read node` shows each vector's length, its key range and a preview of its first and last cells:

```sh
icelatte-cli read node 00000000-0000-4000-8000-000000000001
```

```text
node    00000000-0000-4000-8000-000000000001
graph   ops
type    host
state   up
epoch   10
parent
scalars:
attr      value
hostname  "web-1"
vectors:
attr     count  first_k  last_k  head                 tail
cpu      3      0        2       0:0.12 1:0.3 2:0.05  0:0.12 1:0.3 2:0.05
errors   1      2        2       2:1                  2:1
mem_mib  3      0        2       0:40 1:44 2:41       0:40 1:44 2:41
```

`errors` has one cell, at key 2: it was written with the third row only.

## Reading one vector

A column cursor lists every cell of one attribute — the node, the key, the log sequence number of the cell and its value:

```sh
icelatte-cli cursor of column cpu
```

```text
node                                  k  lsn  value
00000000-0000-4000-8000-000000000001  0  92   0.12
00000000-0000-4000-8000-000000000001  1  92   0.3
00000000-0000-4000-8000-000000000001  2  92   0.05
```

(Log sequence numbers differ from run to run.)

## Reading several, aligned on the key

A key-aligned cursor reads the vectors of one key type together and returns one row per key, with each present cell as `value@lsn` and an absent one empty:

```sh
icelatte-cli cursor of key type ordinal showing cpu, mem_mib, errors
```

```text
node                                  k  cpu       mem_mib  errors
00000000-0000-4000-8000-000000000001  0  0.12@92   40@92
00000000-0000-4000-8000-000000000001  1  0.3@92    44@92
00000000-0000-4000-8000-000000000001  2  0.05@92   41@92    1@92
```

Every cursor is one ascending sequence of `(node, key)` over every graph, so vectors of different nodes come out node by node.

## Folding a node's cells: the kernels

A kernel turns each node's cells into the rows a report needs, instead of listing them:

```sh
icelatte-cli cursor of column cpu with kernel latest        # the cell with the greatest key
```

```text
node                                  k  lsn  value
00000000-0000-4000-8000-000000000001  2  92   0.05
```

```sh
icelatte-cli cursor of column cpu with kernel top 2 greatest     # the two greatest cells
```

```text
node                                  k  lsn  value
00000000-0000-4000-8000-000000000001  1  92   0.3
00000000-0000-4000-8000-000000000001  2  92   0.05
```

```sh
icelatte-cli cursor of column cpu with kernel aggregate avg       # one value per node
```

```text
node                                  k  lsn  value
00000000-0000-4000-8000-000000000001  2  92   0.15666666666666665
```

```sh
icelatte-cli cursor of column errors with kernel aggregate sum
```

```text
node                                  k  lsn  value
00000000-0000-4000-8000-000000000001  2  92   1
```

The kernels are `latest`, `top <n> greatest`, `top <n> least` and `aggregate <sum|avg|min|max|count|first|latest>`. `sum` and `avg` need a numeric attribute; a sum that does not fit its type is refused `LIMIT_EXCEEDED`.

## More cells, and a filter

`append cells` appends to one attribute; without `for keys` each value takes the next key:

```sh
icelatte-cli append cells to 00000000-0000-4000-8000-000000000001 cpu values ( 0.9, 0.7 )
```

```sh
icelatte-cli cursor of column cpu
```

```text
node                                  k  lsn  value
00000000-0000-4000-8000-000000000001  0  92   0.12
00000000-0000-4000-8000-000000000001  1  92   0.3
00000000-0000-4000-8000-000000000001  2  92   0.05
00000000-0000-4000-8000-000000000001  3  306  0.9
00000000-0000-4000-8000-000000000001  4  306  0.7
```

A key-aligned cursor filters per column with `where <attr> from <min> to <max>`, read before the other columns:

```sh
icelatte-cli cursor of key type ordinal showing cpu, mem_mib where cpu from 0.1 to 0.5
```

```text
node                                  k  cpu       mem_mib
00000000-0000-4000-8000-000000000001  0  0.12@92   40@92
00000000-0000-4000-8000-000000000001  1  0.3@92    44@92
```

## A temporal axis

A `Probe` has a sparse temporal key type: each cell's key is a timestamp in microseconds, given explicitly, and it must be above the vector's last key — an append below it is refused `NOT_APPENDABLE`:

```sh
icelatte-cli append cells to 00000000-0000-4000-8000-000000000002 latency_ms for keys ( 1000000, 1500000, 2000000 ) values ( 42, 55, 38 )
```

```text
node  00000000-0000-4000-8000-000000000002
set   true
```

```sh
icelatte-cli cursor of column latency_ms
```

```text
node                                  k        lsn  value
00000000-0000-4000-8000-000000000002  1000000  108  42
00000000-0000-4000-8000-000000000002  1500000  108  55
00000000-0000-4000-8000-000000000002  2000000  108  38
```

## Going further

- [The data model](../concepts/data-model.md) — scalar and vector attributes and the key axis.
- [The command line and the shell](../guides/cli-and-shell.md) — selectors, key ranges, value ranges and paged cursors.
- [Metrics](../reference/metrics.md) — what the database counts about itself.
