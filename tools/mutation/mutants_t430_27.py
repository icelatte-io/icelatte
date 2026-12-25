"""T-430.27 mutants: unique values, `none`, and the holders (SPEC-01 §19
DEC-70 (5)–(7); SPEC-03 §9.17 (d)) — the scope's group, the batch's own
writes, a cell overwriting itself, the code of the refusal; the rules `none`
meets; the record's effect; the holders' refusal, its count and its five; the
tightening's guard; and the tombstone over a part's cell. Each oracle is the
test that holds the rule the mutant breaks, and runs wherever the suite runs.
"""

UNIQUE = ["cargo", "test", "-p", "icelatte-tx", "--test", "unique_none"]
SCOPES = UNIQUE + ["a_second_holder"]
NONE = UNIQUE + ["none_clears"]
HOLDERS = UNIQUE + ["a_node_that_others"]
TIGHT = UNIQUE + ["the_tightening"]
COLUMN = UNIQUE + ["a_cleared_cell_is_absent"]
MOVERS = UNIQUE + ["a_moved_node"]
CLIENT = [
    "cargo", "test", "-p", "icelatte-cli", "--test", "client_mode",
    "none_a_duplicate",
]

STATE = "crates/icelatte-tx/src/state.rs"
READ = "crates/icelatte-tx/src/read.rs"

MUTANTS = [
    # -- the uniqueness rule -------------------------------------------------
    # An attribute without a scope is ruled anyway.
    ("U01", STATE,
     "        if group == UniqueGroup::None {",
     "        if false {",
     TIGHT),
    # Two writes of one command are not compared.
    ("U02", STATE,
     "        if !seen.insert((attr.clone(), group, key.clone())) {",
     "        if false {",
     SCOPES),
    # A cell overwriting itself is a second holder.
    ("U03", STATE,
     "            if writer == Some(holder) && at.0 == k {",
     "            if false {",
     SCOPES),
    # Every node is in the roots' group.
    ("U04", STATE,
     "                parent: self.arrays().parent_of(node).map(|p| p.0),",
     "                parent: None,",
     SCOPES),
    # Every vector is one node's.
    ("U05", STATE,
     "            UniqueScope::Node => UniqueGroup::Node(node.0),",
     "            UniqueScope::Node => UniqueGroup::Node(0),",
     SCOPES),
    # Every key is the first.
    ("U06", STATE,
     "            UniqueScope::SharedKey => UniqueGroup::AtKey(k),",
     "            UniqueScope::SharedKey => UniqueGroup::AtKey(0),",
     SCOPES),
    # The refusal is not ALREADY_EXISTS.
    ("U07", STATE,
     "                    codes::ALREADY_EXISTS,\n                    format!(\"`{attr}` is unique ({said}): {shown}\"),",
     "                    codes::SCHEMA,\n                    format!(\"`{attr}` is unique ({said}): {shown}\"),",
     SCOPES),
    # -- what `none` meets ---------------------------------------------------
    # A required reference is cleared.
    ("N01", STATE,
     "        if def.required {",
     "        if false {",
     NONE),
    # A cell of another type is cleared.
    ("N02", STATE,
     "        if !matches!(\n            def.attr_type,\n            AttrType::Scalar(icelatte_schema::entities::ScalarType::NodeRef)\n        ) {",
     "        if false && !matches!(\n            def.attr_type,\n            AttrType::Scalar(icelatte_schema::entities::ScalarType::NodeRef)\n        ) {",
     NONE),
    # The record changes nothing.
    ("N03", STATE,
     "                self.clear_cell(node.0, attr, lsn)?;",
     "                let _ = (node, attr, lsn);",
     NONE),
    # -- the holders ---------------------------------------------------------
    # A referenced node is deleted.
    ("H01", STATE,
     "        if !holders.is_empty() {",
     "        if false {",
     HOLDERS),
    # Six are shown.
    ("H02", STATE,
     "            for (holder, attr) in holders.iter().take(HOLDERS_SHOWN) {",
     "            for (holder, attr) in holders.iter().take(HOLDERS_SHOWN + 1) {",
     HOLDERS),
    # A holder inside the subtree holds the delete.
    ("H03", STATE,
     "                if !self.arrays().is_alive(node) || targets.contains(&node) {",
     "                if !self.arrays().is_alive(node) {",
     CLIENT),
    # -- the tightening ------------------------------------------------------
    # A tightening with duplicates is taken.
    ("T01", STATE,
     "                    if duplicates > 0 {",
     "                    if false {",
     TIGHT),
    # `none` is guarded like a scope.
    ("T02", STATE,
     "        if scope == UniqueScope::None {",
     "        if false {",
     TIGHT),
    # -- a tombstone over a part's cell --------------------------------------
    # The part's cell stands under the tombstone.
    ("R01", READ,
     "            cells.retain(|(k, _, _)| !staged.get(k).is_some_and(|(_, value)| value.is_none()));",
     "            cells.retain(|_| true);",
     COLUMN),
    # -- a move meets the new parent's group ---------------------------------
    # A moved node's values are not checked.
    ("M01", STATE,
     "                self.check_unique_at(\n                    Some(node),\n                    &attr,\n                    UniqueScope::Parent,\n                    group,",
     "                self.check_unique_at(\n                    Some(node),\n                    &attr,\n                    UniqueScope::Parent,\n                    UniqueGroup::None,",
     MOVERS),
]
