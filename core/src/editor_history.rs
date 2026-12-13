//! Bounded branching text history. The active node is the editor's text.
use crate::document::EditorSnapshot;
use serde::{Deserialize, Deserializer, Serialize};
use std::{sync::Arc, time::SystemTime};

const RECENT_EDITS: usize = 200;
const AGE_LEVELS: usize = u64::BITS as usize;
// The initial source, the active checkpoint (if it is outside the recent
// range), and the recent nodes plus one representative per older tier.
const MAX_NODES: usize = RECENT_EDITS + AGE_LEVELS + 2;
const APPENDING_NODES: usize = MAX_NODES + 1;
const MAX_BYTES: usize = 12 * 1024 * 1024;
const MAX_SPLICE_BYTES: usize = 64 * 1024;
const MAX_RESTORED_BYTES: usize = 1024 * 1024;

#[derive(Clone, Serialize)]
pub struct History<C> {
    nodes: Vec<Node<C>>,
    current: usize,
    next_sequence: u64,
    // Nodes can share backing text across unrelated branches. A checkpoint
    // describes its complete source independently of the tree links.
    anchors: Vec<Option<Arc<str>>>,
    #[serde(skip)]
    anchor_users: Vec<usize>,
    #[serde(skip)]
    stored_bytes: usize,
    #[serde(skip)]
    restored: [Option<(u64, Arc<str>)>; 2],
}

#[derive(Clone, Serialize, Deserialize)]
struct Node<C> {
    parent: Option<usize>,
    preferred: Option<usize>,
    source: StoredSource,
    cursor: Option<C>,
    sequence: u64,
    timestamp: Option<SystemTime>,
}

#[derive(Clone, Serialize, Deserialize)]
enum StoredSource {
    Anchor(usize),
    Splice {
        anchor: usize,
        prefix: usize,
        suffix: usize,
        replacement: Arc<str>,
    },
}

impl StoredSource {
    fn anchor(&self) -> usize {
        match *self {
            Self::Anchor(anchor) | Self::Splice { anchor, .. } => anchor,
        }
    }

    fn extra_bytes(&self) -> usize {
        match self {
            Self::Anchor(_) => 0,
            Self::Splice { replacement, .. } => replacement.len(),
        }
    }

    fn valid(&self, base: &str) -> bool {
        match *self {
            Self::Anchor(_) => true,
            Self::Splice { prefix, suffix, .. } => {
                base.len().checked_sub(suffix).is_some_and(|end| {
                    prefix <= end && base.is_char_boundary(prefix) && base.is_char_boundary(end)
                })
            }
        }
    }

    fn matches(&self, base: &str, text: &str) -> bool {
        match self {
            Self::Anchor(_) => base == text,
            Self::Splice {
                prefix,
                suffix,
                replacement,
                ..
            } => {
                let text = text.as_bytes();
                let end = prefix + replacement.len();
                text.len() == end + suffix
                    && text[..*prefix] == base.as_bytes()[..*prefix]
                    && text[*prefix..end] == *replacement.as_bytes()
                    && text[end..] == base.as_bytes()[base.len() - suffix..]
            }
        }
    }

    fn materialize(&self, base: &Arc<str>) -> Arc<str> {
        match self {
            Self::Anchor(_) => base.clone(),
            Self::Splice {
                prefix,
                suffix,
                replacement,
                ..
            } => {
                let mut text = String::with_capacity(prefix + replacement.len() + suffix);
                text.push_str(&base[..*prefix]);
                text.push_str(replacement);
                text.push_str(&base[base.len() - suffix..]);
                Arc::from(text)
            }
        }
    }
}

#[derive(Deserialize)]
struct FullSnapshot<C> {
    parent: Option<usize>,
    preferred: Option<usize>,
    source: Arc<str>,
    cursor: Option<C>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum HistoryArchive<C> {
    Anchored {
        nodes: Vec<Node<C>>,
        current: usize,
        next_sequence: u64,
        anchors: Vec<Option<Arc<str>>>,
    },
    // Earlier checkpoints stored whole text for every node, without dates.
    FullSnapshots {
        nodes: Vec<FullSnapshot<C>>,
        current: usize,
    },
}

impl<'de, C: Deserialize<'de>> Deserialize<'de> for History<C> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match HistoryArchive::deserialize(deserializer)? {
            HistoryArchive::Anchored {
                nodes,
                current,
                next_sequence,
                anchors,
            } => {
                let mut anchor_users = vec![0; anchors.len()];
                for node in &nodes {
                    let Some(users) = anchor_users.get_mut(node.source.anchor()) else {
                        return Err(serde::de::Error::custom("Invalid edit history anchor"));
                    };
                    *users += 1;
                }
                let stored_bytes = anchors
                    .iter()
                    .flatten()
                    .map(|text| text.len())
                    .sum::<usize>()
                    + nodes
                        .iter()
                        .map(|node| node.source.extra_bytes())
                        .sum::<usize>();
                Ok(Self {
                    nodes,
                    current,
                    next_sequence,
                    anchors,
                    anchor_users,
                    stored_bytes,
                    restored: [None, None],
                })
            }
            HistoryArchive::FullSnapshots { nodes, current } => {
                let mut history = History {
                    current,
                    next_sequence: nodes.len().max(1) as u64,
                    ..History::default()
                };
                for (index, old) in nodes.into_iter().enumerate() {
                    let anchor = old
                        .parent
                        .and_then(|parent| history.nodes.get(parent))
                        .map(|parent| parent.source.anchor());
                    let source = history.store_source(anchor, old.source);
                    history.nodes.push(Node {
                        parent: old.parent,
                        preferred: old.preferred,
                        source,
                        cursor: old.cursor,
                        sequence: index as u64,
                        timestamp: None,
                    });
                }
                Ok(history)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryEntry {
    pub index: usize,
    pub parent: Option<usize>,
    pub current: bool,
    pub sequence: u64,
    pub timestamp: Option<SystemTime>,
}

/// The immutable backing text of one retained undo checkpoint.
pub struct HistorySource {
    stored: StoredSource,
    anchor: Arc<str>,
}

impl HistorySource {
    pub fn materialize(&self) -> Arc<str> {
        self.stored.materialize(&self.anchor)
    }
}

impl<C> Default for History<C> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            current: 0,
            next_sequence: 1,
            anchors: Vec::new(),
            anchor_users: Vec::new(),
            stored_bytes: 0,
            restored: [None, None],
        }
    }
}

impl<C> History<C> {
    pub(crate) fn record_at(
        &mut self,
        previous: Arc<str>,
        cursor: C,
        next: Arc<str>,
        timestamp: Option<SystemTime>,
        amend_current: bool,
    ) {
        if self.next_sequence == u64::MAX {
            *self = Self::default();
        }
        if self.nodes.is_empty() {
            let source = self.store_source(None, previous);
            self.nodes.push(Node {
                parent: None,
                preferred: None,
                source,
                cursor: None,
                sequence: 0,
                timestamp,
            });
        } else {
            debug_assert!(self.source_matches(&self.nodes[self.current].source, &previous));
        }

        if amend_current
            && self.current + 1 == self.nodes.len()
            && let Some(parent) = self.nodes[self.current].parent
        {
            // Coalesced strokes preserve the first stroke's undo cursor.
            let anchor = self.nodes[parent].source.anchor();
            let source = self.store_source(Some(anchor), next);
            let old = std::mem::replace(&mut self.nodes[self.current].source, source);
            self.release_source(old);
            let current = &mut self.nodes[self.current];
            current.timestamp = timestamp;
            for recent in &mut self.restored {
                if recent
                    .as_ref()
                    .is_some_and(|(sequence, _)| *sequence == current.sequence)
                {
                    *recent = None;
                }
            }
            if self.stored_bytes > MAX_BYTES {
                self.prune();
            }
            return;
        }

        let child = self.nodes.len();
        let source = self.store_source(Some(self.nodes[self.current].source.anchor()), next);
        self.nodes[self.current].cursor = Some(cursor);
        self.nodes[self.current].preferred = Some(child);
        self.nodes.push(Node {
            parent: Some(self.current),
            preferred: None,
            source,
            cursor: None,
            sequence: self.next_sequence,
            timestamp,
        });
        self.next_sequence += 1;
        self.current = child;
        if self.nodes[child].sequence > RECENT_EDITS as u64 || self.stored_bytes > MAX_BYTES {
            self.prune();
        }
    }

    fn store_source(&mut self, anchor: Option<usize>, next: Arc<str>) -> StoredSource {
        if let Some(anchor) = anchor
            && let Some(base) = &self.anchors[anchor]
            && let Some(source) = splice_from(anchor, base, &next)
        {
            self.anchor_users[anchor] += 1;
            self.stored_bytes += source.extra_bytes();
            return source;
        }

        self.stored_bytes += next.len();
        let anchor = if let Some(index) = self.anchors.iter().position(Option::is_none) {
            self.anchors[index] = Some(next);
            self.anchor_users[index] = 1;
            index
        } else {
            self.anchors.push(Some(next));
            self.anchor_users.push(1);
            self.anchors.len() - 1
        };
        StoredSource::Anchor(anchor)
    }

    fn release_source(&mut self, source: StoredSource) {
        self.stored_bytes -= source.extra_bytes();
        let index = source.anchor();
        self.anchor_users[index] -= 1;
        if self.anchor_users[index] == 0 {
            self.stored_bytes -= self.anchors[index]
                .take()
                .expect("history owns its anchor")
                .len();
        }
    }

    fn source_matches(&self, source: &StoredSource, text: &str) -> bool {
        self.anchors
            .get(source.anchor())
            .and_then(Option::as_deref)
            .is_some_and(|base| source.valid(base) && source.matches(base, text))
    }

    fn prune(&mut self) {
        let latest = self.next_sequence - 1;
        let mut retained = [false; APPENDING_NODES];
        let keep = &mut retained[..self.nodes.len()];
        keep[0] = true;
        keep[self.current] = true;
        let mut levels = [false; AGE_LEVELS];
        for (index, node) in self.nodes.iter().enumerate().skip(1) {
            let age = latest - node.sequence;
            if age < RECENT_EDITS as u64 {
                keep[index] = true;
            } else {
                // The oldest surviving point graduates to the next tier on
                // its own, leaving this tier open for a younger checkpoint.
                let level = (age - RECENT_EDITS as u64 + 1).ilog2() as usize;
                if !std::mem::replace(&mut levels[level], true) {
                    keep[index] = true;
                }
            }
        }
        if self.stored_bytes > MAX_BYTES {
            self.limit_bytes(keep);
        }
        if keep.iter().any(|&retained| !retained) {
            self.relink(keep);
        }
    }

    fn limit_bytes(&self, keep: &mut [bool]) {
        let mut anchors = [false; APPENDING_NODES];
        let mut bytes = 0;
        let mut charge = |index: usize, force: bool| {
            let source = &self.nodes[index].source;
            let anchor = source.anchor();
            let cost = source.extra_bytes()
                + if anchors[anchor] {
                    0
                } else {
                    self.anchors[anchor]
                        .as_ref()
                        .expect("used history anchor")
                        .len()
                };
            if force || bytes + cost <= MAX_BYTES {
                anchors[anchor] = true;
                bytes += cost;
                true
            } else {
                false
            }
        };
        charge(0, true);
        if self.current != 0 {
            charge(self.current, true);
        }
        for (index, retained) in keep.iter_mut().enumerate().skip(1).rev() {
            if *retained && index != self.current {
                *retained = charge(index, false);
            }
        }
    }

    fn relink(&mut self, keep: &[bool]) {
        let mut nearest = [0; APPENDING_NODES];
        let mut next = 0;
        for (index, node) in self.nodes.iter().enumerate() {
            if keep[index] {
                nearest[index] = next;
                next += 1;
            } else {
                nearest[index] = nearest[node.parent.expect("history retains its root")];
            }
        }

        // Each dropped branch head resolves to the first retained checkpoint
        // along its preferred path, falling back to a surviving child.
        let mut preferred = [None; APPENDING_NODES];
        let mut fallback = [None; APPENDING_NODES];
        for (index, node) in self.nodes.iter().enumerate().rev() {
            if let Some(child) = node.preferred {
                preferred[index] = if keep[child] {
                    Some(nearest[child])
                } else {
                    preferred[child]
                };
            }
            preferred[index] = preferred[index].or(fallback[index]);
            let branch = if keep[index] {
                Some(nearest[index])
            } else {
                preferred[index]
            };
            if let Some(parent) = node.parent {
                fallback[parent] = fallback[parent].or(branch);
            }
        }

        self.current = nearest[self.current];
        let original = std::mem::take(&mut self.nodes);
        self.nodes.reserve_exact(next);
        for (index, mut node) in original.into_iter().enumerate() {
            if keep[index] {
                node.parent = node.parent.map(|parent| nearest[parent]);
                node.preferred = preferred[index];
                self.nodes.push(node);
            } else {
                self.release_source(node.source);
            }
        }
    }

    pub(crate) fn availability(&self) -> (bool, bool) {
        self.nodes.get(self.current).map_or((false, false), |node| {
            (node.parent.is_some(), self.redo_target(false).is_some())
        })
    }

    pub fn has_alternate(&self) -> bool {
        self.children().take(2).count() == 2
    }

    fn children(&self) -> impl DoubleEndedIterator<Item = usize> + '_ {
        self.nodes
            .iter()
            .enumerate()
            .filter_map(|(index, node)| (node.parent == Some(self.current)).then_some(index))
    }

    fn redo_target(&self, alternate: bool) -> Option<usize> {
        let current = self.nodes.get(self.current)?;
        let mut children = self.children();
        let primary = current.preferred.or_else(|| children.next_back())?;
        if alternate {
            children
                .find(|&child| child > primary)
                .or_else(|| self.children().next().filter(|&child| child != primary))
        } else {
            Some(primary)
        }
    }

    pub(crate) fn step(
        &mut self,
        redo: bool,
        alternate: bool,
        cursor: C,
    ) -> Option<EditorSnapshot<C>> {
        self.steps(redo, alternate, cursor, 1).map(|(next, _)| next)
    }

    fn step_target(&self, redo: bool, alternate: bool) -> Option<usize> {
        if redo {
            self.redo_target(alternate)
        } else {
            self.nodes.get(self.current)?.parent
        }
    }

    pub(crate) fn steps(
        &mut self,
        redo: bool,
        alternate: bool,
        mut cursor: C,
        count: usize,
    ) -> Option<(EditorSnapshot<C>, usize)> {
        let mut moved = 0;
        while moved < count {
            let Some(destination) = self.step_target(redo, alternate && moved == 0) else {
                break;
            };
            let Some(target) = self.nodes[destination].cursor.take() else {
                break;
            };
            self.nodes[self.current].cursor = Some(cursor);
            if redo {
                self.nodes[self.current].preferred = Some(destination);
            } else {
                self.nodes[destination].preferred = Some(self.current);
            }
            self.current = destination;
            cursor = target;
            moved += 1;
        }
        (moved != 0).then(|| (self.snapshot(cursor), moved))
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = HistoryEntry> + '_ {
        self.nodes
            .iter()
            .enumerate()
            .map(|(index, node)| self.entry(index, node))
    }

    pub(crate) fn source(&self, sequence: u64) -> Option<HistorySource> {
        let index = self
            .nodes
            .binary_search_by_key(&sequence, |node| node.sequence)
            .ok()?;
        let stored = self.nodes[index].source.clone();
        let anchor = self.anchors[stored.anchor()]
            .as_ref()
            .expect("history owns its source")
            .clone();
        Some(HistorySource { stored, anchor })
    }

    pub(crate) fn current_entry(&self) -> Option<HistoryEntry> {
        Some(self.entry(self.current, self.nodes.get(self.current)?))
    }

    fn entry(&self, index: usize, node: &Node<C>) -> HistoryEntry {
        HistoryEntry {
            index,
            parent: node.parent,
            current: index == self.current,
            sequence: node.sequence,
            timestamp: node.timestamp,
        }
    }

    pub(crate) fn jump(&mut self, destination: usize, cursor: C) -> Option<EditorSnapshot<C>> {
        if destination == self.current {
            return None;
        }
        let target = self.nodes.get_mut(destination)?.cursor.take()?;
        self.nodes[self.current].cursor = Some(cursor);

        // Parent indices precede children. Walk the two paths to their common
        // ancestor and choose the preferred edge exactly as Undo/Redo would.
        let mut from = self.current;
        let mut to = destination;
        let mut destination_branch = None;
        while from != to {
            if from > to {
                let parent = self.nodes[from].parent.expect("earlier history ancestor");
                self.nodes[parent].preferred = Some(from);
                from = parent;
            } else {
                let parent = self.nodes[to].parent.expect("earlier history ancestor");
                self.nodes[parent].preferred = Some(to);
                destination_branch = Some(to);
                to = parent;
            }
        }
        // At the fork the path down to the destination takes precedence.
        if let Some(child) = destination_branch {
            self.nodes[to].preferred = Some(child);
        }
        self.current = destination;
        Some(self.snapshot(target))
    }

    fn snapshot(&mut self, cursor: C) -> EditorSnapshot<C> {
        let node = &self.nodes[self.current];
        let base = self.anchors[node.source.anchor()]
            .as_ref()
            .expect("history owns its source");
        let source = if matches!(node.source, StoredSource::Anchor(_)) {
            base.clone()
        } else if let Some(hit) = self.restored.iter().position(|cached| {
            cached
                .as_ref()
                .is_some_and(|(sequence, _)| *sequence == node.sequence)
        }) {
            self.restored.swap(0, hit);
            self.restored[0]
                .as_ref()
                .expect("matched restored source")
                .1
                .clone()
        } else {
            let source = node.source.materialize(base);
            // Held Undo/Redo commonly revisits two destinations. Keep those
            // full texts at a fixed cost, independently of the archive.
            if source.len() <= MAX_RESTORED_BYTES {
                self.restored[1] = self.restored[0].replace((node.sequence, source.clone()));
            }
            source
        };
        EditorSnapshot { source, cursor }
    }

    /// Validate the archive before it can enter the document's history.
    pub(crate) fn applies_to(&self, source: &str) -> bool {
        self.nodes.len() <= MAX_NODES
            && self.anchors.len() <= APPENDING_NODES
            && self
                .anchors
                .iter()
                .zip(&self.anchor_users)
                .all(|(anchor, users)| anchor.is_some() == (*users > 0))
            && self.stored_bytes <= MAX_BYTES
            && self
                .nodes
                .last()
                .is_some_and(|node| node.sequence < self.next_sequence)
            && self
                .nodes
                .get(self.current)
                .is_some_and(|node| self.source_matches(&node.source, source))
            && self.nodes.iter().enumerate().all(|(index, node)| {
                (if index == 0 {
                    node.parent.is_none() && node.sequence == 0
                } else {
                    node.parent.is_some_and(|parent| parent < index)
                        && self.nodes[index - 1].sequence < node.sequence
                }) && node.preferred.is_none_or(|child| {
                    self.nodes
                        .get(child)
                        .is_some_and(|node| node.parent == Some(index))
                }) && (index == self.current || node.cursor.is_some())
                    && self
                        .anchors
                        .get(node.source.anchor())
                        .and_then(Option::as_deref)
                        .is_some_and(|base| node.source.valid(base))
            })
    }
}

fn splice_from(anchor: usize, base: &str, next: &str) -> Option<StoredSource> {
    let old = base.as_bytes();
    let new = next.as_bytes();
    // Skip large unchanged runs in fixed blocks. A text edit typically
    // changes only a few bytes in a large document.
    let mut offset = 0;
    for block in [4096, 64] {
        offset += old[offset..]
            .chunks_exact(block)
            .zip(new[offset..].chunks_exact(block))
            .take_while(|(left, right)| left == right)
            .count()
            * block;
    }
    let mut prefix = offset
        + old[offset..]
            .iter()
            .zip(&new[offset..])
            .take_while(|(left, right)| left == right)
            .count();
    if prefix == old.len() && prefix == new.len() {
        return Some(StoredSource::Anchor(anchor));
    }
    while !base.is_char_boundary(prefix) {
        prefix -= 1;
    }

    let mut offset = 0;
    for block in [4096, 64] {
        offset += old[prefix..old.len() - offset]
            .rchunks_exact(block)
            .zip(new[prefix..new.len() - offset].rchunks_exact(block))
            .take_while(|(left, right)| left == right)
            .count()
            * block;
    }
    let mut suffix = offset
        + old[prefix..old.len() - offset]
            .iter()
            .rev()
            .zip(new[prefix..new.len() - offset].iter().rev())
            .take_while(|(left, right)| left == right)
            .count();
    while !base.is_char_boundary(base.len() - suffix) {
        suffix -= 1;
    }
    let replacement = &next[prefix..next.len() - suffix];
    (replacement.len() < next.len() && replacement.len() <= MAX_SPLICE_BYTES).then(|| {
        StoredSource::Splice {
            anchor,
            prefix,
            suffix,
            replacement: Arc::from(replacement),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(sequence: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(sequence)
    }

    fn append(history: &mut History<u64>, previous: &str, next: &str, sequence: u64) {
        history.record_at(
            Arc::from(previous),
            sequence,
            Arc::from(next),
            Some(at(sequence)),
            false,
        );
    }

    #[test]
    fn preserves_two_hundred_recent_edits_and_keeps_one_checkpoint_per_older_age_level() {
        let mut history = History::default();
        let mut previous = "State à0".to_owned();
        let newest = 4_096;
        for sequence in 1..=newest {
            let next = format!("State à{sequence}");
            append(&mut history, &previous, &next, sequence);
            previous = next;
        }

        assert!(history.applies_to(&previous));
        assert_eq!(history.nodes[0].sequence, 0);
        let mut levels = [false; AGE_LEVELS];
        let mut recent = Vec::new();
        for entry in history.entries().skip(1) {
            let age = newest - entry.sequence;
            if age < RECENT_EDITS as u64 {
                recent.push(entry.sequence);
            } else {
                let level = (age - RECENT_EDITS as u64 + 1).ilog2() as usize;
                assert!(!std::mem::replace(&mut levels[level], true));
            }
        }
        assert_eq!(
            recent,
            (newest - RECENT_EDITS as u64 + 1..=newest).collect::<Vec<_>>()
        );
        assert!(
            history
                .entries()
                .any(|node| (1..=newest / 2).contains(&node.sequence))
        );
        assert!(history.nodes.len() < RECENT_EDITS + 20);

        let (prior, steps) = history
            .steps(false, false, newest + 1, RECENT_EDITS)
            .unwrap();
        let prior_sequence = newest - RECENT_EDITS as u64;
        assert_eq!(steps, RECENT_EDITS);
        assert_eq!(&*prior.source, format!("State à{prior_sequence}"));
        assert_eq!(prior.cursor, prior_sequence + 1);
        let (restored, steps) = history
            .steps(true, false, prior.cursor, RECENT_EDITS)
            .unwrap();
        assert_eq!(steps, RECENT_EDITS);
        assert_eq!(&*restored.source, previous);
        assert_eq!(restored.cursor, newest + 1);
    }

    #[test]
    fn hundred_kib_documents_keep_small_edits_under_the_byte_limit() {
        let mut history = History::default();
        let mut previous = "a".repeat(100 * 1024);
        let newest = 512;
        for sequence in 1..=newest {
            let mut next = previous.clone();
            next.insert(30 * 1024, 'β');
            append(&mut history, &previous, &next, sequence);
            previous = next;
        }

        assert!(history.applies_to(&previous));
        assert!(history.stored_bytes < MAX_BYTES / 4);
        assert_eq!(history.anchors.iter().flatten().count(), 1);
        let (prior, steps) = history
            .steps(false, false, newest + 1, RECENT_EDITS)
            .unwrap();
        assert_eq!(steps, RECENT_EDITS);
        assert_eq!(
            prior.source.matches('β').count(),
            newest as usize - RECENT_EDITS
        );
        let (restored, steps) = history
            .steps(true, false, prior.cursor, RECENT_EDITS)
            .unwrap();
        assert_eq!(steps, RECENT_EDITS);
        assert_eq!(&*restored.source, previous);
    }

    #[test]
    fn compaction_follows_a_preferred_branch_through_dropped_nodes() {
        let mut history = History::default();
        append(&mut history, "R", "RA", 1);
        append(&mut history, "RA", "RAB", 2);
        append(&mut history, "RAB", "RABC", 3);
        history.jump(1, 4).unwrap();
        append(&mut history, "RA", "RAD", 5);
        append(&mut history, "RAD", "RADE", 6);
        history.jump(0, 7).unwrap();

        history.relink(&[true, false, false, true, false, true]);
        assert!(history.applies_to("R"));
        assert!(history.has_alternate());
        let preferred = history.step(true, false, 1).unwrap();
        assert_eq!((&*preferred.source, preferred.cursor), ("RADE", 7));
        assert_eq!(history.current_entry().unwrap().sequence, 5);
        history.step(false, false, preferred.cursor).unwrap();
        let alternate = history.step(true, true, 1).unwrap();
        assert_eq!((&*alternate.source, alternate.cursor), ("RABC", 4));
        assert_eq!(history.current_entry().unwrap().sequence, 3);
    }

    #[test]
    fn amends_only_the_current_leaf_without_changing_its_sequence_or_undo_cursor() {
        let mut history = History::default();
        append(&mut history, "α", "αλ", 1);
        history.step(false, false, 2).unwrap();
        assert_eq!(&*history.step(true, false, 1).unwrap().source, "αλ");
        history.record_at(Arc::from("αλ"), 2, Arc::from("αλé"), Some(at(2)), true);
        let typing = history.current_entry().unwrap();
        assert_eq!(typing.sequence, 1);
        assert_eq!(typing.timestamp, Some(at(2)));
        assert_eq!(history.nodes.len(), 2);
        let root = history.step(false, false, 3).unwrap();
        assert_eq!((&*root.source, root.cursor), ("α", 1));
        assert!(history.applies_to("α"));
        let typed = history.step(true, false, 1).unwrap();
        assert_eq!((&*typed.source, typed.cursor), ("αλé", 3));
        append(&mut history, "αλé", "αλéX", 4);
        history.step(false, false, 5).unwrap();
        history.record_at(Arc::from("αλé"), 3, Arc::from("αλéZ"), Some(at(5)), true);
        assert_eq!(history.nodes.len(), 4);
        assert_eq!(history.current_entry().unwrap().parent, Some(1));
        assert_eq!(
            history.entries().nth(1).unwrap(),
            HistoryEntry {
                current: false,
                ..typing
            }
        );
    }

    #[test]
    fn splice_checkpoints_preserve_utf8_boundaries_at_both_ends() {
        let texts = [
            "",
            "根",
            "áβé",
            "àγê",
            "áβé終",
            "first🦀middle各end",
            "first🥨middle吋end",
            "😀😀",
        ];
        for base in texts {
            for next in texts {
                let mut history = History::default();
                append(&mut history, base, next, 1);
                assert!(history.applies_to(next));
                assert_eq!(&*history.step(false, false, 2).unwrap().source, base);
                assert_eq!(&*history.step(true, false, 1).unwrap().source, next);
            }
        }
    }
}
