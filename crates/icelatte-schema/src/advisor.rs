//! The Schema Advisor (TASKS.md T-428; SPEC-01 §16): a lint over a catalog,
//! never a gate. Verdicts gate; advisories speak. An advisory has a stable
//! id, a severity, the entity it is about, the facts that make it hold, and
//! the line that would resolve it — copy-pasteable where one exists. Nothing
//! here refuses, changes or commits anything: [`advise`] reads a catalog and
//! answers in a deterministic order (by id, then by key), so the same
//! catalog reads the same twice.

use crate::catalog::Catalog;
use crate::entities::{ActorClass, AttrType, StateModel, Transition};
use crate::key::Key;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// How much an advisory matters. Neither level blocks anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// A fact worth knowing; often intended.
    Info,
    /// Very likely a mistake: something declared that nothing uses, or
    /// something that cannot work as declared.
    Warn,
}

impl Severity {
    pub fn name(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warn => "warn",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The stable ids of the advisories, in the order they are answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AdvisoryId {
    /// An attribute bound to no attribute set.
    AttrOrphan,
    /// An enum no attribute's type names.
    EnumUnused,
    /// An attribute set no node type carries.
    SetUnbound,
    /// A named rule no transition requires.
    RuleDead,
    /// Two transitions from one state into another.
    PathDuplicate,
    /// A state that is not final and that no transition leaves.
    StateDeadend,
    /// An engine-only transition with a lag that no deadline arms: only a
    /// guard edge names it, and without one it never fires.
    GuardNotArmed,
}

impl AdvisoryId {
    /// The id as it is written: `ADV-ATTR-ORPHAN`.
    pub fn name(self) -> &'static str {
        match self {
            Self::AttrOrphan => "ADV-ATTR-ORPHAN",
            Self::EnumUnused => "ADV-ENUM-UNUSED",
            Self::SetUnbound => "ADV-SET-UNBOUND",
            Self::RuleDead => "ADV-RULE-DEAD",
            Self::PathDuplicate => "ADV-PATH-DUPLICATE",
            Self::StateDeadend => "ADV-STATE-DEADEND",
            Self::GuardNotArmed => "ADV-GUARD-NOT-ARMED",
        }
    }

    /// What the id says, in a line.
    pub fn meaning(self) -> &'static str {
        match self {
            Self::AttrOrphan => "an attribute that no attribute set holds",
            Self::EnumUnused => "an enum that no attribute's type names",
            Self::SetUnbound => "an attribute set that no node type carries",
            Self::RuleDead => "a named rule that no transition requires",
            Self::PathDuplicate => "two transitions from one state into one other",
            Self::StateDeadend => "a state that is not final and that nothing leaves",
            Self::GuardNotArmed => {
                "an engine-only transition with a lag, armed by no deadline: without a guard edge it never fires"
            }
        }
    }

    fn severity(self) -> Severity {
        match self {
            Self::EnumUnused | Self::RuleDead | Self::PathDuplicate => Severity::Info,
            Self::AttrOrphan | Self::SetUnbound | Self::StateDeadend | Self::GuardNotArmed => {
                Severity::Warn
            }
        }
    }
}

/// One advisory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advisory {
    pub id: AdvisoryId,
    pub severity: Severity,
    /// The entity it is about, by key.
    pub key: Key,
    /// Why it holds: the facts, each one checkable.
    pub reason: String,
    /// What resolves it: a line to write, or a sentence where no line is.
    pub fix: String,
}

impl fmt::Display for Advisory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} `{}`: {} — {}",
            self.id.name(),
            self.severity,
            self.key,
            self.reason,
            self.fix
        )
    }
}

/// Every advisory that holds for `catalog`, by id then by key.
pub fn advise(catalog: &Catalog) -> Vec<Advisory> {
    let mut found = Vec::new();
    found.extend(orphans(catalog));
    found.extend(unused_enums(catalog));
    found.extend(unbound_sets(catalog));
    found.extend(dead_rules(catalog));
    found.extend(duplicate_paths(catalog));
    for model in catalog.state_models.values() {
        found.extend(dead_ends(model, &catalog.transitions));
    }
    found.extend(unarmed_guards(&catalog.transitions));
    found.sort_by(|a, b| (a.id, &a.key).cmp(&(b.id, &b.key)));
    found
}

/// The keys a transition's deadline fires.
fn deadline_targets(transitions: &BTreeMap<Key, Transition>) -> BTreeSet<Key> {
    transitions
        .values()
        .filter_map(|transition| transition.timing.on_deadline.clone())
        .collect()
}

fn orphans(catalog: &Catalog) -> Vec<Advisory> {
    let held: BTreeSet<&Key> = catalog
        .attr_sets
        .values()
        .flat_map(|set| set.members.iter())
        .collect();
    catalog
        .attributes
        .values()
        .filter(|attribute| !held.contains(&attribute.key))
        .map(|attribute| Advisory {
            id: AdvisoryId::AttrOrphan,
            severity: AdvisoryId::AttrOrphan.severity(),
            key: attribute.key.clone(),
            reason: format!(
                "the attribute `{}` is declared and no attribute set holds it: no node type shows it, and no write reaches it",
                attribute.key
            ),
            fix: format!(
                "add it to a set — `set create <set> scalar <attr> … {}` — or remove the declaration",
                attribute.key
            ),
        })
        .collect()
}

/// Whether an attribute's type names the enum `key`.
fn names_enum(attr_type: &AttrType, key: &Key) -> bool {
    match attr_type {
        AttrType::Enum(named) => named == key,
        AttrType::Vector { elem } => {
            matches!(elem, crate::entities::ElemType::Enum(named) if named == key)
        }
        AttrType::Scalar(_) | AttrType::Record(_) => false,
    }
}

fn unused_enums(catalog: &Catalog) -> Vec<Advisory> {
    catalog
        .enums
        .values()
        .filter(|entry| {
            !catalog
                .attributes
                .values()
                .any(|attribute| names_enum(&attribute.attr_type, &entry.key))
        })
        .map(|entry| Advisory {
            id: AdvisoryId::EnumUnused,
            severity: AdvisoryId::EnumUnused.severity(),
            key: entry.key.clone(),
            reason: format!(
                "the enum `{}` is declared and no attribute's type names it",
                entry.key
            ),
            fix: format!(
                "declare an attribute of it — `attr create <attr> enum:{}` — or remove the enum",
                entry.key
            ),
        })
        .collect()
}

fn unbound_sets(catalog: &Catalog) -> Vec<Advisory> {
    let carried: BTreeSet<&Key> = catalog
        .node_types
        .values()
        .flat_map(|node_type| node_type.attribute_sets.iter())
        .collect();
    catalog
        .attr_sets
        .values()
        .filter(|set| !carried.contains(&set.key))
        .map(|set| Advisory {
            id: AdvisoryId::SetUnbound,
            severity: AdvisoryId::SetUnbound.severity(),
            key: set.key.clone(),
            reason: format!(
                "the attribute set `{}` is declared and no node type carries it",
                set.key
            ),
            fix: format!(
                "attach it to a node type — `node-type create <type> \"…\" --set {}` — or remove the set",
                set.key
            ),
        })
        .collect()
}

fn dead_rules(catalog: &Catalog) -> Vec<Advisory> {
    let required: BTreeSet<&Key> = catalog
        .transitions
        .values()
        .flat_map(|transition| transition.requirements.iter())
        .collect();
    catalog
        .rules
        .values()
        .filter(|rule| !required.contains(&rule.key))
        .map(|rule| Advisory {
            id: AdvisoryId::RuleDead,
            severity: AdvisoryId::RuleDead.severity(),
            key: rule.key.clone(),
            reason: format!(
                "the rule `{}` is declared and no transition requires it",
                rule.key
            ),
            fix: format!(
                "require it from a transition — `transition add <t> … --require {}` — or remove the rule",
                rule.key
            ),
        })
        .collect()
}

fn duplicate_paths(catalog: &Catalog) -> Vec<Advisory> {
    // The transitions of one path, in key order: by model, then from, then to.
    let mut paths: BTreeMap<(Key, Key, Key), Vec<&Key>> = BTreeMap::new();
    for transition in catalog.transitions.values() {
        paths
            .entry((
                transition.model.clone(),
                transition.from.clone(),
                transition.to.clone(),
            ))
            .or_default()
            .push(&transition.key);
    }
    paths
        .into_iter()
        .filter(|(_, keys)| keys.len() > 1)
        .map(|((model, from, to), keys)| {
            let named: Vec<String> = keys.iter().map(|key| format!("`{key}`")).collect();
            Advisory {
                id: AdvisoryId::PathDuplicate,
                severity: AdvisoryId::PathDuplicate.severity(),
                key: (*keys[0]).clone(),
                reason: format!(
                    "{} {} `{from}` → `{to}` in model `{model}`",
                    named.join(" and "),
                    if keys.len() == 2 { "both go" } else { "all go" }
                ),
                fix: "keep one, or give them different guards if both are meant".to_string(),
            }
        })
        .collect()
}

fn dead_ends(model: &StateModel, transitions: &BTreeMap<Key, Transition>) -> Vec<Advisory> {
    let left: BTreeSet<&Key> = transitions
        .values()
        .filter(|transition| transition.model == model.key)
        .map(|transition| &transition.from)
        .collect();
    model
        .states
        .iter()
        .filter(|state| {
            !state.success_terminal
                && !state.failure_terminal
                && !left.contains(&state.key)
        })
        .map(|state| Advisory {
            id: AdvisoryId::StateDeadend,
            severity: AdvisoryId::StateDeadend.severity(),
            key: state.key.clone(),
            reason: format!(
                "the state `{}` of model `{}` is not final and no transition leaves it: a node that reaches it stays there",
                state.key, model.key
            ),
            fix: format!(
                "add a transition that leaves it — `transition add <t> --model {} --from {} --to <next> --actor human` — or mark the state final (`{}@success` or `{}@failure`)",
                model.key, state.key, state.key, state.key
            ),
        })
        .collect()
}

fn unarmed_guards(transitions: &BTreeMap<Key, Transition>) -> Vec<Advisory> {
    let armed = deadline_targets(transitions);
    transitions
        .values()
        .filter(|transition| {
            transition.actors.is_empty()
                && transition.timing.lag_ms.is_some()
                && !armed.contains(&transition.key)
        })
        .map(|transition| Advisory {
            id: AdvisoryId::GuardNotArmed,
            severity: AdvisoryId::GuardNotArmed.severity(),
            key: transition.key.clone(),
            reason: format!(
                "the transition `{}` is engine-only and has a lag, and no deadline fires it: only a guard edge naming it fires it, and without one it never fires",
                transition.key
            ),
            fix: format!(
                "link a guard edge that names it — `link <src> <dst> --kind guard --guard <sigma>,{},predicate=<rule>` — or give it an actor (`--actor human`), or arm a deadline for it (`--deadline <ms> --on-deadline {}` on the transition that waits)",
                transition.key, transition.key
            ),
        })
        .collect()
}

/// Whether a transition is one a human or an agent fires: it names an actor
/// other than the engine's own.
pub fn invokable(transition: &Transition) -> bool {
    transition
        .actors
        .iter()
        .any(|actor| matches!(actor, ActorClass::Human | ActorClass::Agent))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{
        AttributeDef, AttributeSet, Monotonicity, NamedRule, NodeType, State, TransitionTiming,
    };

    fn key(text: &str) -> Key {
        Key::parse(text).expect("a key")
    }

    fn attribute(name: &str, attr_type: AttrType) -> AttributeDef {
        AttributeDef {
            key: key(name),
            attr_type,
            required: false,
            default: None,
            codec_override: None,
            monotonicity: Monotonicity::None,
            write_scope: None,
            unique: crate::entities::UniqueScope::None,
        }
    }

    fn set(name: &str, members: &[&str]) -> AttributeSet {
        AttributeSet {
            key: key(name),
            kind: crate::entities::SetKind::ScalarSet,
            members: members.iter().map(|m| key(m)).collect(),
            write_scope: None,
        }
    }

    fn state(name: &str, success: bool, failure: bool) -> State {
        State {
            key: key(name),
            name: name.to_string(),
            success_terminal: success,
            failure_terminal: failure,
        }
    }

    fn transition(name: &str, from: &str, to: &str) -> Transition {
        Transition {
            key: key(name),
            model: key("flow"),
            from: key(from),
            to: key(to),
            requirements: Vec::new(),
            actors: vec![ActorClass::Human],
            payload_type: None,
            timing: TransitionTiming::default(),
            effects: Vec::new(),
        }
    }

    /// A small, clean catalog: every lint quiet.
    fn clean() -> Catalog {
        let mut catalog = Catalog::fresh();
        catalog.enums.insert(
            key("prio"),
            crate::entities::EnumType {
                key: key("prio"),
                values: vec![key("low"), key("high")],
            },
        );
        catalog.attributes.insert(
            key("title"),
            attribute(
                "title",
                AttrType::Scalar(crate::entities::ScalarType::String),
            ),
        );
        catalog
            .attributes
            .insert(key("rank"), attribute("rank", AttrType::Enum(key("prio"))));
        catalog
            .attr_sets
            .insert(key("meta"), set("meta", &["title", "rank"]));
        catalog.state_models.insert(
            key("flow"),
            StateModel {
                key: key("flow"),
                class: crate::entities::ModelClass::Endless,
                states: vec![state("open", false, false), state("done", true, false)],
                initial: key("open"),
            },
        );
        catalog
            .transitions
            .insert(key("finish"), transition("finish", "open", "done"));
        catalog.rules.insert(
            key("amount_gte_10"),
            NamedRule {
                key: key("amount_gte_10"),
                form: crate::entities::PredicateForm::AttrCmp {
                    attr: key("title"),
                    op: crate::entities::CmpOp::Gte,
                    value: icelatte_core::value::Value::I64(10),
                },
            },
        );
        catalog
            .transitions
            .get_mut(&key("finish"))
            .expect("the transition")
            .requirements = vec![key("amount_gte_10")];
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
        catalog
    }

    fn ids_of(catalog: &Catalog) -> Vec<(String, String)> {
        advise(catalog)
            .into_iter()
            .map(|advisory| (advisory.id.name().to_string(), advisory.key.to_string()))
            .collect()
    }

    #[test]
    fn a_clean_catalog_raises_nothing() {
        assert_eq!(ids_of(&clean()), Vec::<(String, String)>::new());
        assert_eq!(ids_of(&Catalog::fresh()), Vec::<(String, String)>::new());
    }

    #[test]
    fn every_lint_fires_on_its_own_case_with_its_severity_reason_and_fix() {
        let advisory = |catalog: &Catalog, name: &str| {
            let found: Vec<_> = advise(catalog)
                .into_iter()
                .filter(|advisory| advisory.id.name() == name)
                .collect();
            assert_eq!(found.len(), 1, "{name}: {:?}", found);
            found.into_iter().next().expect("one")
        };

        let mut catalog = clean();
        catalog.attributes.insert(
            key("orphan"),
            attribute("orphan", AttrType::Scalar(crate::entities::ScalarType::I64)),
        );
        let found = advisory(&catalog, "ADV-ATTR-ORPHAN");
        assert_eq!(
            (found.severity, found.key.as_str()),
            (Severity::Warn, "orphan")
        );
        assert!(
            found.reason.contains("no attribute set holds it"),
            "{found}"
        );
        assert!(
            found
                .fix
                .contains("set create <set> scalar <attr> … orphan"),
            "{found}"
        );

        let mut catalog = clean();
        catalog.enums.insert(
            key("colour"),
            crate::entities::EnumType {
                key: key("colour"),
                values: vec![key("red")],
            },
        );
        let found = advisory(&catalog, "ADV-ENUM-UNUSED");
        assert_eq!(
            (found.severity, found.key.as_str()),
            (Severity::Info, "colour")
        );
        assert!(
            found.fix.contains("attr create <attr> enum:colour"),
            "{found}"
        );
        // A vector of the enum uses it too.
        catalog.attributes.insert(
            key("shades"),
            attribute(
                "shades",
                AttrType::Vector {
                    elem: crate::entities::ElemType::Enum(key("colour")),
                },
            ),
        );
        catalog
            .attr_sets
            .insert(key("shades"), set("shades", &["shades"]));
        catalog
            .node_types
            .get_mut(&key("task"))
            .expect("the type")
            .attribute_sets
            .push(key("shades"));
        assert!(
            !ids_of(&catalog)
                .iter()
                .any(|(id, _)| id == "ADV-ENUM-UNUSED")
        );

        let mut catalog = clean();
        catalog
            .attr_sets
            .insert(key("loose"), set("loose", &["title"]));
        let found = advisory(&catalog, "ADV-SET-UNBOUND");
        assert_eq!(
            (found.severity, found.key.as_str()),
            (Severity::Warn, "loose")
        );
        assert!(found.fix.contains("--set loose"), "{found}");

        let mut catalog = clean();
        catalog.rules.insert(
            key("never"),
            NamedRule {
                key: key("never"),
                form: crate::entities::PredicateForm::AttrPresent { attr: key("title") },
            },
        );
        let found = advisory(&catalog, "ADV-RULE-DEAD");
        assert_eq!(
            (found.severity, found.key.as_str()),
            (Severity::Info, "never")
        );
        assert!(found.fix.contains("--require never"), "{found}");

        let mut catalog = clean();
        catalog
            .transitions
            .insert(key("complete"), transition("complete", "open", "done"));
        let found = advisory(&catalog, "ADV-PATH-DUPLICATE");
        assert_eq!(
            (found.severity, found.key.as_str()),
            (Severity::Info, "complete")
        );
        assert!(
            found
                .reason
                .contains("`complete` and `finish` both go `open` → `done` in model `flow`"),
            "{}",
            found.reason
        );

        let mut catalog = clean();
        catalog
            .state_models
            .get_mut(&key("flow"))
            .expect("the model")
            .states
            .push(state("stuck", false, false));
        let found = advisory(&catalog, "ADV-STATE-DEADEND");
        assert_eq!(
            (found.severity, found.key.as_str()),
            (Severity::Warn, "stuck")
        );
        assert!(found.fix.contains("--from stuck"), "{found}");
        // Final states are ends, not dead ends.
        catalog
            .state_models
            .get_mut(&key("flow"))
            .expect("the model")
            .states
            .push(state("archived", true, false));
        assert_eq!(
            ids_of(&catalog),
            [("ADV-STATE-DEADEND".to_string(), "stuck".to_string())]
        );

        let mut catalog = clean();
        let mut lagged = transition("nudge", "open", "done");
        lagged.actors = Vec::new();
        lagged.timing.lag_ms = Some(500);
        catalog.transitions.insert(key("nudge"), lagged);
        let found = advisory(&catalog, "ADV-GUARD-NOT-ARMED");
        assert_eq!(
            (found.severity, found.key.as_str()),
            (Severity::Warn, "nudge")
        );
        assert!(
            found.fix.contains("--guard <sigma>,nudge,predicate=<rule>"),
            "{found}"
        );
        assert!(found.fix.contains("--on-deadline nudge"), "{found}");
    }

    #[test]
    fn a_lagged_engine_only_transition_is_armed_by_a_deadline_or_by_an_actor() {
        let lagged = |actors: &[ActorClass], lag: Option<u64>| Transition {
            actors: actors.to_vec(),
            timing: TransitionTiming {
                lag_ms: lag,
                ..TransitionTiming::default()
            },
            ..transition("nudge", "open", "done")
        };
        let only = |transition: Transition| {
            let mut transitions = BTreeMap::new();
            transitions.insert(transition.key.clone(), transition);
            transitions
        };
        assert!(
            !invokable(&lagged(&[], Some(500))) && !invokable(&lagged(&[ActorClass::Timer], None))
        );
        assert!(invokable(&lagged(&[ActorClass::Human], Some(500))));
        assert_eq!(unarmed_guards(&only(lagged(&[], Some(500)))).len(), 1);
        assert!(
            unarmed_guards(&only(lagged(&[], None))).is_empty(),
            "no lag: nothing waits to fire"
        );
        assert!(
            unarmed_guards(&only(lagged(&[ActorClass::Human], Some(500)))).is_empty(),
            "an actor fires it"
        );
        assert_eq!(
            unarmed_guards(&only(lagged(&[], Some(0)))).len(),
            1,
            "a lag of zero is a lag declared"
        );
        let mut armed = only(lagged(&[], Some(500)));
        armed
            .get_mut(&key("nudge"))
            .expect("the transition")
            .timing
            .on_deadline = Some(key("nudge"));
        assert!(unarmed_guards(&armed).is_empty(), "a deadline fires it");
    }

    #[test]
    fn the_answer_is_in_a_fixed_order_and_spells_its_id() {
        let mut catalog = Catalog::fresh();
        catalog.attributes.insert(
            key("zeta"),
            attribute("zeta", AttrType::Scalar(crate::entities::ScalarType::Bool)),
        );
        catalog.attributes.insert(
            key("alpha"),
            attribute("alpha", AttrType::Scalar(crate::entities::ScalarType::Bool)),
        );
        catalog.enums.insert(
            key("e"),
            crate::entities::EnumType {
                key: key("e"),
                values: vec![key("v")],
            },
        );
        let again = advise(&catalog);
        assert_eq!(
            again
                .iter()
                .map(|advisory| (advisory.id.name(), advisory.key.as_str()))
                .collect::<Vec<_>>(),
            [
                ("ADV-ATTR-ORPHAN", "alpha"),
                ("ADV-ATTR-ORPHAN", "zeta"),
                ("ADV-ENUM-UNUSED", "e")
            ]
        );
        // Within one id the key decides, not the path the groups were met in.
        let mut catalog = clean();
        catalog
            .transitions
            .insert(key("a_cancel"), transition("a_cancel", "running", "failed"));
        catalog.transitions.insert(
            key("a_cancel_again"),
            transition("a_cancel_again", "running", "failed"),
        );
        catalog
            .transitions
            .insert(key("z_arch"), transition("z_arch", "open", "archived"));
        catalog.transitions.insert(
            key("z_arch_again"),
            transition("z_arch_again", "open", "archived"),
        );
        assert_eq!(
            ids_of(&catalog),
            [
                ("ADV-PATH-DUPLICATE".to_string(), "a_cancel".to_string()),
                ("ADV-PATH-DUPLICATE".to_string(), "z_arch".to_string()),
            ],
            "two groups met in path order (`open` → `archived` first), answered in key order"
        );
        assert_eq!(
            advise(&catalog),
            advise(&catalog),
            "the same catalog, the same answer"
        );
        let text = again[0].to_string();
        assert_eq!(
            text,
            "ADV-ATTR-ORPHAN warn `alpha`: the attribute `alpha` is declared and no attribute set holds it: no node type shows it, and no write reaches it — add it to a set — `set create <set> scalar <attr> … alpha` — or remove the declaration"
        );
        for id in [
            AdvisoryId::AttrOrphan,
            AdvisoryId::EnumUnused,
            AdvisoryId::SetUnbound,
            AdvisoryId::RuleDead,
            AdvisoryId::PathDuplicate,
            AdvisoryId::StateDeadend,
            AdvisoryId::GuardNotArmed,
        ] {
            assert!(id.name().starts_with("ADV-"), "{}", id.name());
            assert!(!id.meaning().is_empty());
        }
        assert!(Severity::Info < Severity::Warn);
        assert_eq!(Severity::Warn.to_string(), "warn");
    }
}
