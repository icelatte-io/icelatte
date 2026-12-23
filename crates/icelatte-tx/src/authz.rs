//! Authorization (SPEC-01 §14, §19 DEC-16–18; SPEC-02 §4, §12.18;
//! `engineering/ACCESS-CONTROL.md`). A grant covers its target and everything
//! structurally below it — a node's grant covers its subtree, a graph's grant
//! every node of the graph — so "is this node covered" is an ancestor walk.
//! A trusted subject (the library-mode host) holds every scope and is never
//! checked; a grant-checked one is allowed a scope on a resource iff the
//! scope is in its ceiling AND one of its grants covering the resource
//! carries it. Default deny; roles union; no explicit deny in v1.

use crate::error::KernelError;
use crate::records::Record;
use crate::state::{EngineState, Subject};
use icelatte_core::ids::NodeId;
use icelatte_schema::catalog::Catalog;
use icelatte_schema::entities::{GrantTarget, Scope};
use icelatte_schema::key::Key;
use icelatte_validate::RequiredScope;
use std::collections::{BTreeMap, BTreeSet};

/// What a command touches — the resource a scope is asked on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resource {
    Node(NodeId),
    /// By key — a root creation, a graph-scoped read.
    Graph(Key),
    Database,
}

impl Resource {
    /// The resource in words: a node by its reference, as `arrays` names it
    /// — never by its slot (SPEC-02 §12.64).
    pub fn describe(&self, arrays: &icelatte_core::arrays::GraphArrays) -> String {
        match self {
            Resource::Node(n) => format!("node {}", arrays.text_of(*n)),
            Resource::Graph(k) => format!("graph `{k}`"),
            Resource::Database => String::from("the database"),
        }
    }
}

impl From<NodeId> for Resource {
    fn from(node: NodeId) -> Self {
        Resource::Node(node)
    }
}

/// The name of a scope, as the registry and the hints write it.
pub fn scope_name(scope: RequiredScope) -> &'static str {
    match scope {
        RequiredScope::ReadSubtree => "read_subtree",
        RequiredScope::WriteStructure => "write_structure",
        RequiredScope::WriteAttribute => "write_attribute",
        RequiredScope::InvokeAction => "invoke_action",
        RequiredScope::Administer => "administer",
    }
}

fn required(scope: Scope) -> RequiredScope {
    match scope {
        Scope::ReadSubtree => RequiredScope::ReadSubtree,
        Scope::WriteStructure => RequiredScope::WriteStructure,
        Scope::WriteAttribute => RequiredScope::WriteAttribute,
        Scope::InvokeAction => RequiredScope::InvokeAction,
        Scope::Administer => RequiredScope::Administer,
    }
}

/// The scope an attribute's `write_scope` names (DEC-06); `None` when it
/// declares none or names nothing the registry has.
pub fn write_scope_of(text: Option<&str>) -> Option<RequiredScope> {
    match text {
        Some("read_subtree") => Some(RequiredScope::ReadSubtree),
        Some("write_structure") => Some(RequiredScope::WriteStructure),
        Some("write_attribute") => Some(RequiredScope::WriteAttribute),
        Some("invoke_action") => Some(RequiredScope::InvokeAction),
        Some("administer") => Some(RequiredScope::Administer),
        _ => None,
    }
}

/// The grants of one database, read over the live containment tree.
pub struct Authorizer<'a> {
    catalog: &'a Catalog,
    arrays: &'a icelatte_core::arrays::GraphArrays,
    graph_keys: BTreeMap<u16, Key>,
}

impl<'a> Authorizer<'a> {
    pub fn new(state: &'a EngineState) -> Self {
        Self {
            catalog: &state.schema.catalog,
            arrays: state.arrays(),
            graph_keys: state
                .schema
                .graph_ids()
                .into_iter()
                .map(|(key, id)| (id, key))
                .collect(),
        }
    }

    /// The resource in words, as a refusal and the `AUTHZ` record name it.
    pub fn describe(&self, resource: &Resource) -> String {
        resource.describe(self.arrays)
    }

    /// Does the grant's target cover the resource? The ancestor walk.
    fn target_covers(&self, target: &GrantTarget, resource: &Resource) -> bool {
        match (target, resource) {
            (GrantTarget::Database, _) => true,
            (GrantTarget::Graph(k), Resource::Graph(g)) => k == g,
            (GrantTarget::Graph(k), Resource::Node(n)) => {
                self.graph_keys.get(&self.graph_of(*n)) == Some(k)
            }
            // A grant's node target is a reference (DEC-70 (3)): the walk is
            // over slots, from the slot the reference names.
            (GrantTarget::Node(root), Resource::Node(n)) => {
                let Some(root) = self.arrays.slot_of(root) else {
                    return false;
                };
                let mut at = Some(*n);
                while let Some(node) = at {
                    if node == root {
                        return true;
                    }
                    at = self.parent_of(node);
                }
                false
            }
            (GrantTarget::Node(_), Resource::Graph(_) | Resource::Database)
            | (GrantTarget::Graph(_), Resource::Database) => false,
        }
    }

    fn graph_of(&self, node: NodeId) -> u16 {
        if self.arrays.is_alive(node) {
            self.arrays.graph_of(node).0
        } else {
            u16::MAX
        }
    }

    fn parent_of(&self, node: NodeId) -> Option<NodeId> {
        self.arrays
            .is_alive(node)
            .then(|| self.arrays.parent_of(node))
            .flatten()
    }

    /// May the subject hold `scope` on the resource — by a grant, within
    /// its ceiling? Pure: no error, no hint.
    pub fn granted(&self, subject: &Subject, scope: RequiredScope, resource: &Resource) -> bool {
        if !subject.grant_checked {
            return true;
        }
        subject.holds(scope)
            && self.catalog.grants.iter().any(|grant| {
                grant.subject == subject.id
                    && self
                        .catalog
                        .roles
                        .get(&grant.role)
                        .is_some_and(|role| role.scopes.iter().any(|s| required(*s) == scope))
                    && self.target_covers(&grant.target, resource)
            })
    }

    /// The same, as the registry says it (SPEC-02 §12.18 b): a refusal
    /// names the subject, the scope and the resource.
    pub fn require(
        &self,
        subject: &Subject,
        scope: RequiredScope,
        resource: &Resource,
    ) -> Result<(), KernelError> {
        if self.granted(subject, scope, resource) {
            return Ok(());
        }
        let name = scope_name(scope);
        Err(KernelError::new(
            crate::error::codes::FORBIDDEN,
            format!(
                "subject `{}` may not `{name}`: {}",
                subject.id,
                self.describe(resource)
            ),
            format!(
                "no grant covering {} with `{name}`{}",
                self.describe(resource),
                if subject.holds(scope) {
                    ""
                } else {
                    " — and the session's ceiling does not hold it"
                }
            ),
        ))
    }

    /// The graphs the subject holds a grant for (SPEC-02 §12.27): `None`
    /// when a grant of its covers the database — every graph; else the
    /// graphs its graph grants name and the ones its node grants stand in,
    /// whatever scope the grants carry. Empty when it holds none.
    pub fn readable_graphs(&self, subject: &Subject) -> Option<BTreeSet<Key>> {
        if !subject.grant_checked {
            return None;
        }
        let grants: Vec<&icelatte_schema::entities::Grant> = self
            .catalog
            .grants
            .iter()
            .filter(|grant| {
                grant.subject == subject.id
                    && self
                        .catalog
                        .roles
                        .get(&grant.role)
                        .is_some_and(|role| !role.scopes.is_empty())
            })
            .collect();
        if grants
            .iter()
            .any(|g| matches!(g.target, GrantTarget::Database))
        {
            return None;
        }
        let mut graphs: BTreeSet<Key> = grants
            .iter()
            .filter_map(|g| match &g.target {
                GrantTarget::Graph(key) => Some(key.clone()),
                GrantTarget::Node(root) => self.arrays.slot_of(root).and_then(|root| {
                    let graph = self.graph_of(root);
                    (graph != u16::MAX)
                        .then(|| self.graph_keys.get(&graph).cloned())
                        .flatten()
                }),
                GrantTarget::Database => None,
            })
            .collect();
        graphs.retain(|key| self.catalog.graphs.contains_key(key));
        Some(graphs)
    }

    /// The nodes the subject may read: `None` when it may read every node
    /// (trusted, or a graph/database grant over all there is), else the
    /// covered set. Used to filter cursors, snapshots and watches.
    pub fn readable_nodes(&self, subject: &Subject) -> Option<BTreeSet<u32>> {
        if !subject.grant_checked {
            return None;
        }
        if !subject.holds(RequiredScope::ReadSubtree) {
            return Some(BTreeSet::new());
        }
        let mine: Vec<&icelatte_schema::entities::Grant> = self
            .catalog
            .grants
            .iter()
            .filter(|grant| {
                grant.subject == subject.id
                    && self
                        .catalog
                        .roles
                        .get(&grant.role)
                        .is_some_and(|role| role.scopes.contains(&Scope::ReadSubtree))
            })
            .collect();
        if mine
            .iter()
            .any(|g| matches!(g.target, GrantTarget::Database))
        {
            return None;
        }
        let graphs: BTreeSet<&Key> = mine
            .iter()
            .filter_map(|g| match &g.target {
                GrantTarget::Graph(k) => Some(k),
                _ => None,
            })
            .collect();
        let roots: BTreeSet<NodeId> = mine
            .iter()
            .filter_map(|g| match &g.target {
                GrantTarget::Node(reference) => self.arrays.slot_of(reference),
                _ => None,
            })
            .collect();
        let mut covered = BTreeSet::new();
        for id in 0..self.arrays.len() as u32 {
            let node = NodeId(id);
            if !self.arrays.is_alive(node) {
                continue;
            }
            let in_graph = self
                .graph_keys
                .get(&self.graph_of(node))
                .is_some_and(|k| graphs.contains(k));
            let mut under_root = false;
            let mut at = Some(node);
            while let Some(cur) = at {
                if roots.contains(&cur) {
                    under_root = true;
                    break;
                }
                at = self.parent_of(cur);
            }
            if in_graph || under_root {
                covered.insert(id);
            }
        }
        Some(covered)
    }
}

/// What a command was checked on, for the `AUTHZ` record.
pub struct Checked {
    pub command: &'static str,
    pub scopes: Vec<&'static str>,
    pub targets: Vec<String>,
}

impl Checked {
    pub fn empty(command: &'static str) -> Self {
        Self {
            command,
            scopes: Vec::new(),
            targets: Vec::new(),
        }
    }
}

/// Record one check: `Ok` accumulates what was checked, `Err` is the refusal.
pub fn check(
    auth: &Authorizer<'_>,
    subject: &Subject,
    checked: &mut Checked,
    scope: RequiredScope,
    resource: Resource,
) -> Result<(), KernelError> {
    // Recorded before the verdict: a deny names what was asked and refused.
    checked.scopes.push(scope_name(scope));
    checked.targets.push(auth.describe(&resource));
    auth.require(subject, scope, &resource)
}

/// Build the `AUTHZ` record of a decision.
pub fn record(subject: &Subject, allow: bool, checked: &Checked, missing: Option<&str>) -> Record {
    Record::new(crate::records::RecordData::Authz {
        subject: subject.id.clone(),
        allow,
        command: checked.command.to_string(),
        scopes: checked.scopes.iter().map(|s| s.to_string()).collect(),
        targets: checked.targets.clone(),
        missing: missing.map(str::to_string),
    })
}
