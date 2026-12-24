"""T-430.25.2 mutants: a node's path and its alias, read by reference
(`engineering/ledgers/TASKS.md` T-430.25.2; SPEC-02 §12 entry 69, DEC-74) —
the path on `NODE_READ`'s ACK, the `ALIAS_OF` read with its refusals, and
what a terminal shows beside a reference. Each oracle is the test that holds
the rule the mutant breaks, and runs wherever the suite runs.
"""

NAMING = ["cargo", "test", "-p", "icelatte-tx", "--test", "naming"]
WIRE = ["cargo", "test", "-p", "icelatte-wire", "--test", "reads_wpt8"]
GOLDEN = ["cargo", "test", "-p", "icelatte-wire", "--test", "registry_golden"]
SERVE = ["cargo", "test", "-p", "icelatte", "--test", "serve", "wpt_8_7"]
DUAL = ["cargo", "test", "-p", "icelatte-cli", "--test", "client_mode", "the_path_rides"]
TERM = [
    "cargo", "test", "-p", "icelatte-cli", "--test", "presentation",
    "on_a_terminal_a_node",
]

TX_READ = "crates/icelatte-tx/src/read.rs"
KERNEL = "crates/icelatte-tx/src/kernel.rs"
WIRE_READS = "crates/icelatte-wire/src/reads.rs"
WIRE_FRAME = "crates/icelatte-wire/src/frame.rs"
SERVE_SRC = "crates/icelatte/src/serve.rs"
CLIENT_READ = "crates/icelatte-client/src/read.rs"
CLI_READ = "cli/src/read.rs"
CLI_OUTPUT = "cli/src/output.rs"

MUTANTS = [
    # -- the path on NODE_READ ----------------------------------------------
    # A node's path is answered empty.
    ("P01", TX_READ,
     "    let path = state.path_of(node)?;",
     "    let path = String::new();", NAMING),
    # The path the kernel answered is not the one on the wire.
    ("P02", WIRE_READS,
     "    t.put_str(crate::handle::address_book::PATH, path);",
     "    t.put_str(crate::handle::address_book::PATH, \"\");", WIRE),
    # The path is derived from the node's place, not from its names.
    ("P03", TX_READ,
     "    let path = state.path_of(node)?;",
     "    let path = state.path_of(arrays.parent_of(node).unwrap_or(node))?;", NAMING),
    # -- the ALIAS_OF read ---------------------------------------------------
    # The node whose alias is read is not checked for reading.
    ("A02", KERNEL,
     "            Read::AliasOf { node } => (\"ALIAS_OF\", vec![Resource::Node(*node)]),",
     "            Read::AliasOf { node } => (\"ALIAS_OF\", vec![]),", NAMING),
    # Every node is answered without an alias.
    ("A03", KERNEL,
     "                    .alias_of(&reference)\n                    .map(|alias| {",
     "                    .alias_of(&reference)\n                    .filter(|_| false)\n                    .map(|alias| {", NAMING),
    # The alias is looked up for another node.
    ("A05", KERNEL,
     "                let reference = self.state.reference_of(*node)?;",
     "                let reference = NodeRef::from_random_bits(0);", NAMING),
    # The alias is read from the address book of another alias.
    ("A06", WIRE_READS,
     "    if let Some(alias) = alias {\n        t.put_str(crate::handle::address_book::ALIAS, alias);",
     "    if let Some(alias) = alias.filter(|_| false) {\n        t.put_str(crate::handle::address_book::ALIAS, alias);", WIRE),
    # The ACK carries the alias of the address, not of the node.
    ("A07", SERVE_SRC,
     "        ReadReply::Alias(alias) => ack(reads::alias_payload(alias.as_ref().map(Key::as_str)))?,",
     "        ReadReply::Alias(_) => ack(reads::alias_payload(None))?,", SERVE),
    # `ALIAS_OF` is not a read.
    ("A08", SERVE_SRC,
     "            | FrameType::AliasOf\n",
     "", SERVE),
    # Its frame type is another number.
    ("A09", WIRE_FRAME,
     "            FrameType::AliasOf => 0x3A,",
     "            FrameType::AliasOf => 0x3B,", GOLDEN),
    # The read is counted as another one.
    ("A10", KERNEL,
     "            Read::AliasOf { .. } => ReadKind::AliasOf,",
     "            Read::AliasOf { .. } => ReadKind::NodeRead,", NAMING),
    # -- the client ----------------------------------------------------------
    # The alias read over the wire is dropped.
    ("C01", CLIENT_READ,
     "        .map(str::to_string))",
     "        .map(|_| String::new()))", DUAL),
    # The labels read pipelined carry no alias.
    ("C02", CLIENT_READ,
     "        labels.push((alias, read.path));",
     "        labels.push((None, read.path));", DUAL),
    # -- what a terminal shows -----------------------------------------------
    # A terminal is not annotated; a pipe is.
    ("T02", CLI_READ,
     "    if !out.is_terminal() || out.is_json() {",
     "    if out.is_terminal() {", DUAL),
    # A table's nodes are not annotated.
    ("T03", CLI_READ,
     "            .flat_map(|n| [Some(n.node), n.parent])",
     "            .flat_map(|n| [Some(n.node), n.parent].into_iter().filter(|_| false))", DUAL),
    # A record's node is not annotated.
    ("T04", CLI_READ,
     "        [Some(view.node), view.parent].into_iter().flatten(),",
     "        [Some(view.node), view.parent].into_iter().flatten().filter(|_| false),", DUAL),
    # Nothing is shown beside a reference.
    ("T05", CLI_OUTPUT,
     "        Some(beside) if !beside.is_empty() =>",
     "        Some(beside) if beside.is_empty() =>", TERM),
    # No alias is said to be `none` in JSON Lines, and `null` in text.
    ("T06", CLI_READ,
     "        None if out.is_json() => none,",
     "        None if !out.is_json() => none,", DUAL),
]
