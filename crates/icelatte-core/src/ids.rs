//! Identifiers and epochs (ARCHITECTURE §4). One slot space per Database
//! across all graphs; graphs own subsets via `graph_id`.
//!
//! A node is identified by its [`NodeRef`] — a 128-bit reference (SPEC-01 §19
//! DEC-70 (1)) — and found inside the kernel through its [`NodeId`], the slot.

use std::fmt;

pub const NO_PARENT: u32 = u32::MAX;

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident, $inner:ty) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub $inner);

        impl From<$inner> for $name {
            fn from(v: $inner) -> Self {
                Self(v)
            }
        }
        impl From<$name> for $inner {
            fn from(v: $name) -> Self {
                v.0
            }
        }        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

id_type!(
    /// A node's **slot**: the dense `u32` index of the node in the kernel's
    /// arrays and in the files' dense structures (SPEC-03 §9.17). One space
    /// across all graphs; allocated in the order of creation and never reused.
    /// It is the kernel's own locater: carried by no frame, no record and no
    /// reply — a node is named outside the kernel by its [`NodeRef`].
    NodeId,
    u32
);

/// The **reference** of a node — its identifier (SPEC-01 §19 DEC-70 (1)):
/// 16 bytes, a UUID in the layout of version 4 (RFC 9562) — 122 random bits
/// between a fixed version and a fixed variant. Assigned once, at the node's
/// creation, and never changed; unique in the Database by the contract. The
/// nil UUID is not a reference.
///
/// It is compared, stored and printed, and nothing is read from it: the text
/// form is RFC 9562's, lower case, with no sign before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeRef(pub [u8; 16]);

impl NodeRef {
    /// The nil UUID (RFC 9562 §4.1) — never a node's reference.
    pub const NIL: NodeRef = NodeRef([0u8; 16]);

    /// From 122 random bits, in the layout of version 4: the version nibble
    /// is `4` and the variant's two high bits are `10`. A seeded source draws
    /// its bits and calls this; the operating system's source is
    /// [`NodeRef::from_os`] in the kernel.
    pub fn from_random_bits(bits: u128) -> Self {
        const VERSION: u128 = 0xF << 76;
        const VARIANT: u128 = 0x3 << 62;
        let v = (bits & !VERSION & !VARIANT) | (0x4 << 76) | (0x2 << 62);
        Self::from_u128(v)
    }

    pub fn from_u128(v: u128) -> Self {
        Self(v.to_be_bytes())
    }

    /// The reference of a node **the engine creates** — a spawn (SPEC-01 §9
    /// effects): derived from the creation's own facts, the same at every
    /// replay. A spawn by a guard is derived state, recomputed by the
    /// propagation fixpoint and never journaled (SPEC-01 §19 DEC-11), so its
    /// reference cannot be drawn: it is a mixing of the parent's reference,
    /// the node type's code and the slot the child takes — three facts the
    /// journal fixes — laid out as version 4. No engine-derived byte depends
    /// on randomness or on the clock (SPEC-03 §9.17 (e)).
    pub fn derived(parent: NodeRef, node_type: u16, slot: u32) -> Self {
        const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;
        let p = parent.as_u128();
        let seed = (p as u64)
            ^ (u64::from(node_type) << 48)
            ^ (u64::from(slot) << 32)
            ^ ((p >> 64) as u64);
        let lo = splitmix64(seed ^ GOLDEN);
        let hi = splitmix64(seed.rotate_left(29) ^ lo);
        Self::from_random_bits((u128::from(hi) << 64) | u128::from(lo))
    }

    pub fn as_u128(&self) -> u128 {
        u128::from_be_bytes(self.0)
    }

    pub fn to_bytes(self) -> [u8; 16] {
        self.0
    }

    pub fn is_nil(&self) -> bool {
        self.0 == [0u8; 16]
    }

    /// A new node's name when its creator gives none (SPEC-01 §19 DEC-70
    /// (2)): `n` and the reference's 32 lower-case hexadecimal digits — a
    /// key by §2's grammar, which no sibling of another reference shares.
    pub fn derived_name(&self) -> String {
        format!("n{}", self.text().replace('-', ""))
    }

    /// Version 4's layout: the version nibble is `4` and the variant's two
    /// high bits are `10`. A reference in another layout is not one.
    pub fn is_version4(&self) -> bool {
        self.0[6] >> 4 == 0x4 && (self.0[8] & 0xC0) == 0x80
    }

    /// The text form of RFC 9562 §4: five groups of lower-case hexadecimal
    /// digits, 8-4-4-4-12, hyphenated.
    pub fn text(&self) -> String {
        let h = self.as_u128();
        format!(
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            h >> 96,
            (h >> 80) & 0xFFFF,
            (h >> 64) & 0xFFFF,
            (h >> 48) & 0xFFFF,
            h & 0xFFFF_FFFF_FFFF
        )
    }

    /// A reference by its shape (SPEC-02 §12.66): 36 characters, the five
    /// hyphenated groups, hexadecimal digits in either case, no sign before
    /// it — and version 4's layout. Anything else is `None`.
    pub fn parse_text(s: &str) -> Option<Self> {
        let b = s.as_bytes();
        if b.len() != 36 || b[8] != b'-' || b[13] != b'-' || b[18] != b'-' || b[23] != b'-' {
            return None;
        }
        let nibble = |c: u8| match c {
            b'0'..=b'9' => Some(u128::from(c - b'0')),
            b'a'..=b'f' => Some(u128::from(c - b'a') + 10),
            b'A'..=b'F' => Some(u128::from(c - b'A') + 10),
            _ => None,
        };
        let mut v: u128 = 0;
        for (i, &c) in b.iter().enumerate() {
            if matches!(i, 8 | 13 | 18 | 23) {
                continue;
            }
            v = (v << 4) | nibble(c)?;
        }
        let r = Self::from_u128(v);
        r.is_version4().then_some(r)
    }
}

/// splitmix64 (Steele, Lea and Flood): pure `u64` arithmetic, the same on
/// every machine and in every build — what a derived reference needs.
fn splitmix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut x = z;
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

impl fmt::Display for NodeRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text())
    }
}

impl AsRef<[u8]> for NodeRef {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl From<[u8; 16]> for NodeRef {
    fn from(b: [u8; 16]) -> Self {
        Self(b)
    }
}

id_type!(
    /// Graph namespace partition inside a Database.
    GraphId,
    u16
);
id_type!(
    /// Catalog-scoped attribute definition id, stable per schema-epoch lineage.
    AttrId,
    u16
);
id_type!(
    /// Per-node monotone change counter; also the snapshot marker.
    Epoch,
    u64
);
id_type!(
    /// Journal log sequence number: total order of committed facts per Database.
    Lsn,
    u64
);
id_type!(
    /// Position on a node's key axis (`k`, the "primary key of the node-table").
    KeyIndex,
    u64
);
id_type!(
    /// Edge identifier, monotone per Database.
    EdgeId,
    u32
);

impl std::ops::Add for Epoch {
    type Output = Epoch;
    fn add(self, rhs: Epoch) -> Epoch {
        Epoch(self.0 + rhs.0)
    }
}

impl std::ops::Add<u64> for Epoch {
    type Output = Epoch;
    fn add(self, rhs: u64) -> Epoch {
        Epoch(self.0 + rhs)
    }
}

/// Node-id allocation error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdSpaceError {
    Exhausted,
}

impl fmt::Display for IdSpaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IdSpaceError::Exhausted => write!(
                f,
                "a database may create at most 2^32 nodes ever (the slot space is exhausted)"
            ),
        }
    }
}

impl std::error::Error for IdSpaceError {}

/// The per-Database slot space. Deterministic by construction: slots are
/// allocated in the order of creation and never reused, so replay and snapshot
/// restore reproduce identical assignments. `u32::MAX` is reserved as
/// `NO_PARENT`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeIdSpace {
    next: u32,
}

impl NodeIdSpace {
    pub const fn new() -> Self {
        Self { next: 0 }
    }

    /// Restore from a snapshot (T-106): `next` is the persisted watermark.
    pub fn restore(next: u32) -> Self {
        Self { next }
    }

    pub fn allocate(&mut self) -> Result<NodeId, IdSpaceError> {
        if self.next == NO_PARENT {
            return Err(IdSpaceError::Exhausted);
        }
        let id = NodeId(self.next);
        self.next += 1;
        Ok(id)
    }

    /// Allocation watermark (persisted in snapshots).
    pub fn watermark(&self) -> u32 {
        self.next
    }

    pub fn len(&self) -> u32 {
        self.next
    }

    pub fn is_empty(&self) -> bool {
        self.next == 0
    }
}

impl Default for NodeIdSpace {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(bits: u128) -> NodeRef {
        NodeRef::from_random_bits(bits)
    }

    #[test]
    fn a_reference_is_version_4_whatever_its_bits() {
        for bits in [0u128, 1, u128::MAX, 0x1234_5678_9ABC_DEF0] {
            let r = v4(bits);
            assert!(r.is_version4(), "{r}");
            assert!(!r.is_nil());
        }
        assert!(!NodeRef::NIL.is_version4());
        // Another layout is not a reference.
        let v7 = NodeRef::from_u128((0x7u128 << 120) | 1);
        assert!(!v7.is_version4());
        let bad_variant = NodeRef::from_u128((0x4u128 << 120) | 1);
        assert!(!bad_variant.is_version4());
    }

    #[test]
    fn the_text_form_is_rfc_9562_s_and_reads_back() {
        let r = NodeRef::from_u128(0x06c9_2459_307a_4a60_92e0_3587_7d28_b227);
        assert_eq!(r.text(), "06c92459-307a-4a60-92e0-35877d28b227");
        assert_eq!(
            NodeRef::parse_text("06c92459-307a-4a60-92e0-35877d28b227"),
            Some(r)
        );
        assert_eq!(
            NodeRef::parse_text("06C92459-307A-4A60-92E0-35877D28B227"),
            Some(r)
        );
        assert_eq!(r.to_string(), r.text());
    }

    #[test]
    fn a_reference_is_read_by_its_shape_alone() {
        let good = "06c92459-307a-4a60-92e0-35877d28b227";
        for bad in [
            "",
            "06c92459-307a-4a60-92e0-35877d28b22",
            "06c92459-307a-4a60-92e0-35877d28b2277",
            "06c92459_307a_4a60_92e0_35877d28b227",
            "06c9245g-307a-4a60-92e0-35877d28b227",
            // a sign before it
            "-06c92459-307a-4a60-92e0-35877d28b227",
            "+06c92459-307a-4a60-92e0-35877d28b227",
            // the nil UUID, and another version's layout
            "00000000-0000-0000-0000-000000000000",
            "018f47a1-6b01-7ef0-9c2a-8d3e5f6a7b8c",
            // a key and a path are not a reference
            "task_42",
            "/pm/projects/alpha",
        ] {
            assert_eq!(NodeRef::parse_text(bad), None, "{bad:?}");
        }
        assert_ne!(NodeRef::parse_text(good), None);
    }

    #[test]
    fn a_derived_reference_is_the_same_at_every_replay_and_another_for_another_creation() {
        let parent = v4(0xABCD);
        let a = NodeRef::derived(parent, 7, 42);
        assert!(a.is_version4() && !a.is_nil());
        // the same facts: the same reference — what replay needs
        assert_eq!(NodeRef::derived(parent, 7, 42), a);
        assert_eq!(NodeRef::from_random_bits(a.as_u128()), a);
        // another parent, type or slot: another reference
        assert_ne!(NodeRef::derived(v4(0xABCE), 7, 42), a);
        assert_ne!(NodeRef::derived(parent, 8, 42), a);
        assert_ne!(NodeRef::derived(parent, 7, 43), a);
        // and never a caller's seed drawn through the same bits
        assert_ne!(v4(0xABCD), a);
    }

    #[test]
    fn the_122_random_bits_survive_the_layout() {
        let bits = 0x0123_4567_89AB_CDEF_0123_4567_89AB_CDEF;
        let r = v4(bits);
        let kept = r.as_u128() & !(0xFu128 << 76) & !(0x3u128 << 62);
        assert_eq!(kept, bits & !(0xFu128 << 76) & !(0x3u128 << 62));
    }

    #[test]
    fn allocation_is_monotone_and_never_reused() {
        let mut space = NodeIdSpace::new();
        assert_eq!(space.allocate().unwrap(), NodeId(0));
        assert_eq!(space.allocate().unwrap(), NodeId(1));
        assert_eq!(space.watermark(), 2);
        assert_eq!(space.len(), 2);
        assert!(!space.is_empty());
    }

    #[test]
    fn exhaustion_is_an_error_not_a_wrap() {
        let mut space = NodeIdSpace::restore(NO_PARENT);
        assert_eq!(space.allocate(), Err(IdSpaceError::Exhausted));
    }

    #[test]
    fn restore_resumes_at_watermark() {
        let mut space = NodeIdSpace::restore(7);
        assert_eq!(space.allocate().unwrap(), NodeId(7));
        assert_eq!(space.watermark(), 8);
    }
}
