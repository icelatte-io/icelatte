//! Structural SoA/CSR arrays (ARCHITECTURE §4): the composition forest and
//! the dependency DAG over one node-id space.
//!
//! Design invariants (all asserted by [`GraphArrays::assert_invariants`],
//! exercised in tests):
//! - `node_id` == array index; ids are allocated monotonically and never
//!   reused; deletion is a tombstone (`alive = false`) — logical, replayable.
//! - parents are allocated before children (`parent < id`) and composition
//!   edges stay inside their graph (ARCHITECTURE §4).
//! - dependency edges MAY cross graphs; self-loops are structurally banned.
//! - every mutation of a node (add child, delete, edge attach/detach, state
//!   change) bumps that node's epoch by exactly 1.
//! - CSR target lists are strictly ascending (binary-searchable); edge CSR
//!   entries reference live edges only.
//! - every slot holds one node's reference, and a reference names one slot
//!   (SPEC-01 §19 DEC-70 (1); SPEC-03 §9.17 (c)): the reference is the
//!   identifier a caller names a node by, the slot the kernel's own locater.

use std::collections::HashMap;

use crate::ids::{EdgeId, Epoch, GraphId, IdSpaceError, NO_PARENT, NodeId, NodeIdSpace, NodeRef};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArrayError {
    IdSpace(IdSpaceError),
    NodeNotFound(NodeId),
    NodeDead(NodeId),
    ParentNotFound(NodeId),
    ParentDead(NodeId),
    /// Composition edges must stay inside their graph (ARCH §4).
    CrossGraphComposition {
        parent: GraphId,
        child: GraphId,
    },
    /// Structural HAS_DEPENDENTS guard: children or dependency edges exist.
    HasDependents {
        children: usize,
        dep_edges: usize,
    },
    /// Snapshot import rejected: raw vectors are structurally inconsistent.
    MalformedRaw {
        reason: String,
    },
    EdgeNotFound(EdgeId),
    /// Dependency self-loop (cycle detection beyond this is R4, engine).
    SelfLoop {
        node: NodeId,
    },
    EdgeAlreadyDead(EdgeId),
    /// A reference another node holds — alive or deleted, a reference is
    /// never given twice (SPEC-01 §19 DEC-70 (1)).
    ReferenceHeld(NodeRef),
    /// A node's reference is not one: the nil UUID, or another layout than
    /// version 4's.
    ReferenceNotVersion4(NodeRef),
    /// A name a node of the same group holds — a sibling, or for a root
    /// another root of the graph (SPEC-01 §19 DEC-70 (2)).
    NameHeld {
        name: Box<str>,
        holder: NodeId,
    },
    /// A move under a parent of another graph: a composition edge stays
    /// inside its graph (SPEC-01 §15; SPEC-02 §12.65).
    AnotherGraph {
        node: NodeId,
        parent: NodeId,
    },
    /// A move under the node itself or under a node below it.
    MoveCycle {
        node: NodeId,
        parent: NodeId,
    },
}

impl std::fmt::Display for ArrayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ArrayError::IdSpace(e) => write!(f, "{e}"),
            ArrayError::NodeNotFound(n) => write!(f, "node {n} not found"),
            ArrayError::NodeDead(n) => write!(f, "node {n} is deleted"),
            ArrayError::ParentNotFound(n) => write!(f, "parent {n} not found"),
            ArrayError::ParentDead(n) => write!(f, "parent {n} is deleted"),
            ArrayError::CrossGraphComposition { parent, child } => {
                write!(
                    f,
                    "composition edge crosses graphs: parent graph {parent}, child graph {child}"
                )
            }
            ArrayError::HasDependents {
                children,
                dep_edges,
            } => {
                write!(
                    f,
                    "node has dependents: {children} children, {dep_edges} dependency edges"
                )
            }
            ArrayError::MalformedRaw { reason } => {
                write!(f, "malformed raw arrays: {reason}")
            }
            ArrayError::EdgeNotFound(e) => write!(f, "edge {e} not found"),
            ArrayError::SelfLoop { node } => write!(f, "self-loop on node {node}"),
            ArrayError::EdgeAlreadyDead(e) => write!(f, "edge {e} already removed"),
            ArrayError::ReferenceHeld(r) => write!(f, "the reference {r} is held by a node"),
            ArrayError::ReferenceNotVersion4(r) => {
                write!(f, "the reference {r} is not a UUID in version 4's layout")
            }
            ArrayError::NameHeld { name, holder } => {
                write!(f, "the name {name} is held by node {holder}")
            }
            ArrayError::AnotherGraph { node, parent } => {
                write!(
                    f,
                    "node {node} is of another graph than its parent {parent}"
                )
            }
            ArrayError::MoveCycle { node, parent } => {
                write!(f, "node {node} cannot lie below its parent {parent}")
            }
        }
    }
}

impl std::error::Error for ArrayError {}

impl From<IdSpaceError> for ArrayError {
    fn from(e: IdSpaceError) -> Self {
        ArrayError::IdSpace(e)
    }
}

/// One dependency edge record (ARCH §4 edge table).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeRec {
    pub src: NodeId,
    pub dst: NodeId,
    /// EdgeKind registry byte (SPEC-01 §10; validated at schema level).
    pub kind: u8,
    pub aux: u32,
    pub alive: bool,
}

/// Raw SoA snapshot of the arrays (SPEC-03 §3 structural_arrays block).
/// Field widths and ordering are fixed by the spec.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RawArrays {
    pub alive: Vec<u8>,
    pub parent: Vec<u32>,
    pub graph: Vec<u16>,
    pub node_type: Vec<u16>,
    pub state: Vec<u8>,
    pub epoch: Vec<u64>,
    pub attr_count: Vec<u16>,
    pub child_off: Vec<u64>,
    pub child_tgt: Vec<u32>,
    pub dep_out_off: Vec<u64>,
    pub dep_out_tgt: Vec<u32>,
    pub dep_in_off: Vec<u64>,
    pub dep_in_tgt: Vec<u32>,
    /// `(src, dst, kind, aux, alive)` per edge, edge_id == index.
    pub edges: Vec<(u32, u32, u8, u32, u8)>,
    /// `reference[u8·16·V]` (SPEC-03 §9.17 (c)): each node's reference.
    pub reference: Vec<[u8; 16]>,
    /// Each node's name (SPEC-01 §19 DEC-70 (2)), in slot order; empty for a
    /// slot no node was ever given, or whose node is deleted.
    pub name: Vec<Box<str>>,
}

/// The scope of a root's names: a root is named among the roots of its
/// graph, a child among the children of its parent — the scope is the
/// parent's slot, or this mark and the graph's id.
const ROOT_SCOPE: u64 = 1 << 63;

/// Structural SoA/CSR arrays. `V` = id-space watermark; all per-node vectors
/// are indexed by `node_id`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GraphArrays {
    space: NodeIdSpace,
    alive: Vec<bool>,
    parent: Vec<Option<NodeId>>,
    graph: Vec<GraphId>,
    node_type: Vec<u16>,
    state: Vec<u8>,
    epoch: Vec<Epoch>,
    attr_count: Vec<u16>,
    // Composition CSR: children sorted strictly ascending.
    child_off: Vec<u64>,
    child_tgt: Vec<NodeId>,
    // Dependency CSR: edge ids sorted ascending (both directions).
    dep_out_off: Vec<u64>,
    dep_out_tgt: Vec<EdgeId>,
    dep_in_off: Vec<u64>,
    dep_in_tgt: Vec<EdgeId>,
    // Edge table; edge_id == index.
    edges: Vec<EdgeRec>,
    // The reference of each slot, and its inverse — the view from a reference
    // to its slot. Both are rebuilt together at a snapshot restore.
    reference: Vec<NodeRef>,
    ref_index: HashMap<NodeRef, u32>,
    // Each node's name, and the view from a group and a name to the node
    // that holds it — what an address by name is resolved by.
    name: Vec<Box<str>>,
    named: HashMap<(u64, Box<str>), u32>,
}

impl GraphArrays {
    pub fn new(space: NodeIdSpace) -> Self {
        let v = space.watermark() as usize;
        Self {
            space,
            alive: vec![false; v],
            parent: vec![None; v],
            graph: vec![GraphId(0); v],
            node_type: vec![0; v],
            state: vec![0; v],
            epoch: vec![Epoch(0); v],
            attr_count: vec![0; v],
            child_off: vec![0; v + 1],
            child_tgt: Vec::new(),
            dep_out_off: vec![0; v + 1],
            dep_out_tgt: Vec::new(),
            dep_in_off: vec![0; v + 1],
            dep_in_tgt: Vec::new(),
            edges: Vec::new(),
            reference: vec![NodeRef::NIL; v],
            ref_index: HashMap::new(),
            name: vec![Box::<str>::from(""); v],
            named: HashMap::new(),
        }
    }

    pub fn id_space(&self) -> &NodeIdSpace {
        &self.space
    }

    pub fn len(&self) -> usize {
        self.space.watermark() as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn touch(&mut self, id: NodeId) {
        self.epoch[id.0 as usize].0 += 1;
    }

    /// Grow the SoA vectors for a freshly allocated id: per-node slots plus
    /// a new CSR sentinel (each offset run's end == current target length).
    fn grow_for(&mut self) {
        self.alive.push(false);
        self.parent.push(None);
        self.graph.push(GraphId(0));
        self.node_type.push(0);
        self.state.push(0);
        self.epoch.push(Epoch(0));
        self.attr_count.push(0);
        self.child_off.push(self.child_tgt.len() as u64);
        self.dep_out_off.push(self.dep_out_tgt.len() as u64);
        self.dep_in_off.push(self.dep_in_tgt.len() as u64);
        self.reference.push(NodeRef::NIL);
        self.name.push(Box::<str>::from(""));
    }

    /// The group a node's name is unique in: its parent's slot, or — for a
    /// root — the mark and its graph.
    fn scope_of(&self, id: NodeId) -> u64 {
        match self.parent[id.0 as usize] {
            Some(parent) => u64::from(parent.0),
            None => ROOT_SCOPE | u64::from(self.graph[id.0 as usize].0),
        }
    }

    fn check_name(&self, scope: u64, name: &str) -> Result<(), ArrayError> {
        match self.named.get(&(scope, Box::<str>::from(name))) {
            Some(&holder) => Err(ArrayError::NameHeld {
                name: name.into(),
                holder: NodeId(holder),
            }),
            None => Ok(()),
        }
    }

    /// Give a live node its name, checked free in its group; the name it had
    /// is given back.
    fn set_name(&mut self, id: NodeId, name: &str) -> Result<(), ArrayError> {
        let scope = self.scope_of(id);
        self.check_name(scope, name)?;
        self.forget_name(id);
        self.name[id.0 as usize] = name.into();
        self.named.insert((scope, name.into()), id.0);
        Ok(())
    }

    /// Take the node's name out of the view; the name is free again.
    fn forget_name(&mut self, id: NodeId) {
        let scope = self.scope_of(id);
        let name = std::mem::take(&mut self.name[id.0 as usize]);
        if !name.is_empty() {
            self.named.remove(&(scope, name));
        }
    }

    /// The reference of a node — `None` for a slot no node was ever given.
    pub fn reference_of(&self, id: NodeId) -> Option<NodeRef> {
        self.reference.get(id.0 as usize).copied()
    }

    /// How a node is named in a message: its reference's text — a slot is
    /// named by no reply (SPEC-02 §12.64). A slot no creation gave a
    /// reference is said to be one: an invariant, never an answer.
    pub fn text_of(&self, id: NodeId) -> String {
        match self.reference_of(id) {
            Some(reference) if !reference.is_nil() => reference.text(),
            _ => format!("slot {} (no reference)", id.0),
        }
    }

    /// Every slot's reference, in slot order — what a checkpoint carries
    /// and what the reference table is loaded from.
    pub fn references(&self) -> &[NodeRef] {
        &self.reference
    }

    /// The slot a reference names — alive or deleted; `None` when no node
    /// was ever given it. The liveness is the caller's to read.
    pub fn slot_of(&self, reference: &NodeRef) -> Option<NodeId> {
        self.ref_index.get(reference).map(|&s| NodeId(s))
    }

    /// Does a node — alive or deleted — hold this reference?
    pub fn holds_reference(&self, reference: &NodeRef) -> bool {
        self.ref_index.contains_key(reference)
    }

    fn check_reference(&self, reference: NodeRef) -> Result<(), ArrayError> {
        if !reference.is_version4() {
            return Err(ArrayError::ReferenceNotVersion4(reference));
        }
        if self.ref_index.contains_key(&reference) {
            return Err(ArrayError::ReferenceHeld(reference));
        }
        Ok(())
    }

    fn set_reference(&mut self, id: NodeId, reference: NodeRef) {
        let idx = id.0 as usize;
        self.reference[idx] = reference;
        self.ref_index.insert(reference, id.0);
    }

    fn alive_node(&self, id: NodeId) -> Result<usize, ArrayError> {
        let idx = id.0 as usize;
        if idx >= self.alive.len() {
            return Err(ArrayError::NodeNotFound(id));
        }
        if !self.alive[idx] {
            return Err(ArrayError::NodeDead(id));
        }
        Ok(idx)
    }

    /// Insert `item` into the ascending run `tgt[lo..hi]`.
    fn csr_insert<T: Ord + Copy>(tgt: &mut Vec<T>, lo: usize, hi: usize, item: T) {
        let pos = lo + tgt[lo..hi].partition_point(|x| *x < item);
        tgt.insert(pos, item);
    }

    /// Remove `item` from the ascending run `tgt[lo..hi]` (must exist).
    fn csr_remove<T: Ord + Copy + std::fmt::Debug>(
        tgt: &mut Vec<T>,
        lo: usize,
        hi: usize,
        item: T,
    ) {
        let pos = lo + tgt[lo..hi].partition_point(|x| *x < item);
        debug_assert_eq!(tgt[pos], item, "csr item must exist");
        tgt.remove(pos);
    }

    // -- structural mutations ------------------------------------------------

    /// Add a root of the composition forest (its own graph subset), with
    /// its reference — the node's identifier, checked before a slot is spent
    /// — and the name a nameless creation takes.
    pub fn add_root(
        &mut self,
        graph: GraphId,
        node_type: u16,
        reference: NodeRef,
    ) -> Result<NodeId, ArrayError> {
        self.add_root_as(graph, node_type, reference, &reference.derived_name())
    }

    /// A root with the name its creator gives it (SPEC-01 §19 DEC-70 (2)).
    pub fn add_root_as(
        &mut self,
        graph: GraphId,
        node_type: u16,
        reference: NodeRef,
        name: &str,
    ) -> Result<NodeId, ArrayError> {
        let scope = ROOT_SCOPE | u64::from(graph.0);
        self.check_name(scope, name)?;
        self.check_reference(reference)?;
        let id = self.space.allocate()?;
        self.grow_for();
        let idx = id.0 as usize;
        self.alive[idx] = true;
        self.parent[idx] = None;
        self.graph[idx] = graph;
        self.node_type[idx] = node_type;
        self.epoch[idx] = Epoch(1); // creation is the first mutation
        self.set_reference(id, reference);
        self.set_name(id, name)?;
        Ok(id)
    }

    /// Add a child under `parent` (composition edge, same graph, epoch bumps),
    /// with its reference — and the name a nameless creation takes.
    pub fn add_child(
        &mut self,
        parent: NodeId,
        node_type: u16,
        reference: NodeRef,
    ) -> Result<NodeId, ArrayError> {
        self.add_child_as(parent, node_type, reference, &reference.derived_name())
    }

    /// A child with the name its creator gives it (SPEC-01 §19 DEC-70 (2)).
    pub fn add_child_as(
        &mut self,
        parent: NodeId,
        node_type: u16,
        reference: NodeRef,
        name: &str,
    ) -> Result<NodeId, ArrayError> {
        self.alive_node(parent).map_err(|e| match e {
            ArrayError::NodeNotFound(_) => ArrayError::ParentNotFound(parent),
            ArrayError::NodeDead(_) => ArrayError::ParentDead(parent),
            other => other,
        })?;
        self.check_name(u64::from(parent.0), name)?;
        self.check_reference(reference)?;
        let p = self.alive_node(parent).map_err(|e| match e {
            ArrayError::NodeNotFound(_) => ArrayError::ParentNotFound(parent),
            ArrayError::NodeDead(_) => ArrayError::ParentDead(parent),
            other => other,
        })?;
        let id = self.space.allocate()?;
        self.grow_for();
        let idx = id.0 as usize;
        self.alive[idx] = true;
        self.parent[idx] = Some(parent);
        self.graph[idx] = self.graph[p];
        self.node_type[idx] = node_type;
        self.epoch[idx] = Epoch(1);

        self.set_reference(id, reference);
        self.set_name(id, name)?;

        // Composition CSR insert for the parent.
        self.touch(parent);
        let lo = self.child_off[parent.0 as usize] as usize;
        let hi = self.child_off[parent.0 as usize + 1] as usize;
        Self::csr_insert(&mut self.child_tgt, lo, hi, id);
        for off in self.child_off[parent.0 as usize + 1..].iter_mut() {
            *off += 1;
        }
        Ok(id)
    }

    /// Structurally delete a node: rejected while alive children or live
    /// dependency edges reference it (the HAS_DEPENDENTS guard, SPEC-01 §3).
    pub fn delete_node(&mut self, id: NodeId) -> Result<(), ArrayError> {
        let idx = self.alive_node(id)?;
        let children = self.child_off[idx + 1] - self.child_off[idx];
        let dep_out = self.dep_out_off[idx + 1] - self.dep_out_off[idx];
        let dep_in = self.dep_in_off[idx + 1] - self.dep_in_off[idx];
        if children != 0 || dep_out != 0 || dep_in != 0 {
            return Err(ArrayError::HasDependents {
                children: children as usize,
                dep_edges: (dep_out + dep_in) as usize,
            });
        }
        self.forget_name(id);
        if let Some(parent) = self.parent[idx] {
            let lo = self.child_off[parent.0 as usize] as usize;
            let hi = self.child_off[parent.0 as usize + 1] as usize;
            Self::csr_remove(&mut self.child_tgt, lo, hi, id);
            for off in self.child_off[parent.0 as usize + 1..].iter_mut() {
                *off -= 1;
            }
            self.touch(parent);
        }
        self.alive[idx] = false;
        self.parent[idx] = None;
        self.touch(id);
        Ok(())
    }

    /// The node's name (SPEC-01 §19 DEC-70 (2)).
    pub fn name_of(&self, id: NodeId) -> &str {
        &self.name[id.0 as usize]
    }

    /// The live child of `parent` that holds `name`, if one does.
    pub fn child_named(&self, parent: NodeId, name: &str) -> Option<NodeId> {
        self.named
            .get(&(u64::from(parent.0), Box::<str>::from(name)))
            .map(|&slot| NodeId(slot))
    }

    /// The live root of `graph` that holds `name`, if one does.
    pub fn root_named(&self, graph: GraphId, name: &str) -> Option<NodeId> {
        self.named
            .get(&(ROOT_SCOPE | u64::from(graph.0), Box::<str>::from(name)))
            .map(|&slot| NodeId(slot))
    }

    /// Give a live node another name: refused for a name a node of its
    /// group holds, free for its own.
    pub fn rename(&mut self, id: NodeId, name: &str) -> Result<(), ArrayError> {
        self.alive_node(id)?;
        self.set_name(id, name)?;
        self.touch(id);
        Ok(())
    }

    /// Move a live node, with everything below it, under another live parent
    /// of its graph: its name must be free among the new parent's children,
    /// and the parent must not be the node or lie below it. The composition
    /// edge moves; nothing stored does.
    pub fn move_under(&mut self, id: NodeId, parent: NodeId) -> Result<(), ArrayError> {
        self.alive_node(id)?;
        self.alive_node(parent).map_err(|e| match e {
            ArrayError::NodeNotFound(_) => ArrayError::ParentNotFound(parent),
            ArrayError::NodeDead(_) => ArrayError::ParentDead(parent),
            other => other,
        })?;
        if self.graph[id.0 as usize] != self.graph[parent.0 as usize] {
            return Err(ArrayError::AnotherGraph { node: id, parent });
        }
        let old = self.parent[id.0 as usize];
        if old == Some(parent) {
            return Ok(());
        }
        let mut above = Some(parent);
        while let Some(node) = above {
            if node == id {
                return Err(ArrayError::MoveCycle { node: id, parent });
            }
            above = self.parent[node.0 as usize];
        }
        self.check_name(u64::from(parent.0), &self.name[id.0 as usize])?;
        // The name leaves the old group before the parent changes — it is
        // indexed by the group it is unique in.
        let name = self.name[id.0 as usize].clone();
        self.forget_name(id);
        // Out of the old parent's children, into the new parent's.
        if let Some(old) = old {
            let lo = self.child_off[old.0 as usize] as usize;
            let hi = self.child_off[old.0 as usize + 1] as usize;
            Self::csr_remove(&mut self.child_tgt, lo, hi, id);
            for off in self.child_off[old.0 as usize + 1..].iter_mut() {
                *off -= 1;
            }
            self.touch(old);
        }
        let lo = self.child_off[parent.0 as usize] as usize;
        let hi = self.child_off[parent.0 as usize + 1] as usize;
        Self::csr_insert(&mut self.child_tgt, lo, hi, id);
        for off in self.child_off[parent.0 as usize + 1..].iter_mut() {
            *off += 1;
        }
        self.parent[id.0 as usize] = Some(parent);
        self.name[id.0 as usize] = name.clone();
        self.named.insert((u64::from(parent.0), name), id.0);
        self.touch(parent);
        self.touch(id);
        Ok(())
    }

    /// Add a dependency edge `src --kind--> dst`. May cross graphs (ARCH §4);
    /// both endpoints must be alive; self-loops rejected structurally.
    pub fn add_edge(
        &mut self,
        src: NodeId,
        dst: NodeId,
        kind: u8,
        aux: u32,
    ) -> Result<EdgeId, ArrayError> {
        self.alive_node(src)?;
        self.alive_node(dst)?;
        if src == dst {
            return Err(ArrayError::SelfLoop { node: src });
        }
        let eid = EdgeId(self.edges.len() as u32);
        self.edges.push(EdgeRec {
            src,
            dst,
            kind,
            aux,
            alive: true,
        });

        let s = src.0 as usize;
        let d = dst.0 as usize;
        Self::csr_insert(
            &mut self.dep_out_tgt,
            self.dep_out_off[s] as usize,
            self.dep_out_off[s + 1] as usize,
            eid,
        );
        for off in self.dep_out_off[s + 1..].iter_mut() {
            *off += 1;
        }
        Self::csr_insert(
            &mut self.dep_in_tgt,
            self.dep_in_off[d] as usize,
            self.dep_in_off[d + 1] as usize,
            eid,
        );
        for off in self.dep_in_off[d + 1..].iter_mut() {
            *off += 1;
        }
        self.touch(src);
        self.touch(dst);
        Ok(eid)
    }

    /// Remove a live dependency edge; both endpoint epochs bump.
    pub fn remove_edge(&mut self, eid: EdgeId) -> Result<(), ArrayError> {
        let idx = eid.0 as usize;
        let rec = self
            .edges
            .get(idx)
            .copied()
            .ok_or(ArrayError::EdgeNotFound(eid))?;
        if !rec.alive {
            return Err(ArrayError::EdgeAlreadyDead(eid));
        }
        let s = rec.src.0 as usize;
        let d = rec.dst.0 as usize;
        Self::csr_remove(
            &mut self.dep_out_tgt,
            self.dep_out_off[s] as usize,
            self.dep_out_off[s + 1] as usize,
            eid,
        );
        for off in self.dep_out_off[s + 1..].iter_mut() {
            *off -= 1;
        }
        Self::csr_remove(
            &mut self.dep_in_tgt,
            self.dep_in_off[d] as usize,
            self.dep_in_off[d + 1] as usize,
            eid,
        );
        for off in self.dep_in_off[d + 1..].iter_mut() {
            *off -= 1;
        }
        self.edges[idx].alive = false;
        self.touch(rec.src);
        self.touch(rec.dst);
        Ok(())
    }

    /// Raw state write (engine guards transitions — R5/T-201); epoch bumps.
    pub fn set_state(&mut self, id: NodeId, state: u8) -> Result<(), ArrayError> {
        self.alive_node(id)?;
        self.state[id.0 as usize] = state;
        self.touch(id);
        Ok(())
    }

    /// Attribute-set cardinality update (engine/tx on cell writes); epoch bumps.
    pub fn set_attr_count(&mut self, id: NodeId, count: u16) -> Result<(), ArrayError> {
        self.alive_node(id)?;
        self.attr_count[id.0 as usize] = count;
        self.touch(id);
        Ok(())
    }

    /// Bump a node's epoch for a mutation the arrays do not carry
    /// themselves (cell writes live in the engine's cell store; the epoch is
    /// the per-node change counter, ARCHITECTURE §4).
    pub fn touch_node(&mut self, id: NodeId) -> Result<(), ArrayError> {
        self.alive_node(id)?;
        self.touch(id);
        Ok(())
    }

    // -- reads ---------------------------------------------------------------

    pub fn is_alive(&self, id: NodeId) -> bool {
        id.0 < self.alive.len() as u32 && self.alive[id.0 as usize]
    }

    pub fn parent_of(&self, id: NodeId) -> Option<NodeId> {
        self.parent[id.0 as usize]
    }

    pub fn graph_of(&self, id: NodeId) -> GraphId {
        self.graph[id.0 as usize]
    }

    pub fn type_of(&self, id: NodeId) -> u16 {
        self.node_type[id.0 as usize]
    }

    pub fn state_of(&self, id: NodeId) -> u8 {
        self.state[id.0 as usize]
    }

    pub fn epoch_of(&self, id: NodeId) -> Epoch {
        self.epoch[id.0 as usize]
    }

    pub fn attr_count_of(&self, id: NodeId) -> u16 {
        self.attr_count[id.0 as usize]
    }

    /// Children of `id`, strictly ascending (composition CSR run).
    pub fn children_of(&self, id: NodeId) -> &[NodeId] {
        let lo = self.child_off[id.0 as usize] as usize;
        let hi = self.child_off[id.0 as usize + 1] as usize;
        &self.child_tgt[lo..hi]
    }

    pub fn dep_out_ids(&self, id: NodeId) -> &[EdgeId] {
        let lo = self.dep_out_off[id.0 as usize] as usize;
        let hi = self.dep_out_off[id.0 as usize + 1] as usize;
        &self.dep_out_tgt[lo..hi]
    }

    pub fn dep_in_ids(&self, id: NodeId) -> &[EdgeId] {
        let lo = self.dep_in_off[id.0 as usize] as usize;
        let hi = self.dep_in_off[id.0 as usize + 1] as usize;
        &self.dep_in_tgt[lo..hi]
    }

    pub fn edge(&self, eid: EdgeId) -> Option<&EdgeRec> {
        self.edges.get(eid.0 as usize).filter(|e| e.alive)
    }

    /// The edge-table slot, live OR dead (`edge` serves live edges only).
    pub fn edge_slot(&self, eid: EdgeId) -> Option<&EdgeRec> {
        self.edges.get(eid.0 as usize)
    }

    pub fn edge_count(&self) -> usize {
        self.edges.iter().filter(|e| e.alive).count()
    }

    /// Edge-table slots — live AND dead. Edge ids are slot indexes and dead
    /// slots are never reused, so this is also the id the next edge takes.
    pub fn edge_slots(&self) -> usize {
        self.edges.len()
    }

    pub fn alive_count(&self) -> usize {
        self.alive.iter().filter(|a| **a).count()
    }

    /// Export to the snapshot encoding (SPEC-03 §3 structural_arrays).
    /// Roots and dead nodes carry `NO_PARENT`; dead nodes carry `alive = 0`.
    pub fn to_raw(&self) -> RawArrays {
        RawArrays {
            alive: self.alive.iter().map(|a| u8::from(*a)).collect(),
            parent: self
                .parent
                .iter()
                .map(|p| p.map_or(NO_PARENT, |n| n.0))
                .collect(),
            graph: self.graph.iter().map(|g| g.0).collect(),
            node_type: self.node_type.clone(),
            state: self.state.clone(),
            epoch: self.epoch.iter().map(|e| e.0).collect(),
            attr_count: self.attr_count.clone(),
            child_off: self.child_off.clone(),
            child_tgt: self.child_tgt.iter().map(|n| n.0).collect(),
            dep_out_off: self.dep_out_off.clone(),
            dep_out_tgt: self.dep_out_tgt.iter().map(|e| e.0).collect(),
            dep_in_off: self.dep_in_off.clone(),
            dep_in_tgt: self.dep_in_tgt.iter().map(|e| e.0).collect(),
            edges: self
                .edges
                .iter()
                .map(|e| (e.src.0, e.dst.0, e.kind, e.aux, u8::from(e.alive)))
                .collect(),
            reference: self.reference.iter().map(|r| r.0).collect(),
            name: self.name.clone(),
        }
    }

    /// Rebuild from a snapshot export; the id-space watermark derives from
    /// the per-node vector length. Callers verify invariants after import.
    pub fn from_raw(raw: &RawArrays) -> Result<Self, ArrayError> {
        let v = raw.alive.len();
        if raw.parent.len() != v
            || raw.graph.len() != v
            || raw.node_type.len() != v
            || raw.state.len() != v
            || raw.epoch.len() != v
            || raw.attr_count.len() != v
            || raw.child_off.len() != v + 1
            || raw.dep_out_off.len() != v + 1
            || raw.dep_in_off.len() != v + 1
            || raw.reference.len() != v
            || raw.name.len() != v
        {
            return Err(ArrayError::MalformedRaw {
                reason: "per-node vector length mismatch".into(),
            });
        }
        let mut arrays = Self::new(NodeIdSpace::restore(v as u32));
        arrays.reference = raw.reference.iter().map(|b| NodeRef(*b)).collect();
        arrays.ref_index.clear();
        for (idx, r) in arrays.reference.iter().enumerate() {
            if !r.is_version4() || arrays.ref_index.insert(*r, idx as u32).is_some() {
                return Err(ArrayError::MalformedRaw {
                    reason: format!(
                        "the reference {} of slot {idx} is held twice or is no reference",
                        r.text()
                    ),
                });
            }
        }
        arrays.name = raw.name.clone();
        arrays.alive = raw.alive.iter().map(|a| *a != 0).collect();
        arrays.parent = raw
            .parent
            .iter()
            .map(|p| {
                if *p == NO_PARENT {
                    None
                } else {
                    Some(NodeId(*p))
                }
            })
            .collect();
        arrays.graph = raw.graph.iter().map(|g| GraphId(*g)).collect();
        arrays.node_type = raw.node_type.clone();
        arrays.state = raw.state.clone();
        arrays.epoch = raw.epoch.iter().map(|e| Epoch(*e)).collect();
        arrays.attr_count = raw.attr_count.clone();
        arrays.child_off = raw.child_off.clone();
        arrays.child_tgt = raw.child_tgt.iter().map(|n| NodeId(*n)).collect();
        arrays.dep_out_off = raw.dep_out_off.clone();
        arrays.dep_out_tgt = raw.dep_out_tgt.iter().map(|e| EdgeId(*e)).collect();
        arrays.dep_in_off = raw.dep_in_off.clone();
        arrays.dep_in_tgt = raw.dep_in_tgt.iter().map(|e| EdgeId(*e)).collect();
        arrays.edges = raw
            .edges
            .iter()
            .map(|(src, dst, kind, aux, alive)| EdgeRec {
                src: NodeId(*src),
                dst: NodeId(*dst),
                kind: *kind,
                aux: *aux,
                alive: *alive != 0,
            })
            .collect();
        // The view from a group and a name to its node, from the names as
        // they were written: a name held twice in one group is not a
        // database this builds.
        for slot in 0..v as u32 {
            let id = NodeId(slot);
            if !arrays.alive[slot as usize] {
                continue;
            }
            let scope = arrays.scope_of(id);
            let name = arrays.name[slot as usize].clone();
            if arrays.named.insert((scope, name.clone()), slot).is_some() {
                return Err(ArrayError::MalformedRaw {
                    reason: format!("the name {name} is held twice in one group"),
                });
            }
        }
        Ok(arrays)
    }

    /// Full structural invariant check (tests + debug builds).
    pub fn assert_invariants(&self) {
        let v = self.len();
        assert_eq!(self.alive.len(), v);
        assert_eq!(
            self.child_off.len(),
            v + 1,
            "composition CSR offsets are V+1"
        );
        assert_eq!(self.dep_out_off.len(), v + 1, "dep-out CSR offsets are V+1");
        assert_eq!(self.dep_in_off.len(), v + 1, "dep-in CSR offsets are V+1");

        let check_off = |off: &Vec<u64>, what: &str| {
            assert!(
                off.windows(2).all(|w| w[0] <= w[1]),
                "{what} offsets must be monotone"
            );
            assert_eq!(off[0], 0, "{what} offsets start at 0");
        };
        check_off(&self.child_off, "composition");
        check_off(&self.dep_out_off, "dep-out");
        check_off(&self.dep_in_off, "dep-in");
        assert_eq!(self.reference.len(), v, "one reference a slot");
        assert_eq!(self.ref_index.len(), v, "one slot a reference");
        assert_eq!(self.name.len(), v, "one name a slot");
        assert_eq!(
            self.named.len(),
            self.alive.iter().filter(|a| **a).count(),
            "one entry a live node"
        );
        for ((scope, name), &slot) in &self.named {
            assert!(self.alive[slot as usize], "a deleted node holds no name");
            assert_eq!(
                &*self.name[slot as usize], &**name,
                "the view names the node's name"
            );
            assert_eq!(self.scope_of(NodeId(slot)), *scope, "in the node's group");
        }
        for (idx, r) in self.reference.iter().enumerate() {
            assert!(r.is_version4(), "a slot holds a reference, not {r}");
            assert_eq!(
                self.ref_index.get(r),
                Some(&(idx as u32)),
                "a reference names the slot that holds it"
            );
        }

        for id in 0..v as u32 {
            let nid = NodeId(id);
            if !self.alive[id as usize] {
                continue;
            }
            if let Some(p) = self.parent[id as usize] {
                assert!(p.0 < id, "parent must be allocated before child");
                assert!(self.alive[p.0 as usize], "parent must be alive");
                assert_eq!(
                    self.graph[p.0 as usize], self.graph[id as usize],
                    "composition stays in-graph"
                );
            }
            let kids = self.children_of(nid);
            assert!(
                kids.windows(2).all(|w| w[0].0 < w[1].0),
                "children must be strictly ascending"
            );
            for run in [self.dep_out_ids(nid), self.dep_in_ids(nid)] {
                assert!(
                    run.windows(2).all(|w| w[0].0 < w[1].0),
                    "edge-id runs ascending"
                );
                for &e in run {
                    match self.edges.get(e.0 as usize) {
                        Some(rec) => assert!(rec.alive, "csr references only live edges"),
                        None => panic!("csr edge id {e} missing from edge table"),
                    }
                }
            }
        }
        for (i, rec) in self.edges.iter().enumerate() {
            if rec.alive {
                assert!(rec.src.0 != rec.dst.0, "no self-loops");
                assert!(self.alive[rec.src.0 as usize], "live edge src alive");
                assert!(self.alive[rec.dst.0 as usize], "live edge dst alive");
            } else {
                assert!(self.edges[i].src.0 < v as u32 && self.edges[i].dst.0 < v as u32);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(id: u16) -> GraphId {
        GraphId(id)
    }

    // Composition forest basics + invariants + epoch discipline.
    #[test]
    fn forest_build_delete_and_invariants() {
        let mut a = GraphArrays::new(NodeIdSpace::new());
        let root = a
            .add_root(g(1), 10, NodeRef::from_random_bits(1007))
            .unwrap();
        let c1 = a
            .add_child(root, 10, NodeRef::from_random_bits(1008))
            .unwrap();
        let c2 = a
            .add_child(root, 11, NodeRef::from_random_bits(1009))
            .unwrap();
        let gc = a
            .add_child(c1, 11, NodeRef::from_random_bits(1010))
            .unwrap();
        a.assert_invariants();

        assert_eq!(a.parent_of(c1), Some(root));
        assert_eq!(a.graph_of(gc), g(1), "child inherits parent's graph");
        assert_eq!(a.children_of(root), &[c1, c2], "children ascending");
        assert_eq!(a.epoch_of(root), Epoch(3), "creation + two children");
        assert_eq!(a.epoch_of(c1), Epoch(2), "creation + one grandchild");

        // Grandchild blocks deletion (HAS_DEPENDENTS guard).
        let e = a.delete_node(c1).unwrap_err();
        assert!(
            matches!(
                e,
                ArrayError::HasDependents {
                    children: 1,
                    dep_edges: 0
                }
            ),
            "got: {e}"
        );

        a.delete_node(gc).unwrap();
        assert_eq!(a.epoch_of(c1), Epoch(3), "losing a child bumps the parent");
        assert!(!a.is_alive(gc));
        a.delete_node(c1).unwrap();
        a.assert_invariants();
        assert_eq!(a.alive_count(), 2);
    }

    #[test]
    fn composition_never_crosses_graphs() {
        let mut a = GraphArrays::new(NodeIdSpace::new());
        let r1 = a
            .add_root(g(1), 0, NodeRef::from_random_bits(1011))
            .unwrap();
        let r2 = a
            .add_root(g(2), 0, NodeRef::from_random_bits(1012))
            .unwrap();
        // Composition is same-graph by construction (child inherits parent's
        // graph); the cross-graph case is structurally impossible: assert the
        // two roots own disjoint graph subsets.
        assert_ne!(a.graph_of(r1), a.graph_of(r2));
        a.assert_invariants();
    }

    // Dependency edges: attach, cross-graph legal, remove, epoch bumps.
    #[test]
    fn dependency_edges_attach_remove_epoch_bumps() {
        let mut a = GraphArrays::new(NodeIdSpace::new());
        let x = a
            .add_root(g(1), 0, NodeRef::from_random_bits(1013))
            .unwrap();
        let y = a
            .add_root(g(2), 0, NodeRef::from_random_bits(1014))
            .unwrap();
        let ex = a.epoch_of(x);
        let ey = a.epoch_of(y);

        let e1 = a.add_edge(x, y, 3, 0).unwrap(); // cross-graph dep edge: legal
        assert_eq!(a.epoch_of(x), ex + Epoch(1));
        assert_eq!(a.epoch_of(y), ey + Epoch(1));
        assert_eq!(a.dep_out_ids(x), &[e1]);
        assert_eq!(a.dep_in_ids(y), &[e1]);
        assert_eq!(a.edge(e1).unwrap().dst, y);
        a.assert_invariants();

        // Endpoint with a live edge cannot be deleted.
        let e = a.delete_node(x).unwrap_err();
        assert!(
            matches!(
                e,
                ArrayError::HasDependents {
                    children: 0,
                    dep_edges: 1
                }
            ),
            "got: {e}"
        );

        a.remove_edge(e1).unwrap();
        assert!(a.edge(e1).is_none(), "removed edge reads as absent");
        assert!(a.dep_out_ids(x).is_empty());
        assert!(a.dep_in_ids(y).is_empty());
        assert_eq!(a.epoch_of(x), ex + Epoch(2), "attach + detach = two bumps");
        a.assert_invariants();
        a.delete_node(x).unwrap();
    }

    #[test]
    fn self_loop_and_unknown_targets_rejected() {
        let mut a = GraphArrays::new(NodeIdSpace::new());
        let x = a
            .add_root(g(1), 0, NodeRef::from_random_bits(1015))
            .unwrap();
        assert!(matches!(
            a.add_edge(x, x, 0, 0),
            Err(ArrayError::SelfLoop { node: _ })
        ));
        assert!(matches!(
            a.add_edge(x, NodeId(999), 0, 0),
            Err(ArrayError::NodeNotFound(_))
        ));
        assert!(matches!(
            a.remove_edge(EdgeId(0)),
            Err(ArrayError::EdgeNotFound(_))
        ));
    }

    // State and attr-count writes are epoch-bumping mutations.
    #[test]
    fn state_and_attr_count_bump_epoch() {
        let mut a = GraphArrays::new(NodeIdSpace::new());
        let n = a
            .add_root(g(0), 5, NodeRef::from_random_bits(1016))
            .unwrap();
        assert_eq!(a.state_of(n), 0);
        assert_eq!(a.type_of(n), 5);
        a.set_state(n, 7).unwrap();
        assert_eq!(a.state_of(n), 7);
        a.set_attr_count(n, 12).unwrap();
        assert_eq!(a.attr_count_of(n), 12);
        assert_eq!(a.epoch_of(n), Epoch(3));
        assert!(a.set_state(NodeId(42), 1).is_err(), "unknown node rejected");
    }

    // Deleting twice / dead-node reads fail loudly.
    #[test]
    fn dead_nodes_are_rejected_on_mutation() {
        let mut a = GraphArrays::new(NodeIdSpace::new());
        let n = a
            .add_root(g(0), 0, NodeRef::from_random_bits(1017))
            .unwrap();
        a.delete_node(n).unwrap();
        assert!(matches!(a.delete_node(n), Err(ArrayError::NodeDead(_))));
        assert!(matches!(a.set_state(n, 1), Err(ArrayError::NodeDead(_))));
        assert!(matches!(
            a.add_child(n, 0, NodeRef::from_random_bits(1018)),
            Err(ArrayError::ParentDead(_))
        ));
    }

    // Larger forest keeps CSR invariants under interleaved deletes.
    #[test]
    fn interleaved_structure_stays_consistent() {
        let mut a = GraphArrays::new(NodeIdSpace::new());
        let r = a
            .add_root(g(3), 0, NodeRef::from_random_bits(1019))
            .unwrap();
        let mut kids = Vec::new();
        // A reference is never given twice (SPEC-01 §19 DEC-70 (1)).
        for i in 0..8u128 {
            kids.push(
                a.add_child(r, 0, NodeRef::from_random_bits(1020 + i))
                    .unwrap(),
            );
        }
        // Remove every second child, then re-add: CSR runs stay sorted.
        for k in kids.iter().step_by(2).copied().collect::<Vec<_>>() {
            a.delete_node(k).unwrap();
        }
        let later = a.add_child(r, 0, NodeRef::from_random_bits(1030)).unwrap();
        a.assert_invariants();
        let children = a.children_of(r);
        assert!(children.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(children.len(), 5, "4 survivors + 1 late child");
        assert!(children.contains(&later));
    }
}
