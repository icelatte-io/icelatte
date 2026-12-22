"""T-430.16 mutants: `HISTORY` of a node that is not there is `NOT_FOUND`,
naming the node — the guard in `Kernel::read_inner` (`crates/icelatte-tx/src/
kernel.rs`; DEC-69, SPEC-02 §12.63). The oracle is the kernel test that asks
`NODE_READ`, `BLOCKERS` and `HISTORY` of a node that is not there and holds
the code, the words and the LSN.
"""

TEST = ["cargo", "test", "-p", "icelatte-tx", "--test", "kernel_read_path", "a_read_that_names"]
KERNEL = "crates/icelatte-tx/src/kernel.rs"

MUTANTS = [
    # No guard: an empty history answers, as before.
    ("K01", KERNEL, "                if !self.state.arrays().is_alive(*node) {\n                    return Err(KernelError::new(\n                        codes::NOT_FOUND,\n                        \"node must exist\",\n                        format!(\"node {} not found\", node.0),", "                if false {\n                    return Err(KernelError::new(\n                        codes::NOT_FOUND,\n                        \"node must exist\",\n                        format!(\"node {} not found\", node.0),", TEST),
    # Another code.
    ("K02", KERNEL, "                        codes::NOT_FOUND,\n                        \"node must exist\",\n                        format!(\"node {} not found\", node.0),", "                        codes::INVALID_KEY,\n                        \"node must exist\",\n                        format!(\"node {} not found\", node.0),", TEST),
    # The node is not named.
    ("K03", KERNEL, "                        format!(\"node {} not found\", node.0),", "                        format!(\"a node not found\"),", TEST),
]
