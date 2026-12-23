"""T-430.24 mutants: the reference of a node — the drawing, the view and the
decoding (`engineering/ledgers/TASKS.md` T-430.24; SPEC-01 §19 DEC-70 (1);
SPEC-02 §12.64; SPEC-03 §9.17). Each oracle is the test that holds the rule
the mutant breaks, and runs wherever the suite runs.
"""

REFERENCE = ["cargo", "test", "-p", "icelatte-tx", "--test", "reference"]
VALUE = ["cargo", "test", "-p", "icelatte-cli", "--test", "value_golden"]
CORE_TEXT = ["cargo", "test", "-p", "icelatte-core", "--lib", "the_text_form"]
CORE_DERIVED = ["cargo", "test", "-p", "icelatte-core", "--lib", "a_derived_reference"]
HANDLE = ["cargo", "test", "-p", "icelatte-wire", "--lib", "handle"]
NO_SLOT = ["cargo", "test", "-p", "icelatte", "--test", "wpt_sockets", "wpt_7_6"]

IDS = "crates/icelatte-core/src/ids.rs"
ARRAYS = "crates/icelatte-core/src/arrays.rs"
STATE = "crates/icelatte-tx/src/state.rs"
KERNEL = "crates/icelatte-tx/src/kernel.rs"
TABLE = "crates/icelatte-tx/src/reference.rs"
WIRE_HANDLE = "crates/icelatte-wire/src/handle.rs"

MUTANTS = [
    # -- the drawing ---------------------------------------------------------
    # A drawn reference keeps whatever layout its bits came with.
    ("D01", IDS,
     "        let v = (bits & !VERSION & !VARIANT) | (0x4 << 76) | (0x2 << 62);",
     "        let v = bits;", REFERENCE),
    # The operating system's source answers the same reference every time.
    ("D02", STATE,
     "        getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;",
     "        bytes[15] = 1;", REFERENCE),
    # A reference a node holds is given to the next creation too.
    ("D03", STATE,
     "        if let Some(holder) = self.arrays().slot_of(&reference) {",
     "        if let Some(holder) = None::<NodeId> {", REFERENCE),
    # A reference in another layout than version 4's is taken.
    ("D04", STATE,
     "        if !reference.is_version4() {",
     "        if false {", REFERENCE),
    # A seeded source ignores the floor: a reopened database draws what it
    # drew before.
    ("D05", STATE,
     "        let position = (*next).max(floor);",
     "        let position = *next;", REFERENCE),
    # A seeded source never advances: every creation draws one reference.
    ("D06", STATE,
     "        *next = position + 1;",
     "        *next = position;", REFERENCE),
    # A derived reference hears neither the type, the slot nor the parent.
    ("D07", IDS,
     "            ^ (u64::from(node_type) << 48)",
     "            ^ 0", CORE_DERIVED),
    ("D08", IDS,
     "            ^ (u64::from(slot) << 32)",
     "            ^ 0", CORE_DERIVED),
    ("D09", IDS,
     "        let p = parent.as_u128();",
     "        let p = 0u128;", CORE_DERIVED),
    # -- the view ------------------------------------------------------------
    # The inverse of the reference array is never filled.
    ("V01", ARRAYS,
     "        self.ref_index.insert(reference, id.0);",
     "        let _ = &reference;", REFERENCE),
    # A reference names the slot after the one that holds it.
    ("V02", ARRAYS,
     "        self.ref_index.get(reference).map(|&s| NodeId(s))",
     "        self.ref_index.get(reference).map(|&s| NodeId(s + 1))", REFERENCE),
    # The kernel finds a deleted node by its reference.
    ("V03", KERNEL,
     "            Some(slot) if self.state.arrays().is_alive(slot) => Ok(slot),\n            _ => Err(KernelError::new(\n                crate::error::codes::NOT_FOUND,\n                format!(\"no node has the reference {reference}\"),",
     "            Some(slot) if self.state.arrays().is_alive(slot) || true => Ok(slot),\n            _ => Err(KernelError::new(\n                crate::error::codes::NOT_FOUND,\n                format!(\"no node has the reference {reference}\"),", REFERENCE),
    # The table a surface resolves by takes no reference.
    ("V04", TABLE,
     "                table.by_reference.insert(*reference, slot as u32);",
     "                let _ = &reference;", NO_SLOT),
    # A command naming a deleted node resolves to its slot.
    ("V05", KERNEL,
     "        match state.arrays().slot_of(&self) {\n            Some(slot) if state.arrays().is_alive(slot) => Ok(slot),",
     "        match state.arrays().slot_of(&self) {\n            Some(slot) if state.arrays().is_alive(slot) || true => Ok(slot),", REFERENCE),
    # -- the decoding --------------------------------------------------------
    # The text of a reference is read whatever layout it names.
    ("C01", IDS,
     "        r.is_version4().then_some(r)",
     "        Some(r)", VALUE),
    # The text form is printed in upper case.
    ("C02", IDS,
     "            \"{:08x}-{:04x}-{:04x}-{:04x}-{:012x}\",",
     "            \"{:08X}-{:04X}-{:04X}-{:04X}-{:012X}\",", CORE_TEXT),
    # A handle's reference is read in any layout.
    ("C03", WIRE_HANDLE,
     "                if !reference.is_version4() {\n                    return Err(BadHandle::NotAReference(reference));",
     "                if false {\n                    return Err(BadHandle::NotAReference(reference));", HANDLE),
    # A reply's reference is read from any number of bytes but 16.
    ("C04", WIRE_HANDLE,
     "    if !reference.is_version4() {\n        return Err(BadHandle::NotAReference(reference));\n    }\n    Ok(reference)",
     "    if false {\n        return Err(BadHandle::NotAReference(reference));\n    }\n    Ok(reference)", HANDLE),
]
