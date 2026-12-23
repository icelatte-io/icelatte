//! The reference table: every node's reference by slot, and its inverse.
//!
//! A surface — the listener's session threads, the tool — names a node by
//! its reference (SPEC-02 §12.64); the kernel finds it by its slot (SPEC-03
//! §9.17 (a)). The table is the one place the two meet outside the kernel
//! thread: the kernel keeps it current after every unit it applies, and any
//! thread reads it. A reference is assigned once and never changes, so the
//! table only ever grows — a reader sees every node the kernel has applied,
//! and never a stale reference.

use icelatte_core::ids::NodeId;
use icelatte_core::ids::NodeRef;
use std::collections::HashMap;
use std::sync::RwLock;

#[derive(Default)]
struct Table {
    by_slot: Vec<NodeRef>,
    by_reference: HashMap<NodeRef, u32>,
}

/// Every node's reference, by slot, and the slot of every reference.
#[derive(Default)]
pub struct ReferenceTable {
    table: RwLock<Table>,
}

impl ReferenceTable {
    pub fn new() -> Self {
        Self::default()
    }

    /// The lock's poison is a panic of the kernel thread's while a unit was
    /// applied; the table itself is whole — a reader takes it as it is, an
    /// invariant asserted rather than a silent "no such node".
    fn read(&self) -> std::sync::RwLockReadGuard<'_, Table> {
        self.table
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The reference of a node — `None` for a slot no node was ever given.
    pub fn reference_of(&self, slot: NodeId) -> Option<NodeRef> {
        self.read().by_slot.get(slot.0 as usize).copied()
    }

    /// The slot a reference names — alive or deleted; the liveness is the
    /// kernel's to read. `None` when no node was ever given the reference.
    pub fn slot_of(&self, reference: &NodeRef) -> Option<NodeId> {
        self.read()
            .by_reference
            .get(reference)
            .map(|&slot| NodeId(slot))
    }

    /// Take every reference of `references` the table does not hold yet, in
    /// slot order. The kernel calls it after each unit it applies and once
    /// at open; a reference never changes, so what is held stays.
    pub fn extend_from(&self, references: &[NodeRef]) {
        let mut table = self
            .table
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        {
            for (slot, reference) in references.iter().enumerate().skip(table.by_slot.len()) {
                table.by_slot.push(*reference);
                table.by_reference.insert(*reference, slot as u32);
            }
        }
    }

    /// How many slots the table names.
    pub fn len(&self) -> usize {
        self.read().by_slot.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// splitmix64's odd constant — the golden ratio's, in 64 bits.
pub(crate) const SPLITMIX_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

/// splitmix64 (Steele, Lea and Flood): pure `u64` arithmetic, the same on
/// every machine and in every build — a seeded source's step.
pub(crate) fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(SPLITMIX_GAMMA);
    let mut x = *state;
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(bits: u128) -> NodeRef {
        NodeRef::from_random_bits(bits)
    }

    #[test]
    fn the_table_names_a_slot_by_its_reference_and_back_and_only_grows() {
        let table = ReferenceTable::new();
        assert!(table.is_empty());
        assert_eq!(table.reference_of(NodeId(0)), None);
        assert_eq!(table.slot_of(&r(1)), None);

        table.extend_from(&[r(1), r(2)]);
        assert_eq!(table.reference_of(NodeId(0)), Some(r(1)));
        assert_eq!(table.reference_of(NodeId(1)), Some(r(2)));
        assert_eq!(table.slot_of(&r(2)), Some(NodeId(1)));
        assert_eq!(table.slot_of(&r(3)), None);

        // what is held stays: a longer array adds its tail and rewrites nothing
        table.extend_from(&[r(9), r(2), r(3)]);
        assert_eq!(table.reference_of(NodeId(0)), Some(r(1)));
        assert_eq!(table.reference_of(NodeId(2)), Some(r(3)));
        assert_eq!(table.len(), 3);
        // a shorter array changes nothing
        table.extend_from(&[]);
        table.extend_from(&[r(7)]);
        assert_eq!(table.reference_of(NodeId(0)), Some(r(1)));
        assert_eq!(table.len(), 3);
    }
}
