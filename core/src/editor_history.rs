//! Bounded branching text history. The active node is the editor's text.
use crate::document::EditorSnapshot;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const MAX_NODES: usize = 101;
const MAX_BYTES: usize = 12 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
pub struct History<C> {
    nodes: Vec<Node<C>>,
    current: usize,
}

#[derive(Clone, Serialize, Deserialize)]
struct Node<C> {
    parent: Option<usize>,
    preferred: Option<usize>,
    source: Arc<str>,
    cursor: Option<C>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryEntry {
    pub index: usize,
    pub parent: Option<usize>,
    pub current: bool,
}

impl<C> Default for History<C> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            current: 0,
        }
    }
}

impl<C> History<C> {
    pub(crate) fn record(&mut self, previous: Arc<str>, cursor: C, next: Arc<str>) {
        if self.nodes.is_empty() {
            self.nodes.push(Node {
                parent: None,
                preferred: None,
                source: previous,
                cursor: None,
            });
        } else {
            debug_assert!(self.nodes[self.current].source == previous);
        }
        let child = self.nodes.len();
        self.nodes[self.current].cursor = Some(cursor);
        self.nodes[self.current].preferred = Some(child);
        self.nodes.push(Node {
            parent: Some(self.current),
            preferred: None,
            source: next,
            cursor: None,
        });
        self.current = child;
        self.prune();
    }

    fn prune(&mut self) {
        let mut bytes = self
            .nodes
            .iter()
            .map(|node| node.source.len())
            .sum::<usize>();
        while self.nodes.len() > MAX_NODES || self.nodes.len() > 2 && bytes > MAX_BYTES {
            let mut has_children = [false; MAX_NODES + 1];
            for node in &self.nodes {
                if let Some(parent) = node.parent {
                    has_children[parent] = true;
                }
            }
            let remove = (0..self.nodes.len())
                .find(|&index| !has_children[index] && index != self.current)
                .unwrap_or(0);
            bytes -= self.nodes.remove(remove).source.len();
            let remap = |index| {
                if index == remove {
                    None
                } else {
                    Some(index - usize::from(index > remove))
                }
            };
            self.current = remap(self.current).expect("history retains the active node");
            for node in &mut self.nodes {
                node.parent = node.parent.and_then(remap);
                node.preferred = node.preferred.and_then(remap);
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
            .map(|(index, node)| HistoryEntry {
                index,
                parent: node.parent,
                current: index == self.current,
            })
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

    fn snapshot(&self, cursor: C) -> EditorSnapshot<C> {
        EditorSnapshot {
            source: self.nodes[self.current].source.clone(),
            cursor,
        }
    }

    /// Validate the archive before it can enter the document's history.
    pub(crate) fn applies_to(&self, source: &str) -> bool {
        self.nodes.len() <= MAX_NODES
            && self
                .nodes
                .iter()
                .map(|node| node.source.len())
                .sum::<usize>()
                <= MAX_BYTES
            && self
                .nodes
                .get(self.current)
                .is_some_and(|node| node.source.as_ref() == source)
            && self.nodes.iter().enumerate().all(|(index, node)| {
                (if index == 0 {
                    node.parent.is_none()
                } else {
                    node.parent.is_some_and(|parent| parent < index)
                }) && node.preferred.is_none_or(|child| {
                    self.nodes
                        .get(child)
                        .is_some_and(|node| node.parent == Some(index))
                }) && (index == self.current || node.cursor.is_some())
            })
    }
}
