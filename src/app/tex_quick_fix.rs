//! Dispatch a single TeX autofix from an owned keyboard popup.
use super::{tex_refactor::Operation, *};
use crate::delimiters::sizing::{Pair, Size};
use crate::{math_conversion, shortcuts::QuickFixSlot, tex::autofix::Rule};
use egui::Key;
use std::sync::atomic::{AtomicBool, Ordering};

const OVERLAY: &str = "tiptoptyp-popup-overlay";
pub(super) const SIZE: Vec2 = egui::vec2(520.0, 420.0);
const ACTION_HEIGHT: f32 = 46.0;
const KEYCAP_HEIGHT: f32 = 24.0;
const MIN_COLUMN_WIDTH: f32 = 184.0;

const REFACTOR_SLOTS: [Operation; 12] = [
    Operation::Inline,
    Operation::InlineAll,
    Operation::Extract,
    Operation::ToggleArrow,
    Operation::AddLabel,
    Operation::ConvertReference,
    Operation::UnusedLabels,
    Operation::UnnumberUnused,
    Operation::AddLabels,
    Operation::RenameLabel,
    Operation::RenameCitation,
    Operation::SizeBrackets,
];

#[derive(Clone, Copy, Debug)]
pub(super) struct Panel {
    tab: u64,
    document: DocumentKey,
    generation: u64,
    focus: Option<egui::Id>,
}

#[derive(Clone, Debug)]
pub(super) enum Action {
    Autofix(Rule),
    Refactor(tex_refactor::Target, Operation),
    Math(math_conversion::Target, &'static str),
    Resize(Pair, Size),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Autofix(Rule),
    Refactor(Operation),
    OpenMath,
    Math(&'static str),
    Resize(Size),
    Back,
    Dismiss,
}

pub(super) enum Outcome {
    Stay,
    PageChanged,
    Apply(Action),
    Dismiss,
}

struct ActionRow {
    label: &'static str,
    shortcut: ShortcutAction,
    choice: Choice,
}

impl ActionRow {
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    fn observe(&self, response: &egui::Response) {
        let target = match self.choice {
            Choice::OpenMath => "tex_quick_fix.convert_math".to_owned(),
            Choice::Refactor(operation) => format!("tex_quick_fix.{}", operation.target()),
            Choice::Autofix(rule) => format!("tex_quick_fix.{}", rule.id()),
            Choice::Math(_) | Choice::Resize(_) => {
                let ShortcutAction::QuickFixMathOption(slot) = self.shortcut else {
                    unreachable!("math choices have math shortcuts");
                };
                let index = QuickFixSlot::MATH
                    .iter()
                    .position(|candidate| *candidate == slot)
                    .expect("the math slot belongs to the shortcut registry");
                let page = if matches!(self.choice, Choice::Resize(_)) {
                    "brackets"
                } else {
                    "math"
                };
                format!("tex_quick_fix.{page}.{}", index + 1)
            }
            Choice::Back | Choice::Dismiss => return,
        };
        crate::desktop_test::observe(&target, response);
    }
}

pub(super) struct Model {
    refactors: Option<(tex_refactor::Target, Vec<Operation>)>,
    availability: Availability,
    page: Page,
}

enum Page {
    Actions(Option<MathChoices>),
    Math(MathChoices),
    Brackets(Pair, Option<MathChoices>),
}

struct MathChoices {
    target: math_conversion::Target,
    choices: Vec<&'static str>,
}

impl MathChoices {
    fn capture(app: &EditorApp, context: &egui::Context) -> Option<Self> {
        let caret = egui::text_edit::TextEditState::load(context, source_editor_id(context))?
            .cursor
            .char_range()?
            .primary
            .index
            .0;
        let document = app.document();
        let target = math_conversion::Target::at(document.source(), caret, document.kind())?
            .bind_document(document.key());
        let choices: Vec<_> = target
            .choices()
            .iter()
            .copied()
            .filter(|choice| {
                target
                    .replacement(choice)
                    .is_some_and(|text| text != target.original)
            })
            .collect();
        (!choices.is_empty()).then_some(Self { target, choices })
    }
}

enum Availability {
    Checking(Scan),
    Ready(Findings),
}

struct Scan {
    cancel: Arc<AtomicBool>,
    job: LatestJob<Findings>,
}

#[derive(Default)]
struct Findings {
    rules: std::collections::BTreeSet<Rule>,
    warning: Option<String>,
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Model {
    fn new(app: &EditorApp, context: &egui::Context, tab: u64) -> Self {
        let refactors = app.tex_refactor_target_at_cursor(context).map(|target| {
            let operations = app.tex_refactor_actions(&target);
            (target, operations)
        });
        let page = Page::Actions(MathChoices::capture(app, context));
        let tool = app
            .tex_tools
            .badness
            .is_available()
            .then(|| app.tex_tools.badness.clone());
        let mut settings = app.settings.autofix.clone();
        settings
            .enabled
            .retain(|rule| !rule.requires_badness() || tool.is_some());
        if settings.enabled.is_empty() || app.is_bibliography() {
            return Self {
                refactors,
                availability: Availability::Ready(Findings::default()),
                page,
            };
        }
        let markers = app.settings.comment_controls.clone();
        let source = app.document().snapshot().shared_source();
        let root = app
            .tab_workspace(tab)
            .unwrap_or(&app.workspace_root)
            .to_owned();
        let cancel = Arc::<AtomicBool>::default();
        let cancelled = cancel.clone();
        let mut job = LatestJob::default();
        let availability = match job.start_and_repaint("TeX Quick Fix", context, move || {
            let plan = crate::tex::autofix::compute(
                &source,
                &settings,
                &markers,
                &root,
                tool.as_ref(),
                &cancelled,
            )?;
            Ok(Findings {
                rules: plan.edits.iter().map(|edit| edit.rule).collect(),
                warning: plan.warning,
            })
        }) {
            Ok(()) => Availability::Checking(Scan { cancel, job }),
            Err(warning) => Availability::Ready(Findings {
                warning: Some(warning),
                ..Findings::default()
            }),
        };
        Self {
            refactors,
            availability,
            page,
        }
    }

    pub(super) fn poll(&mut self) -> bool {
        let Availability::Checking(scan) = &mut self.availability else {
            return false;
        };
        self.availability = match scan.job.poll() {
            LatestJobPoll::Ready(findings) => Availability::Ready(findings),
            LatestJobPoll::Failed(warning) => Availability::Ready(Findings {
                warning: Some(warning),
                ..Findings::default()
            }),
            LatestJobPoll::Idle | LatestJobPoll::Pending => return false,
        };
        true
    }

    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn checking(&self) -> bool {
        matches!(self.availability, Availability::Checking(_))
    }

    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn visible_rules(&self) -> Vec<&'static str> {
        self.action_rows()
            .into_iter()
            .filter_map(|row| match row.choice {
                Choice::Autofix(rule) => Some(rule.id()),
                _ => None,
            })
            .collect()
    }

    fn applicable(&self, rule: Rule) -> bool {
        matches!(&self.availability, Availability::Ready(findings) if findings.rules.contains(&rule))
    }

    fn admit(&self, choice: Choice) -> Option<Action> {
        match (&self.page, choice) {
            (Page::Actions(_), Choice::Autofix(rule)) if self.applicable(rule) => {
                Some(Action::Autofix(rule))
            }
            (Page::Actions(_), Choice::Refactor(operation)) => {
                let (target, operations) = self.refactors.as_ref()?;
                operations
                    .contains(&operation)
                    .then(|| Action::Refactor(target.clone(), operation))
            }
            (Page::Brackets(pair, _), Choice::Resize(size))
                if Size::ALL.contains(&size) && pair.changes(size) =>
            {
                Some(Action::Resize(pair.clone(), size))
            }
            (Page::Math(math), Choice::Math(choice)) => math
                .choices
                .contains(&choice)
                .then(|| Action::Math(math.target.clone(), choice)),
            _ => None,
        }
    }

    pub(super) fn choose(&mut self, choice: Choice) -> Outcome {
        if choice == Choice::Dismiss {
            return Outcome::Dismiss;
        }
        let page = std::mem::replace(&mut self.page, Page::Actions(None));
        self.page = match (page, choice) {
            (Page::Actions(math), Choice::Refactor(Operation::SizeBrackets)) => {
                let pair = self
                    .refactors
                    .as_ref()
                    .filter(|(_, ops)| ops.contains(&Operation::SizeBrackets))
                    .and_then(|(target, _)| target.bracket_pair());
                let Some(pair) = pair else {
                    self.page = Page::Actions(math);
                    return Outcome::Stay;
                };
                Page::Brackets(pair, math)
            }
            (Page::Brackets(_, math), Choice::Back) if self.refactors.is_some() => {
                Page::Actions(math)
            }
            (Page::Actions(Some(math)), Choice::OpenMath) => Page::Math(math),
            (Page::Math(math), Choice::Back) => Page::Actions(Some(math)),
            (page, _) => {
                self.page = page;
                return self.admit(choice).map_or(Outcome::Stay, Outcome::Apply);
            }
        };
        Outcome::PageChanged
    }

    fn action_rows(&self) -> Vec<ActionRow> {
        let mut rows = Vec::new();
        match &self.page {
            Page::Actions(math) => {
                if math.is_some() {
                    rows.push(ActionRow {
                        label: "Convert math…",
                        shortcut: ShortcutAction::QuickFixMath,
                        choice: Choice::OpenMath,
                    });
                }
                if let Some((_, available)) = &self.refactors {
                    rows.extend(
                        QuickFixSlot::ALL
                            .into_iter()
                            .zip(REFACTOR_SLOTS)
                            .filter(|(_, operation)| available.contains(operation))
                            .map(|(slot, operation)| ActionRow {
                                label: operation.label(),
                                shortcut: ShortcutAction::QuickFixOption(slot),
                                choice: Choice::Refactor(operation),
                            }),
                    );
                }
                rows.extend(
                    Rule::ALL
                        .iter()
                        .copied()
                        .filter(|&rule| self.applicable(rule))
                        .map(|rule| ActionRow {
                            label: rule.label(),
                            shortcut: ShortcutAction::QuickFixRule(rule),
                            choice: Choice::Autofix(rule),
                        }),
                );
            }
            Page::Brackets(pair, _) => {
                if self.refactors.is_some() {
                    rows.push(ActionRow {
                        label: "Back",
                        shortcut: ShortcutAction::BackDialog,
                        choice: Choice::Back,
                    });
                }
                rows.extend(
                    QuickFixSlot::MATH
                        .into_iter()
                        .zip(Size::ALL)
                        .filter(|(_, size)| pair.changes(*size))
                        .map(|(slot, size)| ActionRow {
                            label: size.label(),
                            shortcut: ShortcutAction::QuickFixMathOption(slot),
                            choice: Choice::Resize(size),
                        }),
                );
            }
            Page::Math(math) => {
                rows.push(ActionRow {
                    label: "Back",
                    shortcut: ShortcutAction::BackDialog,
                    choice: Choice::Back,
                });
                rows.extend(QuickFixSlot::MATH.into_iter().zip(&math.choices).map(
                    |(slot, &label)| ActionRow {
                        label,
                        shortcut: ShortcutAction::QuickFixMathOption(slot),
                        choice: Choice::Math(label),
                    },
                ));
            }
        }
        rows
    }

    fn keyboard_choice(
        &self,
        events: &[egui::Event],
        shortcuts: &ShortcutBindings,
    ) -> Option<Choice> {
        let mut available = None;
        pressed_keys(events).find_map(|(key, modifiers)| {
            let matches = |action| shortcuts.matches_exact(action, key, modifiers);
            if matches(ShortcutAction::TexQuickFix) {
                return Some(Choice::Dismiss);
            }
            if matches(ShortcutAction::CancelDialog) {
                return Some(match &self.page {
                    Page::Actions(_) => Choice::Dismiss,
                    Page::Brackets(..) if self.refactors.is_none() => Choice::Dismiss,
                    Page::Math(_) | Page::Brackets(..) => Choice::Back,
                });
            }
            available
                .get_or_insert_with(|| self.action_rows())
                .iter()
                .find(|row| matches(row.shortcut))
                .map(|row| row.choice)
        })
    }
}

fn pressed_keys(events: &[egui::Event]) -> impl Iterator<Item = (Key, Modifiers)> + '_ {
    events.iter().filter_map(|event| match event {
        egui::Event::Key {
            key,
            modifiers,
            pressed: true,
            repeat: false,
            ..
        } => Some((*key, *modifiers)),
        _ => None,
    })
}

pub(super) fn show(
    ui: &mut egui::Ui,
    model: &Model,
    shortcuts: &ShortcutBindings,
) -> Option<Choice> {
    let (choice, accept) = ui.input_mut(|input| {
        let choice = model.keyboard_choice(&input.events, shortcuts);
        let accept = pressed_keys(&input.events).any(|(key, modifiers)| {
            shortcuts.matches_exact(ShortcutAction::AcceptDialog, key, modifiers)
        });
        // egui otherwise clicks a focused button on either Enter or Space,
        // silently restoring an old binding after Accept has been reassigned.
        input.events.retain(|event| {
            !matches!(
                event,
                egui::Event::Key {
                    key: Key::Enter | Key::Space,
                    ..
                }
            )
        });
        (choice, accept)
    });
    ui.spacing_mut().item_spacing.y = theme::SPACE.control;
    let rows = model.action_rows();
    match &model.page {
        Page::Actions(_) => {
            ui.heading("TeX Quick Fix");
            match &model.availability {
                Availability::Checking(_) => {
                    ui.label("Checking TeX autofixes…");
                }
                Availability::Ready(findings) => {
                    if rows.is_empty() && findings.warning.is_none() {
                        ui.label("No applicable TeX fixes");
                    }
                    if let Some(warning) = &findings.warning {
                        ui.weak(warning);
                    }
                }
            }
        }
        Page::Brackets(..) => {
            ui.heading("Convert brackets");
        }
        Page::Math(_) => {
            ui.heading("Convert math");
        }
    }
    choice.or(show_action_grid(ui, &rows, shortcuts, accept))
}

fn show_action_grid(
    ui: &mut egui::Ui,
    actions: &[ActionRow],
    shortcuts: &ShortcutBindings,
    accept: bool,
) -> Option<Choice> {
    let available = ui.available_width().max(1.0);
    let gap = ui.spacing().item_spacing.x;
    let columns = if available >= MIN_COLUMN_WIDTH * 2.0 + gap {
        2
    } else {
        1
    };
    let width = (available - gap * (columns - 1) as f32) / columns as f32;
    let mut choice = None;
    for row in actions.chunks(columns) {
        let cards = row
            .iter()
            .map(|item| {
                let shortcut = shortcuts.display(item.shortcut);
                let layout = layout_card(ui, item.label, shortcut.as_deref(), width);
                (shortcut, layout)
            })
            .collect::<Vec<_>>();
        let height = cards
            .iter()
            .fold(ACTION_HEIGHT, |height, (_, card)| height.max(card.height));
        ui.horizontal(|ui| {
            for (item, (shortcut, card)) in row.iter().zip(cards) {
                let response = action_card(
                    ui,
                    item,
                    shortcut.as_deref(),
                    card,
                    egui::vec2(width, height),
                );
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                if ui.is_rect_visible(response.rect) {
                    item.observe(&response);
                }
                if (response.clicked() || (accept && response.has_focus())) && choice.is_none() {
                    choice = Some(item.choice);
                }
                if let Choice::Autofix(rule) = item.choice {
                    response.on_hover_text(rule.description());
                }
            }
        });
    }
    choice
}

struct CardLayout {
    padding: f32,
    height: f32,
    caption: Arc<egui::Galley>,
    keycap: Option<(Arc<egui::Galley>, Vec2)>,
}

fn layout_card(ui: &egui::Ui, label: &str, shortcut: Option<&str>, width: f32) -> CardLayout {
    let padding = theme::SPACE.card.min(width * 0.25);
    let content_width = (width - 2.0 * padding).max(1.0);
    let text_color = ui.visuals().text_color();
    let key_font = egui::TextStyle::Button.resolve(ui.style());
    let (caption, keycap) = ui.fonts_mut(|fonts| {
        let keycap = shortcut.map(|shortcut| {
            let key = fonts.layout_no_wrap(shortcut.to_owned(), key_font.clone(), text_color);
            let desired_width = key.size().x + theme::SPACE.content * 2.0;
            let width = desired_width.max(KEYCAP_HEIGHT).min(content_width * 0.5);
            let key = if desired_width > width {
                fonts.layout(
                    shortcut.to_owned(),
                    key_font,
                    text_color,
                    (width - theme::SPACE.tight * 2.0).max(1.0),
                )
            } else {
                key
            };
            let height = KEYCAP_HEIGHT.max(key.size().y + theme::SPACE.control);
            (key, egui::vec2(width, height))
        });
        let key_space = keycap
            .as_ref()
            .map_or(0.0, |(_, size)| size.x + theme::SPACE.content);
        let mut caption = popup_layout::menu_caption_job(ui.style(), label, text_color);
        caption.wrap.max_width = (content_width - key_space).max(1.0);
        (fonts.layout_job(caption), keycap)
    });
    let content_height = keycap
        .as_ref()
        .map_or(caption.size().y, |(_, size)| caption.size().y.max(size.y));
    CardLayout {
        padding,
        height: content_height + 2.0 * theme::SPACE.control,
        caption,
        keycap,
    }
}

fn action_card(
    ui: &mut egui::Ui,
    item: &ActionRow,
    shortcut: Option<&str>,
    card: CardLayout,
    size: Vec2,
) -> egui::Response {
    let CardLayout {
        padding,
        caption,
        keycap,
        ..
    } = card;
    let label = item.label;
    let text_color = ui.visuals().text_color();
    let (rect, response) = ui
        .push_id(item.shortcut, |ui| {
            ui.allocate_exact_size(size, Sense::click())
        })
        .inner;
    response.widget_info(|| {
        let name = shortcut.map_or_else(|| label.to_owned(), |key| format!("{label} {key}"));
        egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), name)
    });
    let visuals = ui.style().interact(&response);
    let painter = ui.painter().with_clip_rect(rect);
    let fill = if response.hovered() || response.has_focus() {
        visuals.bg_fill
    } else {
        ui.visuals().faint_bg_color
    };
    painter.rect(
        rect,
        theme::RADIUS.row,
        fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let caption_pos = rect.left_center() + egui::vec2(padding, -caption.size().y / 2.0);
    painter.galley(caption_pos, caption, text_color);
    if let Some((key, size)) = keycap {
        let keycap = Rect::from_center_size(
            rect.right_center() - egui::vec2(padding + size.x / 2.0, 0.0),
            size,
        );
        painter.rect(
            keycap,
            theme::RADIUS.row,
            ui.visuals().extreme_bg_color,
            ui.visuals().widgets.inactive.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let position = keycap.center() - key.size() / 2.0;
        painter
            .with_clip_rect(keycap.shrink2(egui::vec2(theme::SPACE.tight.min(size.x * 0.25), 0.0)))
            .galley(position, key, text_color);
    }
    response
}

impl EditorApp {
    pub(super) fn tex_quick_fix_panel(&self) -> Option<Panel> {
        match self.app_popup.as_ref() {
            Some(AppPopup::TexQuickFix { panel, .. }) => Some(*panel),
            _ => None,
        }
    }

    pub(super) fn tex_quick_fix_available(&self) -> bool {
        (self.document().kind() == DocumentKind::Tex || self.is_bibliography())
            && !self.source_edit_blocked()
            && !self.document_flow_busy()
            && !self.process_close_pending()
            && !self.autofix.busy()
    }

    pub(super) fn tex_quick_fix_current(&self, panel: Panel) -> bool {
        self.app_popup_generation == panel.generation
            && self.tabs.active_id() == Some(panel.tab)
            && self.document().key() == panel.document
            && self.tex_quick_fix_available()
    }

    pub(super) fn open_tex_quick_fix(&mut self, context: &egui::Context) {
        self.open_fix_panel(context, None);
    }

    pub(super) fn open_bracket_sizes(&mut self, context: &egui::Context, pair: Pair) {
        self.open_fix_panel(context, Some(pair));
    }

    fn open_fix_panel(&mut self, context: &egui::Context, pair: Option<Pair>) {
        if !self.tex_quick_fix_available()
            || self.workspace_chooser_visible
            || self.typst_overrides_visible
        {
            return;
        }
        let Some(tab) = self.tabs.active_id() else {
            return;
        };
        let panel = Panel {
            tab,
            document: self.document().key(),
            generation: self.app_popup_generation.wrapping_add(1),
            focus: context.memory(|memory| memory.focused()),
        };
        let model = match pair {
            Some(pair) => Model {
                refactors: None,
                availability: Availability::Ready(Findings::default()),
                page: Page::Brackets(pair, None),
            },
            None => Model::new(self, context, tab),
        };
        let anchor = egui::pos2(
            (context.content_rect().width() - SIZE.x) * 0.5,
            METRICS.chrome.toolbar_height + 16.0,
        );
        self.editor_completion = None;
        self.clear_editor_hover();
        self.clear_asset_hover();
        self.open_app_popup(AppPopup::TexQuickFix {
            anchor,
            panel,
            model: Box::new(model),
        });
        ChildViewHost::request_focus_on_show(context, OVERLAY);
    }

    pub(super) fn close_tex_quick_fix(
        &mut self,
        panel: Panel,
        context: &egui::Context,
        restore_focus: bool,
    ) {
        self.close_app_popup();
        if restore_focus {
            if let Some(focus) = panel.focus {
                context.memory_mut(|memory| memory.request_focus(focus));
            }
            crate::window_host::return_focus(context);
        }
    }

    pub(super) fn run_tex_quick_fix(
        &mut self,
        panel: Panel,
        action: Action,
        context: &egui::Context,
    ) {
        if !self.tex_quick_fix_current(panel) {
            return;
        }
        match action {
            Action::Autofix(rule)
                if !rule.requires_badness() || self.tex_tools.badness.is_available() =>
            {
                self.begin_autofix_rule(rule, context)
            }
            Action::Autofix(_) => {}
            Action::Refactor(target, operation) => {
                self.begin_tex_refactor(target, operation, context)
            }
            Action::Resize(pair, size) => {
                let cursor = self.editor_snapshot(context).cursor;
                let mut caret = cursor.primary.index.0;
                self.document_mut().edit(cursor, |source| {
                    caret = pair.apply(source, caret, size);
                });
                self.pending_editor_selection = Some(EditorSelection::Focus(caret..caret));
                self.find_bar.search.clear();
                self.mark_edited();
                self.report_action(
                    NoticeKind::Success,
                    format!("Converted brackets to {}", size.label()),
                );
                context.request_repaint();
            }
            Action::Math(target, choice) => self.convert_math_from_menu(target, choice, context),
        }
    }

    pub(super) fn handle_tex_quick_fix_shortcuts(
        &mut self,
        context: &egui::Context,
        viewport: egui::ViewportId,
        shortcuts: &ShortcutBindings,
    ) -> bool {
        let Some(panel) = self.tex_quick_fix_panel() else {
            return false;
        };
        if !self.tex_quick_fix_current(panel) {
            self.close_tex_quick_fix(panel, context, false);
            return false;
        }
        handle_window_management_shortcuts(context, viewport, shortcuts);
        if viewport != context.viewport_id() {
            // The child reads its keyboard events in its own paint.
            return viewport == scoped_child_viewport_id(context, OVERLAY);
        }
        if context.input(|input| input.pointer.any_pressed()) {
            self.close_tex_quick_fix(panel, context, false);
            return false;
        }
        // During the native focus handoff, keys can still arrive at the
        // source viewport. Give them the same meaning as in the popup.
        let Some(AppPopup::TexQuickFix { model, .. }) = &mut self.app_popup else {
            unreachable!("the admitted panel still owns its popup");
        };
        if model.poll() {
            context.request_repaint_of(scoped_child_viewport_id(context, OVERLAY));
        }
        let choice = context.input_mut(|input| {
            let choice = model.keyboard_choice(&input.events, shortcuts);
            input.events.retain(|event| {
                !matches!(
                    event,
                    egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::Ime(_)
                        | egui::Event::Paste(_)
                        | egui::Event::Cut
                        | egui::Event::Copy
                )
            });
            choice
        });
        if let Some(choice) = choice {
            match model.choose(choice) {
                Outcome::Dismiss => self.close_tex_quick_fix(panel, context, true),
                Outcome::Apply(action) => {
                    self.close_tex_quick_fix(panel, context, true);
                    self.run_tex_quick_fix(panel, action, context);
                }
                Outcome::PageChanged => {
                    context.request_repaint_of(scoped_child_viewport_id(context, OVERLAY))
                }
                Outcome::Stay => {}
            }
        }
        true
    }

    pub(super) fn tex_quick_fix_native_command(
        &mut self,
        command: AppCommand,
        context: &egui::Context,
    ) -> bool {
        let Some(panel) = self.tex_quick_fix_panel() else {
            return false;
        };
        let focused = focused_input_viewport(context);
        if focused != context.viewport_id() && focused != scoped_child_viewport_id(context, OVERLAY)
        {
            return false;
        }
        if matches!(command, AppCommand::TexQuickFix | AppCommand::CloseTab) {
            self.close_tex_quick_fix(panel, context, true);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable as _};

    fn key(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn quick_fix_actions_have_distinct_keys_and_configurable_open_shortcut() {
        assert_eq!(REFACTOR_SLOTS.len(), Operation::ALL.len());
        for operation in Operation::ALL {
            assert_eq!(
                REFACTOR_SLOTS
                    .iter()
                    .filter(|&&row| row == operation)
                    .count(),
                1
            );
        }
        for platform in [ShortcutPlatform::MacOs, ShortcutPlatform::Other] {
            let shortcuts = ShortcutBindings::defaults(platform);
            assert!(shortcuts.conflicts().is_empty());
            assert_eq!(
                shortcuts.binding(ShortcutAction::TexQuickFix),
                Some(ShortcutChord::primary(Key::Period)),
            );
            assert_eq!(
                command_spec(AppCommand::TexQuickFix).shortcut_action,
                ShortcutAction::TexQuickFix,
            );
        }
    }

    #[test]
    fn quick_fix_tiles_form_a_grid_and_stack_in_a_narrow_popup() {
        let long = "Remove the redundant braces from this superscript without moving the following subscript";
        let rule_action = ShortcutAction::QuickFixRule(Rule::RedundantScriptBraces);
        let mut overrides = crate::shortcuts::ShortcutOverrides::default();
        overrides.set(
            rule_action,
            Some(ShortcutChord::parse("Ctrl+Alt+Shift+Backspace").unwrap()),
        );
        let shortcuts = ShortcutBindings::from_overrides(ShortcutPlatform::Other, &overrides);
        let rows = [
            ActionRow {
                label: "Convert math…",
                shortcut: ShortcutAction::QuickFixMath,
                choice: Choice::OpenMath,
            },
            ActionRow {
                label: long,
                shortcut: rule_action,
                choice: Choice::Autofix(Rule::RedundantScriptBraces),
            },
            ActionRow {
                label: "Back",
                shortcut: ShortcutAction::BackDialog,
                choice: Choice::Back,
            },
        ];

        for width in [520.0, 230.0] {
            let mut harness = Harness::builder()
                .with_size(egui::vec2(width, 360.0))
                .build_ui(|ui| {
                    ui.spacing_mut().item_spacing.y = theme::SPACE.control;
                    show_action_grid(ui, &rows, &shortcuts, false);
                });
            harness.run();
            let math = harness.get_by_label("Convert math… 0").rect();
            let rule = harness
                .get_by_label(&format!("{long} Ctrl+Alt+Shift+Backspace"))
                .rect();
            let back = harness.get_by_label("Back Backspace").rect();
            assert_eq!(math.min.x, back.min.x);
            assert_eq!(math.max.x, back.max.x);
            assert!(back.min.y - rule.max.y >= theme::SPACE.control);
            assert!(rule.max.x <= width);
            assert!(math.height() >= ACTION_HEIGHT);
            if width == 520.0 {
                assert_eq!(math.min.y, rule.min.y);
                assert_eq!(math.max.y, rule.max.y);
                assert!(math.max.x < rule.min.x);
                assert!((math.width() - rule.width()).abs() < 0.1);
            } else {
                assert!(rule.height() > math.height());
                assert_eq!(math.min.x, rule.min.x);
                assert_eq!(math.max.x, rule.max.x);
                assert!(rule.min.y - math.max.y >= theme::SPACE.control);
            }
        }
    }

    #[test]
    fn remapped_rule_shortcut_matches_exactly_and_leaves_the_card_clickable() {
        let action = ShortcutAction::QuickFixRule(Rule::ReferenceTies);
        let mut overrides = crate::shortcuts::ShortcutOverrides::default();
        overrides.set(action, Some(ShortcutChord::parse("Shift+F2").unwrap()));
        let shortcuts = ShortcutBindings::from_overrides(ShortcutPlatform::Other, &overrides);
        let label = Rule::ReferenceTies.label();
        let visible_name = format!("{label} {}", shortcuts.display(action).unwrap());
        let model = Model {
            refactors: None,
            availability: Availability::Ready(Findings {
                rules: [Rule::ReferenceTies].into(),
                warning: None,
            }),
            page: Page::Actions(None),
        };
        let choice = Choice::Autofix(Rule::ReferenceTies);
        for event in [
            key(Key::R, Modifiers::NONE),
            key(Key::F2, Modifiers::NONE),
            key(Key::F2, Modifiers::SHIFT | Modifiers::ALT),
        ] {
            assert_eq!(model.keyboard_choice(&[event], &shortcuts), None);
        }
        let remapped = key(Key::F2, Modifiers::SHIFT);
        assert_eq!(
            model.keyboard_choice(std::slice::from_ref(&remapped), &shortcuts),
            Some(choice)
        );
        let mut repeated = remapped;
        if let egui::Event::Key { repeat, .. } = &mut repeated {
            *repeat = true;
        }
        assert_eq!(model.keyboard_choice(&[repeated], &shortcuts), None);

        let mut harness = Harness::builder().with_size(SIZE).build_ui_state(
            move |ui, choices: &mut Vec<Choice>| {
                choices.extend(show(ui, &model, &shortcuts));
            },
            Vec::new(),
        );
        harness.run();
        assert!(harness.query_by_label(&format!("{label} R")).is_none());
        harness.get_by_label(&visible_name).click();
        harness.run();
        assert_eq!(harness.state(), &[choice]);
    }

    #[test]
    fn panel_shows_only_proven_fixes_and_rejects_unavailable_keys() {
        let shortcuts = ShortcutBindings::defaults(ShortcutPlatform::Other);
        let model = Model {
            refactors: None,
            availability: Availability::Ready(Findings {
                rules: [Rule::ReferenceTies].into(),
                warning: None,
            }),
            page: Page::Actions(None),
        };
        let mut harness = Harness::builder().with_size(SIZE).build_ui_state(
            move |ui, choices: &mut Vec<Choice>| {
                if let Some(choice) = show(ui, &model, &shortcuts) {
                    choices.push(choice);
                }
            },
            Vec::new(),
        );
        let reference = format!("{} R", Rule::ReferenceTies.label());
        let citation = format!("{} C", Rule::CitationTies.label());
        let deprecated = format!("{} F", Rule::DeprecatedCommands.label());
        assert!(harness.query_by_label(&citation).is_none());
        assert!(harness.query_by_label(&deprecated).is_none());
        for unavailable in [Key::C, Key::F] {
            harness.key_press(unavailable);
            harness.run();
        }
        assert!(harness.state().is_empty());
        harness.key_press(Key::R);
        harness.run();
        assert_eq!(harness.state(), &[Choice::Autofix(Rule::ReferenceTies)]);
        harness.get_by_label(&reference).click();
        harness.run();
        harness.key_press(Key::Escape);
        harness.run();
        assert_eq!(
            harness.state(),
            &[
                Choice::Autofix(Rule::ReferenceTies),
                Choice::Autofix(Rule::ReferenceTies),
                Choice::Dismiss
            ],
        );
    }

    #[test]
    fn quick_fix_offers_a_label_at_an_unlabelled_theorem_and_reviews_before_writing() {
        use tex_refactor::Operation;

        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let source = "\\newtheorem{thm}{Theorem}\n\\begin{document}\nOrdinary prose.\n\\begin{thm}\nA result.\n\\end{thm}\n\\end{document}\n";
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            root.path().join("labels.tex"),
            DocumentKind::Tex,
            None,
        );
        app.settings.autofix.enabled.clear();
        for (text, available) in [("Ordinary prose", false), ("A result", true)] {
            app.store_editor_cursor(
                &context,
                CCursorRange::one(CCursor::new(source.find(text).unwrap())),
            );
            app.open_tex_quick_fix(&context);
            let Some(AppPopup::TexQuickFix { panel, model, .. }) = &app.app_popup else {
                panic!("expected Quick Fix");
            };
            assert!(
                model
                    .admit(Choice::Refactor(Operation::AddLabels))
                    .is_some()
            );
            assert_eq!(
                model.keyboard_choice(
                    &[key(Key::Num5, Modifiers::NONE)],
                    &app.settings.effective_shortcuts(),
                ),
                available.then_some(Choice::Refactor(Operation::AddLabel)),
            );
            let action = model.admit(Choice::Refactor(Operation::AddLabel));
            assert_eq!(action.is_some(), available);
            let panel = *panel;
            app.close_tex_quick_fix(panel, &context, true);
            if let Some(action) = action {
                app.run_tex_quick_fix(panel, action, &context);
                assert!(app.tex_refactor.visible());
                assert_eq!(app.document().source(), source);
            }
        }
    }

    #[test]
    fn quick_fix_math_keys_stay_in_their_page_and_share_the_guarded_conversion() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let source = "See \\(x\\).\n";
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            root.path().join("math.tex"),
            DocumentKind::Tex,
            None,
        );
        app.settings.auto_save = false;
        app.settings.autofix.enabled.clear();
        app.store_editor_cursor(
            &context,
            CCursorRange::one(CCursor::new(source.find('x').unwrap())),
        );
        app.open_tex_quick_fix(&context);
        let shortcuts = app.settings.effective_shortcuts();
        let Some(AppPopup::TexQuickFix { panel, model, .. }) = &mut app.app_popup else {
            panic!("expected Quick Fix");
        };
        let keyboard_choice = |model: &Model, key_code| {
            model.keyboard_choice(&[key(key_code, Modifiers::NONE)], &shortcuts)
        };
        let display = Choice::Math(r"Display math \[...\]");
        assert!(matches!(model.choose(display), Outcome::Stay));
        assert_eq!(keyboard_choice(model, Key::Num0), Some(Choice::OpenMath));
        assert!(matches!(
            model.choose(Choice::OpenMath),
            Outcome::PageChanged
        ));
        assert_eq!(keyboard_choice(model, Key::Num1), Some(display));
        assert_eq!(keyboard_choice(model, Key::Num0), None);
        assert_eq!(keyboard_choice(model, Key::Escape), Some(Choice::Back));
        assert_eq!(keyboard_choice(model, Key::Backspace), Some(Choice::Back));
        assert!(matches!(model.choose(Choice::Back), Outcome::PageChanged));
        assert_eq!(keyboard_choice(model, Key::Escape), Some(Choice::Dismiss));
        assert!(matches!(
            model.choose(Choice::OpenMath),
            Outcome::PageChanged
        ));
        let Outcome::Apply(action) = model.choose(display) else {
            panic!("expected the displayed conversion");
        };
        let panel = *panel;
        app.close_tex_quick_fix(panel, &context, true);
        app.run_tex_quick_fix(panel, action.clone(), &context);
        assert_eq!(app.document().source(), "See \\[x.\\]\n");
        assert_eq!(
            app.status_message(Instant::now()).0,
            "Converted to display math and moved punctuation inside"
        );
        app.run_tex_quick_fix(panel, action, &context);
        assert_eq!(app.document().source(), "See \\[x.\\]\n");
    }

    #[test]
    fn bracket_sizing_accepts_only_the_current_pair_and_returns_to_the_owner() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let source = r"$a+(x)^2$";
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            root.path().join("math.tex"),
            DocumentKind::Tex,
            None,
        );
        app.settings.autofix.enabled.clear();
        app.store_editor_cursor(&context, CCursorRange::one(CCursor::new(4)));
        app.open_tex_quick_fix(&context);
        let shortcuts = app.settings.effective_shortcuts();
        let Some(AppPopup::TexQuickFix { panel, model, .. }) = &mut app.app_popup else {
            panic!("expected Quick Fix");
        };
        let choose =
            |model: &Model, code| model.keyboard_choice(&[key(code, Modifiers::NONE)], &shortcuts);
        let resize = Choice::Refactor(Operation::SizeBrackets);
        assert_eq!(choose(model, Key::G), Some(resize));
        assert!(matches!(model.choose(resize), Outcome::PageChanged));
        assert_eq!(choose(model, Key::Num1), None);
        assert_eq!(choose(model, Key::Escape), Some(Choice::Back));
        assert!(matches!(model.choose(Choice::Back), Outcome::PageChanged));
        assert!(matches!(model.choose(resize), Outcome::PageChanged));
        let choice = choose(model, Key::Num2).unwrap();
        let Outcome::Apply(action) = model.choose(choice) else {
            panic!("expected automatic sizing")
        };
        let panel = *panel;
        app.close_tex_quick_fix(panel, &context, true);
        app.run_tex_quick_fix(panel, action.clone(), &context);
        assert_eq!(app.document().source(), r"$a+\left(x\right)^2$");
        app.run_tex_quick_fix(panel, action, &context);
        assert_eq!(app.document().source(), r"$a+\left(x\right)^2$");
    }

    #[test]
    fn file_menu_label_actions_keep_local_context_actions_and_open_review() {
        let operations: Vec<_> = command_specs(CommandMenu::File)
            .filter_map(|spec| {
                let operation = Operation::for_file_command(spec.command)?;
                assert_eq!(operation.file_command(), Some(spec.command));
                assert_eq!(operation.label(), spec.title);
                Some(operation)
            })
            .collect();
        assert_eq!(
            operations,
            [
                Operation::UnusedLabels,
                Operation::UnnumberUnused,
                Operation::AddLabels
            ]
        );

        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let source =
            "\\documentclass{article}\n\\begin{document}\n\\section{A section}\n\\end{document}\n";
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            root.path().join("section.tex"),
            DocumentKind::Tex,
            None,
        );
        let cursor = CCursorRange::one(CCursor::new(source.find("A section").unwrap()));
        app.store_editor_cursor(&context, cursor);
        let target = app.tex_refactor_target_at_cursor(&context).unwrap();
        assert!(
            app.tex_refactor_actions(&target)
                .contains(&Operation::AddLabels)
        );
        let menu = tex_refactor::MenuTarget::capture(&app, target).unwrap();
        assert!(menu.actions.contains(&Operation::AddLabel));
        assert!(
            menu.actions
                .iter()
                .all(|operation| operation.file_command().is_none())
        );
        assert!(app.native_command_enabled(AppCommand::AddMissingTexLabels));
        app.execute_app_command(AppCommand::AddMissingTexLabels, &context, None);
        assert!(matches!(
            app.tex_refactor,
            tex_refactor::State::Reviewing(_)
        ));
        assert_eq!(app.document().source(), source);
    }

    #[test]
    fn opening_and_applying_one_rule_keeps_other_fixes_and_rejects_stale_selections() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let source = "See  \\ref{x}.\n\\[\nx+y\n\n\\]\n";
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            root.path().join("fix.tex"),
            DocumentKind::Tex,
            None,
        );
        app.document_mut().set_history_reset(false);
        app.settings.auto_save = false;
        app.settings.autofix.enabled = [Rule::ReferenceTies, Rule::DisplayMathParagraphs].into();
        let chord = app
            .settings
            .effective_shortcuts()
            .egui(ShortcutAction::TexQuickFix)
            .unwrap();
        let route = |app: &mut EditorApp, events| {
            context
                .run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        app.handle_shortcuts(ui.ctx(), None);
                    },
                )
                .drop_without_applying_deltas();
        };
        route(&mut app, vec![key(chord.logical_key, chord.modifiers)]);
        let old_panel = app.tex_quick_fix_panel().unwrap();
        app.close_tex_quick_fix(old_panel, &context, true);
        route(&mut app, vec![key(chord.logical_key, chord.modifiers)]);
        app.run_tex_quick_fix(old_panel, Action::Autofix(Rule::ReferenceTies), &context);
        assert!(
            !app.autofix.busy(),
            "an old popup cannot submit an action to the reopened popup"
        );
        let Some(AppPopup::TexQuickFix { model, .. }) = &mut app.app_popup else {
            panic!("expected reopened Quick Fix");
        };
        let Availability::Checking(scan) = &mut model.availability else {
            panic!("expected a source scan");
        };
        scan.job.wait_until_ready_for_test().unwrap();
        model.poll();
        assert!(model.applicable(Rule::ReferenceTies));
        assert!(model.applicable(Rule::DisplayMathParagraphs));
        let ordinary_text = egui::Event::Text("r".into());
        route(&mut app, vec![key(Key::R, Modifiers::NONE), ordinary_text]);
        assert!(app.tex_quick_fix_panel().is_none());
        app.autofix.wait_until_ready_for_test().unwrap();
        app.update_autofix(&context);
        assert_eq!(app.document().source(), &source.replace("See  ", "See~"));
        assert_eq!(
            app.status_message(Instant::now()).0,
            "Applied 1 TeX autofix · Non-breaking spaces before references"
        );
        app.run_tex_quick_fix(
            old_panel,
            Action::Autofix(Rule::DisplayMathParagraphs),
            &context,
        );
        assert!(!app.autofix.busy());
        app.document_mut()
            .history_step(false, CCursorRange::default())
            .unwrap();
        assert_eq!(app.document().source(), source);
    }
}
