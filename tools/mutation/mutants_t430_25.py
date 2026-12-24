"""T-430.25 mutants: the name, the alias, the path and the session context
(`engineering/ledgers/TASKS.md` T-430.25; SPEC-01 §19 DEC-70 (2)–(4); SPEC-02
§12.65–§12.66) — the resolution of an address, and the views it reads and the
journal rebuilds. Each oracle is the test that holds the rule the mutant
breaks, and runs wherever the suite runs.
"""

NAMING = ["cargo", "test", "-p", "icelatte-tx", "--test", "naming"]
SERVE = ["cargo", "test", "-p", "icelatte", "--test", "serve", "wpt_7_7"]

STATE = "crates/icelatte-tx/src/state.rs"
KERNEL = "crates/icelatte-tx/src/kernel.rs"
ARRAYS = "crates/icelatte-core/src/arrays.rs"
SNAPSHOT = "crates/icelatte-storage/src/snapshot.rs"

MUTANTS = [
    # -- the resolution ------------------------------------------------------
    # `@` names nothing.
    ("R01", STATE,
     "            return match self.aliases.get(alias) {",
     "            return match self.aliases.get(\"_no_such_alias_\") {", NAMING),
    # An alias outside the key grammar is looked up, not refused.
    ("R02", STATE,
     "            Key::parse(alias).map_err(|_| {",
     "            Key::parse(\"key\").map_err(|_| {", NAMING),
    # A relative path ignores the base.
    ("R03", STATE,
     "                Some(slot) if self.arrays().is_alive(slot) => Place::Node(slot),",
     "                Some(slot) if self.arrays().is_alive(slot) => Place::Database,", NAMING),
    # `..` stays where it is.
    ("R04", STATE,
     "                        place = Place::Node(self.arrays().parent_of(node).unwrap_or(node));",
     "                        place = Place::Node(node);", NAMING),
    # Under the Database's root a path finds no graph.
    ("R05", STATE,
     "                            .map(|&id| Place::Graph(GraphId(id)))",
     "                            .map(|&id| Place::Graph(GraphId(id.wrapping_add(1))))", NAMING),
    # A graph's roots are looked for among a node's children.
    ("R06", STATE,
     "                                .root_named(graph, key)",
     "                                .root_named(GraphId(key.len() as u16), key)", NAMING),
    # A node named through the address book is not checked for reading.
    ("R07", KERNEL,
     "        if NodeRef::parse_text(address).is_none() {",
     "        if false {", NAMING),
    # A refusal names the node without its path.
    ("R08", KERNEL,
     "    if let Some(path) = &named.path {",
     "    if let Some(path) = named.path.as_ref().filter(|_| false) {", NAMING),
    # -- the views -----------------------------------------------------------
    # A creation's name is not checked against its group.
    ("V01", STATE,
     "        if let Some(holder) = holder {",
     "        if let Some(holder) = holder.filter(|_| false) {", NAMING),
    # A reserved word is taken as a name.
    ("V02", STATE,
     "        if name.is_reserved() {",
     "        if false {", NAMING),
    # A path is derived without the graph.
    ("V03", STATE,
     "        Ok(format!(\"/{key}/{}\", segments.join(\"/\")))",
     "        Ok(format!(\"/{}\", segments.join(\"/\")))", NAMING),
    # A deleted node keeps its name.
    ("V04", ARRAYS,
     "        self.forget_name(id);\n        if let Some(parent) = self.parent[idx] {",
     "        let _ = id;\n        if let Some(parent) = self.parent[idx] {", NAMING),
    # A rename changes the name and not the view.
    ("V05", ARRAYS,
     "        self.set_name(id, name)?;\n        self.touch(id);",
     "        self.name[id.0 as usize] = name.into();\n        self.touch(id);", SERVE),
    # A child's name is looked for among the roots.
    ("V06", ARRAYS,
     "            .get(&(u64::from(parent.0), Box::<str>::from(name)))",
     "            .get(&(ROOT_SCOPE, Box::<str>::from(name)))", NAMING),
    # A move leaves the name in its old group.
    ("V07", ARRAYS,
     "        self.forget_name(id);\n        // Out of the old parent's children, into the new parent's.",
     "        let _ = id;\n        // Out of the old parent's children, into the new parent's.", NAMING),
    # `SET_ALIAS` applied takes the alias away.
    ("V08", STATE,
     "                    self.aliases.insert(alias.clone(), *node);",
     "                    self.aliases.remove(alias);", NAMING),
    # A base whose node is gone stays; a living one is dropped.
    ("V09", KERNEL,
     "            if context.base().is_some_and(|base| !alive(&base)) {",
     "            if context.base().is_some_and(|base| alive(&base)) {", NAMING),
    # A checkpoint carries no name.
    ("V10", SNAPSHOT,
     "    for name in &raw.name {",
     "    for name in raw.name.iter().take(0) {", NAMING),
]
