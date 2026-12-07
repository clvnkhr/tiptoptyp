//! Modal source editing with scalar-indexed motions and owner-bound text indexing.
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tiptoptyp_core::document::DocumentKey;
use vimlet::{
    ByteOffset, CharacterMotion, Motion as VimMotion, MotionResolver, Operator as VimOperator,
    ResolvedRange, Shape, TextObjectKind as Object, TextObjectScope, TextSource, WordClass,
    WordDestination,
};

pub(crate) type VimBindings = BTreeMap<String, String>;

const MAX_COUNT: usize = 100_000;
const MAX_KEYS: usize = 16;
const MAX_BINDINGS: usize = 128;
const MAX_REPEAT_BYTES: usize = 256 * 1024;
const MAPPING_TIMEOUT: Duration = Duration::from_millis(750);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Key {
    Char(char),
    Ctrl(char),
    Escape,
    Enter,
    Backspace,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

fn parse_keys(sequence: &str) -> Result<Vec<Key>, String> {
    let mut keys = Vec::new();
    let mut remaining = sequence;
    while let Some(first) = remaining.chars().next() {
        remaining = &remaining[first.len_utf8()..];
        let key = if first == '<' && remaining.contains('>') {
            let (name, rest) = remaining.split_once('>').expect("checked delimiter");
            remaining = rest;
            match name.to_ascii_lowercase().as_str() {
                "esc" => Key::Escape,
                "cr" | "enter" => Key::Enter,
                "bs" | "backspace" => Key::Backspace,
                "tab" => Key::Tab,
                "left" => Key::Left,
                "right" => Key::Right,
                "up" => Key::Up,
                "down" => Key::Down,
                "home" => Key::Home,
                "end" => Key::End,
                "space" => Key::Char(' '),
                "lt" => Key::Char('<'),
                name if name.starts_with("c-") && name.len() == 3 => {
                    Key::Ctrl(char::from(name.as_bytes()[2]))
                }
                _ => return Err(format!("Unknown Vim key <{name}>")),
            }
        } else if first.is_control() {
            return Err("Use named keys like <CR> and <Tab> for control characters".to_owned());
        } else {
            Key::Char(first)
        };
        keys.push(key);
        if keys.len() > MAX_KEYS {
            return Err(format!(
                "Vim key sequences may contain up to {MAX_KEYS} keys"
            ));
        }
    }
    Ok(keys)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Scope {
    Normal,
    Insert,
    Replace,
    Visual,
    Operator,
}

impl Scope {
    fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Insert => "insert",
            Self::Replace => "replace",
            Self::Visual => "visual",
            Self::Operator => "operator",
        }
    }
}

pub(crate) fn validate_bindings(bindings: &VimBindings) -> Result<(), String> {
    if bindings.len() > MAX_BINDINGS {
        return Err(format!("Use at most {MAX_BINDINGS} Vim key bindings"));
    }
    let mut parsed = Vec::<(&str, &str, Vec<Key>)>::new();
    for (binding, destination) in bindings {
        let (scope, keys) = binding.split_once(':').ok_or_else(|| {
            format!("Use mode:key for the Vim binding {binding:?}, such as normal:H")
        })?;
        if !matches!(
            scope,
            "normal" | "insert" | "replace" | "visual" | "operator"
        ) {
            return Err(format!("Unknown Vim binding mode {scope:?}"));
        }
        let keys = parse_keys(keys)?;
        if keys.is_empty() {
            return Err(format!("Vim binding {binding:?} needs a key"));
        }
        if let Some((_, other, _)) = parsed.iter().find(|(mode, _, previous)| {
            *mode == scope && (keys.starts_with(previous) || previous.starts_with(&keys))
        }) {
            return Err(format!("Vim bindings {other:?} and {binding:?} overlap"));
        }
        parse_keys(destination)?;
        parsed.push((scope, binding, keys));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Mode {
    Normal,
    Insert,
    Replace,
    Visual,
    VisualLine,
}

impl Mode {
    pub(super) const ALL: [Self; 5] = [
        Self::Normal,
        Self::Insert,
        Self::Replace,
        Self::Visual,
        Self::VisualLine,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Insert => "INSERT",
            Self::Replace => "REPLACE",
            Self::Visual => "VISUAL",
            Self::VisualLine => "V-LINE",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Prompt {
    Ex,
    Search { backward: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Pane {
    Left,
    Down,
    Up,
    Right,
    Next,
    Previous,
}

impl Pane {
    fn from_key(key: Key) -> Option<Self> {
        Some(match key {
            Key::Char('h') | Key::Ctrl('h') | Key::Left => Self::Left,
            Key::Char('j') | Key::Ctrl('j') | Key::Down => Self::Down,
            Key::Char('k') | Key::Ctrl('k') | Key::Up => Self::Up,
            Key::Char('l') | Key::Ctrl('l') | Key::Right => Self::Right,
            Key::Char('w') | Key::Ctrl('w') => Self::Next,
            Key::Char('W') => Self::Previous,
            _ => return None,
        })
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum PanelKey {
    Pending,
    Move(Pane),
    Ignore,
    Pass,
}

/// Apply the same nonrecursive Normal bindings as the editor to a window
/// chord. Other Normal commands must never run in panel input fields.
pub(super) fn panel_key(sequence: &[Key], bindings: &VimBindings) -> PanelKey {
    let mut partial = false;
    for (name, destination) in bindings {
        let Some(keys) = name
            .strip_prefix("normal:")
            .and_then(|keys| parse_keys(keys).ok())
        else {
            continue;
        };
        if keys == sequence {
            return match parse_keys(destination).as_deref() {
                Ok([Key::Ctrl('w'), key]) => {
                    Pane::from_key(*key).map_or(PanelKey::Ignore, PanelKey::Move)
                }
                _ => PanelKey::Ignore,
            };
        }
        partial |= keys.starts_with(sequence);
    }
    if partial || sequence == [Key::Ctrl('w')] {
        PanelKey::Pending
    } else if let [Key::Ctrl('w'), key] = sequence {
        Pane::from_key(*key).map_or(PanelKey::Pass, PanelKey::Move)
    } else {
        PanelKey::Pass
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ScrollPosition {
    Top,
    Center,
    Bottom,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Action {
    Undo(usize),
    Redo(usize),
    Prompt(Prompt),
    FindNext {
        reverse: bool,
    },
    FindWord {
        backward: bool,
    },
    Tab {
        backward: bool,
        count: usize,
    },
    Definition,
    Hover,
    References,
    FileUnderCaret,
    Diagnostic {
        backward: bool,
    },
    GitHunk {
        backward: bool,
    },
    Pane(Pane),
    ScrollTo(ScrollPosition),
    Page {
        backward: bool,
        half: bool,
        count: usize,
    },
    ToggleComment,
    Format,
    FoldToggle,
    FoldAll {
        collapse: bool,
    },
    SaveAndClose,
    Close,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Outcome {
    Pass,
    Handled,
    Select {
        anchor: usize,
        head: usize,
    },
    Edit {
        range: Range<usize>,
        replacement: String,
        cursor: usize,
    },
    Action(Action),
    /// Evaluate these keys through the stock grammar without remapping.
    Replay(Vec<Key>),
}

impl Outcome {
    fn caret(at: usize) -> Self {
        Self::Select {
            anchor: at,
            head: at,
        }
    }
}

#[derive(Default)]
enum Phase {
    #[default]
    Normal,
    Insert(Insert),
    Replace(Vec<Overwrite>),
    Visual(Visual),
}

#[derive(Clone, Copy, Debug)]
struct Visual {
    anchor: usize,
    head: usize,
    linewise: bool,
}

impl Visual {
    fn bounds(self, text: &Text<'_>) -> Range<usize> {
        let low = self.anchor.min(self.head);
        let high = self.anchor.max(self.head);
        if self.linewise {
            text.line_start(text.line_at(low))..text.line_after(text.line_at(high))
        } else {
            low..text.grapheme_after(high)
        }
    }

    fn selection(self, text: &Text<'_>) -> Outcome {
        let range = self.bounds(text);
        let (anchor, head) = if self.head < self.anchor {
            (range.end, range.start)
        } else {
            (range.start, range.end)
        };
        Outcome::Select { anchor, head }
    }
}

struct Overwrite {
    cursor: usize,
    previous: Option<char>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Placement {
    Before,
    After,
    FirstNonblank,
    End,
    OpenAbove,
    OpenBelow,
}

struct Insert {
    start: usize,
    base_len: usize,
    repeat: Option<InsertTarget>,
    count: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum InsertTarget {
    Place(Placement),
    Change { target: Target, count: usize },
}

#[derive(Clone)]
struct Register {
    text: Arc<str>,
    linewise: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Change {
    Edit {
        command: EditCommand,
        count: usize,
    },
    Insert {
        target: InsertTarget,
        text: String,
        count: usize,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EditCommand {
    Delete { backward: bool },
    Operator { operator: Operator, target: Target },
    Replace(char),
    Put { before: bool },
    Join { preserve_spacing: bool },
    SwapCase,
    Increment { backward: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Operator {
    Delete,
    Change,
    Yank,
    Upper,
    Lower,
    Swap,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Target {
    Motion(Motion),
    Line,
    Object { around: bool, kind: Object },
    Characters(usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Motion {
    Left,
    Right,
    Down,
    Up,
    Start,
    FirstNonblank,
    End,
    Word { direction: WordMotion, big: bool },
    Column,
    FirstLine,
    LastLine,
    AbsoluteLine,
    LineStart { backward: bool },
    Paragraph { backward: bool },
    Match,
    Percent,
    Find(Find),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WordMotion {
    Forward,
    Backward,
    End,
    BackwardEnd,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Find {
    character: char,
    backward: bool,
    till: bool,
    repeated: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Prefix {
    G,
    Find { backward: bool, till: bool },
    Object { around: bool },
    Replace,
    Window,
    Z,
    Scroll,
    Comment,
    Diagnostic { backward: bool },
}

#[derive(Default)]
struct Pending {
    count: Option<usize>,
    operation: Option<(Operator, usize)>,
    prefix: Option<Prefix>,
}

impl Pending {
    fn count(&mut self, digit: usize) {
        let value = self.count.unwrap_or(0) * 10 + digit;
        self.count = Some(value.min(MAX_COUNT));
    }

    fn take_count(&mut self) -> usize {
        self.count.take().unwrap_or(1)
    }

    fn take_target(&mut self) -> (Option<Operator>, usize, bool) {
        let has_count = self.count.is_some() || self.operation.is_some_and(|(_, count)| count != 1);
        let inner = self.take_count();
        match self.operation.take() {
            Some((operator, outer)) => (
                Some(operator),
                outer.saturating_mul(inner).min(MAX_COUNT),
                has_count,
            ),
            None => (None, inner, has_count),
        }
    }
}

struct Binding {
    scope: Scope,
    from: Vec<Key>,
    to: Vec<Key>,
}

#[derive(Default)]
struct Keymap {
    settings: VimBindings,
    compiled: Vec<Binding>,
}

impl Keymap {
    fn update(&mut self, bindings: &VimBindings) {
        if self.settings == *bindings {
            return;
        }
        self.settings.clone_from(bindings);
        self.compiled = bindings
            .iter()
            .filter_map(|(binding, destination)| {
                let (name, sequence) = binding.split_once(':')?;
                let scope = [
                    Scope::Normal,
                    Scope::Insert,
                    Scope::Replace,
                    Scope::Visual,
                    Scope::Operator,
                ]
                .into_iter()
                .find(|scope| scope.name() == name)?;
                let from = parse_keys(sequence).ok()?;
                let to = parse_keys(destination).ok()?;
                Some(Binding { scope, from, to })
            })
            .collect();
    }
}

#[derive(Default)]
pub(super) struct State {
    phase: Phase,
    pending: Pending,
    keymap: Keymap,
    mapping: Vec<Key>,
    mapping_deadline: Option<Instant>,
    column: Option<usize>,
    register: Option<Register>,
    last_change: Option<Change>,
    last_find: Option<Find>,
    index: Option<Index>,
}

impl State {
    pub(super) fn reset(&mut self) {
        // The unnamed register can be pasted in another tab.
        let register = self.register.take();
        *self = Self {
            register,
            ..Self::default()
        };
    }

    pub(super) fn cancel_pending(&mut self) {
        self.pending = Pending::default();
        self.mapping.clear();
        self.mapping_deadline = None;
        self.column = None;
    }

    pub(super) fn mode(&self) -> Mode {
        match self.phase {
            Phase::Normal => Mode::Normal,
            Phase::Insert(_) => Mode::Insert,
            Phase::Replace(_) => Mode::Replace,
            Phase::Visual(Visual {
                linewise: false, ..
            }) => Mode::Visual,
            Phase::Visual(Visual { linewise: true, .. }) => Mode::VisualLine,
        }
    }

    pub(super) fn active_cursor(&self, default: usize) -> usize {
        match self.phase {
            Phase::Visual(visual) => visual.head,
            _ => default,
        }
    }

    pub(super) fn relocate(&mut self, source: &str, document: DocumentKey, at: usize) -> Outcome {
        self.cancel_pending();
        let index = self.take_index(source, document);
        let text = Text {
            source,
            index: &index,
        };
        let outcome = match &mut self.phase {
            Phase::Visual(visual) => {
                visual.head = text.normal(at);
                visual.selection(&text)
            }
            Phase::Normal => Outcome::caret(text.normal(at)),
            Phase::Insert(insert) => {
                insert.repeat = None;
                Outcome::caret(at.min(text.len()))
            }
            Phase::Replace(history) => {
                history.clear();
                Outcome::caret(at.min(text.len()))
            }
        };
        self.index = Some(index);
        outcome
    }

    pub(super) fn retire_external_selection(&mut self) {
        self.cancel_pending();
        match &mut self.phase {
            Phase::Visual(_) => self.phase = Phase::Normal,
            Phase::Insert(insert) => insert.repeat = None,
            Phase::Replace(history) => history.clear(),
            Phase::Normal => {}
        }
    }

    fn take_index(&mut self, source: &str, document: DocumentKey) -> Index {
        self.index
            .take()
            .filter(|index| index.document == document)
            .unwrap_or_else(|| Index::new(document, source))
    }

    fn scope(&self) -> Scope {
        if self.pending.operation.is_some() {
            return Scope::Operator;
        }
        match self.mode() {
            Mode::Normal => Scope::Normal,
            Mode::Insert => Scope::Insert,
            Mode::Replace => Scope::Replace,
            Mode::Visual | Mode::VisualLine => Scope::Visual,
        }
    }

    pub(super) fn handles_ctrl(&self, key: char, bindings: &VimBindings) -> bool {
        matches!(key, '[' | 'c')
            || (self.scope() != Scope::Insert
                && matches!(key, 'r' | 'w' | 'f' | 'b' | 'd' | 'u' | 'a' | 'x'))
            || matches!(self.pending.prefix, Some(Prefix::Window))
                && Pane::from_key(Key::Ctrl(key)).is_some()
            || self.scope() == Scope::Insert && !self.mapping.is_empty()
            || bindings.keys().any(|binding| {
                binding.split_once(':').is_some_and(|(scope, sequence)| {
                    scope == self.scope().name()
                        && parse_keys(sequence).is_ok_and(|keys| {
                            keys.starts_with(&self.mapping)
                                && keys.get(self.mapping.len()) == Some(&Key::Ctrl(key))
                        })
                })
            })
    }

    pub(super) fn forwards_insert_key(&mut self, key: Key, bindings: &VimBindings) -> bool {
        if !self.mapping.is_empty()
            || matches!(
                key,
                Key::Escape
                    | Key::Ctrl(_)
                    | Key::Left
                    | Key::Right
                    | Key::Up
                    | Key::Down
                    | Key::Home
                    | Key::End
            )
        {
            return false;
        }
        self.keymap.update(bindings);
        !self
            .keymap
            .compiled
            .iter()
            .any(|binding| binding.scope == Scope::Insert && binding.from.first() == Some(&key))
    }

    pub(super) fn pending_deadline(&self) -> Option<Instant> {
        self.mapping_deadline
    }

    pub(super) fn flush_mapping(&mut self) -> Vec<Key> {
        self.mapping_deadline = None;
        std::mem::take(&mut self.mapping)
    }

    pub(super) fn input(
        &mut self,
        key: Key,
        source: &str,
        document: DocumentKey,
        cursor: usize,
        bindings: &VimBindings,
    ) -> Outcome {
        if !bindings.is_empty() || !self.mapping.is_empty() {
            self.keymap.update(bindings);
            let scope = self.scope();
            self.mapping.push(key);
            let mut prefix = false;
            for binding in &self.keymap.compiled {
                if binding.scope != scope || !binding.from.starts_with(&self.mapping) {
                    continue;
                }
                if binding.from.len() == self.mapping.len() {
                    self.mapping.clear();
                    self.mapping_deadline = None;
                    return if binding.to.is_empty() {
                        Outcome::Handled
                    } else {
                        Outcome::Replay(binding.to.clone())
                    };
                }
                prefix = true;
            }
            if prefix {
                self.mapping_deadline = Some(Instant::now() + MAPPING_TIMEOUT);
                return Outcome::Handled;
            }
            if self.mapping.len() > 1 {
                return Outcome::Replay(self.flush_mapping());
            }
            self.mapping.clear();
            self.mapping_deadline = None;
        }

        self.dispatch(key, source, document, cursor)
    }

    pub(super) fn dispatch(
        &mut self,
        key: Key,
        source: &str,
        document: DocumentKey,
        caret: usize,
    ) -> Outcome {
        let escape = matches!(key, Key::Escape | Key::Ctrl('[' | 'c'));
        if let Phase::Insert(insert) = &mut self.phase
            && !escape
        {
            if matches!(
                key,
                Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End
            ) {
                insert.repeat = None;
            }
            return Outcome::Pass;
        }
        let index = self.take_index(source, document);
        let text = Text {
            source,
            index: &index,
        };
        let outcome = if escape {
            self.escape(&text, caret)
        } else if matches!(self.phase, Phase::Replace(_)) {
            self.replace_input(key, &text, caret)
        } else {
            let caret = match self.phase {
                Phase::Visual(visual) => text.normal(visual.head),
                _ => text.normal(caret),
            };
            self.normal_input(key, &text, caret)
        };
        self.index = Some(index);
        outcome
    }

    fn escape(&mut self, text: &Text<'_>, caret: usize) -> Outcome {
        self.cancel_pending();
        match std::mem::take(&mut self.phase) {
            Phase::Insert(insert) => {
                let caret = caret.min(text.len());
                if let Some(target) = insert.repeat
                    && let Some(typed) = (caret >= insert.start
                        && text.len().checked_sub(insert.base_len) == Some(caret - insert.start))
                    .then(|| text.slice(insert.start..caret))
                    && !typed.is_empty()
                    && typed.len() <= MAX_REPEAT_BYTES
                {
                    self.last_change = Some(Change::Insert {
                        target,
                        text: typed.to_owned(),
                        count: insert.count,
                    });
                    if insert.count > 1
                        && typed.len().saturating_mul(insert.count) <= MAX_REPEAT_BYTES
                    {
                        let replacement = typed.repeat(insert.count - 1);
                        let cursor = caret + replacement.chars().count() - 1;
                        return Outcome::Edit {
                            range: caret..caret,
                            replacement,
                            cursor,
                        };
                    }
                }
                Outcome::caret(text.insert_exit(caret))
            }
            Phase::Replace(_) => Outcome::caret(text.insert_exit(caret)),
            Phase::Visual(visual) => Outcome::caret(text.normal(visual.head)),
            Phase::Normal => Outcome::caret(text.normal(caret)),
        }
    }

    fn replace_input(&mut self, key: Key, text: &Text<'_>, caret: usize) -> Outcome {
        let caret = caret.min(text.len());
        let Phase::Replace(history) = &mut self.phase else {
            unreachable!()
        };
        match key {
            Key::Backspace
                if history
                    .last()
                    .is_some_and(|saved| saved.cursor + 1 == caret) =>
            {
                let saved = history.pop().expect("checked overwrite");
                Outcome::Edit {
                    range: saved.cursor..caret,
                    replacement: saved
                        .previous
                        .map_or_else(String::new, |character| character.to_string()),
                    cursor: saved.cursor,
                }
            }
            Key::Char(character) => {
                let previous = text.get(caret).filter(|c| !matches!(c, '\r' | '\n'));
                history.push(Overwrite {
                    cursor: caret,
                    previous,
                });
                Outcome::Edit {
                    range: caret..caret + usize::from(previous.is_some()),
                    replacement: character.to_string(),
                    cursor: caret + 1,
                }
            }
            Key::Enter | Key::Tab => {
                let replacement = if key == Key::Enter { "\n" } else { "\t" };
                history.push(Overwrite {
                    cursor: caret,
                    previous: None,
                });
                Outcome::Edit {
                    range: caret..caret,
                    replacement: replacement.to_owned(),
                    cursor: caret + 1,
                }
            }
            Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End => {
                history.clear();
                Outcome::Pass
            }
            _ => Outcome::Handled,
        }
    }

    fn normal_input(&mut self, key: Key, text: &Text<'_>, caret: usize) -> Outcome {
        if let Some(prefix) = self.pending.prefix.take() {
            return self.complete_prefix(prefix, key, text, caret);
        }
        if let Key::Char(digit @ '0'..='9') = key
            && (digit != '0' || self.pending.count.is_some())
        {
            self.pending.count((digit as u8 - b'0') as usize);
            return Outcome::Handled;
        }
        if let Some(motion) = stock_motion(key) {
            return self.motion(text, caret, motion);
        }
        if let Some(prefix) = stock_prefix(key) {
            self.pending.prefix = Some(prefix);
            return Outcome::Handled;
        }
        if let Key::Char(character) = key
            && let Some(operator) = operator_key(character)
        {
            return self.operator(text, caret, operator);
        }
        if self.pending.operation.is_some() {
            if let Key::Char(object @ ('i' | 'a')) = key {
                self.pending.prefix = Some(Prefix::Object {
                    around: object == 'a',
                });
                return Outcome::Handled;
            }
            if matches!(key, Key::Char(';' | ',')) {
                return self.repeat_find(text, caret, key == Key::Char(','));
            }
            return self.cancel();
        }

        if matches!(key, Key::Char(';' | ',')) {
            return self.repeat_find(text, caret, key == Key::Char(','));
        }
        let count_override = self.pending.count;
        let count = self.pending.take_count();
        self.column = None;
        match key {
            Key::Char('v' | 'V') => self.toggle_visual(text, caret, key == Key::Char('V')),
            Key::Char('o') if matches!(self.phase, Phase::Visual(_)) => {
                if let Phase::Visual(visual) = &mut self.phase {
                    std::mem::swap(&mut visual.head, &mut visual.anchor);
                    return visual.selection(text);
                }
                unreachable!()
            }
            Key::Char('i' | 'a') if matches!(self.phase, Phase::Visual(_)) => {
                self.pending.prefix = Some(Prefix::Object {
                    around: key == Key::Char('a'),
                });
                Outcome::Handled
            }
            Key::Char('x' | 'X') => self.edit(
                text,
                caret,
                EditCommand::Delete {
                    backward: key == Key::Char('X'),
                },
                count,
            ),
            Key::Char('s') => self.edit(
                text,
                caret,
                EditCommand::Operator {
                    operator: Operator::Change,
                    target: Target::Motion(Motion::Right),
                },
                count,
            ),
            Key::Char('S') => self.edit(
                text,
                caret,
                EditCommand::Operator {
                    operator: Operator::Change,
                    target: Target::Line,
                },
                count,
            ),
            Key::Char('D' | 'C' | 'Y') => {
                let (operator, target) = match key {
                    Key::Char('D') => (Operator::Delete, Target::Motion(Motion::End)),
                    Key::Char('C') => (Operator::Change, Target::Motion(Motion::End)),
                    _ => (Operator::Yank, Target::Line),
                };
                self.edit(
                    text,
                    caret,
                    EditCommand::Operator { operator, target },
                    count,
                )
            }
            Key::Char('p' | 'P') => self.edit(
                text,
                caret,
                EditCommand::Put {
                    before: key == Key::Char('P'),
                },
                count,
            ),
            Key::Char('J') => self.edit(
                text,
                caret,
                EditCommand::Join {
                    preserve_spacing: false,
                },
                count,
            ),
            Key::Char('~') => self.edit(text, caret, EditCommand::SwapCase, count),
            Key::Ctrl('a' | 'x') => self.edit(
                text,
                caret,
                EditCommand::Increment {
                    backward: key == Key::Ctrl('x'),
                },
                count,
            ),
            Key::Char('.') => self.dot(text, caret, count_override),
            Key::Char('u') if matches!(self.phase, Phase::Visual(_)) => self.edit(
                text,
                caret,
                EditCommand::Operator {
                    operator: Operator::Lower,
                    target: Target::Line,
                },
                1,
            ),
            Key::Char('U') if matches!(self.phase, Phase::Visual(_)) => self.edit(
                text,
                caret,
                EditCommand::Operator {
                    operator: Operator::Upper,
                    target: Target::Line,
                },
                1,
            ),
            Key::Char('u') => Outcome::Action(Action::Undo(count)),
            Key::Ctrl('r') => Outcome::Action(Action::Redo(count)),
            Key::Ctrl('d' | 'u' | 'f' | 'b') => Outcome::Action(Action::Page {
                backward: matches!(key, Key::Ctrl('u' | 'b')),
                half: matches!(key, Key::Ctrl('d' | 'u')),
                count,
            }),
            Key::Char(':') => Outcome::Action(Action::Prompt(Prompt::Ex)),
            Key::Char('/' | '?') => Outcome::Action(Action::Prompt(Prompt::Search {
                backward: key == Key::Char('?'),
            })),
            Key::Char('n' | 'N') => Outcome::Action(Action::FindNext {
                reverse: key == Key::Char('N'),
            }),
            Key::Char('*' | '#') => Outcome::Action(Action::FindWord {
                backward: key == Key::Char('#'),
            }),
            Key::Char('K') => Outcome::Action(Action::Hover),
            Key::Char('R') if matches!(self.phase, Phase::Normal) => {
                self.phase = Phase::Replace(Vec::new());
                Outcome::caret(caret)
            }
            Key::Char(character) if matches!(self.phase, Phase::Normal) => {
                let placement = match character {
                    'i' => Placement::Before,
                    'a' => Placement::After,
                    'I' => Placement::FirstNonblank,
                    'A' => Placement::End,
                    'o' => Placement::OpenBelow,
                    'O' => Placement::OpenAbove,
                    _ => return Outcome::Handled,
                };
                self.begin_insert(text, caret, placement, count)
            }
            _ => Outcome::Handled,
        }
    }

    fn cancel(&mut self) -> Outcome {
        self.cancel_pending();
        Outcome::Handled
    }

    fn complete_prefix(
        &mut self,
        prefix: Prefix,
        key: Key,
        text: &Text<'_>,
        caret: usize,
    ) -> Outcome {
        match (prefix, key) {
            (Prefix::Find { backward, till }, Key::Char(character)) => {
                let find = Find {
                    character,
                    backward,
                    till,
                    repeated: false,
                };
                self.last_find = Some(find);
                return self.motion(text, caret, Motion::Find(find));
            }
            (Prefix::Object { around }, Key::Char(character)) => {
                let Some(kind) = Object::from_key(character) else {
                    return self.cancel();
                };
                let (operator, count, _) = self.pending.take_target();
                let target = Target::Object { around, kind };
                if let Some(operator) = operator {
                    return self.edit(
                        text,
                        caret,
                        EditCommand::Operator { operator, target },
                        count,
                    );
                }
                if let Some((range, linewise)) = text.object(caret, around, kind, count) {
                    let visual = Visual {
                        anchor: range.start,
                        head: text.grapheme_before(range.end).max(range.start),
                        linewise,
                    };
                    self.phase = Phase::Visual(visual);
                    return visual.selection(text);
                }
                return Outcome::Handled;
            }
            (Prefix::G, Key::Char('c')) if self.pending.operation.is_none() => {
                if matches!(self.phase, Phase::Visual(_)) {
                    self.pending = Pending::default();
                    return Outcome::Action(Action::ToggleComment);
                }
                self.pending.prefix = Some(Prefix::Comment);
                return Outcome::Handled;
            }
            (Prefix::G, Key::Char('g')) => return self.motion(text, caret, Motion::FirstLine),
            (Prefix::G, Key::Char('e' | 'E')) => {
                return self.motion(
                    text,
                    caret,
                    Motion::Word {
                        direction: WordMotion::BackwardEnd,
                        big: key == Key::Char('E'),
                    },
                );
            }
            (Prefix::G, Key::Char('~' | 'U' | 'u')) if self.pending.operation.is_none() => {
                let operator = match key {
                    Key::Char('U') => Operator::Upper,
                    Key::Char('u') => Operator::Lower,
                    _ => Operator::Swap,
                };
                return self.operator(text, caret, operator);
            }
            _ if self.pending.operation.is_some() => return self.cancel(),
            _ => {}
        }
        let count = self.pending.take_count();
        match (prefix, key) {
            (Prefix::Replace, Key::Char(character)) => {
                self.edit(text, caret, EditCommand::Replace(character), count)
            }
            (Prefix::Replace, Key::Enter) => {
                self.edit(text, caret, EditCommand::Replace('\n'), count)
            }
            (Prefix::G, Key::Char('t' | 'T')) => Outcome::Action(Action::Tab {
                backward: key == Key::Char('T'),
                count,
            }),
            (Prefix::G, Key::Char('d' | 'D')) => Outcome::Action(Action::Definition),
            (Prefix::G, Key::Char('r')) => Outcome::Action(Action::References),
            (Prefix::G, Key::Char('f')) => Outcome::Action(Action::FileUnderCaret),
            (Prefix::G, Key::Char('q')) => Outcome::Action(Action::Format),
            (Prefix::Comment, Key::Char('c')) => Outcome::Action(Action::ToggleComment),
            (Prefix::Scroll, Key::Char('a')) => Outcome::Action(Action::FoldToggle),
            (Prefix::Scroll, Key::Char('M' | 'R')) => Outcome::Action(Action::FoldAll {
                collapse: key == Key::Char('M'),
            }),
            (Prefix::G, Key::Char('J')) => self.edit(
                text,
                caret,
                EditCommand::Join {
                    preserve_spacing: true,
                },
                count,
            ),
            (Prefix::Window, Key::Char('q' | 'c')) | (Prefix::Z, Key::Char('Q')) => {
                Outcome::Action(Action::Close)
            }
            (Prefix::Window, key) => Pane::from_key(key)
                .map_or(Outcome::Handled, |pane| Outcome::Action(Action::Pane(pane))),
            (Prefix::Z, Key::Char('Z')) => Outcome::Action(Action::SaveAndClose),
            (Prefix::Scroll, Key::Char('z' | '.')) => {
                Outcome::Action(Action::ScrollTo(ScrollPosition::Center))
            }
            (Prefix::Scroll, Key::Char('t') | Key::Enter) => {
                Outcome::Action(Action::ScrollTo(ScrollPosition::Top))
            }
            (Prefix::Scroll, Key::Char('b' | '-')) => {
                Outcome::Action(Action::ScrollTo(ScrollPosition::Bottom))
            }
            (Prefix::Diagnostic { backward }, Key::Char('d')) => {
                Outcome::Action(Action::Diagnostic { backward })
            }
            (Prefix::Diagnostic { backward }, Key::Char('c')) => {
                Outcome::Action(Action::GitHunk { backward })
            }
            _ => Outcome::Handled,
        }
    }

    fn toggle_visual(&mut self, text: &Text<'_>, caret: usize, linewise: bool) -> Outcome {
        match self.phase {
            Phase::Visual(visual) if visual.linewise == linewise => {
                self.phase = Phase::Normal;
                Outcome::caret(caret)
            }
            Phase::Visual(mut visual) => {
                visual.linewise = linewise;
                self.phase = Phase::Visual(visual);
                visual.selection(text)
            }
            _ => {
                let visual = Visual {
                    anchor: caret,
                    head: caret,
                    linewise,
                };
                self.phase = Phase::Visual(visual);
                visual.selection(text)
            }
        }
    }

    fn repeat_find(&mut self, text: &Text<'_>, caret: usize, reverse: bool) -> Outcome {
        if let Some(mut find) = self.last_find {
            find.backward ^= reverse;
            find.repeated = true;
            self.motion(text, caret, Motion::Find(find))
        } else {
            self.cancel()
        }
    }

    fn operator(&mut self, text: &Text<'_>, caret: usize, operator: Operator) -> Outcome {
        if let Phase::Visual(visual) = self.phase {
            self.pending = Pending::default();
            return self.visual_operator(text, visual, operator);
        }
        if let Some((previous, _)) = self.pending.operation {
            if previous != operator {
                return self.cancel();
            }
            let (_, count, _) = self.pending.take_target();
            self.edit(
                text,
                caret,
                EditCommand::Operator {
                    operator,
                    target: Target::Line,
                },
                count,
            )
        } else {
            let count = self.pending.take_count();
            self.pending.operation = Some((operator, count));
            Outcome::Handled
        }
    }

    fn motion(&mut self, text: &Text<'_>, caret: usize, motion: Motion) -> Outcome {
        let (operator, count, explicit_count) = self.pending.take_target();
        if let Some(operator) = operator {
            let motion = match (explicit_count, motion) {
                (true, Motion::LastLine) => Motion::AbsoluteLine,
                (true, Motion::Match) => Motion::Percent,
                _ => motion,
            };
            return self.edit(
                text,
                caret,
                EditCommand::Operator {
                    operator,
                    target: Target::Motion(motion),
                },
                count,
            );
        }
        if !matches!(motion, Motion::Up | Motion::Down) {
            self.column = None;
        }
        let column = self.column.unwrap_or_else(|| text.column(caret));
        let Some(destination) = text.destination(caret, motion, count, explicit_count, column)
        else {
            return Outcome::Handled;
        };
        if matches!(motion, Motion::Up | Motion::Down) {
            self.column = Some(column);
        }
        let head = text.normal(destination);
        if let Phase::Visual(visual) = &mut self.phase {
            visual.head = head;
            visual.selection(text)
        } else {
            Outcome::caret(head)
        }
    }

    fn visual_operator(&mut self, text: &Text<'_>, visual: Visual, operator: Operator) -> Outcome {
        let range = visual.bounds(text);
        let (target, count) = if visual.linewise {
            let first = text.line_at(visual.anchor.min(visual.head));
            let last = text.line_at(visual.anchor.max(visual.head));
            (Target::Line, last - first + 1)
        } else {
            (Target::Characters(range.len()), 1)
        };
        self.phase = Phase::Normal;
        let result = self.apply_operator(
            text,
            visual.head,
            range,
            visual.linewise,
            operator,
            Some((target, count)),
        );
        if matches!(result, Outcome::Edit { .. }) && operator != Operator::Change {
            self.last_change = Some(Change::Edit {
                command: EditCommand::Operator { operator, target },
                count,
            });
        }
        result
    }

    fn edit(
        &mut self,
        text: &Text<'_>,
        caret: usize,
        command: EditCommand,
        count: usize,
    ) -> Outcome {
        self.column = None;
        let visual = match self.phase {
            Phase::Visual(visual) => Some(visual),
            _ => None,
        };
        let output = match command {
            EditCommand::Operator { operator, target } => {
                if let Some(visual) = visual {
                    return self.visual_operator(text, visual, operator);
                }
                let Some((range, linewise)) = text.target(caret, target, operator, count) else {
                    return Outcome::Handled;
                };
                self.apply_operator(
                    text,
                    caret,
                    range,
                    linewise,
                    operator,
                    Some((target, count)),
                )
            }
            EditCommand::Delete { backward } => {
                if let Some(visual) = visual {
                    return self.visual_operator(text, visual, Operator::Delete);
                }
                let motion = if backward {
                    Motion::Left
                } else {
                    Motion::Right
                };
                let Some((range, linewise)) =
                    text.target(caret, Target::Motion(motion), Operator::Delete, count)
                else {
                    return Outcome::Handled;
                };
                self.apply_operator(text, caret, range, linewise, Operator::Delete, None)
            }
            EditCommand::Replace(character) => {
                let range = if let Some(visual) = visual {
                    visual.bounds(text)
                } else {
                    let end = caret + count;
                    if end > text.line_end(text.line_at(caret)) {
                        return Outcome::Handled;
                    }
                    caret..end
                };
                if range.is_empty() {
                    return Outcome::Handled;
                }
                let replacement = if character == '\n' {
                    "\n".to_owned()
                } else {
                    text.slice(range.clone())
                        .chars()
                        .map(|old| {
                            if visual.is_some() && matches!(old, '\r' | '\n') {
                                old
                            } else {
                                character
                            }
                        })
                        .collect()
                };
                let cursor = if visual.is_some() {
                    range.start
                } else {
                    range.start + replacement.chars().count() - 1
                };
                self.phase = Phase::Normal;
                Outcome::Edit {
                    range,
                    replacement,
                    cursor,
                }
            }
            EditCommand::Put { before } => self.put(text, caret, visual, before, count),
            EditCommand::Join { preserve_spacing } => {
                let first = visual.map_or_else(
                    || text.line_at(caret),
                    |visual| text.line_at(visual.anchor.min(visual.head)),
                );
                let last = visual.map_or_else(
                    || (first + count.max(2) - 1).min(text.last_line()),
                    |visual| text.line_at(visual.anchor.max(visual.head)),
                );
                if first == last {
                    return Outcome::Handled;
                }
                let mut replacement = String::new();
                for line in first..=last {
                    let contents = text.slice(text.line_start(line)..text.line_end(line));
                    if line == first || preserve_spacing {
                        replacement.push_str(contents);
                    } else {
                        let contents = contents.trim_start_matches([' ', '\t']);
                        if !replacement.is_empty()
                            && !replacement.ends_with(char::is_whitespace)
                            && !contents.is_empty()
                        {
                            replacement.push(' ');
                        }
                        replacement.push_str(contents);
                    }
                }
                self.phase = Phase::Normal;
                Outcome::Edit {
                    range: text.line_start(first)..text.line_end(last),
                    replacement,
                    cursor: text.line_end(first),
                }
            }
            EditCommand::SwapCase => {
                let range = visual.map_or_else(
                    || caret..(caret + count).min(text.line_end(text.line_at(caret))),
                    |visual| visual.bounds(text),
                );
                if range.is_empty() {
                    return Outcome::Handled;
                }
                let replacement = transformed_case(text.slice(range.clone()), Operator::Swap);
                let cursor = if visual.is_some() {
                    range.start
                } else {
                    (range.start + replacement.chars().count())
                        .min(text.line_end(text.line_at(caret)).saturating_sub(1))
                };
                self.phase = Phase::Normal;
                Outcome::Edit {
                    range,
                    replacement,
                    cursor,
                }
            }
            EditCommand::Increment { backward } => text.increment(caret, count, backward),
        };
        if visual.is_none()
            && matches!(output, Outcome::Edit { .. })
            && !matches!(
                command,
                EditCommand::Operator {
                    operator: Operator::Change,
                    ..
                }
            )
        {
            self.last_change = Some(Change::Edit { command, count });
        }
        output
    }

    fn apply_operator(
        &mut self,
        text: &Text<'_>,
        caret: usize,
        original: Range<usize>,
        linewise: bool,
        operator: Operator,
        repeat_target: Option<(Target, usize)>,
    ) -> Outcome {
        if original.is_empty() && operator != Operator::Change {
            return Outcome::Handled;
        }
        if matches!(
            operator,
            Operator::Delete | Operator::Change | Operator::Yank
        ) {
            self.register = Some(text.register(original.clone(), linewise));
        }
        let range = text.operator_range(original, linewise, operator);
        if operator == Operator::Yank {
            let cursor = if linewise {
                text.first_nonblank(text.line_at(range.start))
            } else {
                caret.min(range.start)
            };
            return Outcome::caret(text.normal(cursor));
        }
        if operator == Operator::Change {
            self.phase = Phase::Insert(Insert {
                start: range.start,
                base_len: text.len() - range.len(),
                repeat: repeat_target.map(|(target, count)| InsertTarget::Change { target, count }),
                count: 1,
            });
        }
        let replacement = if matches!(operator, Operator::Upper | Operator::Lower | Operator::Swap)
        {
            transformed_case(text.slice(range.clone()), operator)
        } else {
            String::new()
        };
        let cursor = if operator == Operator::Delete {
            if linewise {
                text.after_line_deletion(&range)
            } else {
                text.after_deletion(&range)
            }
        } else {
            range.start
        };
        Outcome::Edit {
            range,
            replacement,
            cursor,
        }
    }

    fn put(
        &mut self,
        text: &Text<'_>,
        caret: usize,
        visual: Option<Visual>,
        before: bool,
        count: usize,
    ) -> Outcome {
        let Some(register) = self.register.clone() else {
            return Outcome::Handled;
        };
        if register.text.len().saturating_mul(count) > MAX_REPEAT_BYTES && count > 1 {
            return Outcome::Handled;
        }
        let mut replacement = register.text.repeat(count);
        if let Some(visual) = visual {
            let original = visual.bounds(text);
            let mut range =
                text.operator_range(original.clone(), visual.linewise, Operator::Delete);
            if visual.linewise && range.start < original.start {
                range = original.clone();
            }
            self.register = Some(text.register(original, visual.linewise));
            if visual.linewise && !replacement.ends_with('\n') {
                replacement.push('\n');
            }
            self.phase = Phase::Normal;
            return Outcome::Edit {
                cursor: range.start,
                range,
                replacement,
            };
        }
        if register.linewise {
            let line = text.line_at(caret);
            let mut cursor;
            let at = if before {
                cursor = text.line_start(line);
                cursor
            } else {
                let next = text.line_after(line);
                cursor = next;
                if next == text.line_end(line) {
                    replacement.insert_str(0, text.newline());
                    cursor += text.newline().chars().count();
                    if replacement.ends_with(text.newline()) {
                        replacement.truncate(replacement.len() - text.newline().len());
                    }
                }
                next
            };
            cursor += replacement
                .chars()
                .skip(cursor.saturating_sub(at))
                .take_while(|c| matches!(c, ' ' | '\t'))
                .count();
            Outcome::Edit {
                range: at..at,
                replacement,
                cursor,
            }
        } else {
            let line_end = text.line_end(text.line_at(caret));
            let at = if before {
                caret
            } else {
                caret.saturating_add(1).min(line_end)
            };
            let cursor = at + replacement.chars().count().saturating_sub(1);
            Outcome::Edit {
                range: at..at,
                replacement,
                cursor,
            }
        }
    }

    fn begin_insert(
        &mut self,
        text: &Text<'_>,
        caret: usize,
        placement: Placement,
        count: usize,
    ) -> Outcome {
        let (at, leading, trailing) = text.insertion(caret, placement);
        let start = at + leading.chars().count();
        let inserted = leading.chars().count() + trailing.chars().count();
        self.phase = Phase::Insert(Insert {
            start,
            base_len: text.len() + inserted,
            repeat: Some(InsertTarget::Place(placement)),
            count: if matches!(placement, Placement::OpenAbove | Placement::OpenBelow) {
                1
            } else {
                count
            },
        });
        if inserted == 0 {
            Outcome::caret(start)
        } else {
            Outcome::Edit {
                range: at..at,
                replacement: leading + &trailing,
                cursor: start,
            }
        }
    }

    fn dot(&mut self, text: &Text<'_>, caret: usize, count_override: Option<usize>) -> Outcome {
        let Some(change) = self.last_change.clone() else {
            return Outcome::Handled;
        };
        match change {
            Change::Edit { command, count } => {
                self.edit(text, caret, command, count_override.unwrap_or(count))
            }
            Change::Insert {
                target: InsertTarget::Place(placement),
                text: typed,
                count,
            } => {
                let count = count_override.unwrap_or(count);
                if typed.len().saturating_mul(count) > MAX_REPEAT_BYTES {
                    return Outcome::Handled;
                }
                let (at, leading, trailing) = text.insertion(caret, placement);
                let cursor = at + leading.chars().count() + typed.chars().count() * count - 1;
                Outcome::Edit {
                    range: at..at,
                    replacement: leading + &typed.repeat(count) + &trailing,
                    cursor,
                }
            }
            Change::Insert {
                target: InsertTarget::Change { target, count },
                text: typed,
                ..
            } => {
                let Some((range, linewise)) = text.target(
                    caret,
                    target,
                    Operator::Change,
                    count_override.unwrap_or(count),
                ) else {
                    return Outcome::Handled;
                };
                self.register = Some(text.register(range.clone(), linewise));
                let range = text.operator_range(range, linewise, Operator::Change);
                let cursor = range.start + typed.chars().count().saturating_sub(1);
                Outcome::Edit {
                    range,
                    replacement: typed,
                    cursor,
                }
            }
        }
    }
}

fn transformed_case(text: &str, operator: Operator) -> String {
    let mut result = String::new();
    for c in text.chars() {
        match operator {
            Operator::Upper => result.extend(c.to_uppercase()),
            Operator::Lower => result.extend(c.to_lowercase()),
            Operator::Swap if c.is_uppercase() => result.extend(c.to_lowercase()),
            _ => result.extend(c.to_uppercase()),
        }
    }
    result
}

fn operator_key(character: char) -> Option<Operator> {
    Some(match character {
        'd' => Operator::Delete,
        'c' => Operator::Change,
        'y' => Operator::Yank,
        _ => return None,
    })
}

fn stock_motion(key: Key) -> Option<Motion> {
    Some(match key {
        Key::Char('h') | Key::Left | Key::Backspace => Motion::Left,
        Key::Char('l' | ' ') | Key::Right => Motion::Right,
        Key::Char('j') | Key::Down => Motion::Down,
        Key::Char('k') | Key::Up => Motion::Up,
        Key::Char('0') | Key::Home => Motion::Start,
        Key::Char('^') => Motion::FirstNonblank,
        Key::Char('$') | Key::End => Motion::End,
        Key::Char('|') => Motion::Column,
        Key::Char('G') => Motion::LastLine,
        Key::Char('%') => Motion::Match,
        Key::Char('+' | '-') | Key::Enter => Motion::LineStart {
            backward: key == Key::Char('-'),
        },
        Key::Char('{' | '}') => Motion::Paragraph {
            backward: key == Key::Char('{'),
        },
        Key::Char('w' | 'W' | 'b' | 'B' | 'e' | 'E') => {
            let Key::Char(character) = key else {
                unreachable!()
            };
            let direction = match character.to_ascii_lowercase() {
                'w' => WordMotion::Forward,
                'b' => WordMotion::Backward,
                _ => WordMotion::End,
            };
            Motion::Word {
                direction,
                big: character.is_ascii_uppercase(),
            }
        }
        _ => return None,
    })
}

fn stock_prefix(key: Key) -> Option<Prefix> {
    Some(match key {
        Key::Char('g') => Prefix::G,
        Key::Char('f' | 'F' | 't' | 'T') => Prefix::Find {
            backward: matches!(key, Key::Char('F' | 'T')),
            till: matches!(key, Key::Char('t' | 'T')),
        },
        Key::Char('r') => Prefix::Replace,
        Key::Ctrl('w') => Prefix::Window,
        Key::Char('Z') => Prefix::Z,
        Key::Char('z') => Prefix::Scroll,
        Key::Char('[' | ']') => Prefix::Diagnostic {
            backward: key == Key::Char('['),
        },
        _ => return None,
    })
}

#[derive(Debug)]
struct Index {
    document: DocumentKey,
    bytes: Option<Vec<usize>>,
    lines: Vec<usize>,
    length: usize,
    crlf: bool,
}

impl Index {
    fn new(document: DocumentKey, source: &str) -> Self {
        let mut lines = vec![0];
        let mut length = 0;
        let mut bytes = (!source.is_ascii()).then(Vec::new);
        let mut crlf = false;
        let mut previous = '\0';
        for (byte, character) in source.char_indices() {
            if let Some(bytes) = &mut bytes {
                bytes.push(byte);
            }
            length += 1;
            if character == '\n' {
                lines.push(length);
                crlf |= previous == '\r';
            }
            previous = character;
        }
        // A final line ending terminates the last line, not a phantom Vim row.
        if lines.len() > 1 && lines.last() == Some(&length) {
            lines.pop();
        }
        Self {
            document,
            bytes,
            lines,
            length,
            crlf,
        }
    }
}

struct Text<'a> {
    source: &'a str,
    index: &'a Index,
}

impl TextSource for Text<'_> {
    fn len_bytes(&self) -> usize {
        self.source.len()
    }

    fn chunk_at(&self, _: usize) -> (&str, usize) {
        (self.source, 0)
    }

    fn line_start(&self, byte: usize) -> usize {
        self.byte(self.line_start(self.line_index(byte)))
    }

    fn line_end(&self, byte: usize) -> usize {
        self.byte(self.line_end(self.line_index(byte)))
    }

    fn next_line(&self, byte: usize) -> usize {
        self.byte(self.line_after(self.line_index(byte)))
    }

    fn line_index(&self, byte: usize) -> usize {
        // Vimlet uses the trailing empty row as a legal EOF position.
        if byte == self.source.len() && self.source.ends_with('\n') {
            self.last_line() + 1
        } else {
            self.line_at(self.byte_to_scalar(byte))
        }
    }

    fn line_offset(&self, line: usize) -> usize {
        self.byte(self.line_start(line))
    }

    fn scalar_to_byte(&self, scalar: usize) -> usize {
        self.byte(scalar)
    }

    fn byte_to_scalar(&self, byte: usize) -> usize {
        self.index
            .bytes
            .as_ref()
            .map_or(byte, |lookup| lookup.partition_point(|&start| start < byte))
    }

    fn next_grapheme(&self, byte: usize) -> usize {
        if self.index.bytes.is_some() {
            return TextSource::next_grapheme(&self.source, byte);
        }
        let end = byte.saturating_add(1).min(self.source.len());
        if self.source.as_bytes().get(byte..end.saturating_add(1)) == Some(b"\r\n") {
            end + 1
        } else {
            end
        }
    }

    fn prev_grapheme(&self, byte: usize) -> usize {
        if self.index.bytes.is_some() {
            return TextSource::prev_grapheme(&self.source, byte);
        }
        let start = byte.saturating_sub(1);
        if self.source.as_bytes().get(start.saturating_sub(1)..byte) == Some(b"\r\n") {
            start - 1
        } else {
            start
        }
    }
}

fn resolver_motion(
    motion: Motion,
    count: usize,
    explicit_count: bool,
) -> Option<(VimMotion, usize)> {
    let mapped = match motion {
        Motion::Left => VimMotion::Left,
        Motion::Right => VimMotion::Right,
        Motion::Start => VimMotion::LineStart,
        Motion::FirstNonblank => VimMotion::FirstNonBlank,
        Motion::End => VimMotion::LineEnd,
        Motion::FirstLine | Motion::AbsoluteLine => VimMotion::FirstLine,
        Motion::LastLine => {
            return Some((VimMotion::LastLine, if explicit_count { count } else { 0 }));
        }
        Motion::Word { direction, big } => VimMotion::Word {
            destination: match direction {
                WordMotion::Forward => WordDestination::NextStart,
                WordMotion::Backward => WordDestination::PreviousStart,
                WordMotion::End => WordDestination::NextEnd,
                WordMotion::BackwardEnd => WordDestination::PreviousEnd,
            },
            class: if big {
                WordClass::BigWord
            } else {
                WordClass::Word
            },
        },
        Motion::Paragraph { backward } => VimMotion::Paragraph { backward },
        Motion::Match if !explicit_count => VimMotion::MatchDelimiter,
        Motion::Match | Motion::Percent => VimMotion::Percent,
        Motion::Find(find) => {
            let kind = match (find.backward, find.till) {
                (false, false) => CharacterMotion::Find,
                (false, true) => CharacterMotion::Till,
                (true, false) => CharacterMotion::FindBackward,
                (true, true) => CharacterMotion::TillBackward,
            };
            if find.repeated {
                VimMotion::RepeatCharacter {
                    kind,
                    character: find.character,
                }
            } else {
                VimMotion::Character {
                    kind,
                    character: find.character,
                }
            }
        }
        // Keep indexed logical-row movement and the editor's preferred column.
        Motion::Down | Motion::Up | Motion::Column | Motion::LineStart { .. } => return None,
    };
    Some((mapped, count))
}

impl Text<'_> {
    fn len(&self) -> usize {
        self.index.length
    }

    fn byte(&self, at: usize) -> usize {
        self.index.bytes.as_ref().map_or_else(
            || at.min(self.len()),
            |lookup| lookup.get(at).copied().unwrap_or(self.source.len()),
        )
    }

    fn get(&self, at: usize) -> Option<char> {
        if at >= self.len() {
            return None;
        }
        if self.index.bytes.is_none() {
            return self.source.as_bytes().get(at).copied().map(char::from);
        }
        self.source[self.byte(at)..].chars().next()
    }

    fn slice(&self, range: Range<usize>) -> &str {
        &self.source[self.byte(range.start)..self.byte(range.end)]
    }

    fn line_at(&self, at: usize) -> usize {
        self.index
            .lines
            .partition_point(|start| *start <= at)
            .saturating_sub(1)
    }
    fn line_start(&self, line: usize) -> usize {
        self.index.lines.get(line).copied().unwrap_or(self.len())
    }
    fn last_line(&self) -> usize {
        self.index.lines.len() - 1
    }
    fn line_after(&self, line: usize) -> usize {
        self.line_start(line + 1)
    }

    fn line_end(&self, line: usize) -> usize {
        let next = self.line_after(line);
        let start = self.line_start(line);
        if next > start && self.get(next - 1) == Some('\n') {
            let end = next - 1;
            if end > start && self.get(end - 1) == Some('\r') {
                end - 1
            } else {
                end
            }
        } else {
            next
        }
    }

    fn first_nonblank(&self, line: usize) -> usize {
        let start = self.line_start(line);
        (start..self.line_end(line))
            .find(|&at| self.get(at).is_some_and(|c| !c.is_whitespace()))
            .unwrap_or(start)
    }

    fn normal(&self, caret: usize) -> usize {
        let line = self.line_at(caret);
        let line_head = self.line_start(line);
        let line_end = self.line_end(line);
        let at = caret.min(self.grapheme_before(line_end).max(line_head));
        let previous = self.grapheme_before(at);
        if self.grapheme_after(previous) > at && previous >= line_head {
            previous
        } else {
            at
        }
    }

    fn insert_exit(&self, caret: usize) -> usize {
        self.normal(
            self.grapheme_before(caret)
                .max(self.line_start(self.line_at(caret))),
        )
    }

    fn column(&self, caret: usize) -> usize {
        caret - self.line_start(self.line_at(caret))
    }

    fn line_position(&self, line: usize, column: usize) -> usize {
        self.line_end(line).min(self.line_start(line) + column)
    }

    fn newline(&self) -> &'static str {
        if self.index.crlf { "\r\n" } else { "\n" }
    }

    fn insertion(&self, caret: usize, placement: Placement) -> (usize, String, String) {
        let line = self.line_at(caret);
        let start = self.line_start(line);
        let first = self.first_nonblank(line);
        let end = self.line_end(line);
        let indent = || self.slice(start..first).to_owned();
        match placement {
            Placement::Before => (caret, String::new(), String::new()),
            Placement::After => (
                self.grapheme_after(caret).min(end),
                String::new(),
                String::new(),
            ),
            Placement::FirstNonblank => (first, String::new(), String::new()),
            Placement::End => (end, String::new(), String::new()),
            Placement::OpenAbove => (start, indent(), self.newline().to_owned()),
            Placement::OpenBelow => (end, self.newline().to_owned() + &indent(), String::new()),
        }
    }

    fn register(&self, range: Range<usize>, linewise: bool) -> Register {
        let selected = self.slice(range);
        let text = if linewise && !selected.ends_with('\n') {
            Arc::from(selected.to_owned() + self.newline())
        } else {
            Arc::from(selected)
        };
        Register { text, linewise }
    }

    fn operator_range(
        &self,
        mut range: Range<usize>,
        linewise: bool,
        operator: Operator,
    ) -> Range<usize> {
        if linewise {
            let first = self.line_at(range.start);
            let last = if range.end == self.len() && self.line_start(self.last_line()) != self.len()
            {
                self.last_line()
            } else {
                self.line_at(range.end.saturating_sub(1).max(range.start))
            };
            if operator == Operator::Change {
                range.start = self.first_nonblank(first);
                range.end = self.line_end(last);
            } else if operator == Operator::Delete
                && range.end == self.len()
                && !self.source.ends_with('\n')
                && first > 0
            {
                range.start = self.line_end(first - 1);
            }
        }
        range
    }

    fn after_deletion(&self, range: &Range<usize>) -> usize {
        if self.get(range.end).is_none_or(|c| matches!(c, '\r' | '\n'))
            && range.start > self.line_start(self.line_at(range.start))
        {
            self.grapheme_before(range.start)
        } else {
            range.start
        }
    }

    fn after_line_deletion(&self, range: &Range<usize>) -> usize {
        if range.end < self.len() {
            return self
                .first_nonblank(self.line_at(range.end))
                .saturating_sub(range.len());
        }
        let first_removed = self.line_at(range.start);
        let prior = if range.start == self.line_start(first_removed) {
            first_removed.saturating_sub(1)
        } else {
            first_removed
        };
        self.first_nonblank(prior).min(range.start)
    }

    fn resolver(&self, at: usize) -> MotionResolver<'_> {
        MotionResolver::new(self, ByteOffset(self.byte(at)))
    }

    fn grapheme_before(&self, at: usize) -> usize {
        self.byte_to_scalar(self.prev_grapheme(self.byte(at)))
    }

    fn grapheme_after(&self, at: usize) -> usize {
        self.byte_to_scalar(self.next_grapheme(self.byte(at)))
    }

    fn convert_range(&self, range: ResolvedRange) -> Option<(Range<usize>, bool)> {
        let [span] = range.ranges.as_slice() else {
            return None;
        };
        Some((
            self.byte_to_scalar(span.start.0)..self.byte_to_scalar(span.end.0),
            range.shape == Shape::Line,
        ))
    }

    fn target(
        &self,
        caret: usize,
        target: Target,
        operator: Operator,
        count: usize,
    ) -> Option<(Range<usize>, bool)> {
        let line = self.line_at(caret);
        match target {
            Target::Line => Some((
                self.line_start(line)..self.line_after((line + count - 1).min(self.last_line())),
                true,
            )),
            Target::Object { around, kind } => self.object(caret, around, kind, count),
            Target::Characters(length) => {
                let end = caret
                    .saturating_add(length.saturating_mul(count))
                    .min(self.len());
                let previous = self.grapheme_before(end);
                let end = if self.grapheme_after(previous) > end {
                    self.grapheme_after(previous)
                } else {
                    end
                };
                Some((caret..end, false))
            }
            Target::Motion(motion) => {
                if let Some((motion, count)) = resolver_motion(motion, count, count != 1) {
                    // Delete and yank share range semantics. Change has distinct cw/EOL rules.
                    let operator = if operator == Operator::Change {
                        VimOperator::Change
                    } else {
                        VimOperator::Delete
                    };
                    return self.convert_range(
                        self.resolver(caret)
                            .operator_range(motion, count, operator)?,
                    );
                }
                let next = self.destination(caret, motion, count, false, self.column(caret))?;
                if motion == Motion::Column {
                    self.convert_range(
                        self.resolver(caret)
                            .exclusive_range(ByteOffset(self.byte(next)))?,
                    )
                } else if self.line_at(next) == line {
                    None
                } else {
                    let from = self.line_start(self.line_at(caret.min(next)));
                    let to = self.line_after(self.line_at(caret.max(next)));
                    Some((from..to, true))
                }
            }
        }
    }

    fn destination(
        &self,
        caret: usize,
        motion: Motion,
        count: usize,
        explicit_count: bool,
        column: usize,
    ) -> Option<usize> {
        if let Some((motion, count)) = resolver_motion(motion, count, explicit_count) {
            return self
                .resolver(caret)
                .resolve(motion, count)
                .map(|target| self.byte_to_scalar(target.position.0));
        }
        let line = self.line_at(caret);
        Some(match motion {
            Motion::Down => self.line_position((line + count).min(self.last_line()), column),
            Motion::Up => self.line_position(line.saturating_sub(count), column),
            Motion::Column => self.line_position(line, count - 1),
            Motion::LineStart { backward } => {
                let row = if backward {
                    line.saturating_sub(count)
                } else {
                    (line + count).min(self.last_line())
                };
                self.first_nonblank(row)
            }
            _ => unreachable!("delegated motion"),
        })
    }

    fn object(
        &self,
        caret: usize,
        around: bool,
        kind: Object,
        count: usize,
    ) -> Option<(Range<usize>, bool)> {
        let scope = if around {
            TextObjectScope::Around
        } else {
            TextObjectScope::Inner
        };
        self.convert_range(self.resolver(caret).text_object(scope, kind, count)?)
    }

    fn increment(&self, caret: usize, count: usize, backward: bool) -> Outcome {
        let line = self.line_at(caret);
        let line_end = self.line_end(line);
        let line_start = self.line_start(line);
        let digit = |at| self.get(at).is_some_and(|c| c.is_ascii_digit());
        let Some(mut start) = (caret..line_end).find(|&at| digit(at)) else {
            return Outcome::Handled;
        };
        while start > line_start && digit(start - 1) {
            start -= 1;
        }
        let mut end = start + 1;
        while end < line_end && digit(end) {
            end += 1;
        }
        let negative = start > line_start && self.get(start - 1) == Some('-');
        let width = end - start;
        if negative {
            start -= 1;
        }
        let digits = self.slice(start..end);
        let Ok(number) = digits.parse::<i64>() else {
            return Outcome::Handled;
        };
        let delta = if backward {
            -(count as i64)
        } else {
            count as i64
        };
        let Some(number) = number.checked_add(delta) else {
            return Outcome::Handled;
        };
        let replacement = if digits.trim_start_matches('-').starts_with('0') && width > 1 {
            let sign = if number < 0 { "-" } else { "" };
            format!("{sign}{:0width$}", number.unsigned_abs())
        } else {
            number.to_string()
        };
        Outcome::Edit {
            range: start..end,
            cursor: start + replacement.len() - 1,
            replacement,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiptoptyp_core::document::WindowSessionId;

    struct Editor {
        state: State,
        source: String,
        document: DocumentKey,
        caret: usize,
        bindings: VimBindings,
    }

    impl Editor {
        fn new(source: &str) -> Self {
            Self {
                state: State::default(),
                source: source.to_owned(),
                document: DocumentKey::new(WindowSessionId::new(1), 0, 0),
                caret: 0,
                bindings: VimBindings::new(),
            }
        }

        fn apply(&mut self, key: Key, remap: bool) -> Outcome {
            let result = if remap {
                self.state
                    .input(key, &self.source, self.document, self.caret, &self.bindings)
            } else {
                self.state
                    .dispatch(key, &self.source, self.document, self.caret)
            };
            match &result {
                Outcome::Select { head, .. } => self.caret = *head,
                Outcome::Edit {
                    range,
                    replacement,
                    cursor,
                } => {
                    let byte = |index: usize| {
                        self.source
                            .char_indices()
                            .nth(index)
                            .map_or(self.source.len(), |(byte, _)| byte)
                    };
                    self.source
                        .replace_range(byte(range.start)..byte(range.end), replacement);
                    self.document = self.document.after_edit();
                    self.caret = *cursor;
                }
                Outcome::Pass => {
                    if let Key::Char(character) = key {
                        let byte = self
                            .source
                            .char_indices()
                            .nth(self.caret)
                            .map_or(self.source.len(), |(byte, _)| byte);
                        self.source.insert(byte, character);
                        self.caret += 1;
                        self.document = self.document.after_edit();
                    }
                }
                Outcome::Replay(keys) => {
                    for &key in keys {
                        self.apply(key, false);
                    }
                }
                _ => {}
            }
            result
        }

        fn keys(&mut self, keys: &str) -> Outcome {
            parse_keys(keys)
                .unwrap()
                .into_iter()
                .map(|key| self.apply(key, true))
                .last()
                .unwrap_or(Outcome::Handled)
        }
    }

    #[test]
    fn counts_and_revision_bound_unicode_positions() {
        let mut e = Editor::new("αβ γδ θ𐐀\n短\n  one two three\n");
        e.keys("2w");
        assert_eq!(e.caret, 6);
        e.keys("jk");
        assert_eq!(e.caret, 6, "vertical motions retain their preferred column");
        e.keys("3gg^x");
        assert_eq!(e.source, "αβ γδ θ𐐀\n短\n  ne two three\n");
        e.keys("gg0d2w");
        assert_eq!(e.source, "θ𐐀\n短\n  ne two three\n");
        e.keys("lrx");
        assert_eq!(e.source, "θx\n短\n  ne two three\n");
    }

    #[test]
    fn operator_counts_linewise_registers_and_last_line_paste() {
        let mut e = Editor::new("one two three four five six seven\nlast");
        e.keys("2d2w");
        assert_eq!(e.source, "five six seven\nlast");
        e.keys("Gdd");
        assert_eq!(e.source, "five six seven");
        e.keys("p");
        assert_eq!(e.source, "five six seven\nlast");
        e.keys("yyggP");
        assert_eq!(e.source, "last\nfive six seven\nlast");
    }

    #[test]
    fn change_words_preserve_separators_and_dot_reuses_the_insert() {
        let mut e = Editor::new("one two three");
        e.keys("cw猫<Esc>w.");
        assert_eq!(e.source, "猫 猫 three");
        e.keys("wciwX<Esc>");
        assert_eq!(e.source, "猫 猫 X");
    }

    #[test]
    fn horizontal_moves_and_deletions_keep_graphemes_whole() {
        for glyph in ["e\u{301}", "👨‍👩‍👧‍👦"] {
            let source = format!("{glyph}x");
            let mut e = Editor::new(&source);
            e.keys("l");
            assert_eq!(e.caret, glyph.chars().count());
            e.keys("hdl");
            assert_eq!(e.source, "x");
            e.keys("P");
            assert_eq!(e.source, source);
            e.keys("0x");
            assert_eq!(e.source, "x");
        }
    }

    #[test]
    fn around_quote_includes_trailing_space_and_empty_change_enters_insert() {
        let mut e = Editor::new(r#"prefix "x\"y" suffix ()"#);
        e.keys("f\"lda\"");
        assert_eq!(e.source, "prefix suffix ()");
        e.keys("f(ci(");
        assert_eq!(e.state.mode(), Mode::Insert);
        e.keys("z<Esc>");
        assert_eq!(e.source, "prefix suffix (z)");
    }

    #[test]
    fn visual_head_uses_inclusive_positions_in_both_directions() {
        let mut e = Editor::new("abc def gh\nsecond\nthird");
        let selection = e.keys("wvhh");
        assert_eq!(selection, Outcome::Select { anchor: 5, head: 2 });
        e.keys("d");
        assert_eq!(e.source, "abef gh\nsecond\nthird");
        e.keys("Vj");
        assert_eq!(e.state.mode(), Mode::VisualLine);
        e.keys("d");
        assert_eq!(e.source, "third");
    }

    #[test]
    fn word_and_nested_delimiter_objects_use_unicode_scalar_indices() {
        let mut e = Editor::new("a(é(𐐀字)ö) : \"x\\\"y\"");
        e.keys("f𐐀di(");
        assert_eq!(e.source, "a(é()ö) : \"x\\\"y\"");
        e.keys("2iŸ<Esc>");
        assert_eq!(e.source, "a(é(ŸŸ)ö) : \"x\\\"y\"");
        e.keys("fŸd2a(");
        assert_eq!(e.source, "a : \"x\\\"y\"");
        e.keys("f\"ci\"z<Esc>");
        assert_eq!(e.source, "a : \"z\"");
    }

    #[test]
    fn find_repeat_until_before_and_reverse_keep_the_character_search() {
        let mut e = Editor::new("0a1a2a3a");
        e.keys("ta");
        assert_eq!(e.caret, 0);
        e.keys(";");
        assert_eq!(e.caret, 2);
        e.keys(";");
        assert_eq!(e.caret, 4);
        e.keys(",");
        assert_eq!(e.caret, 2);
        e.keys("0fada");
        assert_eq!(
            e.caret, 1,
            "unrecognized operator prefix never mutates source"
        );
        e.keys("<Esc>dfa");
        assert_eq!(e.source, "02a3a");
    }

    #[test]
    fn replace_can_restore_the_overwritten_character_and_insert_can_repeat() {
        let mut e = Editor::new("αxyz");
        e.keys("Rqβ<BS>!<Esc>");
        assert_eq!(e.source, "q!yz");
        e.keys("A猫<Esc>0.");
        assert_eq!(e.source, "q!yz猫猫");
    }

    #[test]
    fn multi_key_bindings_are_modal_nonrecursive_and_replay_misses() {
        let mut e = Editor::new("abcd");
        e.bindings
            .insert("insert:jk".to_owned(), "<Esc>".to_owned());
        e.bindings.insert("normal:H".to_owned(), "0".to_owned());
        e.bindings.insert("normal:l".to_owned(), "h".to_owned());
        e.bindings.insert("normal:L".to_owned(), "l".to_owned());
        validate_bindings(&e.bindings).unwrap();
        e.keys("$L");
        assert_eq!(e.caret, 3, "RHS l invokes native l, not the h remap");
        e.keys("Hijqjk");
        assert_eq!(e.source, "jqabcd");
        assert_eq!(e.state.mode(), Mode::Normal);
        e.keys("ij");
        assert!(e.state.pending_deadline().is_some());
        for key in e.state.flush_mapping() {
            e.apply(key, false);
        }
        assert_eq!(e.source, "jjqabcd");
        e.bindings.insert("insert:j".to_owned(), "<Esc>".to_owned());
        assert!(validate_bindings(&e.bindings).is_err());
    }

    #[test]
    fn app_navigation_and_prompt_commands_dispatch_semantically() {
        let mut e = Editor::new("file");
        assert_eq!(
            e.keys("2gt"),
            Outcome::Action(Action::Tab {
                backward: false,
                count: 2
            })
        );
        assert_eq!(
            e.keys("]d"),
            Outcome::Action(Action::Diagnostic { backward: false })
        );
        assert_eq!(e.keys("<C-w>h"), Outcome::Action(Action::Pane(Pane::Left)));
        assert_eq!(
            e.keys("?"),
            Outcome::Action(Action::Prompt(Prompt::Search { backward: true }))
        );
        assert_eq!(
            e.keys("N"),
            Outcome::Action(Action::FindNext { reverse: true })
        );
        assert_eq!(e.keys(":"), Outcome::Action(Action::Prompt(Prompt::Ex)));
        assert_eq!(e.keys("<C-r>"), Outcome::Action(Action::Redo(1)));
    }

    #[test]
    fn retiring_an_external_selection_keeps_the_unnamed_register() {
        let mut e = Editor::new("one two three");
        e.keys("yiwv");
        let selected = e.state.relocate(&e.source, e.document, 5);
        assert_eq!(selected, Outcome::Select { anchor: 0, head: 6 });
        assert_eq!(e.state.active_cursor(99), 5);
        e.state.retire_external_selection();
        assert_eq!(e.state.mode(), Mode::Normal);
        e.state.reset();
        e.keys("G$p");
        assert_eq!(e.source, "one two threeone");
    }

    #[test]
    fn explicit_first_line_and_terminated_last_line_are_linewise() {
        let mut e = Editor::new("  first\n  second\n  last\n");
        e.keys("Gdd");
        assert_eq!(e.source, "  first\n  second\n");
        assert_eq!(e.caret, 10);
        e.keys("d1G");
        assert_eq!(e.source, "");
        assert_eq!(e.caret, 0);
    }

    #[test]
    fn closing_a_linewise_change_keeps_indentation_and_crlf() {
        let mut e = Editor::new("  first\r\nsecond\r\nlast");
        e.keys("2ccnew<Esc>");
        assert_eq!(e.source, "  new\r\nlast");
        e.keys("yyGp");
        assert_eq!(e.source, "  new\r\nlast\r\n  new");
    }
}
