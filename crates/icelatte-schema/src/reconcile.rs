//! The declarative reconciler (TASKS.md T-429; SPEC-01 §16, DEC-62): a spec
//! is the schema file's grammar read as desired state — each line says what
//! the catalog should hold — and [`reconcile`] compiles the difference
//! between a catalog and a spec into the fewest of the registry's own ops.
//!
//! Three rules, each DEC-62's:
//!
//! - **Canonical equality is semantic, on the declared fields.** Two
//!   definitions of one key are the same when every field the spec names
//!   reads the same. Keys and names compare by text; types, flags and
//!   numbers by value; enum values, set members, a type's sets, a role's
//!   scopes and a transition's requirements as sets, their order carrying
//!   no meaning; a record's fields and a model's states in order, where the
//!   order is the definition (DEC-02, the ranks). A field the spec does not
//!   name keeps the catalog's value.
//! - **Omission removes nothing.** A catalog object the spec does not name
//!   is left as it is and reported; so is what a declared object holds
//!   beyond the spec (an enum's extra value, a type's extra set). Removal
//!   stays the explicit discipline `deprecate → drain → remove` (DEC-15).
//! - **Absent is created, different is altered where an op alters, and
//!   otherwise the edit is incompatible.** The in-place ops are
//!   `AlterAttributeCodec`, `AlterAttributeUnique`, `AlterNodeType` (its
//!   `add_sets`), `AddEnumValue`, `AddRecordField`, `AddState` and
//!   `AlterTransitionTiming`; an index whose
//!   form differs is dropped and declared again, and so is a rule nothing
//!   requires. An incompatible edit refuses the spec as a whole — nothing is
//!   compiled — and names the way out.
//!
//! The compiled ops are ops like any other: the catalog's verdicts, the
//! planner's words and the advisor (T-428) read them, and they commit as one
//! schema txn. A converged spec compiles nothing: in sync.

use crate::catalog::Catalog;
use crate::entities::{AttrType, ElemType, ModelClass, ScalarType, SetKind, StateModel};
use crate::key::Key;
use crate::txn::SchemaOp;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// One line of a spec: the op it parses to, and the fields it names — the
/// flags of the line, without their `--` (`required`, `monotonicity`,
/// `lag`…). What a positional word declares (a type, a display name, the
/// members of a set) is always named.
#[derive(Debug, Clone, PartialEq)]
pub struct Declared {
    pub op: SchemaOp,
    pub given: BTreeSet<String>,
}

impl Declared {
    /// A declaration naming every field — what a test or a bundle writes.
    pub fn whole(op: SchemaOp) -> Self {
        Self {
            op,
            given: ALL_FLAGS.iter().map(|flag| (*flag).to_string()).collect(),
        }
    }
}

/// Every flag a declaration can name.
pub const ALL_FLAGS: [&str; 18] = [
    "required",
    "default",
    "codec",
    "monotonicity",
    "unique",
    "model",
    "key-type",
    "parent",
    "set",
    "lock",
    "from",
    "to",
    "payload",
    "lag",
    "deadline",
    "on-deadline",
    "require",
    "actor",
];

/// An edit no op makes. One refuses the spec as a whole; this says why, and
/// the way out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incompatible {
    pub namespace: &'static str,
    pub key: Key,
    pub why: String,
    pub way_out: String,
}

impl fmt::Display for Incompatible {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} `{}`: {} — the way out: {}",
            self.namespace, self.key, self.why, self.way_out
        )
    }
}

/// What a declared object keeps beyond the spec, left as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub namespace: &'static str,
    pub key: Key,
    pub what: String,
}

/// What reconciling a spec against a catalog comes to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reconciliation {
    /// The ops that bring the catalog to the spec, in the spec's order.
    /// Empty when an edit is incompatible: nothing is compiled then.
    pub ops: Vec<SchemaOp>,
    /// The objects the spec declares and the catalog lacks — created.
    pub added: Vec<(&'static str, Key)>,
    /// The objects the spec declares differently, and an op alters.
    pub altered: Vec<(&'static str, Key)>,
    /// What a declared object keeps beyond the spec.
    pub kept: Vec<Kept>,
    /// The objects of the catalog the spec does not name.
    pub unspecified: Vec<(&'static str, Key)>,
    /// The edits no op makes.
    pub incompatible: Vec<Incompatible>,
}

impl Reconciliation {
    /// The catalog already holds everything the spec declares, as declared,
    /// and nothing of it is refused: nothing to compile.
    pub fn in_sync(&self) -> bool {
        self.incompatible.is_empty() && self.ops.is_empty()
    }
}

const DRAIN: &str = "deprecate it, drain what uses it, then remove it, and declare the new one";

/// Compile the difference between `live` and `spec` into ops.
pub fn reconcile(live: &Catalog, spec: &[Declared]) -> Reconciliation {
    // What the spec's own transitions require: a rule is not replaced when
    // a transition the spec declares requires it, whether or not the catalog
    // holds that transition yet.
    let required_by_spec: BTreeMap<Key, Vec<Key>> = BTreeMap::new();
    let mut required_by_spec = required_by_spec;
    for declared in spec {
        if let SchemaOp::AddTransition(t) = &declared.op {
            for rule in &t.requirements {
                required_by_spec
                    .entry(rule.clone())
                    .or_default()
                    .push(t.key.clone());
            }
        }
    }
    let mut building = Building {
        out: Reconciliation::default(),
        seen: BTreeMap::new(),
        named: BTreeMap::new(),
        required_by_spec,
    };
    for (at, declared) in spec.iter().enumerate() {
        building.line(live, declared, at);
    }
    let Building { named, .. } = building;
    let mut out = building.out;
    if !out.incompatible.is_empty() {
        // An incompatible edit refuses the spec as a whole.
        out.ops.clear();
        out.added.clear();
        out.altered.clear();
        out.kept.clear();
    }
    out.unspecified = unnamed(live, &named);
    out
}

/// The reconciliation as it is built.
struct Building {
    out: Reconciliation,
    /// Where each object was first named, by line.
    seen: BTreeMap<(&'static str, Key), usize>,
    /// What the spec names, by namespace.
    named: BTreeMap<&'static str, BTreeSet<Key>>,
    /// The transitions the spec declares, by the rule they require.
    required_by_spec: BTreeMap<Key, Vec<Key>>,
}

impl Building {
    fn line(&mut self, live: &Catalog, declared: &Declared, at: usize) {
        let given = |flag: &str| declared.given.contains(flag);
        let op = &declared.op;
        match op {
            SchemaOp::CreateGraph(g) => {
                self.mark("graph", &g.key, at);
                match live.graphs.get(&g.key) {
                    None => self.add(declared),
                    Some(held) if held.display_name != g.display_name => self.refuse(
                        "graph",
                        &g.key,
                        format!(
                            "the display name differs: `{}` in the catalog, `{}` in the spec",
                            held.display_name, g.display_name
                        ),
                        "no operation renames a graph in place: write the catalog's name in the spec",
                    ),
                    Some(_) => {}
                }
            }
            SchemaOp::CreateKeyType(k) => {
                self.mark("key type", &k.key, at);
                match live.key_types.get(&k.key) {
                    None => self.add(declared),
                    Some(held) if held.density != k.density || held.axis != k.axis => self.refuse(
                        "key type",
                        &k.key,
                        format!(
                            "it is declared {} {}, and the catalog holds {} {}",
                            density(k.density),
                            axis(k.axis),
                            density(held.density),
                            axis(held.axis)
                        ),
                        "a key type is never altered in place (a populated axis keeps its keys): declare a new key type, move the node types to it, and drain this one",
                    ),
                    Some(_) => {}
                }
            }
            SchemaOp::CreateEnum(entry) => {
                self.mark("enum", &entry.key, at);
                if let Some(held) = live.enums.get(&entry.key) {
                    for value in &entry.values {
                        if !held.values.contains(value) {
                            self.alter(
                                "enum",
                                &entry.key,
                                SchemaOp::AddEnumValue {
                                    enum_key: entry.key.clone(),
                                    value: value.clone(),
                                },
                            );
                        }
                    }
                    self.beyond(
                        "enum",
                        &entry.key,
                        "the value",
                        held.values.iter().filter(|v| !entry.values.contains(v)),
                    );
                } else {
                    self.add(declared);
                }
            }
            SchemaOp::CreateRecord(record) => {
                self.mark("record type", &record.key, at);
                if let Some(held) = live.records.get(&record.key) {
                    // A record's fields are positional (DEC-02): the
                    // catalog's stay, the spec's may only continue them.
                    let continued = held.fields.len() <= record.fields.len()
                        && held.fields.iter().zip(&record.fields).all(|(a, b)| a == b);
                    if !continued {
                        self.refuse(
                            "record type",
                            &record.key,
                            "the spec's fields are not the catalog's, in their order, continued".to_string(),
                            format!("a record's field positions are its definition, and no operation reorders them: {DRAIN}"),
                        );
                    } else {
                        for (field, elem) in &record.fields[held.fields.len()..] {
                            self.alter(
                                "record type",
                                &record.key,
                                SchemaOp::AddRecordField {
                                    record_key: record.key.clone(),
                                    name: field.clone(),
                                    elem: elem.clone(),
                                },
                            );
                        }
                    }
                } else {
                    self.add(declared);
                }
            }
            SchemaOp::CreateAttribute(a) => {
                self.mark("attribute", &a.key, at);
                if let Some(held) = live.attributes.get(&a.key) {
                    self.attribute(held, a, given);
                } else {
                    self.add(declared);
                }
            }
            SchemaOp::CreateAttributeSet(set) => {
                self.mark("attribute set", &set.key, at);
                if let Some(held) = live.attr_sets.get(&set.key) {
                    let missing: Vec<&Key> = set
                        .members
                        .iter()
                        .filter(|m| !held.members.contains(m))
                        .collect();
                    if held.kind != set.kind {
                        self.refuse(
                            "attribute set",
                            &set.key,
                            format!(
                                "it is declared a {} set, and the catalog holds a {} set",
                                set_kind(set.kind),
                                set_kind(held.kind)
                            ),
                            "no operation changes a set's kind: declare a set of the other kind, attach it to the node types, and drain this one",
                        );
                    } else if !missing.is_empty() {
                        self.refuse(
                            "attribute set",
                            &set.key,
                            format!(
                                "the spec adds {} the catalog's set does not hold",
                                keys(&missing)
                            ),
                            format!("no operation adds a member to a set: declare a set that holds them, attach it to the node types, and drain this one — {DRAIN}"),
                        );
                    } else {
                        self.beyond(
                            "attribute set",
                            &set.key,
                            "the member",
                            held.members.iter().filter(|m| !set.members.contains(m)),
                        );
                    }
                } else {
                    self.add(declared);
                }
            }
            SchemaOp::CreateStateModel(model) => {
                self.mark("state model", &model.key, at);
                if let Some(held) = live.state_models.get(&model.key) {
                    self.model(held, model);
                } else {
                    self.add(declared);
                }
            }
            SchemaOp::AddTransition(t) => {
                self.mark("transition", &t.key, at);
                if let Some(held) = live.transitions.get(&t.key) {
                    self.transition(held, t, given);
                } else {
                    self.add(declared);
                }
            }
            SchemaOp::CreateNodeType(n) => {
                self.mark("node type", &n.key, at);
                if let Some(held) = live.node_types.get(&n.key) {
                    self.node_type(held, n, given);
                } else {
                    self.add(declared);
                }
            }
            // `state add`, in a spec: the model is to hold this state.
            SchemaOp::AddState { model_key, state } => {
                match live.state_models.get(model_key) {
                    Some(held) => match held.state(&state.key) {
                        None => {
                            self.named
                                .entry("state model")
                                .or_default()
                                .insert(model_key.clone());
                            self.alter(
                                "state model",
                                model_key,
                                SchemaOp::AddState {
                                    model_key: model_key.clone(),
                                    state: state.clone(),
                                },
                            );
                        }
                        Some(held_state) => {
                            if held_state.success_terminal != state.success_terminal
                                || held_state.failure_terminal != state.failure_terminal
                            {
                                self.refuse(
                                    "state model",
                                    model_key,
                                    format!(
                                        "the state `{}` is final in one of them and not in the other",
                                        state.key
                                    ),
                                    format!("a state's end is fixed once it exists: {DRAIN}"),
                                );
                            }
                        }
                    },
                    // The model is not in the catalog: the spec declares it
                    // on a line of its own, or the catalog's verdict says so.
                    None => self.add(declared),
                }
            }
            SchemaOp::CreateIndex(index) => {
                self.mark("index", &index.key, at);
                match live.indices.get(&index.key) {
                    None => self.add(declared),
                    // An index is derived: it is dropped and declared again.
                    Some(held) if held.kind != index.kind => {
                        self.out.ops.push(SchemaOp::DropIndex {
                            index_key: index.key.clone(),
                        });
                        self.out.ops.push(SchemaOp::CreateIndex(index.clone()));
                        self.out.altered.push(("index", index.key.clone()));
                    }
                    Some(_) => {}
                }
            }
            SchemaOp::CreateRule(rule) => {
                self.mark("rule", &rule.key, at);
                if let Some(held) = live.rules.get(&rule.key)
                    && held.form != rule.form
                {
                    let mut required_by: Vec<String> = live
                        .transitions
                        .values()
                        .filter(|t| t.requirements.contains(&rule.key))
                        .map(|t| format!("`{}`", t.key))
                        .collect();
                    required_by.extend(
                        self.required_by_spec
                            .get(&rule.key)
                            .into_iter()
                            .flatten()
                            .map(|t| format!("`{t}`")),
                    );
                    required_by.sort();
                    required_by.dedup();
                    if required_by.is_empty() {
                        // A rule nothing requires is replaced: removed, declared again.
                        self.out.ops.push(SchemaOp::RemoveRule {
                            rule_key: rule.key.clone(),
                        });
                        self.out.ops.push(SchemaOp::CreateRule(rule.clone()));
                        self.out.altered.push(("rule", rule.key.clone()));
                    } else {
                        self.refuse(
                            "rule",
                            &rule.key,
                            format!(
                                "its predicate differs, and the transition {} requires it",
                                required_by.join(", ")
                            ),
                            "a rule a transition requires is not removed: declare the new predicate under a new key, point the transitions to it (`--require`), then remove this one",
                        );
                    }
                } else if !live.rules.contains_key(&rule.key) {
                    self.add(declared);
                }
            }
            SchemaOp::CreateRole(role) => {
                self.mark("role", &role.key, at);
                if let Some(held) = live.roles.get(&role.key) {
                    if !same_set(&held.scopes, &role.scopes) {
                        self.refuse(
                            "role",
                            &role.key,
                            "its scopes differ".to_string(),
                            "a role's scopes are fixed once it is granted: declare a new role, grant it, and revoke this one",
                        );
                    }
                } else {
                    self.add(declared);
                }
            }
            other => {
                self.out.incompatible.push(Incompatible {
                    namespace: "spec",
                    key: Key::parse("line").unwrap_or_else(|_| Key::parse("spec").expect("a key")),
                    why: format!("`{other:?}` is an operation, not a declaration"),
                    way_out: "a spec says what the catalog should hold; an operation belongs to `schema apply`".to_string(),
                });
            }
        }
    }

    /// An attribute the catalog holds and the spec declares: the fields the
    /// spec names are compared; the codec is the one altered in place.
    fn attribute(
        &mut self,
        held: &crate::entities::AttributeDef,
        declared: &crate::entities::AttributeDef,
        given: impl Fn(&str) -> bool,
    ) {
        let at = held.key.clone();
        if held.attr_type != declared.attr_type {
            self.refuse(
                "attribute",
                &at,
                format!(
                    "its type differs: `{}` in the catalog, `{}` in the spec",
                    type_text(&held.attr_type),
                    type_text(&declared.attr_type)
                ),
                format!("an attribute's type is never altered in place: {DRAIN}"),
            );
        }
        if given("required") && held.required != declared.required {
            self.refuse(
                "attribute",
                &at,
                format!(
                    "it is declared {}, and the catalog holds it {}",
                    if declared.required {
                        "required"
                    } else {
                        "optional"
                    },
                    if held.required {
                        "required"
                    } else {
                        "optional"
                    }
                ),
                format!("no operation changes what a declaration requires: {DRAIN}"),
            );
        }
        if given("monotonicity") && held.monotonicity != declared.monotonicity {
            self.refuse(
                "attribute",
                &at,
                format!(
                    "its monotonicity differs: {:?} in the catalog, {:?} in the spec",
                    held.monotonicity, declared.monotonicity
                ),
                format!("monotonicity binds the writes that follow, and no operation declares it late: {DRAIN}"),
            );
        }
        if given("default") && held.default != declared.default {
            self.refuse(
                "attribute",
                &at,
                "its default differs".to_string(),
                format!("a default is read, never backfilled, and no operation changes it in place: {DRAIN}"),
            );
        }
        if given("codec")
            && let Some(codec) = &declared.codec_override
            && held.codec_override.as_deref() != Some(codec)
        {
            self.alter(
                "attribute",
                &at,
                SchemaOp::AlterAttributeCodec {
                    attr_key: at.clone(),
                    codec: codec.clone(),
                },
            );
        }
        // The scope a value is unique in is altered on a live attribute; the
        // tightening — a scope over cells that hold a duplicate — is the
        // kernel's to refuse, with the count (SPEC-01 §19 DEC-70 (5)).
        if given("unique") && held.unique != declared.unique {
            self.alter(
                "attribute",
                &at,
                SchemaOp::AlterAttributeUnique {
                    attr_key: at.clone(),
                    unique: declared.unique,
                },
            );
        }
    }

    /// A state model the catalog holds and the spec declares: states are
    /// added; class, initial and a state's end are fixed.
    fn model(&mut self, held: &StateModel, declared: &StateModel) {
        let at = held.key.clone();
        if held.class != declared.class {
            self.refuse(
                "state model",
                &at,
                format!(
                    "it is declared {}, and the catalog holds {}",
                    class(declared.class),
                    class(held.class)
                ),
                format!("a model's class is fixed once it exists: {DRAIN}"),
            );
        } else if held.initial != declared.initial {
            self.refuse(
                "state model",
                &at,
                format!(
                    "it starts at `{}` in the spec, and the catalog's starts at `{}`",
                    declared.initial, held.initial
                ),
                "the initial state is fixed once a model exists: a state is added, a start is not changed",
            );
        } else {
            for state in &declared.states {
                match held.state(&state.key) {
                    None => self.alter(
                        "state model",
                        &at,
                        SchemaOp::AddState {
                            model_key: at.clone(),
                            state: state.clone(),
                        },
                    ),
                    Some(held_state) => {
                        if held_state.success_terminal != state.success_terminal
                            || held_state.failure_terminal != state.failure_terminal
                        {
                            self.refuse(
                                "state model",
                                &at,
                                format!(
                                    "the state `{}` is final in one of them and not in the other",
                                    state.key
                                ),
                                format!("a state's end is fixed once it exists: {DRAIN}"),
                            );
                        }
                    }
                }
            }
            self.beyond(
                "state model",
                &at,
                "the state",
                held.states
                    .iter()
                    .map(|s| &s.key)
                    .filter(|k| declared.state(k).is_none()),
            );
        }
    }

    /// A transition the catalog holds and the spec declares: its timing is
    /// altered field by field; the rest is fixed.
    fn transition(
        &mut self,
        held: &crate::entities::Transition,
        declared: &crate::entities::Transition,
        given: impl Fn(&str) -> bool,
    ) {
        let at = held.key.clone();
        let mut differ: Vec<String> = Vec::new();
        if held.from != declared.from || held.to != declared.to {
            differ.push(format!(
                "its path differs: `{}` → `{}` in the catalog, `{}` → `{}` in the spec",
                held.from, held.to, declared.from, declared.to
            ));
        }
        if held.model != declared.model {
            differ.push(format!(
                "it belongs to the model `{}` in the catalog, and the spec names `{}`",
                held.model, declared.model
            ));
        }
        if !same_set(&held.requirements, &declared.requirements) {
            differ.push("its requirements differ".to_string());
        }
        if !same_set(&held.actors, &declared.actors) {
            differ.push("its actors differ".to_string());
        }
        if held.payload_type != declared.payload_type {
            differ.push("its payload differs".to_string());
        }
        if held.effects != declared.effects {
            differ.push("its effects differ".to_string());
        }
        if !differ.is_empty() {
            self.refuse(
                "transition",
                &at,
                differ.join("; "),
                "a transition's path, requirements, actors, payload and effects are fixed once it exists: declare the new one under a new key, point what fires the old one to it, and leave the old one — it removes only when nothing requires it",
            );
            return;
        }
        // What the spec does not name keeps the catalog's value.
        let mut timing = held.timing.clone();
        if given("lag") {
            timing.lag_ms = declared.timing.lag_ms;
        }
        if given("deadline") {
            timing.deadline_ms = declared.timing.deadline_ms;
        }
        if given("on-deadline") {
            timing.on_deadline = declared.timing.on_deadline.clone();
        }
        if timing != held.timing {
            self.alter(
                "transition",
                &at,
                SchemaOp::AlterTransitionTiming {
                    transition_key: at.clone(),
                    timing,
                },
            );
        }
    }

    /// A node type the catalog holds and the spec declares: its sets are
    /// added to; the rest is fixed.
    fn node_type(
        &mut self,
        held: &crate::entities::NodeType,
        declared: &crate::entities::NodeType,
        given: impl Fn(&str) -> bool,
    ) {
        let at = held.key.clone();
        let mut differ: Vec<String> = Vec::new();
        if held.state_model != declared.state_model {
            differ.push(format!(
                "it uses the state model `{}` in the catalog, and the spec names `{}`",
                held.state_model, declared.state_model
            ));
        }
        if held.key_type != declared.key_type {
            differ.push(format!(
                "it uses the key type `{}` in the catalog, and the spec names `{}`",
                held.key_type, declared.key_type
            ));
        }
        if given("parent") && held.parent_type != declared.parent_type {
            differ.push("its parent differs".to_string());
        }
        if held.display_name != declared.display_name {
            differ.push(format!(
                "its display name differs: `{}` in the catalog, `{}` in the spec",
                held.display_name, declared.display_name
            ));
        }
        if given("lock") && held.state_locks != declared.state_locks {
            differ.push("its state locks differ".to_string());
        }
        if !differ.is_empty() {
            self.refuse(
                "node type",
                &at,
                differ.join("; "),
                format!("a node type's model, key type, parent, locks and name are fixed once nodes carry it: {DRAIN}"),
            );
            return;
        }
        let missing: Vec<Key> = declared
            .attribute_sets
            .iter()
            .filter(|s| !held.attribute_sets.contains(s))
            .cloned()
            .collect();
        if !missing.is_empty() {
            self.alter(
                "node type",
                &at,
                SchemaOp::AlterNodeType {
                    type_key: at.clone(),
                    add_sets: missing,
                    remove_sets: Vec::new(),
                },
            );
        }
        self.beyond(
            "node type",
            &at,
            "the set",
            held.attribute_sets
                .iter()
                .filter(|s| !declared.attribute_sets.contains(s)),
        );
    }

    /// The spec names `key` of `namespace`; a second naming of one key is
    /// refused.
    fn mark(&mut self, namespace: &'static str, key: &Key, at: usize) {
        self.named.entry(namespace).or_default().insert(key.clone());
        match self.seen.get(&(namespace, key.clone())) {
            None => {
                self.seen.insert((namespace, key.clone()), at);
            }
            Some(first) => {
                self.refuse(
                    namespace,
                    key,
                    format!("declared twice: at lines {} and {}", first + 1, at + 1),
                    "a spec names each object once",
                );
            }
        }
    }

    fn refuse(
        &mut self,
        namespace: &'static str,
        key: &Key,
        why: String,
        way_out: impl Into<String>,
    ) {
        self.out.incompatible.push(Incompatible {
            namespace,
            key: key.clone(),
            why,
            way_out: way_out.into(),
        });
    }

    /// Absent: the op as declared.
    fn add(&mut self, declared: &Declared) {
        let (namespace, key) = creates(&declared.op);
        self.out.ops.push(declared.op.clone());
        self.out.added.push((namespace, key));
    }

    /// Different, and an op alters it.
    fn alter(&mut self, namespace: &'static str, key: &Key, op: SchemaOp) {
        self.out.ops.push(op);
        let named = (namespace, key.clone());
        if !self.out.altered.contains(&named) {
            self.out.altered.push(named);
        }
    }

    /// What a declared object keeps beyond the spec.
    fn beyond<'a>(
        &mut self,
        namespace: &'static str,
        key: &Key,
        what: &str,
        extra: impl Iterator<Item = &'a Key>,
    ) {
        let extra: Vec<&Key> = extra.collect();
        if extra.is_empty() {
            return;
        }
        self.out.kept.push(Kept {
            namespace,
            key: key.clone(),
            what: format!("keeps {} {}", what, keys(&extra)),
        });
    }
}

/// The namespace and key a declaration creates.
fn creates(op: &SchemaOp) -> (&'static str, Key) {
    match op {
        SchemaOp::CreateGraph(g) => ("graph", g.key.clone()),
        SchemaOp::CreateKeyType(k) => ("key type", k.key.clone()),
        SchemaOp::CreateEnum(e) => ("enum", e.key.clone()),
        SchemaOp::CreateRecord(r) => ("record type", r.key.clone()),
        SchemaOp::CreateAttribute(a) => ("attribute", a.key.clone()),
        SchemaOp::CreateAttributeSet(s) => ("attribute set", s.key.clone()),
        SchemaOp::CreateStateModel(m) => ("state model", m.key.clone()),
        SchemaOp::AddState { model_key, .. } => ("state model", model_key.clone()),
        SchemaOp::AddTransition(t) => ("transition", t.key.clone()),
        SchemaOp::CreateNodeType(n) => ("node type", n.key.clone()),
        SchemaOp::CreateIndex(i) => ("index", i.key.clone()),
        SchemaOp::CreateRule(r) => ("rule", r.key.clone()),
        SchemaOp::CreateRole(r) => ("role", r.key.clone()),
        _ => ("spec", Key::parse("line").expect("a key")),
    }
}

/// Every object of the live catalog the spec does not name, by kind in
/// registry order. What the compiled ops create is the spec's own: it is not
/// in the live catalog, and never listed.
fn unnamed(
    live: &Catalog,
    named: &BTreeMap<&'static str, BTreeSet<Key>>,
) -> Vec<(&'static str, Key)> {
    let mut all = Vec::new();
    let mut list = |namespace: &'static str, keys: Vec<&Key>| {
        let names = named.get(namespace);
        all.extend(
            keys.into_iter()
                .filter(|key| names.is_none_or(|names| !names.contains(key)))
                .map(|key| (namespace, key.clone())),
        );
    };
    list("graph", live.graphs.keys().collect());
    list("key type", live.key_types.keys().collect());
    list("enum", live.enums.keys().collect());
    list("record type", live.records.keys().collect());
    list("attribute", live.attributes.keys().collect());
    list("attribute set", live.attr_sets.keys().collect());
    list("state model", live.state_models.keys().collect());
    list("transition", live.transitions.keys().collect());
    list("node type", live.node_types.keys().collect());
    list("index", live.indices.keys().collect());
    list("rule", live.rules.keys().collect());
    list("role", live.roles.keys().collect());
    all
}

/// Two lists as sets: the same members, whatever their order.
fn same_set<T: Ord + Clone>(a: &[T], b: &[T]) -> bool {
    let mut a = a.to_vec();
    let mut b = b.to_vec();
    a.sort();
    b.sort();
    a == b
}

fn keys(keys: &[&Key]) -> String {
    keys.iter()
        .map(|key| format!("`{key}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn density(density: crate::entities::Density) -> &'static str {
    match density {
        crate::entities::Density::Dense => "dense",
        crate::entities::Density::Sparse => "sparse",
    }
}

fn axis(axis: crate::entities::AxisKind) -> &'static str {
    match axis {
        crate::entities::AxisKind::Ordinal => "ordinal",
        crate::entities::AxisKind::Temporal => "temporal",
    }
}

fn class(class: ModelClass) -> &'static str {
    match class {
        ModelClass::Finalizing => "finalizing",
        ModelClass::Endless => "endless",
    }
}

fn set_kind(kind: SetKind) -> &'static str {
    match kind {
        SetKind::ScalarSet => "scalar",
        SetKind::TableSet => "table",
    }
}

fn scalar(t: &ScalarType) -> String {
    match t {
        ScalarType::Bool => "bool".to_string(),
        ScalarType::I64 => "i64".to_string(),
        ScalarType::F64 => "f64".to_string(),
        ScalarType::Decimal { precision, scale } => format!("decimal({precision},{scale})"),
        ScalarType::String => "string".to_string(),
        ScalarType::Bytes => "bytes".to_string(),
        ScalarType::Timestamp => "timestamp".to_string(),
        ScalarType::Duration => "duration".to_string(),
        ScalarType::NodeRef => "node_ref".to_string(),
    }
}

fn type_text(t: &AttrType) -> String {
    match t {
        AttrType::Scalar(s) => scalar(s),
        AttrType::Enum(k) => format!("enum:{k}"),
        AttrType::Record(k) => format!("record {k}"),
        AttrType::Vector { elem } => match elem {
            ElemType::Scalar(s) => format!("vector<{}>", scalar(s)),
            ElemType::Enum(k) => format!("vector<enum:{k}>"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{
        ActorClass, AttributeDef, AttributeSet, Density, EnumType, GraphSchema, IndexDef,
        IndexKind, KeyTypeDef, NamedRule, NodeType, PredicateForm, RecordType, State, Transition,
        TransitionTiming,
    };
    use crate::txn::SchemaState;
    use icelatte_core::value::Value;

    fn key(text: &str) -> Key {
        Key::parse(text).expect("a key")
    }

    /// A line of a spec naming the flags `given`.
    fn line(op: SchemaOp, given: &[&str]) -> Declared {
        Declared {
            op,
            given: given.iter().map(|flag| (*flag).to_string()).collect(),
        }
    }

    fn graph(name: &str) -> Declared {
        line(
            SchemaOp::CreateGraph(GraphSchema {
                key: key("pm"),
                display_name: name.to_string(),
                created_at_us: 0,
            }),
            &[],
        )
    }

    fn attr(name: &str, ty: AttrType, given: &[&str]) -> Declared {
        line(
            SchemaOp::CreateAttribute(AttributeDef {
                key: key(name),
                attr_type: ty,
                required: given.contains(&"required"),
                default: None,
                codec_override: given.contains(&"codec").then(|| format!("{name}-codec")),
                monotonicity: if given.contains(&"monotonicity") {
                    crate::entities::Monotonicity::Increasing
                } else {
                    crate::entities::Monotonicity::None
                },
                write_scope: None,
                unique: crate::entities::UniqueScope::None,
            }),
            given,
        )
    }

    fn set(name: &str, members: &[&str]) -> Declared {
        line(
            SchemaOp::CreateAttributeSet(AttributeSet {
                key: key(name),
                kind: SetKind::ScalarSet,
                members: members.iter().map(|m| key(m)).collect(),
                write_scope: None,
            }),
            &[],
        )
    }

    fn enum_of(name: &str, values: &[&str]) -> Declared {
        line(
            SchemaOp::CreateEnum(EnumType {
                key: key(name),
                values: values.iter().map(|v| key(v)).collect(),
            }),
            &[],
        )
    }

    fn transition(
        name: &str,
        from: &str,
        to: &str,
        timing: TransitionTiming,
        given: &[&str],
    ) -> Declared {
        line(
            SchemaOp::AddTransition(Transition {
                key: key(name),
                model: key("flow"),
                from: key(from),
                to: key(to),
                requirements: vec![key("has_title")],
                actors: vec![crate::entities::ActorClass::Human],
                payload_type: None,
                timing,
                effects: Vec::new(),
            }),
            given,
        )
    }

    fn state(name: &str, success: bool) -> State {
        State {
            key: key(name),
            name: name.to_string(),
            success_terminal: success,
            failure_terminal: false,
        }
    }

    /// The catalog a clean spec leaves: the graph `pm`, the key type
    /// `ordinal`, the attributes `title` and `amount`, the set `meta`, the
    /// model `flow` (open, running, done), the transition `start`, the node
    /// type `task`, the rule `has_title`.
    fn live() -> Catalog {
        let mut catalog = Catalog::fresh();
        catalog.graphs.insert(
            key("pm"),
            GraphSchema {
                key: key("pm"),
                display_name: "Project management".to_string(),
                created_at_us: 0,
            },
        );
        catalog.key_types.insert(
            key("ordinal"),
            KeyTypeDef {
                key: key("ordinal"),
                density: Density::Dense,
                axis: crate::entities::AxisKind::Ordinal,
            },
        );
        for (name, ty) in [
            ("title", AttrType::Scalar(ScalarType::String)),
            ("amount", AttrType::Scalar(ScalarType::I64)),
        ] {
            catalog.attributes.insert(
                key(name),
                AttributeDef {
                    key: key(name),
                    attr_type: ty,
                    required: false,
                    default: None,
                    codec_override: None,
                    monotonicity: crate::entities::Monotonicity::None,
                    write_scope: None,
                    unique: crate::entities::UniqueScope::None,
                },
            );
        }
        catalog.attr_sets.insert(
            key("meta"),
            AttributeSet {
                key: key("meta"),
                kind: SetKind::ScalarSet,
                members: vec![key("title"), key("amount")],
                write_scope: None,
            },
        );
        catalog.state_models.insert(
            key("flow"),
            StateModel {
                key: key("flow"),
                class: ModelClass::Endless,
                states: vec![
                    state("open", false),
                    state("running", false),
                    state("done", true),
                ],
                initial: key("open"),
            },
        );
        catalog.transitions.insert(
            key("start"),
            Transition {
                key: key("start"),
                model: key("flow"),
                from: key("open"),
                to: key("running"),
                requirements: vec![key("has_title")],
                actors: vec![crate::entities::ActorClass::Human],
                payload_type: None,
                timing: TransitionTiming {
                    lag_ms: Some(100),
                    ..TransitionTiming::default()
                },
                effects: Vec::new(),
            },
        );
        catalog.node_types.insert(
            key("task"),
            NodeType {
                key: key("task"),
                display_name: "Task".to_string(),
                parent_type: None,
                state_model: key("flow"),
                attribute_sets: vec![key("meta")],
                key_type: key("ordinal"),
                state_locks: Vec::new(),
            },
        );
        catalog.rules.insert(
            key("has_title"),
            NamedRule {
                key: key("has_title"),
                form: PredicateForm::AttrPresent { attr: key("title") },
            },
        );
        catalog
    }

    /// The spec that describes [`live`], line by line.
    fn spec() -> Vec<Declared> {
        vec![
            graph("Project management"),
            line(
                SchemaOp::CreateKeyType(KeyTypeDef {
                    key: key("ordinal"),
                    density: Density::Dense,
                    axis: crate::entities::AxisKind::Ordinal,
                }),
                &[],
            ),
            attr("title", AttrType::Scalar(ScalarType::String), &[]),
            attr("amount", AttrType::Scalar(ScalarType::I64), &[]),
            set("meta", &["title", "amount"]),
            line(
                SchemaOp::CreateStateModel(StateModel {
                    key: key("flow"),
                    class: ModelClass::Endless,
                    states: vec![
                        state("open", false),
                        state("running", false),
                        state("done", true),
                    ],
                    initial: key("open"),
                }),
                &[],
            ),
            transition(
                "start",
                "open",
                "running",
                TransitionTiming {
                    lag_ms: Some(100),
                    ..TransitionTiming::default()
                },
                &["lag", "actor", "require"],
            ),
            line(
                SchemaOp::CreateNodeType(NodeType {
                    key: key("task"),
                    display_name: "Task".to_string(),
                    parent_type: None,
                    state_model: key("flow"),
                    attribute_sets: vec![key("meta")],
                    key_type: key("ordinal"),
                    state_locks: Vec::new(),
                }),
                &[],
            ),
            line(
                SchemaOp::CreateRule(NamedRule {
                    key: key("has_title"),
                    form: PredicateForm::AttrPresent { attr: key("title") },
                }),
                &[],
            ),
        ]
    }

    /// The catalog's verdicts on the compiled ops: all taken, or said.
    fn verdicts(catalog: &Catalog, ops: &[SchemaOp]) -> Vec<OpResult> {
        SchemaState::new(catalog.clone()).plan(ops)
    }

    use crate::txn::OpResult;

    fn taken(catalog: &Catalog, found: &Reconciliation) {
        let verdicts = verdicts(catalog, &found.ops);
        let refused: Vec<&OpResult> = verdicts.iter().filter(|v| !v.accepted).collect();
        assert!(
            refused.is_empty(),
            "every compiled op is taken by the catalog: {refused:?}"
        );
    }

    /// What the catalog is once the compiled ops are applied.
    fn after(catalog: &Catalog, found: &Reconciliation) -> Catalog {
        let mut state = SchemaState::new(catalog.clone());
        state
            .commit(found.ops.clone())
            .expect("the compiled ops commit");
        state.catalog
    }

    #[test]
    fn a_converged_spec_compiles_nothing() {
        let found = reconcile(&live(), &spec());
        assert!(found.in_sync(), "{found:?}");
        assert_eq!(
            found,
            Reconciliation::default(),
            "in sync, and nothing else to say"
        );
    }

    #[test]
    fn an_empty_catalog_takes_the_whole_spec_and_then_nothing() {
        let found = reconcile(&Catalog::fresh(), &spec());
        assert!(!found.in_sync());
        assert_eq!(found.added.len(), spec().len());
        assert!(found.altered.is_empty() && found.kept.is_empty() && found.unspecified.is_empty());
        assert_eq!(found.ops.len(), spec().len());
        taken(&Catalog::fresh(), &found);
        // Applied, the same spec is in sync: the second run compiles zero ops.
        let converged = after(&Catalog::fresh(), &found);
        assert!(reconcile(&converged, &spec()).in_sync());
        assert!(verdicts(&converged, &[]).iter().all(|v| v.accepted));
    }

    #[test]
    fn an_incremental_spec_compiles_the_least_ops_and_nothing_else() {
        let mut next = spec();
        // A new attribute, a new set holding it, attached to the type; a
        // new enum value; a new state; a new record field; a new transition.
        next.push(attr("notes", AttrType::Scalar(ScalarType::String), &[]));
        next.push(set("extra", &["notes"]));
        next.push(enum_of("prio", &["low", "high"]));
        next.extend([line(
            SchemaOp::CreateRecord(RecordType {
                key: key("note"),
                fields: vec![(key("author"), ElemType::Scalar(ScalarType::String))],
            }),
            &[],
        )]);
        let found = reconcile(&live(), &next);
        assert!(found.incompatible.is_empty(), "{:?}", found.incompatible);
        assert_eq!(found.added.len(), 4, "{:?}", found.added);
        taken(&live(), &found);
        assert!(
            reconcile(&after(&live(), &found), &next).in_sync(),
            "converged after one apply"
        );
    }

    #[test]
    fn what_differs_is_altered_in_place_where_an_op_alters() {
        let mut next = spec();
        // The codec of an attribute, the lag of a transition (its other
        // timing kept), a set added to a type.
        *next.get_mut(2).expect("the attribute") =
            attr("title", AttrType::Scalar(ScalarType::String), &["codec"]);
        *next.get_mut(6).expect("the transition") = transition(
            "start",
            "open",
            "running",
            TransitionTiming {
                lag_ms: Some(500),
                deadline_ms: Some(9_000),
                ..TransitionTiming::default()
            },
            &["lag", "actor", "require"],
        );
        let found = reconcile(&live(), &next);
        assert!(found.incompatible.is_empty(), "{:?}", found.incompatible);
        assert_eq!(found.added.len(), 0);
        assert_eq!(
            found.altered,
            [("attribute", key("title")), ("transition", key("start"))]
        );
        assert_eq!(found.ops.len(), 2, "{:?}", found.ops);
        assert!(matches!(
            &found.ops[1],
            SchemaOp::AlterTransitionTiming { timing, .. }
                if timing.lag_ms == Some(500) && timing.deadline_ms.is_none()
        ));
        taken(&live(), &found);
        assert!(reconcile(&after(&live(), &found), &next).in_sync());
    }

    #[test]
    fn a_field_the_spec_does_not_name_keeps_the_catalog_s_value() {
        // The transition's lag is named; its deadline is not.
        let mut next = spec();
        *next.get_mut(6).expect("the transition") = transition(
            "start",
            "open",
            "running",
            TransitionTiming {
                lag_ms: Some(500),
                deadline_ms: None,
                ..TransitionTiming::default()
            },
            &["lag", "actor", "require"],
        );
        let found = reconcile(&live(), &next);
        assert!(matches!(
            &found.ops[..],
            [SchemaOp::AlterTransitionTiming { timing, .. }]
                if timing.lag_ms == Some(500)
        ));
        // An attribute declared without `--required` says nothing of required.
        let mut next = spec();
        *next.get_mut(2).expect("the attribute") =
            attr("title", AttrType::Scalar(ScalarType::String), &[]);
        let found = reconcile(&live(), &next);
        assert!(found.in_sync(), "{found:?}");
        // And one that names it, differently, is refused.
        let mut next = spec();
        *next.get_mut(2).expect("the attribute") =
            attr("title", AttrType::Scalar(ScalarType::String), &["required"]);
        let found = reconcile(&live(), &next);
        assert_eq!(found.incompatible.len(), 1);
        assert!(found.incompatible[0].why.contains("required"));
        assert!(
            found.ops.is_empty() && found.added.is_empty() && found.altered.is_empty(),
            "nothing compiled: {found:?}"
        );
    }

    #[test]
    fn a_lag_the_spec_does_not_name_is_kept_and_a_refusal_clears_what_was_compiled() {
        // The catalog's transition lags 100 ms; the spec's line names no lag.
        let mut next = spec();
        next[6] = transition(
            "start",
            "open",
            "running",
            TransitionTiming::default(),
            &["actor", "require"],
        );
        let found = reconcile(&live(), &next);
        assert!(found.in_sync(), "the catalog's lag stands: {found:?}");
        // The same line naming the lag, as none: altered.
        next[6] = transition(
            "start",
            "open",
            "running",
            TransitionTiming::default(),
            &["lag", "actor", "require"],
        );
        let found = reconcile(&live(), &next);
        assert!(matches!(
            &found.ops[..],
            [SchemaOp::AlterTransitionTiming { timing, .. }] if timing.lag_ms.is_none()
        ));
        // An added object before an incompatible edit: nothing stays compiled.
        let mut next = spec();
        next.push(attr("notes", AttrType::Scalar(ScalarType::String), &[]));
        next[2] = attr("title", AttrType::Scalar(ScalarType::I64), &[]);
        let found = reconcile(&live(), &next);
        assert_eq!(found.incompatible.len(), 1, "{found:?}");
        assert!(
            found.ops.is_empty() && found.added.is_empty(),
            "the refusal clears what was compiled before it: {found:?}"
        );
    }

    #[test]
    fn an_edit_no_op_makes_refuses_the_whole_spec_and_names_the_way_out() {
        // An attribute's type, a set's kind, a node type's parent, a state
        // model's class — each refused with the discipline named.
        for (at, edited) in [
            (2, attr("title", AttrType::Scalar(ScalarType::I64), &[])),
            (
                7,
                line(
                    SchemaOp::CreateNodeType(NodeType {
                        key: key("task"),
                        display_name: "Task".to_string(),
                        parent_type: Some(key("project")),
                        state_model: key("flow"),
                        attribute_sets: vec![key("meta")],
                        key_type: key("ordinal"),
                        state_locks: Vec::new(),
                    }),
                    &["parent"],
                ),
            ),
        ] {
            let mut next = spec();
            next[at] = edited;
            let found = reconcile(&live(), &next);
            assert_eq!(found.incompatible.len(), 1, "{found:?}");
            assert!(
                found.incompatible[0]
                    .way_out
                    .contains("deprecate it, drain what uses it, then remove it"),
                "{}",
                found.incompatible[0]
            );
            assert!(found.ops.is_empty(), "nothing compiled: {:?}", found.ops);
        }
        // A set of the other kind, a record's fields out of order.
        let mut next = spec();
        next[4] = line(
            SchemaOp::CreateAttributeSet(AttributeSet {
                key: key("meta"),
                kind: SetKind::TableSet,
                members: vec![key("title"), key("amount")],
                write_scope: None,
            }),
            &[],
        );
        let found = reconcile(&live(), &next);
        assert!(
            found.incompatible[0].why.contains("a table set"),
            "{found:?}"
        );
        // A rule a transition requires is not replaced.
        let mut next = spec();
        *next.last_mut().expect("the rule") = line(
            SchemaOp::CreateRule(NamedRule {
                key: key("has_title"),
                form: PredicateForm::AttrPresent {
                    attr: key("amount"),
                },
            }),
            &[],
        );
        let found = reconcile(&live(), &next);
        assert!(
            found.incompatible[0]
                .why
                .contains("the transition `start` requires it"),
            "{found:?}"
        );
        assert!(found.incompatible[0].way_out.contains("under a new key"));
    }

    #[test]
    fn what_the_catalog_holds_beyond_the_spec_is_kept_and_reported() {
        let mut next = spec();
        // The spec's set names one member; the catalog's holds two.
        next[4] = set("meta", &["title"]);
        let found = reconcile(&live(), &next);
        assert!(found.incompatible.is_empty(), "{:?}", found.incompatible);
        assert!(found.in_sync(), "nothing to compile: {found:?}");
        assert_eq!(
            found.kept,
            vec![Kept {
                namespace: "attribute set",
                key: key("meta"),
                what: "keeps the member `amount`".to_string(),
            }]
        );
        // An object the spec does not name at all.
        let mut next = spec();
        next.pop();
        let found = reconcile(&live(), &next);
        assert_eq!(found.unspecified, [("rule", key("has_title"))]);
        assert_eq!(
            reconcile(&live(), &[]).unspecified.len(),
            9,
            "every object of the catalog, named by kind"
        );
    }

    #[test]
    fn a_rule_nothing_requires_and_an_index_are_replaced_and_a_duplicate_is_refused() {
        let mut next = spec();
        *next.last_mut().expect("the rule") = line(
            SchemaOp::CreateRule(NamedRule {
                key: key("has_title"),
                form: PredicateForm::AttrPresent { attr: key("title") },
            }),
            &[],
        );
        // The catalog's rule is required by `start`: replaced nowhere.
        let found = reconcile(&live(), &next);
        assert!(found.in_sync());

        let mut catalog = live();
        catalog.transitions.clear();
        next.truncate(6);
        next.push(line(
            SchemaOp::CreateRule(NamedRule {
                key: key("has_title"),
                form: PredicateForm::AttrPresent {
                    attr: key("amount"),
                },
            }),
            &[],
        ));
        let found = reconcile(&catalog, &next);
        assert!(found.incompatible.is_empty(), "{:?}", found.incompatible);
        assert_eq!(found.altered, [("rule", key("has_title"))]);
        assert!(matches!(
            &found.ops[found.ops.len() - 2..],
            [SchemaOp::RemoveRule { .. }, SchemaOp::CreateRule(_)]
        ));
        taken(&catalog, &found);
        assert!(reconcile(&after(&catalog, &found), &next).in_sync());

        // A transition the spec itself declares requires it: not replaced.
        let mut catalog = live();
        catalog.transitions.clear();
        let mut next = spec();
        *next.last_mut().expect("the rule") = line(
            SchemaOp::CreateRule(NamedRule {
                key: key("has_title"),
                form: PredicateForm::AttrPresent {
                    attr: key("amount"),
                },
            }),
            &[],
        );
        let found = reconcile(&catalog, &next);
        assert!(
            found.incompatible[0]
                .why
                .contains("the transition `start` requires it"),
            "{found:?}"
        );

        let mut next = spec();
        next.push(graph("Project management"));
        let found = reconcile(&live(), &next);
        assert!(
            found.incompatible[0]
                .why
                .contains("declared twice: at lines 1 and 10"),
            "{found:?}"
        );
    }

    #[test]
    fn a_state_line_in_a_spec_declares_a_state_of_its_model() {
        let added = line(
            SchemaOp::AddState {
                model_key: key("flow"),
                state: state("archived", false),
            },
            &[],
        );
        let found = reconcile(&live(), std::slice::from_ref(&added));
        assert_eq!(found.altered, [("state model", key("flow"))]);
        taken(&live(), &found);
        assert!(reconcile(&after(&live(), &found), &[added]).in_sync());
        // The same state, final in the spec and not in the catalog.
        let changed = line(
            SchemaOp::AddState {
                model_key: key("flow"),
                state: State {
                    key: key("done"),
                    name: "done".to_string(),
                    success_terminal: false,
                    failure_terminal: false,
                },
            },
            &[],
        );
        let found = reconcile(&live(), &[changed]);
        assert!(
            found.incompatible[0].why.contains("`done` is final"),
            "{found:?}"
        );
        // A model the catalog lacks: the spec's own line declares it.
        let fresh = line(
            SchemaOp::AddState {
                model_key: key("later"),
                state: state("open", false),
            },
            &[],
        );
        let found = reconcile(&live(), std::slice::from_ref(&fresh));
        assert_eq!(found.added, [("state model", key("later"))]);
    }

    /// Every field that no op alters: differing, it refuses the spec with the
    /// discipline named; equal, it is not even mentioned.
    #[test]
    fn a_fixed_field_refuses_the_spec_when_it_differs_and_is_silent_when_equal() {
        let key_type = |density: Density, axis: crate::entities::AxisKind| {
            line(
                SchemaOp::CreateKeyType(KeyTypeDef {
                    key: key("ordinal"),
                    density,
                    axis,
                }),
                &[],
            )
        };
        let node = |model: &str, name: &str, parent: Option<Key>| {
            line(
                SchemaOp::CreateNodeType(NodeType {
                    key: key("task"),
                    display_name: name.to_string(),
                    parent_type: parent,
                    state_model: key(model),
                    attribute_sets: vec![key("meta")],
                    key_type: key("ordinal"),
                    state_locks: Vec::new(),
                }),
                &["parent"],
            )
        };
        let model = |class: ModelClass, initial: &str| {
            line(
                SchemaOp::CreateStateModel(StateModel {
                    key: key("flow"),
                    class,
                    states: vec![
                        state("open", false),
                        state("running", false),
                        state("done", true),
                    ],
                    initial: key(initial),
                }),
                &[],
            )
        };
        let set_kind = |kind: SetKind| {
            line(
                SchemaOp::CreateAttributeSet(AttributeSet {
                    key: key("meta"),
                    kind,
                    members: vec![key("title"), key("amount")],
                    write_scope: None,
                }),
                &[],
            )
        };
        let transition_like = |from: &str, to: &str, requires: &[&str], actors: &[ActorClass]| {
            line(
                SchemaOp::AddTransition(Transition {
                    key: key("start"),
                    model: key("flow"),
                    from: key(from),
                    to: key(to),
                    requirements: requires.iter().map(|r| key(r)).collect(),
                    actors: actors.to_vec(),
                    payload_type: None,
                    timing: TransitionTiming {
                        lag_ms: Some(100),
                        ..TransitionTiming::default()
                    },
                    effects: Vec::new(),
                }),
                &["lag", "actor", "require"],
            )
        };
        let attribute_like =
            |required: bool, monotonicity: crate::entities::Monotonicity, given: &[&str]| {
                line(
                    SchemaOp::CreateAttribute(AttributeDef {
                        key: key("title"),
                        attr_type: AttrType::Scalar(ScalarType::String),
                        required,
                        default: None,
                        codec_override: None,
                        monotonicity,
                        write_scope: None,
                        unique: crate::entities::UniqueScope::None,
                    }),
                    given,
                )
            };
        let cases: Vec<(&str, Declared, &str)> = vec![
            (
                "key type",
                key_type(Density::Sparse, crate::entities::AxisKind::Ordinal),
                "dense",
            ),
            (
                "node type",
                node("later", "Task", None),
                "the state model `flow`",
            ),
            ("node type", node("flow", "Renamed", None), "display name"),
            (
                "node type",
                node("flow", "Task", Some(key("project"))),
                "parent",
            ),
            (
                "state model",
                model(ModelClass::Finalizing, "open"),
                "finalizing",
            ),
            (
                "state model",
                model(ModelClass::Endless, "running"),
                "starts at `running`",
            ),
            ("attribute set", set_kind(SetKind::TableSet), "table set"),
            (
                "attribute set",
                set("meta", &["title", "amount", "prio"]),
                "no operation adds a member",
            ),
            (
                "transition",
                transition_like("open", "done", &["has_title"], &[ActorClass::Human]),
                "path differs",
            ),
            (
                "transition",
                line(
                    SchemaOp::AddTransition(Transition {
                        key: key("start"),
                        model: key("later"),
                        from: key("open"),
                        to: key("running"),
                        requirements: vec![key("has_title")],
                        actors: vec![ActorClass::Human],
                        payload_type: None,
                        timing: TransitionTiming {
                            lag_ms: Some(100),
                            ..TransitionTiming::default()
                        },
                        effects: Vec::new(),
                    }),
                    &["lag", "actor", "require"],
                ),
                "belongs to the model `flow`",
            ),
            (
                "transition",
                transition_like("open", "running", &[], &[ActorClass::Human]),
                "requirements differ",
            ),
            (
                "transition",
                transition_like("open", "running", &["has_title"], &[ActorClass::Agent]),
                "actors differ",
            ),
            (
                "attribute",
                attribute_like(true, crate::entities::Monotonicity::None, &["required"]),
                "required",
            ),
            (
                "attribute",
                attribute_like(
                    false,
                    crate::entities::Monotonicity::Increasing,
                    &["monotonicity"],
                ),
                "monotonicity",
            ),
        ];
        for (namespace, declared, needle) in cases {
            let found = reconcile(&live(), std::slice::from_ref(&declared));
            assert_eq!(
                found.incompatible.len(),
                1,
                "{namespace} / {needle}: {found:?}"
            );
            let edit = &found.incompatible[0];
            assert_eq!(edit.namespace, namespace, "{needle}: {edit}");
            assert!(
                edit.why.contains(needle) || edit.way_out.contains(needle),
                "{needle}: {edit}"
            );
            assert!(found.ops.is_empty(), "nothing compiled: {found:?}");
        }
        // Equal, the same fields are not mentioned.
        let same = vec![
            key_type(Density::Dense, crate::entities::AxisKind::Ordinal),
            node("flow", "Task", None),
            model(ModelClass::Endless, "open"),
            set_kind(SetKind::ScalarSet),
            transition_like("open", "running", &["has_title"], &[ActorClass::Human]),
        ];
        let found = reconcile(&live(), &same);
        assert!(
            found.incompatible.is_empty() && found.ops.is_empty(),
            "{found:?}"
        );
        // A required attribute declared required: in sync.
        let mut catalog = live();
        catalog
            .attributes
            .get_mut(&key("title"))
            .expect("the attribute")
            .required = true;
        let found = reconcile(
            &catalog,
            &[attribute_like(
                true,
                crate::entities::Monotonicity::None,
                &["required"],
            )],
        );
        assert!(found.in_sync(), "{found:?}");
        // A record declared exactly as the catalog holds it: in sync.
        let mut catalog = live();
        catalog.records.insert(
            key("note"),
            RecordType {
                key: key("note"),
                fields: vec![(key("author"), ElemType::Scalar(ScalarType::String))],
            },
        );
        let same = line(
            SchemaOp::CreateRecord(RecordType {
                key: key("note"),
                fields: vec![(key("author"), ElemType::Scalar(ScalarType::String))],
            }),
            &[],
        );
        assert!(reconcile(&catalog, std::slice::from_ref(&same)).in_sync());
    }

    #[test]
    fn an_operation_in_a_spec_is_not_a_declaration() {
        let found = reconcile(
            &live(),
            &[Declared::whole(SchemaOp::DropGraph { key: key("pm") })],
        );
        assert_eq!(found.incompatible.len(), 1);
        assert!(
            found.incompatible[0]
                .why
                .contains("is an operation, not a declaration")
        );
        assert!(found.incompatible[0].way_out.contains("schema apply"));
        assert!(found.ops.is_empty());
    }

    #[test]
    fn sets_compare_as_sets_and_records_in_order() {
        assert!(same_set(&[1, 2, 3], &[3, 1, 2]));
        assert!(!same_set(&[1, 2], &[1, 3]));
        // The type's sets in another order: the same type.
        let mut next = spec();
        next[4] = set("meta", &["amount", "title"]);
        assert!(reconcile(&live(), &next).in_sync());
        // A record's fields continued, not reordered.
        let mut catalog = live();
        catalog.records.insert(
            key("note"),
            RecordType {
                key: key("note"),
                fields: vec![(key("author"), ElemType::Scalar(ScalarType::String))],
            },
        );
        let continued = line(
            SchemaOp::CreateRecord(RecordType {
                key: key("note"),
                fields: vec![
                    (key("author"), ElemType::Scalar(ScalarType::String)),
                    (key("score"), ElemType::Scalar(ScalarType::I64)),
                ],
            }),
            &[],
        );
        let found = reconcile(&catalog, std::slice::from_ref(&continued));
        assert_eq!(found.altered, [("record type", key("note"))]);
        assert!(matches!(&found.ops[..], [SchemaOp::AddRecordField { .. }]));
        let reordered = line(
            SchemaOp::CreateRecord(RecordType {
                key: key("note"),
                fields: vec![
                    (key("score"), ElemType::Scalar(ScalarType::I64)),
                    (key("author"), ElemType::Scalar(ScalarType::String)),
                ],
            }),
            &[],
        );
        let found = reconcile(&catalog, &[reordered]);
        assert!(
            found.incompatible[0]
                .why
                .contains("in their order, continued"),
            "{found:?}"
        );
        let _ = (
            Value::I64(1),
            Density::Sparse,
            IndexKind::ByState {
                type_key: key("task"),
            },
            IndexDef {
                key: key("by_state"),
                kind: IndexKind::ByState {
                    type_key: key("task"),
                },
            },
        );
    }
}
