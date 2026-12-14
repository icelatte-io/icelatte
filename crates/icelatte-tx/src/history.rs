//! Node history index seam and pre-decode record filter (SPEC-02 §12.59,
//! DEC-58; TASKS.md T-425).
//!
//! `HistoryIndex` isolates the history lookup cache behind a strictly
//! consistent, bounded seam so future M5 research (`T-500.1`, `SQ-89`) can
//! replace the backing strategy (adaptive caches, per-segment inverted
//! indices) without altering `Kernel` or the journal format (MANIFEST P7).

use crate::read::HistoryEvent;
use crate::state::DerivedMotion;
use icelatte_core::ids::NodeId;
use icelatte_storage::journal::{LsnRange, RecordKind};
use std::collections::{BTreeMap, VecDeque};

/// Default entry bound of [`BoundedHistoryIndex`] between committed units.
pub const DEFAULT_HISTORY_CACHE_CAPACITY: usize = 64;

/// Observable counters for history index hits, misses, pre-decode skips,
/// and lazy pre-checkpoint derived-motion prefix replays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HistoryStats {
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub records_skipped: u64,
    pub prefix_replays: u64,
}

/// Strictly consistent, rebuildable seam for node history queries.
pub trait HistoryIndex {
    fn lookup(&mut self, node: NodeId, range: LsnRange) -> Option<Vec<HistoryEvent>>;
    fn store(&mut self, node: NodeId, range: LsnRange, events: Vec<HistoryEvent>);
    fn invalidate(&mut self);
    fn record_skipped(&mut self, count: u64);
    fn record_prefix_replay(&mut self);
    fn stats(&self) -> HistoryStats;
}

/// Bounded FIFO cache for answered node histories, invalidated whole on every
/// committed unit so strict consistency always holds with capped memory.
#[derive(Debug, Clone)]
pub struct BoundedHistoryIndex {
    capacity: usize,
    entries: BTreeMap<(NodeId, LsnRange), Vec<HistoryEvent>>,
    order: VecDeque<(NodeId, LsnRange)>,
    stats: HistoryStats,
}

impl Default for BoundedHistoryIndex {
    fn default() -> Self {
        Self::with_capacity(DEFAULT_HISTORY_CACHE_CAPACITY)
    }
}

impl BoundedHistoryIndex {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity,
            entries: BTreeMap::new(),
            order: VecDeque::new(),
            stats: HistoryStats::default(),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl HistoryIndex for BoundedHistoryIndex {
    fn lookup(&mut self, node: NodeId, range: LsnRange) -> Option<Vec<HistoryEvent>> {
        if let Some(events) = self.entries.get(&(node, range)) {
            self.stats.cache_hits += 1;
            return Some(events.clone());
        }
        self.stats.cache_misses += 1;
        None
    }

    fn store(&mut self, node: NodeId, range: LsnRange, events: Vec<HistoryEvent>) {
        if self.capacity == 0 {
            return;
        }
        let key = (node, range);
        if self.entries.insert(key, events).is_none() {
            self.order.push_back(key);
        }
        while self.entries.len() > self.capacity {
            match self.order.pop_front() {
                Some(oldest) => {
                    let _ = self.entries.remove(&oldest);
                }
                None => break,
            }
        }
    }

    fn invalidate(&mut self) {
        self.entries.clear();
        self.order.clear();
    }

    fn record_skipped(&mut self, count: u64) {
        self.stats.records_skipped += count;
    }

    fn record_prefix_replay(&mut self) {
        self.stats.prefix_replays += 1;
    }

    fn stats(&self) -> HistoryStats {
        self.stats
    }
}

/// Whether `kind` can produce a row in [`crate::read::history_events`].
/// Every other record kind (`AdvanceTime`, `Authz`, `SchemaTxn`, `Grant`,
/// `Revoke`) is skipped before payload allocation or decoding (DEC-58).
pub fn is_history_kind(kind: RecordKind) -> bool {
    matches!(
        kind,
        RecordKind::AddVertex
            | RecordKind::DelVertex
            | RecordKind::AddEdge
            | RecordKind::DelEdge
            | RecordKind::SetAttr
            | RecordKind::AppendCells
            | RecordKind::RowAppendBatch
            | RecordKind::Action
    )
}

/// Human-readable detail line for a derived motion in `HISTORY` (DEC-58).
pub fn derived_detail(motion: &DerivedMotion) -> String {
    match (&motion.transition, &motion.from) {
        (Some(transition), Some(from)) => {
            format!("guard fired `{transition}` {from} → {}", motion.to)
        }
        (Some(transition), None) => format!("guard fired `{transition}` → {}", motion.to),
        (None, Some(from)) => format!("mirrored {from} → {}", motion.to),
        (None, None) => format!("mirrored → {}", motion.to),
    }
}
