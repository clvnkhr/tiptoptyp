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
        let destination = if redo {
            self.redo_target(alternate)?
        } else {
            self.nodes.get(self.current)?.parent?
        };
        let target = self.nodes[destination].cursor.take()?;
        self.nodes[self.current].cursor = Some(cursor);
        if redo {
            self.nodes[self.current].preferred = Some(destination);
        } else {
            self.nodes[destination].preferred = Some(self.current);
        }
        self.current = destination;
        Some(EditorSnapshot {
            source: self.nodes[destination].source.clone(),
            cursor: target,
        })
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
