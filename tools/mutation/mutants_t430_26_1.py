"""T-430.26.1 mutants: a reference is the kernel's alone to draw (DEC-77) —
the draw and the redraw, the floor a source is asked with, a source that
answers what is not a reference, the frame that carries the retired tag, the
order of a snapshot's cells, and a `node_ref`'s value by its address
(`engineering/ledgers/TASKS.md` T-430.26.1; SPEC-01 §19 DEC-77; SPEC-02
§12.67 (6), §12.71). Each oracle is the test that holds the rule the mutant
breaks, and runs wherever the suite runs.
"""

REFERENCE = ["cargo", "test", "-p", "icelatte-tx", "--test", "reference"]
DRAW = REFERENCE + ["a_draw_that_repeats"]
FLOOR = REFERENCE + ["replay_checkpoint_reopen"]
SERVE = ["cargo", "test", "-p", "icelatte", "--test", "serve", "wpt_7_7"]
CELLS = [
    "cargo", "test", "-p", "icelatte-cli", "--bin", "icelatte-cli",
    "the_scalars_follow",
]
VALUE = [
    "cargo", "test", "-p", "icelatte-cli", "--test", "acceptance",
    "a_node_ref_takes",
]

STATE = "crates/icelatte-tx/src/state.rs"
SERVE_RS = "crates/icelatte/src/serve.rs"
READ = "cli/src/read.rs"
SESSION = "cli/src/session.rs"

MUTANTS = [
    # -- the kernel draws, and draws again -----------------------------------
    # A held reference is not drawn again: one draw ends the attempt.
    ("K01", STATE,
     "        for _ in 0..4 {\n            let reference = (self.reference_source)",
     "        for _ in 0..1 {\n            let reference = (self.reference_source)",
     DRAW),
    # What is not a reference is taken.
    ("K02", STATE,
     "            if reference.is_nil() || !reference.is_version4() {",
     "            if false {",
     DRAW),
    # A reference a node holds is given to the next node.
    ("K03", STATE,
     "            if !self.arrays().holds_reference(&reference) {",
     "            if true {",
     DRAW),
    # A deleted node's reference is free to take.
    ("K04", STATE,
     "            if !self.arrays().holds_reference(&reference) {",
     "            if self.arrays().slot_of(&reference).is_none_or(|node| !self.arrays().is_alive(node)) {",
     DRAW),
    # The source is not asked with the floor.
    ("K05", STATE,
     "            let reference = (self.reference_source)(self.arrays().len() as u64).map_err(|e| {",
     "            let reference = (self.reference_source)(0).map_err(|e| {",
     FLOOR),
    # The failure does not say what the source did.
    ("K06", STATE,
     "                    format!(\"the source of references answered no reference: {e}\"),",
     "                    format!(\"the source of references answered: {e}\"),",
     DRAW),
    ("K07", STATE,
     "                        \"the source of references answered {}, which is not a reference: a UUID in version 4's layout, never the nil UUID\",",
     "                        \"the source of references answered {}, which is a reference: a UUID in version 4's layout, never the nil UUID\",",
     DRAW),
    ("K08", STATE,
     "            \"the source of references answered a reference a node holds four times\",",
     "            \"the source of references answered a reference a node holds three times\",",
     DRAW),
    # -- the frame that carries the retired tag ------------------------------
    # The tag is carried silently: the frame is taken.
    ("W01", SERVE_RS,
     "            if t.get(address_book::RETIRED_REFERENCE).is_some() {",
     "            if false {",
     SERVE),
    # The refusal does not name the tag.
    ("W02", SERVE_RS,
     "                    \"0x01C1 is no field of CREATE_NODE: a reference is the kernel's to draw, \\",
     "                    \"0x01C0 is no field of CREATE_NODE: a reference is the kernel's to draw, \\",
     SERVE),
    # -- the order of a snapshot's cells -------------------------------------
    # By the references' text.
    ("R01", READ,
     "        (place(node), attr).cmp(&(place(other), other_attr))",
     "        (*node, attr).cmp(&(*other, other_attr))",
     CELLS),
    # By the attribute alone.
    ("R02", READ,
     "        (place(node), attr).cmp(&(place(other), other_attr))",
     "        attr.cmp(other_attr)",
     CELLS),
    # -- a `node_ref`'s value by its address ---------------------------------
    # A bare address is not read.
    ("V01", SESSION,
     "                let address = literal.strip_prefix(\"node:\").unwrap_or(literal);",
     "                let address = literal.strip_prefix(\"node:\").unwrap_or(\"\");",
     VALUE),
    # The address is not resolved: every node is the first root.
    ("V02", SESSION,
     "                Ok(Value::NodeRef(self.resolve(address)?))",
     "                Ok(Value::NodeRef(self.resolve(Address(\"/pm/n1\".into()))?))",
     VALUE),
    # A `node_ref`'s value is read as a string's.
    ("V03", SESSION,
     "            AttrType::Scalar(ScalarType::NodeRef) => {",
     "            AttrType::Scalar(ScalarType::String) => {",
     VALUE),
]
