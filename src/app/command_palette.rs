//! Compact searchable commands; the popup owner executes the returned action.
use super::{SettingsTarget, palette_workspace, tex_refactor};
use crate::{shortcuts::ShortcutAction, tex::autofix::Rule};
use eframe::egui::{self, Pos2, Rect, Vec2};

const ROW_HEIGHT: f32 = 22.0;
const VISIBLE_ROWS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Shortcut(ShortcutAction),
    Quit,
    Workspace(palette_workspace::Command),
    View(ViewCommand),
    TexRefactor(tex_refactor::Operation),
    TexAutofix(Rule),
    OpenLink,
    CheckSelection,
    SuggestFix,
    ConvertMath(MathConversion),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ViewCommand {
    Setting(SettingsTarget),
    Problems,
    Activity,
    PreviewControls,
    PreviewFind,
    PreviewOutline,
    DetachPreview,
    RestorePreview,
}

impl ViewCommand {
    pub(super) const ACTIONS: [Self; 7] = [
        Self::Problems,
        Self::Activity,
        Self::PreviewControls,
        Self::PreviewFind,
        Self::PreviewOutline,
        Self::DetachPreview,
        Self::RestorePreview,
    ];

    pub(super) fn metadata(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Setting(target) => (
                "settings",
                target.id(),
                target.label(),
                target.search_text(),
            ),
            Self::Problems => (
                "panel",
                "problems",
                "Show Problems",
                "diagnostics compiler errors warnings lint language server bottom panel",
            ),
            Self::Activity => (
                "panel",
                "activity",
                "Show Activity",
                "background tasks build progress language server processes bottom panel",
            ),
            Self::PreviewControls => (
                "preview",
                "controls",
                "Show preview controls",
                "pdf toolbar navigation pages zoom popover floating",
            ),
            Self::PreviewFind => (
                "preview",
                "find",
                "Find in preview",
                "pdf search find text rendered document",
            ),
            Self::PreviewOutline => (
                "preview",
                "outline",
                "Show preview outline",
                "pdf table of contents toc bookmarks headings navigation",
            ),
            Self::DetachPreview => (
                "preview",
                "detach",
                "Detach preview",
                "pdf pop out show preview in separate new window",
            ),
            Self::RestorePreview => (
                "preview",
                "restore",
                "Return preview to document",
                "pdf reattach dock restore close detached pop out window",
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MathConversion {
    Inline,
    Display,
    Align,
    AlignStar,
    Gather,
    GatherStar,
    Equation,
    EquationStar,
}

impl MathConversion {
    pub const ALL: [Self; 8] = [
        Self::Inline,
        Self::Display,
        Self::Align,
        Self::AlignStar,
        Self::Gather,
        Self::GatherStar,
        Self::Equation,
        Self::EquationStar,
    ];

    pub fn labels(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Inline => ("Convert to inline math", r"Inline math \(...\)", "inline"),
            Self::Display => (
                "Convert to display math",
                r"Display math \[...\]",
                "display",
            ),
            Self::Align => ("Convert to align", "align", "align"),
            Self::AlignStar => ("Convert to align*", "align*", "align_star"),
            Self::Gather => ("Convert to gather", "gather", "gather"),
            Self::GatherStar => ("Convert to gather*", "gather*", "gather_star"),
            Self::Equation => ("Convert to equation", "equation", "equation"),
            Self::EquationStar => ("Convert to equation*", "equation*", "equation_star"),
        }
    }

    pub(super) fn search_text(self) -> &'static str {
        match self {
            Self::Inline => "formula inline math",
            Self::Display => "formula display math",
            Self::Align => "begin align environment amsmath numbered",
            Self::AlignStar => "begin align* environment amsmath unnumbered",
            Self::Gather => "begin gather environment amsmath numbered",
            Self::GatherStar => "begin gather* environment amsmath unnumbered",
            Self::Equation => "begin equation environment numbered",
            Self::EquationStar => "begin equation* environment unnumbered",
        }
    }

    pub fn choice(self, target: &crate::math_conversion::Target) -> Option<&'static str> {
        let (label, choice, _) = self.labels();
        if let Some((alternative_label, alternative_choice)) = target.single_alternative() {
            return (label == alternative_label).then_some(alternative_choice);
        }
        target.choices().contains(&choice).then_some(choice)
    }
}

impl Command {
    fn identity(self) -> (&'static str, &'static str) {
        match self {
            Self::Shortcut(action) => ("", action.id()),
            Self::Quit => ("application", "quit"),
            Self::Workspace(command) => ("workspace", command.metadata().0),
            Self::View(view) => {
                let (namespace, id, _, _) = view.metadata();
                (namespace, id)
            }
            Self::TexRefactor(operation) => ("", operation.target()),
            Self::TexAutofix(rule) => ("tex_autofix", rule.id()),
            Self::OpenLink => ("", "editor.open_link"),
            Self::CheckSelection => ("", "editor.check_selection"),
            Self::SuggestFix => ("", "editor.suggest_fix"),
            Self::ConvertMath(conversion) => ("editor.convert_math", conversion.labels().2),
        }
    }

    #[cfg(any(test, all(feature = "desktop-ui-tests", target_os = "macos")))]
    pub fn id(self) -> std::borrow::Cow<'static, str> {
        let (namespace, name) = self.identity();
        if namespace.is_empty() {
            name.into()
        } else {
            format!("{namespace}.{name}").into()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub action: Command,
    pub label: &'static str,
    pub category: &'static str,
    pub aliases: &'static str,
    pub unavailable_reason: Option<&'static str>,
    pub shortcut: Option<String>,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Execute(Command),
    Dismiss,
}

#[derive(Clone, Debug)]
struct SearchText {
    label: String,
    category: String,
    aliases: String,
}

#[derive(Clone, Copy, Debug)]
struct Matched {
    entry: usize,
    rank: usize,
    relevance: Relevance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Relevance {
    ExactTitle,
    Words,
    Fuzzy,
}

#[derive(Clone, Debug, Default)]
struct Results {
    catalog: Vec<Entry>,
    text: Vec<SearchText>,
    query: Option<String>,
    matched: Vec<Matched>,
    #[cfg(test)]
    rebuilds: usize,
}

#[derive(Clone, Debug)]
pub(super) struct State {
    pub query: String,
    /// Index in the filtered results, rather than the unfiltered catalog.
    pub selected: usize,
    focus_search: bool,
    scroll_selection: bool,
    composing: bool,
    results: Results,
    #[cfg(test)]
    scroll_offset: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            query: String::new(),
            selected: 0,
            focus_search: true,
            scroll_selection: true,
            composing: false,
            results: Results::default(),
            #[cfg(test)]
            scroll_offset: 0.0,
        }
    }
}

impl State {
    pub fn open(&mut self) {
        self.query.clear();
        self.selected = 0;
        self.focus_search = true;
        self.scroll_selection = true;
        self.composing = false;
    }

    pub fn result_count(&self) -> usize {
        self.results.matched.len()
    }

    #[cfg(any(test, all(feature = "desktop-ui-tests", target_os = "macos")))]
    pub fn result_actions(&self) -> impl Iterator<Item = Command> + '_ {
        self.results
            .matched
            .iter()
            .map(|matched| self.results.catalog[matched.entry].action)
    }

    #[cfg(any(test, all(feature = "desktop-ui-tests", target_os = "macos")))]
    pub fn enabled_actions(&self) -> impl Iterator<Item = Command> + '_ {
        self.results.matched.iter().filter_map(|matched| {
            let entry = &self.results.catalog[matched.entry];
            entry.enabled.then_some(entry.action)
        })
    }

    pub fn selected_action(&self) -> Option<Command> {
        self.results
            .matched
            .get(self.selected)
            .map(|matched| self.results.catalog[matched.entry].action)
    }

    fn refresh(&mut self, entries: &[Entry]) {
        let catalog_changed = self.results.catalog != entries;
        let query_changed = self.results.query.as_ref() != Some(&self.query);
        if !catalog_changed && !query_changed {
            self.selected = self.selected.min(self.result_count().saturating_sub(1));
            if self
                .results
                .matched
                .get(self.selected)
                .is_some_and(|matched| !self.selectable(matched))
            {
                self.selected = self.first_selectable().unwrap_or(0);
            }
            return;
        }
        let selected_action = self.selected_action();
        if catalog_changed {
            self.results.catalog.clear();
            self.results.catalog.extend_from_slice(entries);
            self.results.text = entries
                .iter()
                .map(|entry| {
                    let mut category = normalize(entry.category);
                    if matches!(entry.action, Command::View(ViewCommand::Setting(_))) {
                        category.insert_str(0, "settings ");
                    }
                    let mut aliases = normalize(entry.aliases);
                    if let Command::TexAutofix(rule) = entry.action {
                        aliases.push(' ');
                        aliases.push_str(&normalize(rule.id()));
                    }
                    SearchText {
                        label: normalize(entry.label),
                        category,
                        aliases,
                    }
                })
                .collect();
        }
        let normalized = normalize(&self.query);
        let terms: Vec<_> = normalized.split_whitespace().collect();
        let browsing = self.query.trim().is_empty();
        self.results.matched.clear();
        for (entry, text) in self.results.text.iter().enumerate() {
            let command = self.results.catalog[entry].action;
            if browsing {
                if !matches!(command, Command::View(ViewCommand::Setting(_))) {
                    self.results.matched.push(Matched {
                        entry,
                        rank: browse_rank(command),
                        relevance: Relevance::Words,
                    });
                }
            } else if !terms.is_empty()
                && let Some((relevance, rank)) = search_rank(command, text, &normalized, &terms)
            {
                self.results.matched.push(Matched {
                    entry,
                    rank,
                    relevance,
                });
            }
        }
        self.results.matched.sort_by_key(|matched| {
            let entry = &self.results.catalog[matched.entry];
            (
                matched.relevance,
                !entry.enabled,
                matched.relevance == Relevance::ExactTitle
                    && matches!(entry.action, Command::View(ViewCommand::Setting(_))),
                matched.rank,
                matched.entry,
            )
        });
        self.results.query = Some(self.query.clone());
        let old_selected = self.selected;
        self.selected = if query_changed {
            self.first_selectable().unwrap_or(0)
        } else {
            selected_action
                .and_then(|action| {
                    self.results.matched.iter().position(|matched| {
                        let entry = &self.results.catalog[matched.entry];
                        entry.action == action && self.selectable(matched)
                    })
                })
                .or_else(|| self.first_selectable())
                .unwrap_or(0)
        };
        self.scroll_selection |= query_changed || old_selected != self.selected;
        #[cfg(test)]
        {
            self.results.rebuilds += 1;
        }
    }

    fn selectable(&self, matched: &Matched) -> bool {
        self.results.catalog[matched.entry].enabled || matched.relevance == Relevance::ExactTitle
    }

    fn first_selectable(&self) -> Option<usize> {
        self.results
            .matched
            .iter()
            .position(|matched| self.selectable(matched))
    }

    fn move_selection(&mut self, down: bool) {
        let count = self.result_count();
        let mut next = self.selected.min(count.saturating_sub(1));
        for _ in 0..count {
            next = step_selection(next, count, down);
            if self.selectable(&self.results.matched[next]) {
                self.selected = next;
                return;
            }
        }
        // Keep disabled commands visible when every result is unavailable.
        // Enter still checks enabled rather than executing another command.
        self.selected = 0;
    }

    fn composition_protects_keys(&mut self, events: &[egui::Event]) -> bool {
        let mut protected = self.composing;
        for event in events {
            match event {
                egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                    self.composing = !text.is_empty();
                    protected |= self.composing;
                }
                egui::Event::Ime(egui::ImeEvent::Commit(_)) => {
                    self.composing = false;
                    protected = true;
                }
                _ => {}
            }
        }
        protected
    }

    pub fn show(&mut self, ui: &mut egui::Ui, entries: &[Entry]) -> Option<Action> {
        let protected = ui.input(|input| self.composition_protects_keys(&input.events));
        let enabled = ui.is_enabled();
        let (dismiss, up, down, enter) = ui.input_mut(|input| {
            if !input.focused || !enabled || protected {
                return (false, false, false, false);
            }
            (
                input.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                input.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        });
        ui.spacing_mut().item_spacing.y = 2.0;
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .id_salt("command-palette-search")
                .return_key(None)
                .hint_text("Search commands and settings")
                .char_limit(256)
                .desired_width(ui.available_width()),
        );
        search.widget_info(|| {
            let mut info = egui::WidgetInfo::labeled(
                egui::WidgetType::TextEdit,
                ui.is_enabled(),
                "Search commands",
            );
            info.current_text_value = Some(self.query.clone());
            info
        });
        if std::mem::take(&mut self.focus_search) {
            search.request_focus();
        }
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("palette.search", &search);
        self.refresh(entries);
        if up != down {
            self.move_selection(down);
            self.scroll_selection = true;
        }
        if let Some(reason) = self
            .results
            .matched
            .get(self.selected)
            .and_then(|matched| self.results.catalog[matched.entry].unavailable_reason)
        {
            ui.weak(reason);
        }
        let mut action = if dismiss {
            Some(Action::Dismiss)
        } else if enter {
            self.results.matched.get(self.selected).and_then(|matched| {
                let entry = &self.results.catalog[matched.entry];
                entry.enabled.then_some(Action::Execute(entry.action))
            })
        } else {
            None
        };
        ui.separator();
        let row_height = ROW_HEIGHT.max(ui.spacing().interact_size.y);
        let height = result_window_height(
            row_height,
            ui.spacing().item_spacing.y,
            ui.available_height(),
        );
        if height <= 0.0 {
            return action;
        }
        if self.results.matched.is_empty() {
            let (rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), height),
                egui::Sense::hover(),
            );
            ui.put(
                rect,
                egui::Label::new("No matching commands").selectable(false),
            );
            self.scroll_selection = false;
            return action;
        }
        let selected = self.selected;
        let scroll_selection = std::mem::take(&mut self.scroll_selection);
        let output = egui::ScrollArea::vertical()
            .id_salt("command-palette-results")
            .max_height(height)
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .show_rows(ui, row_height, self.result_count(), |ui, visible| {
                if scroll_selection {
                    let top = ui.max_rect().top()
                        + (selected as f32 - visible.start as f32)
                            * (row_height + ui.spacing().item_spacing.y);
                    ui.scroll_to_rect(
                        Rect::from_min_size(
                            Pos2::new(ui.max_rect().left(), top),
                            Vec2::new(ui.available_width(), row_height),
                        ),
                        None,
                    );
                }
                for result in visible {
                    let entry = &self.results.catalog[self.results.matched[result].entry];
                    let response = ui
                        .push_id(entry.action.identity(), |ui| {
                            ui.add_enabled_ui(entry.enabled, |ui| {
                                command_row(ui, entry, result == selected, row_height)
                            })
                            .inner
                        })
                        .inner;
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    if ui.is_rect_visible(response.rect) {
                        crate::desktop_test::observe(
                            &format!("palette.command.{}", entry.action.id()),
                            &response,
                        );
                    }
                    if response.clicked() && entry.enabled {
                        self.selected = result;
                        action = Some(Action::Execute(entry.action));
                    }
                }
            });
        #[cfg(test)]
        {
            self.scroll_offset = output.state.offset.y;
        }
        #[cfg(not(test))]
        let _ = output;
        action
    }
}

fn result_window_height(row_height: f32, spacing: f32, available: f32) -> f32 {
    let rows = row_height * VISIBLE_ROWS as f32;
    let gaps = spacing * (VISIBLE_ROWS - 1) as f32;
    available.max(0.0).min(rows + gaps)
}

fn step_selection(selected: usize, count: usize, down: bool) -> usize {
    if count == 0 {
        return 0;
    }
    let selected = selected.min(count - 1);
    if down {
        if selected + 1 == count {
            0
        } else {
            selected + 1
        }
    } else if selected == 0 {
        count - 1
    } else {
        selected - 1
    }
}

fn browse_rank(command: Command) -> usize {
    use Command::{Shortcut, View, Workspace};
    const STARTERS: &[Command] = &[
        Shortcut(ShortcutAction::Settings),
        Shortcut(ShortcutAction::Help),
        Shortcut(ShortcutAction::Compile),
        Shortcut(ShortcutAction::Explorer),
        View(ViewCommand::PreviewControls),
        Shortcut(ShortcutAction::Overleaf),
        Workspace(palette_workspace::Command::SetUpGit),
        Shortcut(ShortcutAction::TexQuickFix),
        Shortcut(ShortcutAction::UndoHistory),
        Shortcut(ShortcutAction::KeyboardShortcuts),
    ];
    STARTERS
        .iter()
        .position(|entry| *entry == command)
        .unwrap_or(STARTERS.len())
}

fn normalize(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut gap = false;
    for character in text.chars() {
        if character.is_alphanumeric() {
            if gap {
                result.push(' ');
                gap = false;
            }
            result.extend(character.to_lowercase());
        } else if character == '*' && !gap && !result.is_empty() {
            result.push(character);
        } else {
            gap = !result.is_empty();
        }
    }
    result
}

fn search_rank(
    command: Command,
    text: &SearchText,
    query: &str,
    terms: &[&str],
) -> Option<(Relevance, usize)> {
    if text.label == query {
        return Some((Relevance::ExactTitle, 0));
    }
    if text.label.strip_prefix("toggle ") == Some(query)
        || matches!(command, Command::Shortcut(action) if action.id().rsplit('.').next() == Some(query))
    {
        return Some((Relevance::ExactTitle, 1));
    }
    let mut relevance = Relevance::Words;
    let mut total = 0;
    for term in terms {
        let (fuzzy, rank) = [
            term_rank(&text.label, term),
            term_rank(&text.category, term).map(|(fuzzy, rank)| (fuzzy, rank + 80)),
            term_rank(&text.aliases, term).map(|(fuzzy, rank)| (fuzzy, rank + 60)),
        ]
        .into_iter()
        .flatten()
        .min()?;
        if fuzzy {
            relevance = Relevance::Fuzzy;
        }
        total += rank;
    }
    Some((relevance, total))
}

fn term_rank(text: &str, term: &str) -> Option<(bool, usize)> {
    if text == term {
        return Some((false, 0));
    }
    if let Some(rank) = text
        .split(' ')
        .enumerate()
        .filter_map(|(index, word)| {
            let remainder = word.strip_prefix(term)?;
            let prefix_penalty = if remainder.is_empty() {
                0
            } else {
                remainder.len() + 10
            };
            Some(prefix_penalty + index.min(10) * 2)
        })
        .min()
    {
        return Some((false, rank));
    }
    if let Some(at) = text.find(term) {
        return Some((false, 80 + at));
    }
    let mut wanted = term.chars();
    let mut next = wanted.next()?;
    let mut first = None;
    let mut matched = 0;
    for (at, character) in text.chars().enumerate() {
        if character != next {
            continue;
        }
        first.get_or_insert(at);
        matched += 1;
        if let Some(character) = wanted.next() {
            next = character;
        } else {
            return Some((
                true,
                200 + first.unwrap() * 2 + (at + 1 - first.unwrap() - matched) * 3,
            ));
        }
    }
    None
}

struct RowColumns {
    label: Rect,
    shortcut: Rect,
}

fn row_columns(rect: Rect, shortcut_width: f32) -> RowColumns {
    let padding = 6.0_f32.min(rect.width().max(0.0) / 2.0);
    let content = rect.shrink2(Vec2::new(padding, 0.0));
    let width = shortcut_width.max(0.0).min(content.width().max(0.0) * 0.45);
    let gap = if width > 0.0 {
        8.0_f32.min((content.width() - width).max(0.0))
    } else {
        0.0
    };
    let shortcut = Rect::from_min_max(
        Pos2::new(content.right() - width, content.top()),
        content.max,
    );
    let label = Rect::from_min_max(
        content.min,
        Pos2::new(
            (shortcut.left() - gap).max(content.left()),
            content.bottom(),
        ),
    );
    RowColumns { label, shortcut }
}

fn command_row(ui: &mut egui::Ui, entry: &Entry, selected: bool, height: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::click(),
    );
    if selected || response.hovered() || response.has_focus() {
        let visuals = ui.style().interact_selectable(&response, selected);
        ui.painter().rect_filled(rect, 2.0, visuals.bg_fill);
    }
    let color = if entry.enabled {
        ui.visuals().text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    let font = egui::TextStyle::Body.resolve(ui.style());
    let descriptor = entry.shortcut.as_deref().or_else(|| {
        matches!(entry.action, Command::View(ViewCommand::Setting(_))).then_some("Settings")
    });
    let shortcut = descriptor.map(|text| {
        ui.painter().layout_no_wrap(
            text.to_owned(),
            egui::TextStyle::Small.resolve(ui.style()),
            color,
        )
    });
    let columns = row_columns(
        rect,
        shortcut.as_ref().map_or(0.0, |galley| galley.size().x),
    );
    if columns.label.width() > 0.0 {
        let mut job = egui::text::LayoutJob::simple_singleline(entry.label.to_owned(), font, color);
        job.wrap.max_width = columns.label.width();
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        job.wrap.overflow_character = Some('…');
        let galley = ui.painter().layout_job(job);
        let position = Pos2::new(
            columns.label.left(),
            columns.label.center().y - galley.size().y / 2.0,
        );
        ui.painter()
            .with_clip_rect(columns.label.intersect(ui.clip_rect()))
            .galley(position, galley, color);
    }
    if let Some(galley) = shortcut {
        let position = Pos2::new(
            columns.shortcut.right() - galley.size().x,
            columns.shortcut.center().y - galley.size().y / 2.0,
        );
        ui.painter()
            .with_clip_rect(columns.shortcut.intersect(ui.clip_rect()))
            .galley(position, galley, color);
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Button,
            ui.is_enabled(),
            selected,
            entry.label,
        )
    });
    if let Some(reason) = entry.unavailable_reason {
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_description(reason));
        response.on_disabled_hover_text(reason)
    } else {
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{
        Harness,
        kittest::{NodeT as _, Queryable as _},
    };

    fn entries() -> Vec<Entry> {
        vec![
            Entry {
                action: Command::Shortcut(ShortcutAction::Save),
                label: "Save",
                category: "File",
                aliases: "",
                unavailable_reason: None,
                shortcut: Some("⌘S".into()),
                enabled: true,
            },
            Entry {
                action: Command::Shortcut(ShortcutAction::SaveAs),
                label: "Save As",
                category: "File",
                aliases: "",
                unavailable_reason: None,
                shortcut: Some("⇧⌘S".into()),
                enabled: true,
            },
            Entry {
                action: Command::Shortcut(ShortcutAction::PreviewZoomIn),
                label: "Zoom Preview In",
                category: "Preview",
                aliases: "",
                unavailable_reason: None,
                shortcut: None,
                enabled: true,
            },
            Entry {
                action: Command::Shortcut(ShortcutAction::CloseTab),
                label: "Close Tab",
                category: "File",
                aliases: "",
                unavailable_reason: None,
                shortcut: Some("⌘W".into()),
                enabled: false,
            },
        ]
    }

    fn harness(entries: Vec<Entry>, size: Vec2) -> Harness<'static, (State, Vec<Action>)> {
        Harness::builder().with_size(size).build_ui_state(
            move |ui, state: &mut (State, Vec<Action>)| {
                if let Some(action) = state.0.show(ui, &entries) {
                    state.1.push(action);
                }
            },
            (State::default(), Vec::new()),
        )
    }

    #[test]
    fn result_window_fits_eight_whole_rows_including_the_gaps() {
        for (row_height, spacing) in [(22.0, 2.0), (28.0, 4.0)] {
            let height = result_window_height(row_height, spacing, 1000.0);
            let last_row_bottom = 7.0 * (row_height + spacing) + row_height;
            assert_eq!(height, last_row_bottom);
            assert_eq!(result_window_height(row_height, spacing, 75.0), 75.0);
            assert_eq!(result_window_height(row_height, spacing, -5.0), 0.0);
        }
    }

    #[test]
    fn search_requires_every_term_and_prefers_exact_then_prefix_matches() {
        let entries = entries();
        let mut state = State {
            query: "FILE saVE".into(),
            ..Default::default()
        };
        state.refresh(&entries);
        assert_eq!(state.result_count(), 2);
        assert_eq!(
            state.selected_action(),
            Some(Command::Shortcut(ShortcutAction::Save))
        );
        assert_eq!(
            state.results.catalog[state.results.matched[1].entry].action,
            Command::Shortcut(ShortcutAction::SaveAs)
        );
        state.query = "prvw zm".into();
        state.refresh(&entries);
        assert_eq!(state.result_count(), 1);
        assert_eq!(
            state.selected_action(),
            Some(Command::Shortcut(ShortcutAction::PreviewZoomIn))
        );
        state.query = "file nonexistent".into();
        state.refresh(&entries);
        assert_eq!(state.result_count(), 0);
        assert_eq!(state.selected_action(), None);
        assert_eq!(term_rank("überblick", "über"), Some((false, 15)));
    }

    #[test]
    fn cache_only_rebuilds_for_query_or_catalog_changes_and_preserves_selection() {
        let mut entries = entries();
        let mut state = State::default();
        state.refresh(&entries);
        state.selected = 1;
        for _ in 0..1000 {
            state.refresh(&entries);
        }
        assert_eq!(state.results.rebuilds, 1);
        assert_eq!(state.result_actions().count(), entries.len());
        assert_eq!(state.enabled_actions().count(), 3);
        assert_eq!(
            state.results.rebuilds, 1,
            "inspection iterators must not rescore"
        );
        entries[0].enabled = false;
        state.refresh(&entries);
        assert_eq!(
            state.selected_action(),
            Some(Command::Shortcut(ShortcutAction::SaveAs))
        );
        assert_eq!(state.results.rebuilds, 2);
        state.query = "save".into();
        state.refresh(&entries);
        assert_eq!(
            state.selected_action(),
            Some(Command::Shortcut(ShortcutAction::Save))
        );
        assert_eq!(state.results.rebuilds, 3);
        state.open();
        assert!(state.query.is_empty());
        assert!(state.focus_search && state.scroll_selection);
    }

    #[test]
    fn empty_and_disabled_results_never_fall_through_to_another_command() {
        let mut entries = entries();
        entries[0].enabled = false;
        entries[0].unavailable_reason = Some("Open a document first.");
        let mut harness = harness(entries, Vec2::new(420.0, 260.0));
        harness.run_steps(3);
        harness.state_mut().0.query = "Save".into();
        harness.run();
        assert!(harness.get_by_label("Save").accesskit_node().is_disabled());
        assert!(
            !harness
                .get_by_label("Save As")
                .accesskit_node()
                .is_disabled()
        );
        harness.get_by_label("Open a document first.");
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert!(harness.state().1.is_empty());
        for query in ["no matching command", r"\?"] {
            harness.state_mut().0.query = query.into();
            harness.run();
            harness.get_by_label("No matching commands");
            harness.key_press(egui::Key::Enter);
            harness.run();
            assert!(harness.state().1.is_empty());
        }
        assert_eq!(step_selection(usize::MAX, 0, false), 0);
    }

    #[test]
    fn typing_autofocus_keyboard_selection_execution_and_escape_are_local() {
        let mut harness = harness(entries(), Vec2::new(420.0, 260.0));
        harness.run_steps(3);
        harness
            .input_mut()
            .events
            .push(egui::Event::Text("save".into()));
        harness.run();
        assert_eq!(harness.state().0.query, "save");
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        assert_eq!(
            harness.state().0.selected_action(),
            Some(Command::Shortcut(ShortcutAction::SaveAs))
        );
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(
            harness.state().1,
            [Action::Execute(Command::Shortcut(ShortcutAction::SaveAs))]
        );
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert_eq!(harness.state().1.last(), Some(&Action::Dismiss));
    }

    #[test]
    fn browse_prioritizes_available_rows_and_exact_search_keeps_the_disabled_command() {
        let mut entries = entries();
        entries[0].enabled = false;
        entries[2].enabled = false;
        entries[3].enabled = true;
        let mut state = State::default();
        state.refresh(&entries);
        assert_eq!(state.result_count(), 4);
        assert_eq!(
            state.result_actions().next(),
            Some(Command::Shortcut(ShortcutAction::SaveAs))
        );
        for (down, expected) in [
            (true, ShortcutAction::CloseTab),
            (true, ShortcutAction::SaveAs),
            (false, ShortcutAction::CloseTab),
        ] {
            state.move_selection(down);
            assert_eq!(state.selected_action(), Some(Command::Shortcut(expected)));
        }
        state.query = "save".into();
        state.refresh(&entries);
        assert_eq!(
            state.selected_action(),
            Some(Command::Shortcut(ShortcutAction::Save)),
            "the exact but unavailable Save remains selected above Save As"
        );
        state.move_selection(true);
        assert_eq!(state.selected, 1);
        for entry in &mut entries {
            entry.enabled = false;
        }
        state.refresh(&entries);
        assert_eq!(state.selected, 0);
        for down in [false, true] {
            state.move_selection(down);
            assert_eq!(state.selected, 0);
        }
        let mut harness = harness(entries, Vec2::new(420.0, 260.0));
        harness.run_steps(3);
        harness.key_press(egui::Key::ArrowDown);
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert!(harness.state().1.is_empty());
    }

    #[test]
    fn clicking_an_enabled_row_executes_that_command_once() {
        let mut harness = harness(entries(), Vec2::new(420.0, 260.0));
        harness.run_steps(3);
        harness.get_by_label("Save As").click();
        harness.run();
        assert_eq!(
            harness.state().1,
            [Action::Execute(Command::Shortcut(ShortcutAction::SaveAs))]
        );
    }

    #[test]
    fn ime_preedit_and_commit_protect_candidate_keys_until_the_next_frame() {
        let mut state = State::default();
        assert!(
            state.composition_protects_keys(&[egui::Event::Ime(egui::ImeEvent::Preedit {
                text: "ほぞん".into(),
                active_range_chars: None,
            })])
        );
        assert!(state.composition_protects_keys(&[]));
        assert!(
            state.composition_protects_keys(&[egui::Event::Ime(egui::ImeEvent::Commit(
                "保存".into()
            ))])
        );
        assert!(!state.composition_protects_keys(&[]));
    }

    #[test]
    fn row_columns_stay_inside_narrow_bounds_without_overlapping() {
        for width in [1.0, 12.0, 60.0, 170.0, 420.0] {
            let rect = Rect::from_min_size(Pos2::new(17.0, 29.0), Vec2::new(width, ROW_HEIGHT));
            for shortcut in [0.0, 30.0, 200.0] {
                let columns = row_columns(rect, shortcut);
                assert!(rect.contains_rect(columns.label));
                assert!(rect.contains_rect(columns.shortcut));
                assert!(columns.label.width() >= 0.0 && columns.shortcut.width() >= 0.0);
                assert!(columns.label.right() <= columns.shortcut.left());
            }
        }
    }

    #[test]
    fn narrow_long_rows_remain_fixed_height_when_hovered() {
        let mut entries = entries();
        entries[0].label = "Save a very long document under a different filename";
        entries[0].shortcut = Some("Control Shift Command Option S".into());
        let mut harness = harness(entries, Vec2::new(170.0, 240.0));
        harness.run_steps(3);
        let label = "Save a very long document under a different filename";
        let before = harness.get_by_label(label).rect();
        assert!(before.width() <= 170.0);
        assert_eq!(before.height(), ROW_HEIGHT);
        harness.get_by_label(label).hover();
        harness.run_steps(8);
        assert_eq!(harness.get_by_label(label).rect(), before);
        assert_eq!(harness.state().0.selected, 0);
    }

    #[test]
    fn wheel_scroll_persists_on_hover_and_keyboard_wrap_reveals_the_selection() {
        let entries: Vec<_> = ShortcutAction::ALL
            .into_iter()
            .map(|action| Entry {
                action: Command::Shortcut(action),
                label: action.id(),
                category: "Commands",
                aliases: "",
                unavailable_reason: None,
                shortcut: None,
                enabled: true,
            })
            .collect();
        let first = entries[0].label;
        let last = entries.last().unwrap().label;
        let mut harness = harness(entries, Vec2::new(420.0, 260.0));
        harness.run_steps(3);
        harness.get_by_label(first).hover();
        harness.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            phase: egui::TouchPhase::Move,
            delta: Vec2::new(0.0, -160.0),
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(24);
        let offset = harness.state().0.scroll_offset;
        assert!(offset > 40.0);
        harness.hover_at(Pos2::new(200.0, 190.0));
        harness.run_steps(24);
        assert!((harness.state().0.scroll_offset - offset).abs() < 0.1);
        assert_eq!(harness.state().0.selected, 0);
        harness.key_press(egui::Key::ArrowUp);
        harness.run_steps(24);
        assert_eq!(harness.state().0.selected, ShortcutAction::ALL.len() - 1);
        harness.get_by_label(last);
        harness.key_press(egui::Key::ArrowDown);
        harness.run_steps(24);
        assert_eq!(harness.state().0.selected, 0);
        harness.get_by_label(first);
        assert!(harness.state().0.scroll_offset < 0.1);
    }
}
