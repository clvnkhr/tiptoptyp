use crate::editor_history::{History, HistoryEntry, HistorySource};
use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
    time::{Duration, SystemTime},
};

/// Allocated by the window shell before creating a document or its services.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowSessionId(u64);
impl WindowSessionId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
}

/// Stable identity for work that must not cross a document replacement or
/// overwrite a newer edit in the same document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentKey {
    pub owner: WindowSessionId,
    pub epoch: u64,
    pub revision: u64,
}

impl DocumentKey {
    pub const fn new(owner: WindowSessionId, epoch: u64, revision: u64) -> Self {
        Self {
            owner,
            epoch,
            revision,
        }
    }
    pub const fn after_edit(self) -> Self {
        Self {
            revision: self.revision.wrapping_add(1),
            ..self
        }
    }
}

/// Source and its cache identity cannot be assembled independently by consumers.
#[derive(Debug, Clone)]
pub struct DocumentSnapshot {
    key: DocumentKey,
    source: Arc<str>,
}

#[derive(Debug)]
pub struct SaveRequest {
    snapshot: DocumentSnapshot,
    path: PathBuf,
    kind: DocumentKind,
}
impl SaveRequest {
    pub fn source(&self) -> &str {
        self.snapshot.source()
    }
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
    /// Called by the effect adapter only after the destination is committed.
    pub fn committed(self, disk_fingerprint: u64) -> SaveReceipt {
        SaveReceipt {
            request: self,
            disk_fingerprint,
        }
    }
}
#[derive(Debug)]
pub struct SaveReceipt {
    request: SaveRequest,
    disk_fingerprint: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveStatus {
    /// The receipt became the document's latest persisted snapshot.
    Applied,
    /// A newer receipt for this document epoch was already recorded.
    Stale,
}

impl DocumentSnapshot {
    pub fn key(&self) -> DocumentKey {
        self.key
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn shared_source(&self) -> Arc<str> {
        Arc::clone(&self.source)
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture(key: DocumentKey, source: &str) -> Self {
        Self {
            key,
            source: Arc::from(source),
        }
    }
}

#[derive(Debug, Clone)]
pub struct EditorSnapshot<C> {
    pub source: Arc<str>,
    pub cursor: C,
}

/// The source widget classifies each input batch before it edits the buffer.
#[derive(Clone, Copy, Debug)]
pub enum EditorHistoryInput {
    Idle,
    Boundary,
    Stroke {
        at: Duration,
        before: Option<usize>,
        kind: EditorStroke,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorStroke {
    Typing,
    CompositionUpdate,
    CompositionEnd,
}

#[derive(Clone, Copy, Default)]
enum EditRun {
    #[default]
    Idle,
    Typing {
        last: Duration,
        caret: usize,
        entry: u64,
    },
    Composing {
        entry: Option<u64>,
    },
}

impl EditRun {
    fn continues(
        self,
        at: Duration,
        before: Option<usize>,
        kind: EditorStroke,
        current: Option<u64>,
    ) -> bool {
        match self {
            Self::Typing { last, caret, entry } => {
                current == Some(entry)
                    && before == Some(caret)
                    && at
                        .checked_sub(last)
                        .is_some_and(|gap| gap <= Duration::from_secs(1))
            }
            Self::Composing { entry: Some(entry) } => {
                current == Some(entry) && kind != EditorStroke::Typing
            }
            _ => false,
        }
    }
}

/// Owns the editor buffer, on-disk identity, revision clock, and undo history.
///
/// Document replacement and save transitions live here so their epoch,
/// revision, dirty-state, and history updates cannot drift apart in
/// `EditorApp`.
///
/// ```compile_fail
/// use tiptoptyp_core::document::{DocumentSession, DocumentKind, WindowSessionId};
/// let mut document = DocumentSession::<usize>::new(WindowSessionId::new(1), "text", DocumentKind::Typst);
/// document.source.push_str("unversioned edit");
/// ```
pub struct DocumentSession<C> {
    owner: WindowSessionId,
    source: String,
    source_snapshot: Arc<str>,
    saved_source: String,
    // Compare contents at most once between mutations, even across many tabs
    // and repaint passes. Invalidation needs no allocation or content scan.
    unsaved_changes: OnceLock<bool>,
    path: Option<PathBuf>,
    epoch: u64,
    revision: u64,
    saved_revision: u64,
    disk_fingerprint: Option<u64>,
    kind: DocumentKind,
    pending_edit: bool,
    pub reset_editor_history: bool,
    history: History<C>,
    edit_run: EditRun,
}

impl<C> DocumentSession<C> {
    pub fn new(owner: WindowSessionId, source: impl Into<String>, kind: DocumentKind) -> Self {
        let source = source.into();
        Self {
            owner,
            source_snapshot: Arc::from(source.as_str()),
            saved_source: source.clone(),
            unsaved_changes: OnceLock::from(false),
            source,
            path: None,
            epoch: 0,
            revision: 0,
            saved_revision: 0,
            disk_fingerprint: None,
            kind,
            pending_edit: false,
            reset_editor_history: true,
            history: History::default(),
            edit_run: EditRun::Idle,
        }
    }

    pub const fn key(&self) -> DocumentKey {
        DocumentKey::new(self.owner, self.epoch, self.revision)
    }

    pub fn snapshot(&self) -> DocumentSnapshot {
        DocumentSnapshot {
            key: self.key(),
            source: self.source_snapshot.clone(),
        }
    }
    /// Reattach a parked tab without replacing its buffer or undo history.
    pub fn reactivate_after(&mut self, previous: DocumentKey) {
        assert_eq!(self.owner, previous.owner);
        self.epoch = self.epoch.max(previous.epoch).wrapping_add(1);
        self.revision = self.revision.max(previous.revision).wrapping_add(1);
        self.saved_revision = self.revision;
        self.pending_edit = false;
        self.edit_run = EditRun::Idle;
    }

    /// Coalesces edits until the runtime consumes their effects.
    pub fn take_edit(&mut self) -> Option<DocumentSnapshot> {
        std::mem::take(&mut self.pending_edit).then(|| self.snapshot())
    }

    pub fn is_dirty(&self) -> bool {
        self.kind.is_editable()
            && *self
                .unsaved_changes
                .get_or_init(|| self.source != self.saved_source)
    }

    pub fn name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                match self.kind {
                    DocumentKind::Typst => "Untitled.typ",
                    DocumentKind::Tex => "Untitled.tex",
                    DocumentKind::Markdown => "Untitled.md",
                    DocumentKind::Text => "Untitled.txt",
                    DocumentKind::Pdf => "Untitled.pdf",
                    DocumentKind::Image => "Untitled image",
                }
                .to_owned()
            })
    }

    pub fn source(&self) -> &String {
        &self.source
    }
    pub fn saved_source(&self) -> &String {
        &self.saved_source
    }
    pub fn path(&self) -> &Option<PathBuf> {
        &self.path
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn disk_fingerprint(&self) -> Option<u64> {
        self.disk_fingerprint
    }
    pub fn kind(&self) -> DocumentKind {
        self.kind
    }

    /// The only ordinary buffer mutation boundary. The closure cannot retain
    /// a mutable reference to the source. No-op interactions allocate no snapshot
    /// and do not invalidate caches or undo history.
    pub fn edit<R>(&mut self, cursor: C, edit: impl FnOnce(&mut String) -> R) -> R {
        self.edit_from_editor(
            cursor,
            EditorHistoryInput::Boundary,
            || None,
            |source| (edit(source), None),
        )
    }

    /// Each input batch still advances the document immediately. Only the
    /// history entry is amended when an admitted typing run continues.
    pub fn edit_from_editor<R>(
        &mut self,
        cursor: C,
        input: EditorHistoryInput,
        timestamp: impl FnOnce() -> Option<SystemTime>,
        edit: impl FnOnce(&mut String) -> (R, Option<usize>),
    ) -> R {
        let mut transaction = EditTransaction {
            document: self,
            cursor: Some(cursor),
            outcome: None,
            timestamp: Some(timestamp),
        };
        let (result, caret) = edit(&mut transaction.document.source);
        transaction.outcome = Some((input, caret));
        result
    }

    pub fn rename(&mut self, path: PathBuf, kind: DocumentKind) {
        if self.path.as_ref() != Some(&path) || self.kind != kind {
            self.path = Some(path);
            self.kind = kind;
            self.epoch = self.epoch.wrapping_add(1);
            self.revision = self.revision.wrapping_add(1);
            self.edit_run = EditRun::Idle;
        }
    }

    /// Install an authoritative update to the same file without replacing its
    /// identity. Old whole-buffer undo snapshots cannot safely undo a peer's
    /// changes, so only a real buffer change retires them. Identical snapshots
    /// keep history and cache keys untouched.
    pub fn synchronize_external(
        &mut self,
        source: String,
        saved_source: String,
        disk_fingerprint: u64,
        canonical_changed: bool,
        undo_cursor: C,
        timestamp: Option<SystemTime>,
    ) -> bool {
        let buffer_changed = self.source != source;
        let changed = buffer_changed || canonical_changed;
        if buffer_changed {
            // The caller already owns the complete authoritative buffer and
            // mapped its diff. Move it instead of scanning the same source
            // again to rediscover a replacement span.
            self.source = source;
            self.source_snapshot = Arc::from(self.source.as_str());
            self.clear_history();
            if self.source != saved_source {
                self.history.record_at(
                    Arc::from(saved_source.as_str()),
                    undo_cursor,
                    self.source_snapshot.clone(),
                    timestamp,
                    false,
                );
            }
        }
        if self.saved_source != saved_source {
            self.saved_source = saved_source;
            self.unsaved_changes.take();
        }
        if changed {
            self.revision = self.revision.wrapping_add(1);
            self.pending_edit = true;
            self.unsaved_changes.take();
            self.edit_run = EditRun::Idle;
        }
        self.saved_revision = self.revision;
        self.disk_fingerprint = Some(disk_fingerprint);
        changed
    }

    pub fn restore_saved_source(&mut self) {
        if self.source != self.saved_source {
            self.revision = self.revision.wrapping_add(1);
            self.pending_edit = true;
            self.clear_history();
        }
        self.source.clone_from(&self.saved_source);
        self.source_snapshot = Arc::from(self.source.as_str());
        self.unsaved_changes = OnceLock::from(false);
    }

    pub fn replace_untitled(&mut self, source: impl Into<String>) {
        self.replace(source.into(), None, DocumentKind::Typst, None);
    }

    pub fn replace_untitled_kind(&mut self, kind: DocumentKind) {
        self.replace(String::new(), None, kind, None);
    }

    pub fn replace_loaded(
        &mut self,
        source: String,
        path: PathBuf,
        kind: DocumentKind,
        disk_fingerprint: Option<u64>,
    ) {
        self.replace(source, Some(path), kind, disk_fingerprint);
    }

    /// Switch an editor's source representation without pretending to load or
    /// save a file. Both current and persisted buffers must be supplied in the
    /// new representation. Path, kind and the actual disk fingerprint survive.
    /// Old cursor/history coordinates and in-flight receipts do not.
    pub fn replace_representation(&mut self, source: String, saved_source: String) {
        self.source_snapshot = Arc::from(source.as_str());
        self.source = source;
        self.saved_source = saved_source;
        self.unsaved_changes.take();
        self.epoch = self.epoch.wrapping_add(1);
        self.revision = self.revision.wrapping_add(1);
        self.saved_revision = self.revision;
        self.pending_edit = true;
        self.clear_history();
    }

    fn replace(
        &mut self,
        source: String,
        path: Option<PathBuf>,
        kind: DocumentKind,
        disk_fingerprint: Option<u64>,
    ) {
        self.saved_source = source.clone();
        self.unsaved_changes = OnceLock::from(false);
        self.source_snapshot = Arc::from(source.as_str());
        self.source = source;
        self.path = path;
        self.epoch = self.epoch.wrapping_add(1);
        self.revision = self.revision.wrapping_add(1);
        self.saved_revision = self.revision;
        self.disk_fingerprint = disk_fingerprint;
        self.kind = kind;
        self.pending_edit = false;
        self.clear_history();
    }

    pub fn prepare_save(&self, path: PathBuf, kind: DocumentKind) -> SaveRequest {
        SaveRequest {
            snapshot: self.snapshot(),
            path,
            kind,
        }
    }

    pub fn record_save(&mut self, receipt: SaveReceipt) -> Result<SaveStatus, &'static str> {
        let SaveRequest {
            snapshot,
            path,
            kind,
        } = receipt.request;
        if snapshot.key.owner != self.owner || snapshot.key.epoch != self.epoch {
            return Err("The file was saved, but its document has since been replaced");
        }
        if snapshot.key.revision < self.saved_revision {
            return Ok(SaveStatus::Stale);
        }
        let path_changed = self.path.as_ref() != Some(&path);
        self.path = Some(path);
        if path_changed {
            self.epoch = self.epoch.wrapping_add(1);
            self.revision = self.revision.wrapping_add(1);
            self.kind = kind;
            self.edit_run = EditRun::Idle;
        }
        self.saved_source = snapshot.source.to_string();
        self.unsaved_changes.take();
        self.saved_revision = snapshot.key.revision;
        self.disk_fingerprint = Some(receipt.disk_fingerprint);
        Ok(SaveStatus::Applied)
    }

    pub fn clear_history(&mut self) {
        self.reset_editor_history = true;
        self.history = History::default();
        self.edit_run = EditRun::Idle;
    }

    pub fn history_availability(&self) -> (bool, bool) {
        if self.kind.is_editable() {
            self.history.availability()
        } else {
            (false, false)
        }
    }

    pub fn has_alternate_redo(&self) -> bool {
        self.kind.is_editable() && self.history.has_alternate()
    }

    pub fn history_checkpoint(&self) -> Option<History<C>>
    where
        C: Clone,
    {
        self.history
            .applies_to(&self.source)
            .then(|| self.history.clone())
    }

    pub fn restore_history(&mut self, history: History<C>) -> bool {
        if self.is_dirty() || !history.applies_to(&self.source) {
            return false;
        }
        self.history = history;
        self.edit_run = EditRun::Idle;
        true
    }

    pub fn history_step(&mut self, redo: bool, cursor: C) -> Option<EditorSnapshot<C>> {
        self.history_steps(redo, cursor, 1).map(|(next, _)| next)
    }

    pub fn redo_alternate(&mut self, cursor: C) -> Option<EditorSnapshot<C>> {
        if !self.kind.is_editable() {
            return None;
        }
        self.edit_run = EditRun::Idle;
        let next = self.history.step(true, true, cursor)?;
        Some(self.install_history_snapshot(next))
    }

    pub fn history_steps(
        &mut self,
        redo: bool,
        cursor: C,
        count: usize,
    ) -> Option<(EditorSnapshot<C>, usize)> {
        if !self.kind.is_editable() {
            return None;
        }
        self.edit_run = EditRun::Idle;
        let (next, moved) = self.history.steps(redo, false, cursor, count)?;
        Some((self.install_history_snapshot(next), moved))
    }

    pub fn history_entries(&self) -> impl Iterator<Item = HistoryEntry> + '_ {
        self.history.entries()
    }

    pub fn history_source(&self, key: DocumentKey, sequence: u64) -> Option<HistorySource> {
        if !self.kind.is_editable() || key != self.key() {
            return None;
        }
        self.history.source(sequence)
    }

    pub fn current_history_entry(&self) -> Option<HistoryEntry> {
        self.history.current_entry()
    }

    pub fn jump_history(
        &mut self,
        key: DocumentKey,
        destination: usize,
        cursor: C,
    ) -> Option<EditorSnapshot<C>> {
        if !self.kind.is_editable() || key != self.key() {
            return None;
        }
        self.edit_run = EditRun::Idle;
        let next = self.history.jump(destination, cursor)?;
        Some(self.install_history_snapshot(next))
    }

    fn install_history_snapshot(&mut self, next: EditorSnapshot<C>) -> EditorSnapshot<C> {
        if self.source != next.source.as_ref() {
            self.source.clear();
            self.source.push_str(&next.source);
            self.source_snapshot = next.source.clone();
            self.unsaved_changes.take();
            self.revision = self.revision.wrapping_add(1);
            self.pending_edit = true;
        }
        next
    }
}

/// Finalize even if an adapter unwinds after modifying the buffer.
struct EditTransaction<'a, C, Timestamp: FnOnce() -> Option<SystemTime>> {
    document: &'a mut DocumentSession<C>,
    cursor: Option<C>,
    // A panic in the buffer closure still records the edit as a standalone change.
    outcome: Option<(EditorHistoryInput, Option<usize>)>,
    timestamp: Option<Timestamp>,
}
impl<C, Timestamp: FnOnce() -> Option<SystemTime>> Drop for EditTransaction<'_, C, Timestamp> {
    fn drop(&mut self) {
        let document = &mut self.document;
        let (input, caret) = self.outcome.unwrap_or((EditorHistoryInput::Boundary, None));
        let changed = document.source != document.source_snapshot.as_ref();
        let run = document.edit_run;
        if !changed && !matches!(input, EditorHistoryInput::Stroke { .. }) {
            if matches!(input, EditorHistoryInput::Boundary)
                || matches!(run, EditRun::Typing { caret: before, .. } if caret != Some(before))
            {
                document.edit_run = EditRun::Idle;
            }
            return;
        }
        let entry_before = document.history.current_entry().map(|entry| entry.sequence);
        let amend = match input {
            EditorHistoryInput::Stroke { at, before, kind } => {
                run.continues(at, before, kind, entry_before)
            }
            _ => false,
        };
        if changed {
            document.unsaved_changes.take();
            let next = Arc::from(document.source.as_str());
            document.history.record_at(
                document.source_snapshot.clone(),
                self.cursor.take().expect("transaction owns its cursor"),
                Arc::clone(&next),
                self.timestamp.take().and_then(|timestamp| timestamp()),
                amend,
            );
            document.revision = document.revision.wrapping_add(1);
            document.pending_edit = true;
            document.source_snapshot = next;
        }
        // Coalescence always belongs to the same entry, even if retention
        // reindexed it while recording the stroke.
        let entry = document.history.current_entry().map(|entry| entry.sequence);
        let owned_entry = if amend {
            entry.filter(|entry| Some(*entry) == entry_before)
        } else {
            entry.filter(|_| changed)
        };
        document.edit_run = match input {
            EditorHistoryInput::Stroke {
                kind: EditorStroke::CompositionUpdate,
                ..
            } => EditRun::Composing { entry: owned_entry },
            EditorHistoryInput::Stroke { at, .. } => match (owned_entry, caret) {
                (Some(entry), Some(caret)) => EditRun::Typing {
                    last: at,
                    caret,
                    entry,
                },
                _ => EditRun::Idle,
            },
            _ => EditRun::Idle,
        };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    Typst,
    Tex,
    Markdown,
    Text,
    Image,
    Pdf,
}
impl DocumentKind {
    pub fn is_editable(self) -> bool {
        matches!(self, Self::Typst | Self::Tex | Self::Markdown | Self::Text)
    }
    pub fn is_typst(self) -> bool {
        self == Self::Typst
    }
    /// Editor features implemented against the Typst or TeX syntax tree.
    pub fn is_typst_or_tex(self) -> bool {
        matches!(self, Self::Typst | Self::Tex)
    }
    pub fn preview_only(self) -> bool {
        !self.is_editable()
    }
    /// Source language is independent of installed tools and editing projections.
    pub fn typesetting_language(self) -> Option<TypesettingLanguage> {
        match self {
            Self::Typst => Some(TypesettingLanguage::Typst),
            Self::Tex => Some(TypesettingLanguage::Tex),
            Self::Markdown => Some(TypesettingLanguage::Markdown),
            Self::Text | Self::Image | Self::Pdf => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypesettingLanguage {
    Typst,
    Tex,
    Markdown,
}

impl TypesettingLanguage {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Typst => "typ",
            Self::Tex => "tex",
            Self::Markdown => "md",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_text(document: &mut DocumentSession<usize>, at: Duration, caret: usize, text: &str) {
        document.edit_from_editor(
            caret,
            EditorHistoryInput::Stroke {
                at,
                before: Some(caret),
                kind: EditorStroke::Typing,
            },
            || Some(SystemTime::UNIX_EPOCH + at),
            |source| {
                source.push_str(text);
                ((), Some(caret + text.chars().count()))
            },
        );
    }

    #[test]
    fn only_the_gap_between_consecutive_strokes_limits_a_typing_run() {
        let mut document = DocumentSession::new(WindowSessionId::new(1), "x", DocumentKind::Tex);
        let start = Duration::ZERO;
        type_text(&mut document, start, 1, "α");
        let first = document.current_history_entry().unwrap().sequence;
        document.edit_from_editor(2, EditorHistoryInput::Idle, || None, |_| ((), Some(2)));
        type_text(&mut document, start + Duration::from_secs(1), 2, "β");
        type_text(&mut document, start + Duration::from_secs(2), 3, "c");
        assert_eq!(document.current_history_entry().unwrap().sequence, first);
        assert_eq!(document.revision(), 3, "every stroke publishes a revision");
        type_text(&mut document, start + Duration::from_millis(3001), 4, "d");
        assert_eq!(document.history_entries().count(), 3);

        let previous = document.history_step(false, 5).unwrap();
        assert_eq!((&*previous.source, previous.cursor), ("xαβc", 4));
        let baseline = document.history_step(false, 4).unwrap();
        assert_eq!((&*baseline.source, baseline.cursor), ("x", 1));
        let restored = document.history_step(true, 1).unwrap();
        assert_eq!((&*restored.source, restored.cursor), ("xαβc", 4));
    }

    #[test]
    fn caret_commands_and_branch_moves_end_a_typing_run() {
        let mut document = DocumentSession::new(WindowSessionId::new(1), "", DocumentKind::Tex);
        let at = Duration::ZERO;
        type_text(&mut document, at, 0, "a");
        document.edit_from_editor(1, EditorHistoryInput::Boundary, || None, |_| ((), Some(1)));
        type_text(&mut document, at, 1, "b");
        document.edit(2, |text| text.push_str(" paste "));
        type_text(&mut document, at, 9, "c");
        assert_eq!(
            &*document.history_step(false, 10).unwrap().source,
            "ab paste "
        );
        assert_eq!(&*document.history_step(false, 9).unwrap().source, "ab");
        assert_eq!(&*document.history_step(false, 2).unwrap().source, "a");

        type_text(&mut document, at, 1, "X");
        type_text(&mut document, at, 2, "Y");
        assert_eq!(&*document.history_step(false, 3).unwrap().source, "a");
        assert!(document.has_alternate_redo());
        assert_eq!(&*document.redo_alternate(1).unwrap().source, "ab");
    }

    #[test]
    fn ime_preedit_and_commit_share_one_entry_across_a_composition_pause() {
        let mut document = DocumentSession::new(WindowSessionId::new(1), "", DocumentKind::Tex);
        let start = Duration::ZERO;
        for (index, (text, kind, caret)) in [
            ("n", EditorStroke::CompositionUpdate, None),
            ("ni", EditorStroke::CompositionUpdate, None),
            ("你", EditorStroke::CompositionEnd, Some(1)),
        ]
        .into_iter()
        .enumerate()
        {
            document.edit_from_editor(
                0,
                EditorHistoryInput::Stroke {
                    at: start + Duration::from_secs(3 * index as u64),
                    before: (index == 0).then_some(0),
                    kind,
                },
                || None,
                |source| {
                    source.clear();
                    source.push_str(text);
                    ((), caret)
                },
            );
        }
        assert_eq!(document.history_entries().count(), 2);
        assert_eq!(&*document.history_step(false, 1).unwrap().source, "");
        assert_eq!(&*document.history_step(true, 0).unwrap().source, "你");
    }

    #[test]
    fn rename_can_reclassify_an_already_committed_destination_without_reloading_source() {
        let mut document =
            DocumentSession::<usize>::new(WindowSessionId::new(1), "source", DocumentKind::Tex);
        let request = document.prepare_save("renamed.txt".into(), DocumentKind::Tex);
        document.record_save(request.committed(5)).unwrap();
        let before = document.key();
        let snapshot = document.snapshot();
        document.rename("renamed.txt".into(), DocumentKind::Text);
        assert_eq!(document.kind(), DocumentKind::Text);
        assert_ne!(document.key(), before);
        assert_eq!(
            document.snapshot().source().as_ptr(),
            snapshot.source().as_ptr()
        );
        assert_eq!(document.saved_source(), "source");
        let before = document.key();
        document.rename("renamed.txt".into(), DocumentKind::Text);
        assert_eq!(document.key(), before);
    }

    #[test]
    fn external_updates_keep_document_identity_and_retire_unsafe_history_only_on_change() {
        let mut document = DocumentSession::new(WindowSessionId::new(1), "old", DocumentKind::Tex);
        document.replace_loaded("old".into(), "paper.tex".into(), DocumentKind::Tex, Some(1));
        document.edit(2usize, |text| text.push_str(" local"));
        let key = document.key();
        document.reset_editor_history = false;
        assert!(!document.synchronize_external(
            "old local".into(),
            "old local".into(),
            2,
            false,
            0,
            None,
        ));
        assert_eq!(document.key(), key);
        assert_eq!(document.history_availability(), (true, false));
        assert!(!document.reset_editor_history);
        assert!(!document.is_dirty());
        let _ = document.take_edit();
        assert!(document.synchronize_external(
            "α😀 remote".into(),
            "α😀 baseline".into(),
            3,
            false,
            0,
            None,
        ));
        assert_eq!(document.key(), key.after_edit());
        assert_eq!(document.source(), "α😀 remote");
        assert_eq!(document.saved_source(), "α😀 baseline");
        assert_eq!(document.disk_fingerprint(), Some(3));
        assert!(document.is_dirty());
        assert_eq!(document.history_availability(), (true, false));
        assert!(document.take_edit().is_some());
        assert!(document.take_edit().is_none());
    }

    #[test]
    fn representation_change_retains_disk_identity_but_invalidates_old_coordinates_and_receipts() {
        let mut document =
            DocumentSession::<usize>::new(WindowSessionId::new(1), "", DocumentKind::Typst);
        document.replace_loaded(
            "canonical saved".into(),
            "draft.typ".into(),
            DocumentKind::Typst,
            Some(41),
        );
        document.edit(0, |source| source.push_str(" edit"));
        let old = document.key();
        let receipt = document
            .prepare_save("draft.typ".into(), DocumentKind::Typst)
            .committed(42);
        document.replace_representation("view edited".into(), "view saved".into());
        assert_ne!(document.key().epoch, old.epoch);
        assert!(document.record_save(receipt).is_err());
        assert_eq!(
            document.path().as_deref(),
            Some(std::path::Path::new("draft.typ"))
        );
        assert_eq!(document.kind(), DocumentKind::Typst);
        assert_eq!(document.disk_fingerprint(), Some(41));
        assert_eq!(document.snapshot().source(), "view edited");
        assert_eq!(document.saved_source(), "view saved");
        assert!(document.is_dirty());
        assert_eq!(document.history_availability(), (false, false));
        assert!(document.reset_editor_history);
        assert_eq!(document.take_edit().unwrap().source(), "view edited");
        assert!(document.take_edit().is_none());
    }

    #[test]
    fn no_op_edits_reuse_snapshot_and_preserve_redo() {
        let mut document =
            DocumentSession::new(WindowSessionId::new(1), "文稿", DocumentKind::Typst);
        let initial = document.snapshot();
        document.edit(0usize, |_| {});
        assert_eq!(initial.key(), document.key());
        assert!(Arc::ptr_eq(&initial.source, &document.source_snapshot));
        document.edit(0, |source| source.push('🦀'));
        let revision = document.revision();
        document.history_step(false, 2).unwrap();
        document.edit(0, |_| {});
        assert_eq!(document.history_availability(), (false, true));
        document.history_step(true, 0).unwrap();
        assert_eq!(document.source(), "文稿🦀");
        assert_eq!(document.revision(), revision + 2);
    }

    #[test]
    fn held_history_steps_publish_only_the_destination_and_restore_its_cursor() {
        let mut document = DocumentSession::new(WindowSessionId::new(1), "", DocumentKind::Tex);
        for (index, part) in ['a', 'β', '🦀'].into_iter().enumerate() {
            document.edit(index, |text| text.push(part));
        }
        let revision = document.revision();
        let (initial, moved) = document.history_steps(false, 3, 12).unwrap();
        assert_eq!(moved, 3);
        assert_eq!((&*initial.source, initial.cursor), ("", 0));
        assert_eq!(document.revision(), revision + 1);
        assert_eq!(document.take_edit().unwrap().source(), "");
        assert!(document.take_edit().is_none());
        assert!(document.history_steps(false, 0, 12).is_none());

        let (latest, moved) = document.history_steps(true, 0, 3).unwrap();
        assert_eq!(moved, 3);
        assert_eq!((&*latest.source, latest.cursor), ("aβ🦀", 3));
        assert_eq!(document.revision(), revision + 2);
        assert_eq!(document.take_edit().unwrap().source(), "aβ🦀");
    }

    #[test]
    fn history_explorer_jumps_between_branches_and_selects_the_redo_path() {
        let mut document = DocumentSession::new(WindowSessionId::new(1), "a", DocumentKind::Tex);
        document.edit(1, |text| text.push('b'));
        document.edit(2, |text| text.push('c'));
        document.history_step(false, 3).unwrap();
        let stale_key = document.key();
        document.edit(2, |text| text.push('x'));
        assert!(document.jump_history(stale_key, 2, 3).is_none());
        let key = document.key();
        assert!(document.jump_history(key, usize::MAX, 3).is_none());
        assert!(document.jump_history(key, 3, 3).is_none());
        let entries: Vec<_> = document
            .history_entries()
            .map(|entry| (entry.index, entry.parent, entry.current))
            .collect();
        assert_eq!(
            entries,
            [
                (0, None, false),
                (1, Some(0), false),
                (2, Some(1), false),
                (3, Some(1), true),
            ]
        );
        let target = document.jump_history(key, 2, 1).unwrap();
        assert_eq!((&*target.source, target.cursor), ("abc", 3));
        assert_eq!(document.revision(), key.revision + 1);

        let key = document.key();
        assert_eq!(&*document.jump_history(key, 0, 3).unwrap().source, "a");
        let (target, moved) = document.history_steps(true, 1, 2).unwrap();
        assert_eq!(moved, 2);
        assert_eq!((&*target.source, target.cursor), ("abc", 3));
        assert_eq!(&*document.history_step(false, 3).unwrap().source, "ab");
        let other = document.redo_alternate(2).unwrap();
        assert_eq!((&*other.source, other.cursor), ("abx", 1));
    }

    #[test]
    fn history_comparison_reads_both_branches_without_moving_the_redo_path() {
        let mut document = DocumentSession::new(WindowSessionId::new(1), "α", DocumentKind::Tex);
        document.edit(1, |text| text.push('β'));
        document.edit(2, |text| text.push('γ'));
        document.history_step(false, 3).unwrap();
        document.edit(2, |text| text.push('δ'));
        let key = document.key();
        let [left, right] = [2, 3].map(|sequence| document.history_source(key, sequence).unwrap());
        assert_eq!(&*left.materialize(), "αβγ");
        assert_eq!(&*right.materialize(), "αβδ");
        assert_eq!(document.current_history_entry().unwrap().sequence, 3);
        assert_eq!(document.key(), key);
        assert!(document.history_source(key, 999).is_none());

        document.history_step(false, 3).unwrap();
        assert!(document.history_source(key, 2).is_none());
        let snapshot = document.history_step(true, 2).unwrap();
        assert_eq!((&*snapshot.source, snapshot.cursor), ("αβδ", 3));
        assert_eq!(&*left.materialize(), "αβγ");
    }

    #[test]
    fn dirty_cache_is_reused_until_contents_or_saved_copy_change() {
        let mut document = DocumentSession::new(WindowSessionId::new(1), "αβ", DocumentKind::Text);
        assert_eq!(document.unsaved_changes.get(), Some(&false));
        document.edit((), |text| text.replace_range(.., "αγ"));
        assert!(document.unsaved_changes.get().is_none());
        for _ in 0..100 {
            assert!(document.is_dirty());
        }
        assert_eq!(document.unsaved_changes.get(), Some(&true));
        document.edit((), |_| {});
        assert_eq!(document.unsaved_changes.get(), Some(&true));
        let save = document.prepare_save("draft.txt".into(), DocumentKind::Text);
        document.record_save(save.committed(1)).unwrap();
        assert!(document.unsaved_changes.get().is_none());
        assert!(!document.is_dirty());
        document.history_step(false, ());
        assert!(document.unsaved_changes.get().is_none());
        assert!(document.is_dirty());
        document.history_step(true, ());
        assert!(!document.is_dirty());
    }

    #[test]
    fn dirty_state_matches_contents_across_document_transitions() {
        // Exhaust short transition sequences, comparing against the contents
        // rather than revision numbers (undo and manual reverts can be clean).
        for sequence in 0..9usize.pow(4) {
            let mut document =
                DocumentSession::new(WindowSessionId::new(1), "αβ", DocumentKind::Text);
            for step in 0..4 {
                match (sequence / 9usize.pow(step)) % 9 {
                    0 => document.edit((), |text| text.push('🦀')),
                    1 => document.edit((), |text| {
                        text.pop();
                    }),
                    2 => {
                        document.history_step(false, ());
                    }
                    3 => {
                        document.history_step(true, ());
                    }
                    4 => {
                        let receipt = document
                            .prepare_save("draft.txt".into(), DocumentKind::Text)
                            .committed(1);
                        document.record_save(receipt).unwrap();
                    }
                    5 => document.restore_saved_source(),
                    6 => document.replace_untitled("αβ"),
                    7 => document.replace_representation("αβ".into(), "αγ".into()),
                    _ => {
                        let kind = if document.kind().is_editable() {
                            DocumentKind::Pdf
                        } else {
                            DocumentKind::Text
                        };
                        document.rename(format!("document-{step}").into(), kind);
                    }
                }
                assert_eq!(
                    document.is_dirty(),
                    document.kind().is_editable() && document.source() != document.saved_source(),
                    "sequence {sequence}, step {step}"
                );
            }
        }
    }

    #[test]
    fn edit_unwind_still_versions_the_buffer_and_records_undo() {
        let mut document =
            DocumentSession::new(WindowSessionId::new(1), "before", DocumentKind::Text);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            document.edit(0usize, |source| {
                source.push_str(" after");
                panic!("injected adapter failure");
            });
        }));
        assert!(result.is_err());
        assert_eq!(document.revision(), 1);
        assert_eq!(document.snapshot().source(), "before after");
        assert!(document.is_dirty());
        document.history_step(false, 0).unwrap();
        assert_eq!(document.source(), "before");
        assert!(!document.is_dirty());
    }

    #[test]
    fn save_receipt_records_written_bytes_without_clearing_new_edits() {
        let mut document =
            DocumentSession::new(WindowSessionId::new(1), "saved", DocumentKind::Text);
        let save = document.prepare_save("notes.txt".into(), DocumentKind::Text);
        document.edit(0usize, |source| source.push_str(" later"));
        document.record_save(save.committed(12)).unwrap();
        assert_eq!(document.saved_source(), "saved");
        assert_eq!(document.source(), "saved later");
        assert!(document.is_dirty());
        let stale = document.prepare_save("notes.txt".into(), DocumentKind::Text);
        document.replace_untitled("replacement");
        assert!(document.record_save(stale.committed(13)).is_err());
        assert!(document.path().is_none());
        assert_eq!(document.saved_source(), "replacement");
    }

    #[test]
    fn unicode_edit_sequences_match_history_and_snapshot_identity() {
        // Exhaust all four-step edit/no-op/undo/redo sequences without a GUI,
        // filesystem, random seed, or clock.
        for sequence in 0..256usize {
            let mut document =
                DocumentSession::new(WindowSessionId::new(1), String::new(), DocumentKind::Text);
            let mut expected = String::new();
            let mut undo = Vec::new();
            let mut redo = Vec::new();
            for step in 0..4 {
                let before = document.snapshot();
                match (sequence >> (step * 2)) & 3 {
                    0 => {
                        undo.push(expected.clone());
                        redo.clear();
                        expected.push_str("文🦀e\u{301}\r\n");
                        document.edit(0usize, |source| source.push_str("文🦀e\u{301}\r\n"));
                    }
                    1 => {
                        document.edit(0, |_| {});
                    }
                    2 => {
                        if let Some(next) = undo.pop() {
                            redo.push(expected);
                            expected = next;
                        }
                        document.history_step(false, 0);
                    }
                    _ => {
                        if let Some(next) = redo.pop() {
                            undo.push(expected);
                            expected = next;
                        }
                        document.history_step(true, 0);
                    }
                }
                assert_eq!(document.source(), &expected);
                assert_eq!(document.snapshot().source(), expected);
                assert_eq!(
                    document.revision(),
                    before.key().revision + u64::from(before.source() != expected)
                );
            }
        }
    }
    #[test]
    fn replacement_advances_identity_and_resets_history_as_one_transition() {
        let mut document =
            DocumentSession::<usize>::new(WindowSessionId::new(1), "before", DocumentKind::Typst);
        document.edit(0, |source| *source = "old".to_owned());
        let previous = document.key();

        document.replace_loaded(
            "new".to_owned(),
            PathBuf::from("chapter.typ"),
            DocumentKind::Typst,
            Some(7),
        );

        assert_eq!(document.epoch, previous.epoch.wrapping_add(1));
        assert_eq!(document.revision, previous.revision.wrapping_add(1));
        assert_eq!(document.source, "new");
        assert_eq!(document.saved_source, "new");
        assert!(!document.is_dirty());
        assert_eq!(document.history_availability(), (false, false));
        assert!(document.reset_editor_history);
    }

    #[test]
    fn save_as_changes_identity_but_an_in_place_save_does_not() {
        let mut document =
            DocumentSession::<usize>::new(WindowSessionId::new(1), "draft", DocumentKind::Typst);
        document.edit(0usize, |source| source.push('!'));
        let edited = document.key();

        let save = document.prepare_save(PathBuf::from("draft.typ"), DocumentKind::Typst);
        document.record_save(save.committed(11)).unwrap();
        assert_eq!(document.epoch, edited.epoch.wrapping_add(1));
        assert_eq!(document.revision, edited.revision.wrapping_add(1));
        assert!(!document.is_dirty());

        let saved = document.key();
        document.edit(0usize, |source| source.push('?'));
        let save = document.prepare_save(PathBuf::from("draft.typ"), DocumentKind::Typst);
        document.record_save(save.committed(12)).unwrap();
        assert_eq!(document.epoch, saved.epoch);
        assert_eq!(document.revision, saved.revision.wrapping_add(1));
        assert!(!document.is_dirty());
    }

    #[test]
    fn older_in_place_save_completion_cannot_regress_persisted_metadata() {
        let mut document =
            DocumentSession::<usize>::new(WindowSessionId::new(1), "saved", DocumentKind::Text);
        document.replace_loaded(
            "saved".to_owned(),
            PathBuf::from("draft.txt"),
            DocumentKind::Text,
            Some(1),
        );
        let older = document.prepare_save(PathBuf::from("draft.txt"), DocumentKind::Text);
        document.edit(0usize, |source| source.push_str(" newer"));
        let newer = document.prepare_save(PathBuf::from("draft.txt"), DocumentKind::Text);

        assert_eq!(
            document.record_save(newer.committed(2)).unwrap(),
            SaveStatus::Applied
        );
        assert_eq!(
            document.record_save(older.committed(1)).unwrap(),
            SaveStatus::Stale
        );

        assert_eq!(document.saved_source(), "saved newer");
        assert_eq!(document.disk_fingerprint(), Some(2));
        assert!(!document.is_dirty());
    }

    #[test]
    fn restoring_saved_source_emits_one_change_notification() {
        let mut document =
            DocumentSession::<usize>::new(WindowSessionId::new(1), "saved", DocumentKind::Text);
        document.edit(0usize, |source| source.push_str(" edit"));
        assert!(document.take_edit().is_some());
        let revision = document.revision();

        document.restore_saved_source();

        assert_eq!(document.source(), "saved");
        assert_eq!(document.revision(), revision + 1);
        assert_eq!(document.take_edit().unwrap().source(), "saved");
        assert!(document.take_edit().is_none());
    }
}
