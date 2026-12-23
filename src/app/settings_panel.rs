//! Settings renderer: borrowed presentation inputs and explicit application actions.
//! This module cannot access the document, worker handles, or EditorApp.
use super::settings_controls::{
    FontPickerSelection, color_theme_choice_label, fallback_notice, settings_control_row,
    settings_inline_value, settings_value_row, show_font_family_picker, show_font_weight_control,
    show_page_appearance_sample, show_service_status_chip, show_status_chip,
    tool_preference_editor,
};
#[cfg(test)]
use super::settings_search_results;
use super::{
    SettingsSection, SettingsTarget, ToolPickerTarget, settings_heading, settings_hover_text,
    settings_target_anchor, success_color,
};
use crate::{
    builtin_themes,
    capabilities::CapabilitySnapshot,
    explorer::{ExplorerOrder, ExplorerSection},
    font_catalog::FontCatalog,
    screenshot::{CaptureController, CaptureThemeProfile, UiSnapshotScene},
    settings::{
        ActionEffectSettings, AppSettings, ColorThemeChoice, DocumentTheme, EditorAction,
        EditorEffectSettings, GitDiffStyle, InterfaceTheme, LingeringStyle, ParticleDensity,
        ParticleStyle, PreviewPreference, RevealAnimation, RevealStyle, SourcePreviewTrigger,
        TexNumberHintPlacement,
    },
    shortcuts::ShortcutAction,
    theme::{self, METRICS},
    toolchain::ToolResolution,
};
use eframe::egui::{self, Align, Layout, Rect, RichText, Vec2};
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingsMode {
    #[default]
    Form,
    Json,
    Help,
}

#[derive(Default)]
pub(super) struct SettingsUiState {
    pub(super) category: SettingsSection,
    pub(super) resources: super::settings_resources::Resources,
    pub(super) colors_open: bool,
    pub(super) mode: SettingsMode,
    pub(super) json_search: bool,
    pub(super) json_query: String,
    pub(super) json_match: Option<usize>,
    pub(super) json_draft: Option<crate::settings_json::Draft>,
    pub(super) query: String,
    pub(super) help_query: String,
    search_results: super::settings_navigation::SearchResults,
    /// The owner sets this when a shortcut should return focus to the search
    /// field. The flag is consumed after the widget is built for this frame.
    pub(super) focus_search: bool,
    pub(super) scroll_target: Option<SettingsTarget>,
    pub(super) snippet_library: super::settings_snippets::LibraryState,
    harper_dictionary_draft: Option<(String, String)>,
    dictionary_selection: super::dictionary::Selection,
    comment_controls_draft: Option<CommentControlsDraft>,
    pub(super) staged_ui_font_weight: Option<u16>,
    pub(super) staged_code_font_weight: Option<u16>,
    /// Incomplete form values belong to the form, never the active preferences.
    pub(super) form_draft: Option<SettingsFormDraft>,
}

impl SettingsUiState {
    pub(super) fn reveal_target(
        &mut self,
        target: SettingsTarget,
        context: &egui::Context,
        viewport: egui::ViewportId,
    ) {
        self.mode = SettingsMode::Form;
        self.scroll_target = Some(target);
        super::settings_navigation::clear_target_focus(context, viewport);
        let duration = std::time::Duration::from_secs(3);
        let id = super::settings_highlight_id(viewport);
        context
            .data_mut(|data| data.insert_temp(id, (target, std::time::Instant::now() + duration)));
        context.request_repaint_of(viewport);
        context.request_repaint_after_for(duration, viewport);
    }

    pub(super) fn shows_json(&self) -> bool {
        self.mode == SettingsMode::Json
    }
    pub(super) fn shows_help(&self) -> bool {
        self.mode == SettingsMode::Help
    }
    pub(super) fn open_help(&mut self) {
        self.mode = SettingsMode::Help;
        self.focus_search = true;
    }
    pub(super) fn toggle_mode(&mut self, mode: SettingsMode) {
        self.mode = if self.mode == mode {
            SettingsMode::Form
        } else {
            mode
        };
    }
    pub(super) fn hide_help(&mut self) {
        if self.shows_help() {
            self.mode = SettingsMode::Form;
        }
    }
}

#[cfg(test)]
mod mode_tests {
    use super::*;

    #[test]
    fn switching_settings_modes_keeps_unfinished_drafts_and_has_one_visible_mode() {
        let settings = AppSettings::default();
        let mut state = SettingsUiState {
            json_draft: Some(crate::settings_json::Draft::new(&settings)),
            form_draft: Some(SettingsFormDraft {
                base: settings.clone(),
                edited: settings,
                validation: Err("unfinished form".into()),
            }),
            ..Default::default()
        };
        for _ in 0..10 {
            for target in [SettingsMode::Json, SettingsMode::Help, SettingsMode::Form] {
                state.toggle_mode(target);
                assert_eq!(state.mode, target);
                assert!(!(state.shows_json() && state.shows_help()));
                assert!(state.json_draft.is_some());
                assert_eq!(
                    state
                        .form_draft
                        .as_ref()
                        .unwrap()
                        .validation
                        .as_ref()
                        .err()
                        .map(String::as_str),
                    Some("unfinished form")
                );
            }
        }
        state.toggle_mode(SettingsMode::Help);
        state.hide_help();
        assert_eq!(state.mode, SettingsMode::Form);
        state.toggle_mode(SettingsMode::Json);
        state.hide_help();
        assert_eq!(state.mode, SettingsMode::Json);
        state.toggle_mode(SettingsMode::Json);
        assert_eq!(state.mode, SettingsMode::Form);
    }
}

pub(super) struct SettingsFormDraft {
    base: AppSettings,
    pub(super) edited: AppSettings,
    pub(super) validation: Result<(), String>,
}

impl SettingsFormDraft {
    fn rebase(&mut self, current: &AppSettings) {
        if self.base == *current {
            return;
        }
        let mut merged = current.clone();
        merged.apply_edits(&self.base, self.edited.clone());
        merged.tex =
            super::tool_drafts::rebase_tex(&self.base.tex, &current.tex, self.edited.tex.clone());
        merged.ltex = super::tool_drafts::rebase_ltex(
            &self.base.ltex,
            &current.ltex,
            self.edited.ltex.clone(),
        );
        // Browsing for a binary is delivered asynchronously. A draft that
        // changed only the mode must not restore the old empty path over it.
        for (base, current, draft, merged) in [
            (
                &self.base.typst,
                &current.typst,
                &self.edited.typst,
                &mut merged.typst,
            ),
            (
                &self.base.tinymist,
                &current.tinymist,
                &self.edited.tinymist,
                &mut merged.tinymist,
            ),
        ] {
            *merged = draft.clone();
            if base.mode != current.mode {
                merged.mode = current.mode;
            }
            if base.custom_path != current.custom_path {
                merged.custom_path = current.custom_path.clone();
            }
            merged.command = super::tool_drafts::rebase_command(
                &base.command,
                &current.command,
                merged.command.clone(),
            );
        }
        if merged != self.edited {
            self.validation = merged.validate();
            self.edited = merged;
        }
        self.base = current.clone();
    }

    fn validation_for(&self, edited: &AppSettings) -> Result<(), String> {
        if self.edited == *edited {
            self.validation.clone()
        } else {
            edited.validate()
        }
    }
}

pub(super) enum SettingsAction {
    OpenDocumentation(String),
    ChooseTool(ToolPickerTarget),
    ShowOverrides { dark: bool },
    ShowShortcuts,
    ShowSnippets,
    EditSnippet(super::settings_snippets::Selection),
    RefreshTools,
    ShowPackages,
    InstalledPackages,
    ResourceNotice(Result<String, String>),
    RetryTinymist,
    RestartLtex,
    RedownloadLtex,
    DownloadLiquid,
    DownloadDiagnosticFix,
    CancelResourceRepair,
    ClearBiberCache,
    Update(Box<AppSettings>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SettingsStatus {
    pub(super) spelling_words: Arc<[String]>,
    pub(super) backend_label: &'static str,
    pub(super) preview_failure: Option<String>,
    pub(super) requested_backend: PreviewPreference,
    pub(super) interactive_active: bool,
    pub(super) resource_repair_component: Option<crate::resource_repair::Component>,
    pub(super) resource_repair_busy: bool,
    pub(super) resource_repair_status: Option<String>,
    pub(super) capabilities: CapabilitySnapshot,
}

pub(super) struct SettingsPanel<'a> {
    pub(super) state: &'a mut SettingsUiState,
    pub(super) settings: &'a AppSettings,
    pub(super) pending_settings: Option<&'a AppSettings>,
    pub(super) theme_override: Option<&'a CaptureThemeProfile>,
    pub(super) snapshot_scene: Option<UiSnapshotScene>,
    pub(super) font_catalog: &'a FontCatalog,
    pub(super) font_catalog_scanning: bool,
    pub(super) font_configuration: &'a theme::FontConfiguration,
    pub(super) typst_tool: &'a ToolResolution,
    pub(super) tinymist_tool: &'a ToolResolution,
    pub(super) tex_tools: &'a crate::tex::tools::TexTools,
    pub(super) status: SettingsStatus,
    pub(super) project_root: &'a Path,
    pub(super) captures: &'a CaptureController,
    pub(super) actions: &'a mut Vec<SettingsAction>,
}
impl SettingsPanel<'_> {
    fn show_json(&mut self, ui: &mut egui::Ui) {
        let draft = self
            .state
            .json_draft
            .get_or_insert_with(|| crate::settings_json::Draft::new(self.settings));
        if draft.base != *self.settings
            && draft
                .validation
                .as_ref()
                .is_ok_and(|value| value == &draft.base)
        {
            *draft = crate::settings_json::Draft::new(self.settings);
        }
        ui.horizontal_wrapped(|ui| {
            let save = ui.add_enabled(
                draft.validation.is_ok() && !draft.saved,
                egui::Button::new("Save JSON settings"),
            );
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe("settings.json.save", &save);
            if save.clicked() {
                let mut merged = self.settings.clone();
                merged.apply_edits(&draft.base, draft.validation.as_ref().unwrap().clone());
                self.actions
                    .push(SettingsAction::Update(Box::new(merged.clone())));
                *draft = crate::settings_json::Draft::new(&merged);
                draft.saved = true;
            }
            let reload = ui.button("Reload current settings");
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe("settings.json.reload", &reload);
            if reload.clicked() {
                *draft = crate::settings_json::Draft::new(self.settings);
            }
            if draft.validation.is_ok() {
                ui.weak(if draft.saved {
                    "Settings saved"
                } else {
                    "Valid settings"
                });
            }
        });
        if let Err(error) = &draft.validation {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        let mut find = false;
        let mut focus_match = false;
        if self.state.focus_search {
            self.state.json_search = true;
        }
        if self.state.json_search {
            let row_height = ui
                .text_style_height(&egui::TextStyle::Body)
                .max(ui.text_style_height(&egui::TextStyle::Button))
                + ui.spacing().button_padding.y * 2.0;
            ui.allocate_ui_with_layout(
                Vec2::new(
                    ui.available_width(),
                    row_height.max(ui.spacing().interact_size.y),
                ),
                Layout::right_to_left(Align::Center),
                |ui| {
                    if ui.small_button("Close search").clicked() {
                        self.state.json_search = false;
                    }
                    focus_match |= ui.button("Next match").clicked();
                    let query = ui.add(
                        egui::TextEdit::singleline(&mut self.state.json_query)
                            .id_salt("settings-json-find")
                            .hint_text("Find in JSON")
                            .horizontal_align(Align::Min)
                            .desired_width(ui.available_width().max(1.0)),
                    );
                    query.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Find in JSON")
                    });
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    crate::desktop_test::observe("settings.json.find", &query);
                    if self.state.focus_search {
                        query.request_focus();
                        self.state.focus_search = false;
                    }
                    focus_match |= (query.has_focus() || query.lost_focus())
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    find = query.changed() || focus_match;
                    if query.changed() {
                        self.state.json_match = None;
                    }
                },
            );
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("settings-json-scroll")
            .auto_shrink([false, false])
            .min_scrolled_height(0.0)
            .max_height(ui.available_height().max(1.0))
            .show(ui, |ui| {
                let response = super::code_editor::editor(
                    ui,
                    "settings-json",
                    &mut draft.text,
                    "json",
                    self.settings,
                    30,
                );
                if find && !self.state.json_query.is_empty() {
                    let start = self.state.json_match.map_or(0, |i| {
                        draft.text.floor_char_boundary(
                            (i + self.state.json_query.len()).min(draft.text.len()),
                        )
                    });
                    let found = draft.text[start..]
                        .find(&self.state.json_query)
                        .map(|i| i + start)
                        .or_else(|| draft.text[..start].find(&self.state.json_query));
                    self.state.json_match = found;
                    if let Some(found) = found {
                        let first = draft.text[..found].chars().count();
                        let last = first + self.state.json_query.chars().count();
                        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), response.id) {
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(first),
                                    egui::text::CCursor::new(last),
                                )));
                            state.store(ui.ctx(), response.id);
                        }
                        if focus_match {
                            response.request_focus();
                        }
                    }
                }
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("settings.json", &response);
                if response.changed() {
                    self.state.json_match = None;
                    draft.validate();
                }
            });
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui) {
        self.state.resources.poll(
            self.state.category == SettingsSection::Resources
                && self.state.mode == SettingsMode::Form,
            self.actions,
        );
        self.show_contents(ui);
        super::tool_reference::show(ui, self.settings);
    }

    fn show_contents(&mut self, ui: &mut egui::Ui) {
        let documentation_id = egui::Id::new(("settings-documentation", ui.ctx().viewport_id()));
        if let Some(url) = ui
            .ctx()
            .data_mut(|data| data.remove_temp::<String>(documentation_id))
        {
            self.actions.push(SettingsAction::OpenDocumentation(url));
        }
        let _span = crate::performance::span("ui.settings");
        if self.snapshot_scene == Some(UiSnapshotScene::SettingsFontPicker) {
            ui.heading("Font selection");
            ui.horizontal(|ui| {
                let id = ui.make_persistent_id(egui::IdSalt::new("ui-font-family"));
                egui::Popup::open_id(ui.ctx(), id.with("popup"));
                show_font_family_picker(
                    ui,
                    "ui-font-family",
                    self.font_catalog,
                    None,
                    None,
                    "System UI",
                    true,
                );
                ui.vertical(|ui| {
                    if let Some(family) = self.font_catalog.families().first() {
                        ui.label(&family.name);
                        if !crate::font_preview::show(ui, "ui-font-family", family) {
                            self.captures.defer_target("settings");
                        }
                    }
                });
            });
            return;
        }
        ui.set_min_width(ui.available_width());
        if self.state.shows_help() {
            super::help::show(
                ui,
                self.settings,
                &mut self.state.help_query,
                std::mem::take(&mut self.state.focus_search),
            );
            return;
        }
        if self.state.shows_json() {
            self.show_json(ui);
            return;
        }

        let wide = super::settings_navigation::uses_rail(ui.available_width());
        let results = &mut self.state.search_results;
        let query_changed = results.update(&self.state.query);
        let (search_focused, selection_changed, submit_search) = ui
            .horizontal(|ui| {
                if !wide {
                    super::settings_navigation::selector(ui, &mut self.state.category);
                }
                let search_id = ui.make_persistent_id("settings-search");
                let search_focused = ui.memory(|memory| memory.has_focus(search_id));
                let (selection_changed, submit_search) =
                    ui.input_mut(|input| results.consume_navigation(input, search_focused));
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.state.query)
                        .id(search_id)
                        .return_key(None)
                        .hint_text("Search settings")
                        .desired_width(f32::INFINITY),
                );
                search.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Search settings")
                });
                if self.state.focus_search {
                    self.state.focus_search = false;
                    search.request_focus();
                }
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("settings.search", &search);
                (search.has_focus(), selection_changed, submit_search)
            })
            .inner;
        let scroll_selection =
            results.update(&self.state.query) || query_changed || selection_changed;
        if !self.state.query.trim().is_empty() {
            let selected = results.selected();
            let mut destination = selected
                .filter(|_| submit_search)
                .map(|target| (target, true));
            egui::ScrollArea::vertical()
                .id_salt("settings-search-results")
                .max_height(96.0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if results.matches().is_empty() {
                            ui.weak("No settings found");
                        }
                        for &target in results.matches() {
                            let active = search_focused && selected == Some(target);
                            let response =
                                ui.add(egui::Button::new(target.label()).selected(active));
                            if active && scroll_selection {
                                response.scroll_to_me(None);
                            }
                            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                            crate::desktop_test::observe(
                                &format!("settings.result.{}", target.label()),
                                &response,
                            );
                            if response.clicked() {
                                destination = Some((target, false));
                            }
                        }
                    });
                });
            if let Some((target, focus_control)) = destination {
                self.state
                    .reveal_target(target, ui.ctx(), ui.ctx().viewport_id());
                if focus_control {
                    super::settings_navigation::request_target_focus(ui.ctx(), target);
                }
            }
        }
        // Keep the fixed search area distinct from category navigation and forms.
        ui.separator();
        if let Some(target) = self.state.scroll_target {
            super::settings_navigation::route_target(
                &mut self.state.category,
                &mut self.state.colors_open,
                target,
            );
        }
        let deterministic_settings = matches!(
            self.snapshot_scene,
            Some(
                UiSnapshotScene::SettingsWindow
                    | UiSnapshotScene::SettingsColors
                    | UiSnapshotScene::SettingsEditor
                    | UiSnapshotScene::SettingsStatus
                    | UiSnapshotScene::BracketSettings
                    | UiSnapshotScene::SettingsThemePicker
                    | UiSnapshotScene::SettingsDarkThemePicker
                    | UiSnapshotScene::SettingsTooltip
            )
        );
        if deterministic_settings {
            ui.style_mut().scroll_animation = egui::style::ScrollAnimation::none();
        }
        let original = self.pending_settings.unwrap_or(self.settings);
        let mut form_draft = if deterministic_settings {
            None
        } else {
            self.state.form_draft.take()
        };
        if let Some(draft) = &mut form_draft {
            draft.rebase(original);
        }
        let mut edited = if deterministic_settings {
            AppSettings::default()
        } else {
            form_draft
                .as_ref()
                .map_or_else(|| original.clone(), |draft| draft.edited.clone())
        };
        if let Some(draft) = &form_draft
            && let Err(error) = &draft.validation
        {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        let mut settings_scroll_target = self.state.scroll_target.take();
        if wide {
            let rail_width = super::settings_navigation::rail_width(ui);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(rail_width, ui.available_height()),
                    Layout::top_down(Align::Min),
                    |ui| {
                        super::settings_navigation::scrolling_rail(ui, &mut self.state.category);
                    },
                );
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    settings_scroll_target = self.show_category_scroll(
                        ui,
                        &mut edited,
                        settings_scroll_target,
                        deterministic_settings,
                    );
                });
            });
        } else {
            settings_scroll_target = self.show_category_scroll(
                ui,
                &mut edited,
                settings_scroll_target,
                deterministic_settings,
            );
        }

        self.state.scroll_target = settings_scroll_target;
        super::tool_reference::apply_requested(ui.ctx(), &mut edited);

        if !deterministic_settings {
            let validation = if let Some(draft) = &form_draft {
                draft.validation_for(&edited)
            } else if &edited == original {
                Ok(())
            } else {
                edited.validate()
            };
            if validation.is_ok() {
                if &edited != original {
                    self.actions.push(SettingsAction::Update(Box::new(edited)));
                }
            } else {
                if form_draft
                    .as_ref()
                    .is_none_or(|draft| draft.validation != validation)
                {
                    ui.ctx().request_repaint();
                }
                self.state.form_draft = Some(SettingsFormDraft {
                    base: form_draft.map_or_else(|| original.clone(), |draft| draft.base),
                    edited,
                    validation,
                });
            }
        }
    }
    fn show_category_scroll(
        &mut self,
        ui: &mut egui::Ui,
        edited: &mut AppSettings,
        target: Option<SettingsTarget>,
        deterministic: bool,
    ) -> Option<SettingsTarget> {
        // Responsive rails add layout ancestors, but editor drafts and widget
        // history must retain the same identity when the window crosses them.
        let content_id = egui::Id::new((
            ui.ctx().viewport_id(),
            "settings-category-content",
            self.state.category,
        ));
        ui.scope_builder(egui::UiBuilder::new().id(content_id), |ui| {
            if self.state.category == SettingsSection::Snippets {
                // The library owns its full remaining-height scrolling area.
                return self.show_category(ui, edited, target, deterministic);
            }
            let scroll = egui::ScrollArea::vertical()
                .id_salt(("settings-scroll", self.state.category))
                .auto_shrink([false, false]);
            let reset = deterministic
                && !matches!(
                    self.snapshot_scene,
                    Some(
                        UiSnapshotScene::BracketSettings
                            | UiSnapshotScene::SettingsColors
                            | UiSnapshotScene::SettingsEditor
                            | UiSnapshotScene::SettingsStatus
                    )
                );
            let scroll = if reset {
                scroll.vertical_scroll_offset(0.0)
            } else {
                scroll
            };
            scroll
                .show(ui, |ui| {
                    self.show_category(ui, edited, target, deterministic)
                })
                .inner
        })
        .inner
    }
    fn show_category(
        &mut self,
        ui: &mut egui::Ui,
        edited: &mut AppSettings,
        mut settings_scroll_target: Option<SettingsTarget>,
        deterministic_settings: bool,
    ) -> Option<SettingsTarget> {
        settings_heading(ui, self.state.category);
        match self.state.category {
            SettingsSection::Appearance => {
                let system_theme = ui.ctx().system_theme();
                let effective_theme = ui.ctx().theme();
                let theme_overridden = self.theme_override.is_some();
                let theme_picker_enabled = !theme_overridden
                    || matches!(
                        self.snapshot_scene,
                        Some(
                            UiSnapshotScene::SettingsThemePicker
                                | UiSnapshotScene::SettingsDarkThemePicker
                        )
                    );
                settings_target_anchor(ui, SettingsTarget::Appearance, &mut settings_scroll_target);
                settings_control_row(ui, "Interface", |ui| {
                    ui.add_enabled_ui(theme_picker_enabled, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for appearance in InterfaceTheme::ALL {
                                let response = ui.selectable_value(
                                    &mut edited.interface_theme,
                                    appearance,
                                    appearance.label(),
                                );
                                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                                if ui.is_rect_visible(response.rect) {
                                    crate::desktop_test::observe(
                                        &format!("settings.theme.{}", appearance.label()),
                                        &response,
                                    );
                                }
                                let _ = response;
                            }
                        });
                    });
                    if theme_overridden {
                        ui.weak("QA override");
                    }
                });
                crate::window_background::settings_ui(ui, &mut edited.window_background);
                let reveal_target = matches!(
                    settings_scroll_target,
                    Some(
                        SettingsTarget::SourceRevealAnimation
                            | SettingsTarget::PreviewRevealAnimation
                    )
                );
                egui::CollapsingHeader::new("Effects")
                    .id_salt("appearance-effects")
                    .open(reveal_target.then_some(true))
                    .show(ui, |ui| {
                        for (target, animation) in [
                            (
                                SettingsTarget::SourceRevealAnimation,
                                &mut edited.source_reveal_animation,
                            ),
                            (
                                SettingsTarget::PreviewRevealAnimation,
                                &mut edited.preview_reveal_animation,
                            ),
                        ] {
                            settings_target_anchor(ui, target, &mut settings_scroll_target);
                            reveal_animation_controls(ui, target.label(), animation);
                        }
                    });
                settings_target_anchor(
                    ui,
                    SettingsTarget::TypstSyntax,
                    &mut settings_scroll_target,
                );
                settings_control_row(ui, SettingsTarget::TypstSyntax.label(), |ui| {
                    if crate::app::icons::action_button(ui, "Overrides…").clicked() {
                        self.actions.push(SettingsAction::ShowOverrides {
                            dark: effective_theme == egui::Theme::Dark,
                        });
                    }
                });

                for (appearance, target, picker_id) in [
                    (
                        egui::Theme::Light,
                        SettingsTarget::LightTheme,
                        "light-color-theme",
                    ),
                    (
                        egui::Theme::Dark,
                        SettingsTarget::DarkTheme,
                        "dark-color-theme",
                    ),
                ] {
                    settings_target_anchor(ui, target, &mut settings_scroll_target);
                    let selected_name = color_theme_choice_label(edited.color_theme(appearance));
                    let imported_path = match edited.color_theme(appearance) {
                        ColorThemeChoice::Sublime(path) => Some(path.clone()),
                        ColorThemeChoice::Builtin(_) => None,
                    };
                    settings_control_row(ui, target.label(), |ui| {
                        ui.add_enabled_ui(theme_picker_enabled, |ui| {
                            let open_picker = matches!(
                                (appearance, self.snapshot_scene),
                                (
                                    egui::Theme::Light,
                                    Some(UiSnapshotScene::SettingsThemePicker)
                                ) | (
                                    egui::Theme::Dark,
                                    Some(UiSnapshotScene::SettingsDarkThemePicker)
                                )
                            );
                            if open_picker {
                                // `ComboBox` stores an already-hashed `IdSalt`, so use
                                // the same representation rather than hashing the raw
                                // string along a different ID path.
                                let id = ui.make_persistent_id(egui::IdSalt::new((
                                    picker_id,
                                    self.snapshot_scene,
                                )));
                                egui::Popup::open_id(ui.ctx(), id.with("popup"));
                            }
                            let choice = edited.color_theme_mut(appearance);
                            let picker =
                                egui::ComboBox::from_id_salt((picker_id, self.snapshot_scene))
                                    .width((ui.available_width() - 34.0).clamp(72.0, 220.0))
                                    .height(METRICS.settings.theme_picker_max_height)
                                    .selected_text(selected_name)
                                    .show_ui(ui, |ui| {
                                        show_theme_choices(ui, choice, appearance);
                                    })
                                    .response;
                            if let Some(path) = &imported_path {
                                settings_hover_text(picker, path.clone());
                            }
                            if crate::app::icons::action_button(ui, "Import…").clicked() {
                                self.actions.push(SettingsAction::ChooseTool(
                                    ToolPickerTarget::SublimeTheme {
                                        dark_mode: appearance == egui::Theme::Dark,
                                    },
                                ));
                            }
                        });
                    });
                }

                let (displayed_invert, displayed_hue_shift) = self.theme_override.as_ref().map_or(
                    (edited.theme_invert, edited.theme_hue_shift_degrees),
                    |profile| (profile.invert, profile.hue_shift_degrees),
                );
                settings_target_anchor(
                    ui,
                    SettingsTarget::InvertColors,
                    &mut settings_scroll_target,
                );
                settings_target_anchor(ui, SettingsTarget::HueShift, &mut settings_scroll_target);
                settings_target_anchor(
                    ui,
                    SettingsTarget::ThemeColors,
                    &mut settings_scroll_target,
                );
                // Capture themes intentionally ignore persisted color adjustments.
                let colors = if theme_overridden {
                    Default::default()
                } else {
                    edited.theme_colors
                };
                let mut transform = crate::theme_transform::ThemeTransform::new(
                    displayed_invert,
                    f32::from(displayed_hue_shift),
                )
                .with_colors(colors);
                let reveal_colors = std::mem::take(&mut self.state.colors_open)
                    || matches!(self.snapshot_scene, Some(UiSnapshotScene::SettingsColors));
                let colors = egui::CollapsingHeader::new("Color adjustments")
                    .id_salt("settings-colors")
                    .open(reveal_colors.then_some(true))
                    .show(ui, |ui| {
                        ui.add_enabled_ui(!theme_overridden, |ui| {
                            show_theme_color_controls(ui, &mut transform);
                        });
                    });
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("settings.colors.disclosure", &colors.header_response);
                let _ = colors;

                if !theme_overridden {
                    edited.theme_invert = transform.invert;
                    edited.theme_hue_shift_degrees = transform.hue_shift_degrees as i16;
                    edited.theme_colors = transform.colors;
                }
                if !deterministic_settings
                    && edited.interface_theme == InterfaceTheme::System
                    && system_theme.is_none()
                {
                    fallback_notice(
                        ui,
                        "Theme fallback",
                        "System appearance is unavailable; using the configured dark theme",
                    );
                }

                ui.separator();
                ui.strong("Page appearance");
                let page_width = ui.available_width();
                ui.horizontal_top(|ui| {
                    let controls_width = (page_width - 124.0).max(150.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(controls_width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            settings_target_anchor(
                                ui,
                                SettingsTarget::PageTheme,
                                &mut settings_scroll_target,
                            );
                            ui.horizontal_wrapped(|ui| {
                                for page in DocumentTheme::ALL {
                                    let response = ui.selectable_value(
                                        &mut edited.document_theme,
                                        page,
                                        page.label(),
                                    );
                                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                                    if ui.is_rect_visible(response.rect) {
                                        crate::desktop_test::observe(
                                            &format!("settings.page.{page:?}"),
                                            &response,
                                        );
                                    }
                                    let _ = response;
                                }
                            });
                            let background =
                                ui.checkbox(&mut edited.comfy_background, "Comfy background");
                            let text = ui.checkbox(&mut edited.comfy_text, "Comfy text");
                            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                            {
                                if ui.is_rect_visible(background.rect) {
                                    crate::desktop_test::observe("settings.comfy", &background);
                                }
                                if ui.is_rect_visible(text.rect) {
                                    crate::desktop_test::observe("settings.comfy.text", &text);
                                }
                            }
                            let _ = (background, text);
                            settings_target_anchor(
                                ui,
                                SettingsTarget::DarkImages,
                                &mut settings_scroll_target,
                            );
                            image_appearance_preference(ui, edited);
                        },
                    );
                    show_page_appearance_sample(ui, edited);
                });
                ui.separator();
                settings_target_anchor(
                    ui,
                    SettingsTarget::InterfaceScale,
                    &mut settings_scroll_target,
                );
                settings_target_anchor(
                    ui,
                    SettingsTarget::TitleBarMenus,
                    &mut settings_scroll_target,
                );
                settings_target_anchor(
                    ui,
                    SettingsTarget::FixedTabWidth,
                    &mut settings_scroll_target,
                );
                settings_control_row(ui, SettingsTarget::InterfaceScale.label(), |ui| {
                    ui.add(
                        egui::Slider::new(&mut edited.ui_scale_percent, 75..=150)
                            .suffix("%")
                            .clamping(egui::SliderClamping::Always),
                    );
                });
                settings_control_row(ui, "Tabs and menus", |ui| {
                    ui.checkbox(
                        &mut edited.titlebar_menus,
                        SettingsTarget::TitleBarMenus.label(),
                    );
                    ui.checkbox(
                        &mut edited.fixed_tab_width,
                        SettingsTarget::FixedTabWidth.label(),
                    );
                });
                settings_target_anchor(
                    ui,
                    SettingsTarget::CompactLayoutControls,
                    &mut settings_scroll_target,
                );
                let compact_layout = ui.checkbox(
                    &mut edited.compact_layout_controls,
                    SettingsTarget::CompactLayoutControls.label(),
                );
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("settings.compact_layout", &compact_layout);
                let _ = compact_layout;
                settings_target_anchor(
                    ui,
                    SettingsTarget::FloatingStatusHistory,
                    &mut settings_scroll_target,
                );
                let _floating_status = ui.checkbox(
                    &mut edited.floating_status_history,
                    SettingsTarget::FloatingStatusHistory.label(),
                );
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("settings.floating_status_history", &_floating_status);
                if edited.floating_status_history {
                    ui.indent("floating-status-options", |ui| {
                        let options = &mut edited.floating_status;
                        let field =
                            |ui: &mut egui::Ui, label: &str, value: &mut u8, range, unit: &str| {
                                let label = ui.label(label);
                                ui.add(egui::DragValue::new(value).range(range).suffix(unit))
                                    .labelled_by(label.id);
                            };
                        ui.horizontal_wrapped(|ui| {
                            field(ui, "Lines", &mut options.max_lines, 1..=12, "");
                            field(
                                ui,
                                "Max opacity",
                                &mut options.max_opacity_percent,
                                1..=100,
                                "%",
                            );
                        });
                        ui.horizontal_wrapped(|ui| {
                            field(ui, "Hold", &mut options.hold_seconds, 0..=60, " s");
                            field(ui, "Fade", &mut options.fade_seconds, 1..=30, " s");
                            field(ui, "Rise", &mut options.rise_px, 0..=32, " px");
                        });
                    });
                }
                settings_target_anchor(
                    ui,
                    SettingsTarget::StatusInput,
                    &mut settings_scroll_target,
                );
                ui.checkbox(
                    &mut edited.status_input,
                    SettingsTarget::StatusInput.label(),
                );
                settings_target_anchor(
                    ui,
                    SettingsTarget::ToolbarStyle,
                    &mut settings_scroll_target,
                );
                settings_control_row(ui, SettingsTarget::ToolbarStyle.label(), |ui| {
                    egui::ComboBox::from_id_salt("toolbar-style")
                        .selected_text(edited.toolbar_style.label())
                        .show_ui(ui, |ui| {
                            for style in crate::settings::ToolbarStyle::ALL {
                                ui.selectable_value(
                                    &mut edited.toolbar_style,
                                    style,
                                    style.label(),
                                );
                            }
                        });
                });
                settings_target_anchor(ui, SettingsTarget::UiFont, &mut settings_scroll_target);
                settings_target_anchor(
                    ui,
                    SettingsTarget::UiFontWeight,
                    &mut settings_scroll_target,
                );
                settings_control_row(ui, SettingsTarget::UiFont.label(), |ui| {
                    if let Some(selection) = show_font_family_picker(
                        ui,
                        "ui-font-family",
                        self.font_catalog,
                        edited.ui_font_path.as_deref(),
                        edited.ui_font_family.as_deref(),
                        if edited.ui_font_monospace {
                            "Editor font"
                        } else {
                            "System UI"
                        },
                        true,
                    ) {
                        match selection {
                            FontPickerSelection::Default => {
                                edited.ui_font_path = None;
                                edited.ui_font_family = None;
                                edited.ui_font_face_index = 0;
                                edited.ui_font_monospace = false;
                            }
                            FontPickerSelection::Editor => {
                                edited.ui_font_path = None;
                                edited.ui_font_family = None;
                                edited.ui_font_face_index = 0;
                                edited.ui_font_monospace = true;
                            }
                            FontPickerSelection::Family {
                                name,
                                path,
                                face_index,
                            } => {
                                edited.ui_font_path = Some(path);
                                edited.ui_font_family = Some(name);
                                edited.ui_font_face_index = face_index;
                                edited.ui_font_monospace = false;
                            }
                        }
                    }
                    if crate::app::icons::action_button(ui, "Choose…").clicked() {
                        self.actions
                            .push(SettingsAction::ChooseTool(ToolPickerTarget::UiFont));
                    }
                    ui.separator();
                    show_font_weight_control(
                        ui,
                        "ui-font-weight",
                        &mut edited.ui_font_weight,
                        &mut self.state.staged_ui_font_weight,
                        self.font_configuration.ui_weight_support.as_ref(),
                    );
                });
            }
            SettingsSection::Editor => {
                settings_target_anchor(ui, SettingsTarget::VimMode, &mut settings_scroll_target);
                let _vim = ui.checkbox(&mut edited.vim_mode, SettingsTarget::VimMode.label());
                let _bindings = settings_disclosure(
                    ui,
                    SettingsTarget::VimKeyBindings,
                    &mut settings_scroll_target,
                    |ui| super::settings_writing::vim_key_bindings(ui, edited, self.settings),
                );
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                {
                    crate::desktop_test::observe("settings.vim.enabled", &_vim);
                    crate::desktop_test::observe("settings.vim.bindings.panel", &_bindings);
                }
                settings_target_anchor(
                    ui,
                    SettingsTarget::EditorEffects,
                    &mut settings_scroll_target,
                );
                editor_effect_controls(ui, &mut edited.editor_effects);
                settings_target_anchor(
                    ui,
                    SettingsTarget::IndependentDividers,
                    &mut settings_scroll_target,
                );
                let dividers = ui.checkbox(&mut edited.independent_main_dividers, SettingsTarget::IndependentDividers.label())
                    .on_hover_text("Keep the code/preview divider in place when resizing Explorer. Disable to keep the code panel width fixed.");
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("settings.dividers", &dividers);
                let _ = dividers;
                ui.horizontal_wrapped(|ui| {
                    settings_target_anchor(
                        ui,
                        SettingsTarget::WrapLines,
                        &mut settings_scroll_target,
                    );
                    let _wrap =
                        ui.checkbox(&mut edited.line_wrap, SettingsTarget::WrapLines.label());
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    crate::desktop_test::observe("settings.editor.wrap", &_wrap);
                    settings_target_anchor(
                        ui,
                        SettingsTarget::LineNumbers,
                        &mut settings_scroll_target,
                    );
                    ui.checkbox(
                        &mut edited.line_numbers,
                        SettingsTarget::LineNumbers.label(),
                    );
                    settings_target_anchor(
                        ui,
                        SettingsTarget::StickyContextRows,
                        &mut settings_scroll_target,
                    );
                    ui.checkbox(
                        &mut edited.sticky_context_rows,
                        SettingsTarget::StickyContextRows.label(),
                    );
                    settings_target_anchor(
                        ui,
                        SettingsTarget::AutoSave,
                        &mut settings_scroll_target,
                    );
                    ui.checkbox(&mut edited.auto_save, SettingsTarget::AutoSave.label());
                    settings_target_anchor(
                        ui,
                        SettingsTarget::AutoSaveDelay,
                        &mut settings_scroll_target,
                    );
                    settings_slider_enabled(
                        ui,
                        SettingsTarget::AutoSaveDelay.label(),
                        edited.auto_save,
                        egui::Slider::new(&mut edited.auto_save_delay_ms, 250..=5_000)
                            .suffix(" ms")
                            .logarithmic(true),
                    );
                });
                settings_target_anchor(
                    ui,
                    SettingsTarget::ParkInactiveWindows,
                    &mut settings_scroll_target,
                );
                let _parking = ui.checkbox(
                    &mut edited.park_inactive_windows,
                    SettingsTarget::ParkInactiveWindows.label(),
                );
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("settings.park_inactive_windows", &_parking);
                settings_target_anchor(
                    ui,
                    SettingsTarget::ParkInactiveAfter,
                    &mut settings_scroll_target,
                );
                settings_control_row(ui, SettingsTarget::ParkInactiveAfter.label(), |ui| {
                    let as_seconds = |millis| f64::from(millis) / 1_000.0;
                    let limits = crate::settings::INACTIVE_PARKING_MS;
                    let mut seconds = as_seconds(edited.park_inactive_after_ms);
                    let timeout = ui.add_enabled(
                        edited.park_inactive_windows,
                        egui::DragValue::new(&mut seconds)
                            .range(as_seconds(*limits.start())..=as_seconds(*limits.end()))
                            .speed(0.5)
                            .suffix(" s"),
                    );
                    if timeout.changed() {
                        edited.park_inactive_after_ms = (seconds * 1_000.0).round() as u32;
                    }
                    ui.ctx().accesskit_node_builder(timeout.id, |node| {
                        node.set_label(SettingsTarget::ParkInactiveAfter.label());
                    });
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    crate::desktop_test::observe("settings.park_inactive_after_ms", &timeout);
                });
                settings_target_anchor(
                    ui,
                    SettingsTarget::IndentationGuides,
                    &mut settings_scroll_target,
                );
                ui.horizontal_wrapped(|ui| {
                    let _guides = ui.checkbox(&mut edited.indentation_guides, "Indentation guides");
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    crate::desktop_test::observe("settings.editor.guides", &_guides);
                    ui.label("Guide character");
                    let before = edited.indentation_guide_character.clone();
                    let response = ui.add(egui::TextEdit::singleline(&mut edited.indentation_guide_character).char_limit(1).desired_width(40.0));
                    if response.changed() && (edited.indentation_guide_character.chars().count() != 1 || edited.indentation_guide_character.chars().any(|c| c.is_control() || c.is_whitespace())) {
                        edited.indentation_guide_character = before;
                    }
                }).response.on_hover_text("Display-only lines at each indent level. Choose one visible character, e.g. │ or ┆. Saved whitespace is unchanged.");
                settings_target_anchor(
                    ui,
                    SettingsTarget::LocalUseHighlights,
                    &mut settings_scroll_target,
                );
                let _local_uses = ui.checkbox(&mut edited.highlight_local_uses, SettingsTarget::LocalUseHighlights.label())
                    .on_hover_text("Emphasize uses of names defined or changed in this document, including Typst bindings and TeX macros or environments. Declaration sites stay unchanged.");
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("settings.editor.local-uses", &_local_uses);
                settings_disclosure(
                    ui,
                    SettingsTarget::TextHighlights,
                    &mut settings_scroll_target,
                    |ui| {
                        ui.weak("Literal, case-sensitive matches in source. Later rows win on overlap. Unset colors follow the theme accent.");
                        super::settings_controls::show_text_highlight_editor(
                            ui,
                            &mut edited.highlight_rules,
                            &self.font_configuration.editor_weight_support,
                        );
                    },
                );
                settings_target_anchor(
                    ui,
                    SettingsTarget::AutoPairDelimiters,
                    &mut settings_scroll_target,
                );
                ui.checkbox(&mut edited.auto_pair_delimiters, SettingsTarget::AutoPairDelimiters.label())
                    .on_hover_text("Pair delimiters, complete TeX environments on Enter and surround selections. Paste stays unchanged.");
                settings_target_anchor(
                    ui,
                    SettingsTarget::Indentation,
                    &mut settings_scroll_target,
                );
                ui.horizontal(|ui| {
                    ui.label(SettingsTarget::Indentation.label());
                    let mut spaces = edited.indent_spaces != 0;
                    ui.checkbox(&mut spaces, "Spaces");
                    if spaces {
                        if edited.indent_spaces == 0 {
                            edited.indent_spaces = 2;
                        }
                        ui.add(egui::DragValue::new(&mut edited.indent_spaces).range(1..=16));
                    } else {
                        edited.indent_spaces = 0;
                        ui.label("Tab character");
                    }
                });
                settings_target_anchor(
                    ui,
                    SettingsTarget::GitDiffStyle,
                    &mut settings_scroll_target,
                );
                ui.horizontal_wrapped(|ui| {
                    theme::apply_compact_control_spacing(ui);
                    ui.label(RichText::new(SettingsTarget::GitDiffStyle.label()).strong());
                    for style in GitDiffStyle::ALL {
                        ui.selectable_value(&mut edited.git_diff_style, style, style.label());
                    }
                });
                settings_target_anchor(
                    ui,
                    SettingsTarget::RainbowBrackets,
                    &mut settings_scroll_target,
                );
                show_bracket_controls(ui, &mut edited.rainbow_brackets);
                settings_target_anchor(ui, SettingsTarget::CodeFont, &mut settings_scroll_target);
                settings_target_anchor(
                    ui,
                    SettingsTarget::CodeFontWeight,
                    &mut settings_scroll_target,
                );
                settings_control_row(ui, SettingsTarget::CodeFont.label(), |ui| {
                    if let Some(selection) = show_font_family_picker(
                        ui,
                        "code-font-family",
                        self.font_catalog,
                        edited.code_font_path.as_deref(),
                        edited.code_font_family.as_deref(),
                        "System monospace",
                        false,
                    ) {
                        match selection {
                            FontPickerSelection::Default | FontPickerSelection::Editor => {
                                edited.code_font_path = None;
                                edited.code_font_family = None;
                                edited.code_font_face_index = 0;
                            }
                            FontPickerSelection::Family {
                                name,
                                path,
                                face_index,
                            } => {
                                edited.code_font_path = Some(path);
                                edited.code_font_family = Some(name);
                                edited.code_font_face_index = face_index;
                            }
                        }
                    }
                    if crate::app::icons::action_button(ui, "Choose…").clicked() {
                        self.actions
                            .push(SettingsAction::ChooseTool(ToolPickerTarget::CodeFont));
                    }
                    ui.separator();
                    show_font_weight_control(
                        ui,
                        "code-font-weight",
                        &mut edited.code_font_weight,
                        &mut self.state.staged_code_font_weight,
                        self.font_configuration.code_weight_support.as_ref(),
                    );
                    if self.font_catalog_scanning {
                        ui.label(RichText::new("Scanning fonts…").weak());
                    } else if !self.font_catalog.workspace_directories().is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "{} workspace font folder{}",
                                self.font_catalog.workspace_directories().len(),
                                if self.font_catalog.workspace_directories().len() == 1 {
                                    ""
                                } else {
                                    "s"
                                }
                            ))
                            .weak(),
                        );
                    }
                });
                settings_target_anchor(
                    ui,
                    SettingsTarget::ExplorerOrder,
                    &mut settings_scroll_target,
                );
                show_explorer_order_controls(ui, &mut edited.explorer_order);
                settings_target_anchor(ui, SettingsTarget::HoverDelay, &mut settings_scroll_target);
                settings_control_row(ui, SettingsTarget::HoverDelay.label(), |ui| {
                    ui.add(
                        egui::DragValue::new(&mut edited.hover_delay_ms)
                            .range(0..=2_000)
                            .speed(10)
                            .suffix(" ms"),
                    );
                });
            }
            SettingsSection::CommentControls => {
                settings_target_anchor(
                    ui,
                    SettingsTarget::CommentControls,
                    &mut settings_scroll_target,
                );
                comment_control_preferences(
                    ui,
                    &mut edited.comment_controls,
                    &mut self.state.comment_controls_draft,
                );
            }
            SettingsSection::Grammar => {
                let reveal_harper = matches!(
                    settings_scroll_target,
                    Some(
                        SettingsTarget::EnglishGrammar
                            | SettingsTarget::HarperRules
                            | SettingsTarget::HarperCapitalizedNames
                    )
                );
                settings_target_anchor(
                    ui,
                    SettingsTarget::EnglishGrammar,
                    &mut settings_scroll_target,
                );
                let harper = ui
                    .horizontal_wrapped(|ui| {
                        let response = ui.checkbox(
                            &mut edited.english_grammar,
                            SettingsTarget::EnglishGrammar.label(),
                        );
                        super::tool_reference::controls(
                            ui,
                            crate::tool_reference::ReferenceId::Harper,
                            true,
                            self.settings,
                        );
                        response
                    })
                    .inner;
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("settings.harper.enabled", &harper);
                #[cfg(not(all(feature = "desktop-ui-tests", target_os = "macos")))]
                let _ = harper;
                let harper_setup = egui::CollapsingHeader::new("Harper configuration")
                    .open(reveal_harper.then_some(true))
                    .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Harper language");
                        for language in crate::settings::WritingLanguage::ALL {
                            ui.selectable_value(&mut edited.writing_language, language, language.label());
                        }
                    });
                    settings_target_anchor(
                        ui,
                        SettingsTarget::HarperCapitalizedNames,
                        &mut settings_scroll_target,
                    );
                    let names = ui.checkbox(
                        &mut edited.harper_ignore_capitalized_names,
                        SettingsTarget::HarperCapitalizedNames.label(),
                    );
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    crate::desktop_test::observe("settings.harper.ignore_names", &names);
                    #[cfg(not(all(feature = "desktop-ui-tests", target_os = "macos")))]
                    let _ = names;
                    ui.label(
                        RichText::new("Leray, MacDonald — spelling only. Sentence-initial words and grammar stay checked.")
                            .weak(),
                    );
                    settings_target_anchor(
                        ui,
                        SettingsTarget::HarperRules,
                        &mut settings_scroll_target,
                    );
                    super::settings_writing::harper_rules(ui, edited, self.settings);
                    });
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe(
                    "settings.harper.setup",
                    &harper_setup.header_response,
                );
                #[cfg(not(all(feature = "desktop-ui-tests", target_os = "macos")))]
                let _ = harper_setup;
                settings_target_anchor(ui, SettingsTarget::Ltex, &mut settings_scroll_target);
                super::settings_writing::ltex(
                    ui,
                    edited,
                    self.settings,
                    self.actions,
                    self.status.resource_repair_busy,
                    self.status.resource_repair_component
                        == Some(crate::resource_repair::Component::Ltex),
                    self.status.resource_repair_status.as_deref(),
                );
                settings_target_anchor(
                    ui,
                    SettingsTarget::HarperDictionary,
                    &mut settings_scroll_target,
                );
                let mut dictionary = self
                    .state
                    .harper_dictionary_draft
                    .take()
                    .filter(|(base, _)| base == &edited.harper_dictionary)
                    .map(|(_, text)| text)
                    .unwrap_or_else(|| edited.harper_dictionary.clone());
                let input = self.state.dictionary_selection.show(
                    ui,
                    &mut dictionary,
                    &self.status.spelling_words,
                );
                if input.valid && input.changed {
                    edited.harper_dictionary.clone_from(&dictionary);
                    crate::writing::alphabetize_dictionary(&mut edited.harper_dictionary);
                }
                // Keep the typed order while the caret is active. Persist the
                // sorted list and show that order as soon as focus leaves.
                if !input.valid || (input.focused && dictionary != edited.harper_dictionary) {
                    self.state.harper_dictionary_draft =
                        Some((edited.harper_dictionary.clone(), dictionary));
                }
                settings_target_anchor(
                    ui,
                    SettingsTarget::TexProseRules,
                    &mut settings_scroll_target,
                );
                super::settings_writing::prose_rules(ui, edited, self.settings);
                settings_target_anchor(
                    ui,
                    SettingsTarget::LiquidGrammar,
                    &mut settings_scroll_target,
                );
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(SettingsTarget::LiquidGrammar.label()).strong());
                    super::tool_reference::button(
                        ui,
                        crate::tool_reference::ReferenceId::Liquid,
                        true,
                    );
                    let download = ui.add_enabled(
                        !self.status.resource_repair_busy,
                        egui::Button::new("Download Liquid"),
                    );
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    crate::desktop_test::observe("settings.liquid.download", &download);
                    if download.clicked() {
                        self.actions.push(SettingsAction::DownloadLiquid);
                    }
                    let repair_active = self.status.resource_repair_component
                        == Some(crate::resource_repair::Component::Liquid);
                    if self.status.resource_repair_busy && repair_active {
                        let cancel = ui.small_button("Cancel");
                        cancel.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                true,
                                "Cancel Liquid download",
                            )
                        });
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        crate::desktop_test::observe("settings.liquid.cancel_download", &cancel);
                        if cancel.clicked() {
                            self.actions.push(SettingsAction::CancelResourceRepair);
                        }
                    }
                    if repair_active
                        && let Some(status) = self.status.resource_repair_status.as_deref()
                    {
                        ui.weak(status);
                    }
                });
                ui.label("Select text, right-click → Check selection with Liquid. Review changes before applying.");
                ui.weak("Downloads automatically on first use. Later checks work offline.");
                liquid_runtime_controls(ui, edited, self.settings);
                liquid_input_controls(ui, &mut edited.liquid_input);
            }
            SettingsSection::Autofixing => {
                settings_target_anchor(ui, SettingsTarget::Autofix, &mut settings_scroll_target);
                settings_disclosure(
                    ui,
                    SettingsTarget::QuickFixKeys,
                    &mut settings_scroll_target,
                    |ui| {
                        quick_fix_keys(ui, edited);
                    },
                );
                tex_autofix_preferences(ui, edited);
                settings_target_anchor(ui, SettingsTarget::LiquidFix, &mut settings_scroll_target);
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.strong(SettingsTarget::LiquidFix.label());
                    let download = ui.add_enabled(
                        !self.status.resource_repair_busy,
                        egui::Button::new("Download fix model"),
                    );
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    crate::desktop_test::observe("settings.diagnostic_fix.download", &download);
                    if download.clicked() {
                        self.actions.push(SettingsAction::DownloadDiagnosticFix);
                    }
                    let repair_active = self.status.resource_repair_component
                        == Some(crate::resource_repair::Component::DiagnosticFix);
                    if self.status.resource_repair_busy && repair_active {
                        let cancel = ui.small_button("Cancel");
                        cancel.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                true,
                                "Cancel fix model download",
                            )
                        });
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        crate::desktop_test::observe(
                            "settings.diagnostic_fix.cancel_download",
                            &cancel,
                        );
                        if cancel.clicked() {
                            self.actions.push(SettingsAction::CancelResourceRepair);
                        }
                    }
                    if repair_active
                        && let Some(status) = self.status.resource_repair_status.as_deref()
                    {
                        ui.weak(status);
                    }
                });
                ui.weak("LFM3 1.7B · about 1.1 GB");
                ui.label("Right-click a diagnostic → Suggest fix. Downloads on first use; review changes before accepting.");
                liquid_runtime_controls(ui, edited, self.settings);
            }
            SettingsSection::Writing => {
                settings_target_anchor(
                    ui,
                    SettingsTarget::Handwriting,
                    &mut settings_scroll_target,
                );
                crate::handwriting::settings_ui(ui, &mut edited.handwriting);
                settings_target_anchor(
                    ui,
                    SettingsTarget::UnicodeWarnings,
                    &mut settings_scroll_target,
                );
                ui.checkbox(
                    &mut edited.unicode_warnings,
                    SettingsTarget::UnicodeWarnings.label(),
                );
                settings_target_anchor(
                    ui,
                    SettingsTarget::AsciiPunctuation,
                    &mut settings_scroll_target,
                );
                let ascii = ui.checkbox(
                    &mut edited.ascii_punctuation,
                    SettingsTarget::AsciiPunctuation.label(),
                );
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("settings.editor.ascii", &ascii);
                #[cfg(not(all(feature = "desktop-ui-tests", target_os = "macos")))]
                let _ = ascii;
                settings_target_anchor(
                    ui,
                    SettingsTarget::AutoFormatMath,
                    &mut settings_scroll_target,
                );
                let _math_format = ui.checkbox(&mut edited.format_after_math_conversion, SettingsTarget::AutoFormatMath.label())
                    .on_hover_text("Format the document after switching inline/display math. Uses the selected formatter and ordinary auto-save settings.");
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("settings.editor.math_format", &_math_format);
                settings_target_anchor(
                    ui,
                    SettingsTarget::MitexDollars,
                    &mut settings_scroll_target,
                );
                ui.checkbox(
                    &mut edited.mitex_auto_enable,
                    SettingsTarget::MitexDollars.label(),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label("MiTeX version");
                    ui.add(egui::TextEdit::singleline(&mut edited.mitex_version).desired_width(65.0))
                        .on_hover_text("Pinned package version used when enabling TeX mode. Existing imports are not rewritten.");
                });
                ui.label("$x$ → mi · $ x $ → mitex. Native Typst math prevents enabling.");
            }
            SettingsSection::Preview => {
                settings_target_anchor(
                    ui,
                    SettingsTarget::PreviewBackend,
                    &mut settings_scroll_target,
                );
                ui.horizontal_wrapped(|ui| {
                    for preference in PreviewPreference::ALL {
                        let _response = ui.selectable_value(
                            &mut edited.preview_preference,
                            preference,
                            preference.label(),
                        )
                        .on_hover_text(match preference {
                            PreviewPreference::Interactive => "Tinymist provides interactive Typst preview and source navigation. TeX and opened PDFs always use PDFium. Errors do not switch renderers.",
                            PreviewPreference::InteractivePartial => "Default Typst viewer: render the visible area and a nearby buffer, refilling as you scroll. The complete Tinymist renderer remains a separate option. TeX and opened PDFs always use PDFium.",
                            PreviewPreference::Pdfium => "PDFium displays compiled documents and opened PDFs, retaining the previous page while an update renders.",
                        });
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        if ui.is_rect_visible(_response.rect) {
                            crate::desktop_test::observe(&format!("settings.backend.{preference:?}"), &_response);
                        }
                    }
                    ui.separator();
                    settings_inline_value(
                        ui,
                        "Effective",
                        if deterministic_settings {
                            "Interactive"
                        } else {
                            self.status.backend_label
                        },
                    );
                });
                ui.label("TeX and opened PDFs always use PDFium.");
                if !deterministic_settings
                    && let Some(reason) = self.status.preview_failure.as_ref()
                {
                    ui.colored_label(ui.visuals().error_fg_color, reason);
                }
                settings_target_anchor(
                    ui,
                    SettingsTarget::PreviewZoomSnapshot,
                    &mut settings_scroll_target,
                );
                let _snapshot_response = ui.add_enabled(cfg!(target_os = "macos"), egui::Checkbox::new(
                    &mut edited.preview_zoom_snapshot, SettingsTarget::PreviewZoomSnapshot.label(),
                )).on_hover_text("Scale a cached, higher-resolution viewport image while Tinymist redraws, then reveal the sharp preview. Works with both Tinymist modes on macOS. Keeps one image in memory, capped at four million pixels.");
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                if ui.is_rect_visible(_snapshot_response.rect) {
                    crate::desktop_test::observe(
                        "settings.preview.zoom_snapshot",
                        &_snapshot_response,
                    );
                }
                settings_target_anchor(
                    ui,
                    SettingsTarget::PreviewFollowEdits,
                    &mut settings_scroll_target,
                );
                ui.checkbox(
                    &mut edited.preview_follow_edits,
                    SettingsTarget::PreviewFollowEdits.label(),
                );
                settings_target_anchor(
                    ui,
                    SettingsTarget::TexPreviewFollowEdits,
                    &mut settings_scroll_target,
                );
                let _tex_follow_response = ui.checkbox(
                    &mut edited.tex_preview_follow_edits,
                    SettingsTarget::TexPreviewFollowEdits.label(),
                );
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                if ui.is_rect_visible(_tex_follow_response.rect) {
                    crate::desktop_test::observe(
                        "settings.preview.tex_follow_edits",
                        &_tex_follow_response,
                    );
                }
                if !deterministic_settings
                    && self.status.requested_backend.is_interactive()
                    && !self.status.interactive_active
                    && crate::app::icons::action_button(ui, "Retry Tinymist").clicked()
                {
                    self.actions.push(SettingsAction::RetryTinymist);
                }
                settings_target_anchor(
                    ui,
                    SettingsTarget::PreviewJump,
                    &mut settings_scroll_target,
                );
                ui.checkbox(
                    &mut edited.preview_reading_mode,
                    "Pause editor services after 60 minutes in Preview layout",
                );
                settings_control_row(ui, "Preview → source gesture", |ui| {
                    egui::ComboBox::from_id_salt("preview-source-trigger")
                        .width(
                            ui.available_width()
                                .min(METRICS.settings.source_preview_trigger_width),
                        )
                        .selected_text(edited.preview_source_trigger.label())
                        .show_ui(ui, |ui| {
                            for trigger in SourcePreviewTrigger::ALL {
                                ui.selectable_value(
                                    &mut edited.preview_source_trigger,
                                    trigger,
                                    trigger.label(),
                                );
                            }
                        });
                });
                settings_control_row(ui, SettingsTarget::PreviewJump.label(), |ui| {
                    egui::ComboBox::from_id_salt("source-preview-trigger")
                        .width(
                            ui.available_width()
                                .min(METRICS.settings.source_preview_trigger_width),
                        )
                        .selected_text(edited.source_preview_trigger.label())
                        .show_ui(ui, |ui| {
                            for trigger in SourcePreviewTrigger::ALL {
                                ui.selectable_value(
                                    &mut edited.source_preview_trigger,
                                    trigger,
                                    trigger.label(),
                                );
                            }
                        });
                });
            }
            SettingsSection::TypstTools | SettingsSection::TexTools => {
                let typst = self.state.category == SettingsSection::TypstTools;
                if typst {
                    let staged_typst = self.typst_tool;
                    settings_target_anchor(
                        ui,
                        SettingsTarget::TypstCompiler,
                        &mut settings_scroll_target,
                    );
                    if tool_preference_editor(
                        ui,
                        SettingsTarget::TypstCompiler.label(),
                        &mut edited.typst,
                        staged_typst,
                        deterministic_settings,
                        self.settings,
                    ) {
                        self.actions
                            .push(SettingsAction::ChooseTool(ToolPickerTarget::Typst));
                    }
                    if !deterministic_settings && let Some(reason) = &staged_typst.fallback_reason {
                        fallback_notice(ui, "Binary fallback active", reason);
                    }
                    ui.add_space(METRICS.settings.tool_gap);
                    let staged_tinymist = self.tinymist_tool;
                    settings_target_anchor(
                        ui,
                        SettingsTarget::TinymistLanguageServer,
                        &mut settings_scroll_target,
                    );
                    if tool_preference_editor(
                        ui,
                        SettingsTarget::TinymistLanguageServer.label(),
                        &mut edited.tinymist,
                        staged_tinymist,
                        deterministic_settings,
                        self.settings,
                    ) {
                        self.actions
                            .push(SettingsAction::ChooseTool(ToolPickerTarget::Tinymist));
                    }
                    if !deterministic_settings
                        && let Some(reason) = &staged_tinymist.fallback_reason
                    {
                        fallback_notice(ui, "Binary fallback active", reason);
                    }
                    configuration_editor(
                        ui,
                        crate::toolchain::ToolKind::Tinymist,
                        &mut edited.tinymist_configuration,
                        self.settings,
                        None,
                        &mut settings_scroll_target,
                    );
                    let reveal_markdown =
                        settings_scroll_target == Some(SettingsTarget::MarkdownPreamble);
                    settings_target_anchor(
                        ui,
                        SettingsTarget::MarkdownPreamble,
                        &mut settings_scroll_target,
                    );
                    show_markdown_preamble(
                        ui,
                        &mut edited.markdown_preamble,
                        self.settings,
                        reveal_markdown,
                    );
                    settings_target_anchor(
                        ui,
                        SettingsTarget::BrowseTypstPackages,
                        &mut settings_scroll_target,
                    );
                    if ui
                        .button(SettingsTarget::BrowseTypstPackages.label())
                        .clicked()
                    {
                        self.actions.push(SettingsAction::ShowPackages);
                    }
                } else {
                    settings_target_anchor(
                        ui,
                        SettingsTarget::TexServices,
                        &mut settings_scroll_target,
                    );
                    ui.scope(|ui| {
                        settings_target_anchor(
                            ui,
                            SettingsTarget::TexNumberHints,
                            &mut settings_scroll_target,
                        );
                        show_tex_number_hint_placement(ui, &mut edited.tex_number_hint_placement);
                        for (target, preference) in [
                            (
                                SettingsTarget::TexCitationSummaries,
                                &mut edited.tex_inline_hints.citation_summaries,
                            ),
                            (
                                SettingsTarget::TexLabelCounts,
                                &mut edited.tex_inline_hints.label_counts,
                            ),
                            (
                                SettingsTarget::TexResolvedPaths,
                                &mut edited.tex_inline_hints.resolved_paths,
                            ),
                        ] {
                            settings_target_anchor(ui, target, &mut settings_scroll_target);
                            ui.checkbox(preference, target.label());
                        }
                        settings_disclosure(
                            ui,
                            SettingsTarget::TexLabelPrefixes,
                            &mut settings_scroll_target,
                            |ui| {
                                let prefixes = &mut edited.tex_label_prefixes;
                                if ui.button("Reset label prefixes").clicked() {
                                    *prefixes = Default::default();
                                }
                                egui::Grid::new("tex-label-prefixes").show(ui, |ui| {
                                    for &kind in crate::tex::labels::Kind::ALL {
                                        let label = ui.label(kind.title());
                                        ui.add(
                                            egui::TextEdit::singleline(prefixes.get_mut(kind))
                                                .desired_width(100.0),
                                        )
                                        .labelled_by(label.id);
                                        ui.end_row();
                                    }
                                });
                            },
                        );
                        settings_disclosure(
                            ui,
                            SettingsTarget::BibtexEditor,
                            &mut settings_scroll_target,
                            |ui| {
                                ui.checkbox(
                                    &mut edited.bibliography.format_on_manual_save,
                                    "Format BibTeX on manual save",
                                );
                                ui.checkbox(
                                    &mut edited.bibliography.lint,
                                    "Check BibTeX syntax and citation keys",
                                );
                                ui.checkbox(
                                    &mut edited.bibliography.sort_entries,
                                    "Sort entries by citation key when formatting",
                                );
                                ui.checkbox(
                                    &mut edited.bibliography.sort_fields,
                                    "Sort fields by name when formatting",
                                );
                            },
                        );
                        if show_tex_preferences(
                            ui,
                            &mut edited.tex,
                            self.tex_tools,
                            self.settings,
                            &mut settings_scroll_target,
                        ) {
                            self.actions.push(SettingsAction::ClearBiberCache);
                        }
                        for (kind, preference, resolution) in [
                            (
                                crate::toolchain::ToolKind::Tectonic,
                                &mut edited.tex.tectonic,
                                &self.tex_tools.tectonic,
                            ),
                            (
                                crate::toolchain::ToolKind::Texlab,
                                &mut edited.tex.texlab,
                                &self.tex_tools.texlab,
                            ),
                            (
                                crate::toolchain::ToolKind::Badness,
                                &mut edited.tex.badness,
                                &self.tex_tools.badness,
                            ),
                            (
                                crate::toolchain::ToolKind::TexFmt,
                                &mut edited.tex.tex_fmt,
                                &self.tex_tools.tex_fmt,
                            ),
                        ] {
                            if tool_preference_editor(
                                ui,
                                kind.label(),
                                preference,
                                resolution,
                                deterministic_settings,
                                self.settings,
                            ) {
                                self.actions
                                    .push(SettingsAction::ChooseTool(ToolPickerTarget::Tex(kind)));
                            }
                            if !deterministic_settings
                                && let Some(reason) = &resolution.fallback_reason
                            {
                                fallback_notice(ui, kind.label(), reason);
                            }
                        }
                        settings_target_anchor(
                            ui,
                            SettingsTarget::LatexdiffSettings,
                            &mut settings_scroll_target,
                        );
                        ui.horizontal_wrapped(|ui| {
                            super::tool_reference::controls(
                                ui,
                                crate::tool_reference::ReferenceId::Latexdiff,
                                false,
                                self.settings,
                            );
                            ui.strong("LaTeXdiff");
                            super::tool_reference::button_named(
                                ui,
                                crate::tool_reference::ReferenceId::Texdoc,
                                false,
                                "TeXdoc reference",
                            );
                        });
                        super::latexdiff::preferences(ui, &mut edited.latexdiff);
                        configuration_editor(
                            ui,
                            crate::toolchain::ToolKind::Texlab,
                            &mut edited.tex.texlab_configuration,
                            self.settings,
                            Some(&mut edited.tex.texlab_ignored_codes),
                            &mut settings_scroll_target,
                        );
                        configuration_editor(
                            ui,
                            crate::toolchain::ToolKind::Badness,
                            &mut edited.tex.badness_configuration,
                            self.settings,
                            Some(&mut edited.tex.badness_ignored_codes),
                            &mut settings_scroll_target,
                        );
                    });
                }
                ui.separator();
                ui.small(if typst {
                    "Shared with TeX tools"
                } else {
                    "Shared with Typst tools"
                });
                settings_target_anchor(
                    ui,
                    SettingsTarget::RefreshBinaryStatus,
                    &mut settings_scroll_target,
                );
                if ui
                    .button(SettingsTarget::RefreshBinaryStatus.label())
                    .clicked()
                {
                    self.actions.push(SettingsAction::RefreshTools);
                    ui.ctx().request_repaint();
                }
                ui.separator();
                ui.strong("Service status");
                let status = if deterministic_settings {
                    format!("{} (deterministic QA build)", crate::build_info::APP_NAME)
                } else {
                    crate::build_info::version().to_owned()
                };
                ui.add(egui::Label::new(status).wrap());
                settings_target_anchor(
                    ui,
                    SettingsTarget::ToolchainStatus,
                    &mut settings_scroll_target,
                );
                ui.horizontal_wrapped(|ui| {
                    let syntax_color = success_color(ui.ctx());
                    if deterministic_settings {
                        for name in ["Editing", "LSP", "Interactive", "PDF", "Rendering", "Links"] {
                            show_status_chip(ui, name, "Ready", "Ready", syntax_color);
                        }
                    } else {
                        let capabilities = &self.status.capabilities;
                        show_service_status_chip(ui, "Editing", &capabilities.editing);
                        show_service_status_chip(ui, "LSP", &capabilities.lsp);
                        show_service_status_chip(
                            ui,
                            "Interactive",
                            &capabilities.interactive_preview,
                        );
                        show_service_status_chip(ui, "PDF", &capabilities.pdf_generation);
                        show_service_status_chip(ui, "Rendering", &capabilities.pdf_rendering);
                        show_service_status_chip(ui, "Links", &capabilities.link_extraction);
                    }
                });
                settings_target_anchor(
                    ui,
                    SettingsTarget::ProjectRoot,
                    &mut settings_scroll_target,
                );
                settings_value_row(
                    ui,
                    SettingsTarget::ProjectRoot.label(),
                    &if deterministic_settings {
                        "Theme gallery workspace".to_owned()
                    } else {
                        self.project_root.display().to_string()
                    },
                );
                settings_target_anchor(
                    ui,
                    SettingsTarget::UiScreenshots,
                    &mut settings_scroll_target,
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(SettingsTarget::UiScreenshots.label()).strong());
                    if crate::app::icons::action_button(ui, "Main").clicked() {
                        self.captures.queue("main", "main");
                    }
                    if crate::app::icons::action_button(ui, "Settings").clicked() {
                        self.captures.queue("settings", "settings");
                    }
                    if crate::app::icons::action_button(ui, "Both").clicked() {
                        self.captures.queue("main", "main");
                        self.captures.queue("settings", "settings");
                    }
                    let screenshot_shortcut = edited
                        .effective_shortcuts()
                        .display(ShortcutAction::CaptureUi)
                        .unwrap_or_else(|| "Unassigned".to_owned());
                    settings_hover_text(
                        ui.label(
                            RichText::new(screenshot_shortcut)
                                .size(theme::TYPE.supporting)
                                .weak(),
                        ),
                        format!(
                            "App-window-only PNGs are saved under {}",
                            self.captures.output_directory().display()
                        ),
                    );
                });
            }
            SettingsSection::Resources => {
                settings_target_anchor(ui, SettingsTarget::Downloads, &mut settings_scroll_target);
                self.state.resources.show(
                    ui,
                    edited,
                    self.status.resource_repair_busy,
                    self.actions,
                );
            }
            SettingsSection::Shortcuts => {
                settings_target_anchor(
                    ui,
                    SettingsTarget::KeyboardShortcuts,
                    &mut settings_scroll_target,
                );
                ui.horizontal_wrapped(|ui| {
                    theme::apply_compact_control_spacing(ui);
                    ui.label(RichText::new("Keyboard").strong());
                    if ui
                        .button(SettingsTarget::KeyboardShortcuts.label())
                        .clicked()
                    {
                        self.actions.push(SettingsAction::ShowShortcuts);
                    }
                    ui.label(
                        RichText::new(
                            "All application, editor, build, preview, and window bindings",
                        )
                        .size(theme::TYPE.supporting)
                        .weak(),
                    );
                });
            }
            SettingsSection::Snippets => {
                settings_target_anchor(ui, SettingsTarget::Snippets, &mut settings_scroll_target);
                let snippets = ui.button("Edit snippets…");
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("settings.snippets.open", &snippets);
                if snippets.clicked() {
                    self.actions.push(SettingsAction::ShowSnippets);
                }
                if let Some(selection) =
                    super::settings_snippets::library(ui, &mut self.state.snippet_library, edited)
                {
                    self.actions.push(SettingsAction::EditSnippet(selection));
                }
            }
            SettingsSection::Templates => {
                settings_target_anchor(ui, SettingsTarget::Templates, &mut settings_scroll_target);
                ui.scope(|ui| {
                    ui.weak("These templates appear in New from template. Changes are saved with Settings.");
                    let mut remove = None;
                    for (index, template) in edited.templates.iter_mut().enumerate() {
                        ui.push_id(("template", index), |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Name"); ui.text_edit_singleline(&mut template.name);
                                if ui.small_button("Remove").clicked() { remove = Some(index); }
                            });
                            ui.horizontal(|ui| {
                                ui.selectable_value(&mut template.language, crate::document_templates::Language::Typst, "Typst");
                                ui.selectable_value(&mut template.language, crate::document_templates::Language::Tex, "TeX");
                            });
                            super::code_editor::editor(ui, "template-source", &mut template.source, template.language.extension(), self.settings, 8);
                            ui.separator();
                        });
                    }
                    if let Some(index) = remove { edited.templates.remove(index); }
                    if ui.button("Add template").clicked() { edited.templates.push(crate::document_templates::Template {name:"New template".into(), language:crate::document_templates::Language::Typst, source:String::new()}); }
                    if ui.button("Restore default templates").clicked() { edited.templates = crate::document_templates::defaults(); }
                });
            }
        }
        settings_scroll_target
    }
}

struct CommentControlsDraft {
    observed: crate::comment_controls::Settings,
    value: crate::comment_controls::Settings,
}

impl CommentControlsDraft {
    fn refresh(&mut self, configured: &crate::comment_controls::Settings) {
        if self.observed != *configured {
            // A settings publication acknowledges our edit or replaces it
            // with a newer JSON/sibling-window edit. Invalid local text never
            // prevents an explicit external settings change from appearing.
            if self.value != *configured {
                self.value = configured.clone();
            }
            self.observed = configured.clone();
        }
    }

    fn apply_valid(&self, configured: &mut crate::comment_controls::Settings) {
        if self.value.validate().is_ok() && self.value != *configured {
            *configured = self.value.clone();
        }
    }
}

fn comment_control_preferences(
    ui: &mut egui::Ui,
    configured: &mut crate::comment_controls::Settings,
    state: &mut Option<CommentControlsDraft>,
) {
    let draft = state.get_or_insert_with(|| CommentControlsDraft {
        observed: configured.clone(),
        value: configured.clone(),
    });
    draft.refresh(configured);
    let reset = ui.button("Reset comment controls");
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    if ui.is_rect_visible(reset.rect) {
        crate::desktop_test::observe("settings.comments.reset", &reset);
    }
    if reset.clicked() {
        draft.value = crate::comment_controls::Settings::default();
    }
    ui.label("Standalone comments: %ttt:off in TeX or //ttt:off in Typst. Whitespace is ignored. Off disables; on resumes.");
    if let Err(error) = draft.value.validate() {
        let response = ui.colored_label(ui.visuals().error_fg_color, error);
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        if ui.is_rect_visible(response.rect) {
            crate::desktop_test::observe("settings.comments.error", &response);
        }
        let _ = response;
    }
    for (name, id, markers) in [
        ("Both", "both", &mut draft.value.both),
        ("Formatting", "formatting", &mut draft.value.formatting),
        ("Diagnostics", "diagnostics", &mut draft.value.diagnostics),
    ] {
        ui.push_id(id, |ui| {
            ui.strong(name);
            for (switch, value) in [("off", &mut markers.off), ("on", &mut markers.on)] {
                let label = format!("{name} {switch} marker");
                settings_control_row(ui, &format!("{switch} marker"), |ui| {
                    let field = ui.add(
                        egui::TextEdit::singleline(value)
                            .id_salt(switch)
                            .desired_width(ui.available_width().max(1.0)),
                    );
                    field.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, &label)
                    });
                    if field.changed() {
                        // Invalid drafts do not publish settings, so explicitly
                        // update feedback above the rows after this input frame.
                        ui.ctx().request_repaint();
                    }
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    if ui.is_rect_visible(field.rect) {
                        crate::desktop_test::observe(
                            &format!("settings.comments.{id}.{switch}"),
                            &field,
                        );
                    }
                });
            }
        });
    }
    draft.apply_valid(configured);
}

fn reveal_animation_controls(ui: &mut egui::Ui, label: &str, animation: &mut RevealAnimation) {
    ui.push_id(label, |ui| {
        ui.horizontal_wrapped(|ui| {
            let enabled = ui.checkbox(&mut animation.enabled, label);
            let style = egui::ComboBox::from_id_salt("style")
                .width(94.0)
                .selected_text(animation.style.label())
                .show_ui(ui, |ui| {
                    for value in RevealStyle::ALL {
                        ui.selectable_value(&mut animation.style, value, value.label());
                    }
                })
                .response
                .labelled_by(enabled.id);
            let duration_label = ui.label("Duration");
            let duration = ui
                .add(
                    egui::DragValue::new(&mut animation.duration_ms)
                        .range(250..=2000)
                        .speed(25)
                        .suffix(" ms"),
                )
                .labelled_by(duration_label.id);
            let size_label = ui.label("Size");
            let size = ui
                .add(
                    egui::DragValue::new(&mut animation.size_percent)
                        .range(50..=200)
                        .speed(5)
                        .suffix("%"),
                )
                .labelled_by(size_label.id);
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            for (name, response) in [
                ("enabled", &enabled),
                ("style", &style),
                ("duration", &duration),
                ("size", &size),
            ] {
                let scope = if label == SettingsTarget::SourceRevealAnimation.label() {
                    "source"
                } else {
                    "preview"
                };
                crate::desktop_test::observe(&format!("settings.reveal.{scope}.{name}"), response);
            }
            let _ = (enabled, style, duration, size);
        });
        super::editor_particles::sample::reveal(ui, label, *animation);
    });
}

fn editor_effect_controls(ui: &mut egui::Ui, effects: &mut EditorEffectSettings) {
    ui.horizontal_wrapped(|ui| {
        let enabled = ui.checkbox(&mut effects.enabled, SettingsTarget::EditorEffects.label());
        let density_label = ui.label("Density");
        let density = egui::ComboBox::from_id_salt("editor-effect-density")
            .width(94.0)
            .selected_text(effects.density.label())
            .show_ui(ui, |ui| {
                for value in ParticleDensity::ALL {
                    ui.selectable_value(&mut effects.density, value, value.label());
                }
            })
            .response
            .labelled_by(density_label.id);
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        {
            crate::desktop_test::observe("settings.editor.effects.enabled", &enabled);
            crate::desktop_test::observe("settings.editor.effects.density", &density);
        }
        let _ = (enabled, density);
    });
    ui.horizontal_wrapped(|ui| {
        let unified = ui.checkbox(&mut effects.same_for_all, "Same effects for all actions");
        let afterburner = ui.checkbox(&mut effects.cursor_afterburner, "Cursor afterburner");
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        {
            crate::desktop_test::observe("settings.editor.effects.same_for_all", &unified);
            crate::desktop_test::observe(
                "settings.editor.effects.cursor_afterburner",
                &afterburner,
            );
        }
        let _ = (unified, afterburner);
    });
    ui.horizontal_wrapped(|ui| {
        let trail_label = ui.label("Cursor trail");
        ui.add_enabled_ui(effects.cursor_afterburner, |ui| {
            egui::ComboBox::from_id_salt("cursor-trail")
                .selected_text(effects.cursor_trail.label())
                .width(104.)
                .show_ui(ui, |ui| {
                    for trail in crate::settings::CursorTrail::ALL {
                        ui.selectable_value(&mut effects.cursor_trail, trail, trail.label());
                    }
                })
                .response
                .labelled_by(trail_label.id);
        });
        ui.checkbox(
            &mut effects.scale_with_edit,
            "Scale particles with edit size",
        );
    });
    super::editor_particles::sample::editor(ui, *effects);
    let actions = if effects.same_for_all {
        &EditorAction::ALL[..1]
    } else {
        &EditorAction::ALL[..]
    };
    let same_for_all = effects.same_for_all;
    let action_label = |action: EditorAction| {
        if same_for_all {
            "All actions"
        } else {
            action.label()
        }
    };
    let spacing = Vec2::new(12.0, 3.0);
    let body_font = egui::TextStyle::Body.resolve(ui.style());
    let button_font = egui::TextStyle::Button.resolve(ui.style());
    let ink = ui.visuals().text_color();
    let required_width = ui.fonts_mut(|fonts| {
        let mut width = |text: &str, font: &egui::FontId| {
            fonts
                .layout_no_wrap(text.into(), font.clone(), ink)
                .size()
                .x
        };
        let action_heading = width("Action", &body_font);
        let action = actions
            .iter()
            .copied()
            .map(|action| width(action_label(action), &body_font))
            .fold(action_heading, f32::max);
        let off = width("Off", &button_font);
        let particles = ParticleStyle::ALL
            .into_iter()
            .map(|style| width(style.label(), &button_font))
            .fold(off, f32::max)
            + ui.spacing().icon_width
            + ui.spacing().icon_spacing
            + 2.0 * ui.spacing().button_padding.x;
        let toggles: f32 = ["Shake", "Flash", "Glow"]
            .into_iter()
            .map(|label| width(label, &body_font).max(ui.spacing().interact_size.y))
            .sum();
        let lingering = LingeringStyle::ALL
            .into_iter()
            .map(|style| width(style.label(), &button_font))
            .fold(off, f32::max)
            + ui.spacing().icon_width
            + ui.spacing().icon_spacing
            + 2.0 * ui.spacing().button_padding.x;
        action + particles.max(128.0) + lingering.max(94.0) + toggles + 5.0 * spacing.x
    });
    if required_width > ui.available_width() {
        for &action in actions {
            let name = action_label(action);
            let value = effects.actions.get_mut(action);
            ui.horizontal_wrapped(|ui| {
                let label = ui.label(name);
                editor_action_particles(ui, action, value, label.id);
                editor_action_lingering(ui, action, name, value);
            });
            ui.horizontal_wrapped(|ui| editor_action_toggles(ui, action, name, value, true));
        }
    } else {
        egui::Grid::new("editor-action-effects")
            .spacing(spacing)
            .show(ui, |ui| {
                for heading in ["Action", "Particles", "Linger", "Shake", "Flash", "Glow"] {
                    ui.weak(heading);
                }
                ui.end_row();
                for &action in actions {
                    let name = action_label(action);
                    let label = ui.label(name);
                    let value = effects.actions.get_mut(action);
                    editor_action_particles(ui, action, value, label.id);
                    editor_action_lingering(ui, action, name, value);
                    editor_action_toggles(ui, action, name, value, false);
                    ui.end_row();
                }
            });
    }
}

fn editor_action_particles(
    ui: &mut egui::Ui,
    action: EditorAction,
    value: &mut ActionEffectSettings,
    label: egui::Id,
) {
    let particles = egui::ComboBox::from_id_salt(("particles", action.key()))
        .width(128.0)
        .selected_text(value.particles.map_or("Off", ParticleStyle::label))
        .show_ui(ui, |ui| {
            for style in [None].into_iter().chain(ParticleStyle::ALL.map(Some)) {
                let label = style.map_or("Off", ParticleStyle::label);
                let response = ui.selectable_value(&mut value.particles, style, label);
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe(
                    &format!("settings.editor.effects.{}.particles.{label}", action.key()),
                    &response,
                );
                let _ = response;
            }
        })
        .response
        .labelled_by(label);
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe(
        &format!("settings.editor.effects.{}.particles", action.key()),
        &particles,
    );
    let _ = particles;
}

fn editor_action_lingering(
    ui: &mut egui::Ui,
    action: EditorAction,
    name: &str,
    value: &mut ActionEffectSettings,
) {
    let lingering = egui::ComboBox::from_id_salt(("lingering", action.key()))
        .width(94.0)
        .selected_text(value.lingering.map_or("Off", LingeringStyle::label))
        .show_ui(ui, |ui| {
            for style in [None].into_iter().chain(LingeringStyle::ALL.map(Some)) {
                let label = style.map_or("Off", LingeringStyle::label);
                let response = ui.selectable_value(&mut value.lingering, style, label);
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe(
                    &format!("settings.editor.effects.{}.lingering.{label}", action.key()),
                    &response,
                );
                let _ = response;
            }
        })
        .response;
    lingering.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(
            egui::WidgetType::ComboBox,
            ui.is_enabled(),
            format!("{name} lingering"),
        );
        info.current_text_value = Some(value.lingering.map_or("Off", LingeringStyle::label).into());
        info
    });
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe(
        &format!("settings.editor.effects.{}.lingering", action.key()),
        &lingering,
    );
}

fn editor_action_toggles(
    ui: &mut egui::Ui,
    action: EditorAction,
    name: &str,
    value: &mut ActionEffectSettings,
    labelled: bool,
) {
    let _ = action;
    for (kind, label, enabled) in [
        ("shake", "Shake", &mut value.shake),
        ("flash", "Flash", &mut value.flash),
        ("glow", "Glow", &mut value.glow),
    ] {
        let response = ui.checkbox(enabled, if labelled { label } else { "" });
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Checkbox,
                ui.is_enabled(),
                *enabled,
                format!("{name} {kind}"),
            )
        });
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe(
            &format!("settings.editor.effects.{}.{kind}", action.key()),
            &response,
        );
    }
}

/// Reserve the complete label/control width before egui places the group in a
/// wrapping row. A non-wrapping child alone starts at the old cursor position.
pub(super) fn settings_slider(
    ui: &mut egui::Ui,
    label: &str,
    slider: egui::Slider<'_>,
) -> egui::Response {
    settings_slider_enabled(ui, label, true, slider)
}

fn settings_slider_enabled(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    slider: egui::Slider<'_>,
) -> egui::Response {
    let label_width = ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(
                label.to_owned(),
                egui::TextStyle::Body.resolve(ui.style()),
                ui.visuals().text_color(),
            )
            .size()
            .x
    });
    let gap = ui.spacing().item_spacing.x;
    let width = (label_width + gap + 172.0).min(ui.max_rect().width());
    ui.allocate_ui_with_layout(
        Vec2::new(width, ui.spacing().interact_size.y),
        Layout::left_to_right(Align::Center),
        |ui| {
            if !enabled {
                ui.disable();
            }
            ui.spacing_mut().slider_width = (width - label_width - gap - 72.0).max(32.0);
            let label = ui.add(egui::Label::new(label).extend());
            ui.add(slider).labelled_by(label.id)
        },
    )
    .inner
}

pub(super) fn show_theme_choices(
    ui: &mut egui::Ui,
    choice: &mut ColorThemeChoice,
    appearance: egui::Theme,
) {
    let preferred_dark = appearance == egui::Theme::Dark;
    for dark in [preferred_dark, !preferred_dark] {
        if dark != preferred_dark {
            ui.separator();
        }
        ui.label(RichText::new(if dark { "Dark themes" } else { "Light themes" }).strong());
        for builtin in builtin_themes::for_mode(dark) {
            let selected = matches!(choice, ColorThemeChoice::Builtin(id) if id == builtin.id);
            if ui.selectable_label(selected, builtin.name).clicked() {
                *choice = ColorThemeChoice::builtin(builtin.id);
            }
        }
    }
}

pub(super) const LUMINOSITY_HINT: &str = "Adjust midtones while preserving black and white.";

fn show_theme_color_reset(
    ui: &mut egui::Ui,
    transform: &mut crate::theme_transform::ThemeTransform,
) {
    if crate::app::icons::action_button_enabled(
        ui,
        *transform != Default::default(),
        "Reset colors",
    )
    .clicked()
    {
        *transform = Default::default();
    }
}

#[derive(Clone)]
struct LiquidExamples {
    options: crate::liquid_grammar::InputOptions,
    sent: [String; 2],
}
const LIQUID_EXAMPLES: [(&str, crate::document::DocumentKind, &str); 2] = [
    (
        "TeX",
        crate::document::DocumentKind::Tex,
        r"Before \emph{the result} is $u$.",
    ),
    (
        "Typst",
        crate::document::DocumentKind::Typst,
        "Before #emph[the result] is $u$.",
    ),
];
fn quick_fix_keys(ui: &mut egui::Ui, edited: &mut AppSettings) {
    use crate::shortcuts::QuickFixSlot;
    let bindings = edited.effective_shortcuts();
    let main = std::iter::once(ShortcutAction::QuickFixMath)
        .chain(QuickFixSlot::ALL.map(ShortcutAction::QuickFixOption))
        .chain(
            crate::tex::autofix::Rule::ALL
                .iter()
                .copied()
                .map(ShortcutAction::QuickFixRule),
        );
    ui.weak("Choosing a key already in use swaps the two shortcuts.");
    for (name, actions) in [
        ("Quick Fix", main.collect::<Vec<_>>()),
        (
            "Math and bracket conversion submenus",
            QuickFixSlot::MATH
                .map(ShortcutAction::QuickFixMathOption)
                .to_vec(),
        ),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.strong(name);
            if ui.small_button("Reset keys").clicked() {
                for &action in &actions {
                    edited.shortcut_overrides.reset(action);
                }
            }
        });
        for &action in &actions {
            ui.horizontal_wrapped(|ui| {
                let current = bindings.binding(action);
                let mut selected = current;
                egui::ComboBox::from_id_salt(action.id())
                    .width(90.)
                    .selected_text(bindings.display(action).unwrap_or_else(|| "Unbound".into()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut selected, None, "Unbound");
                        for key in ('0'..='9').chain('A'..='Z') {
                            quick_fix_key_option(ui, &bindings, &actions, &mut selected, key);
                        }
                    });
                if selected != current {
                    edited
                        .shortcut_overrides
                        .set_quick_fix_key(action, selected);
                }
                ui.label(action.label());
            });
        }
    }
}

fn quick_fix_key_option(
    ui: &mut egui::Ui,
    bindings: &crate::shortcuts::ShortcutBindings,
    actions: &[ShortcutAction],
    selected: &mut Option<crate::shortcuts::ShortcutChord>,
    key: char,
) {
    let Some(code) = egui::Key::from_name(&key.to_string()) else {
        return;
    };
    let chord = crate::shortcuts::ShortcutChord::key_only(code);
    let owner = actions
        .iter()
        .find(|&&a| bindings.binding(a) == Some(chord));
    let label = owner.map_or_else(|| key.to_string(), |a| format!("{key}   {}", a.label()));
    ui.selectable_value(selected, Some(chord), label);
}

fn tex_autofix_preferences(ui: &mut egui::Ui, edited: &mut AppSettings) {
    ui.strong(SettingsTarget::Autofix.label());
    ui.checkbox(&mut edited.autofix_ltex, "LTeX+ unambiguous corrections");
    ui.indent("ltex-autofix-rules", |ui| {
        ui.add_enabled_ui(edited.autofix_ltex, |ui| {
            ui.horizontal_wrapped(|ui| {
                for category in crate::ltex::autofix::Category::ALL {
                    let mut enabled = edited.ltex_autofix_rules.categories.contains(&category);
                    if ui.checkbox(&mut enabled, category.label()).changed() {
                        if enabled {
                            edited.ltex_autofix_rules.categories.insert(category);
                        } else {
                            edited.ltex_autofix_rules.categories.remove(&category);
                        }
                    }
                }
            });
            super::settings_controls::settings_control_row(ui, "Exclude LTeX+ rules", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut edited.ltex_autofix_rules.excluded_rules)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY)
                        .char_limit(crate::ltex::autofix::MAX_EXCLUSIONS_LENGTH)
                        .hint_text("Rule codes, separated by commas or spaces"),
                )
                .on_hover_text("Excluded rules still appear in diagnostics.");
            });
        });
    });
    let on_manual_save = ui
        .checkbox(&mut edited.autofix_on_manual_save, "Autofix on manual save")
        .on_hover_text("Apply enabled autofixes before a manual save. Off by default.");
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe("settings.autofix.on_manual_save", &on_manual_save);
    #[cfg(not(all(feature = "desktop-ui-tests", target_os = "macos")))]
    let _ = on_manual_save;
    let on_autosave = ui
        .checkbox(&mut edited.autofix_on_autosave, "Autofix on autosave")
        .on_hover_text("Apply enabled autofixes before an automatic save. Off by default.");
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe("settings.autofix.on_autosave", &on_autosave);
    #[cfg(not(all(feature = "desktop-ui-tests", target_os = "macos")))]
    let _ = on_autosave;
    let shortcuts = edited.effective_shortcuts();
    for action in [ShortcutAction::Autofix, ShortcutAction::TexQuickFix] {
        ui.horizontal_wrapped(|ui| {
            ui.label(action.label());
            ui.monospace(
                shortcuts
                    .display(action)
                    .unwrap_or_else(|| "Unbound".into()),
            );
        });
    }
    for &rule in crate::tex::autofix::Rule::ALL {
        let mut enabled = rule.enabled(&edited.autofix);
        let response = ui
            .checkbox(&mut enabled, rule.label())
            .on_hover_text(rule.description());
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe(&format!("settings.autofix.{}", rule.id()), &response);
        if response.changed() {
            rule.set_enabled(&mut edited.autofix, enabled);
        }
    }
}

fn liquid_runtime_controls(ui: &mut egui::Ui, edited: &mut AppSettings, settings: &AppSettings) {
    ui.weak("Model folder and CPU threads apply to both Liquid models.");
    settings_control_row(ui, "Model folder", |ui| {
        ui.add(
            egui::TextEdit::singleline(&mut edited.liquid_cache_directory)
                .desired_width(f32::INFINITY)
                .hint_text("Default app data folder"),
        );
    });
    settings_control_row(ui, "CPU threads", |ui| {
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut edited.liquid_threads).range(1..=8));
            super::tool_reference::profile_buttons(
                ui,
                crate::tool_reference::ReferenceId::Liquid,
                settings,
            );
        });
    });
    if let Err(error) = crate::liquid_runtime::validate_settings(
        &edited.liquid_cache_directory,
        edited.liquid_threads,
    ) {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
}

fn liquid_input_controls(ui: &mut egui::Ui, options: &mut crate::liquid_grammar::InputOptions) {
    use crate::liquid_grammar::{FormattedText, ProtectedContent, Selection};
    ui.label("Math, code and links stay protected. Formatting syntax is never sent.");
    settings_control_row(ui, "Math / code / links", |ui| {
        for mode in ProtectedContent::ALL {
            let response = ui.selectable_value(&mut options.protected_content, mode, mode.label());
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe(
                &format!("settings.liquid.protected.{}", mode.label()),
                &response,
            );
            let _ = response;
        }
    });
    settings_control_row(ui, "Placeholder text", |ui| {
        let response = ui.add_enabled(
            options.protected_content == ProtectedContent::Placeholder,
            egui::TextEdit::singleline(&mut options.placeholder)
                .desired_width(110.0)
                .char_limit(24),
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::TextEdit,
                response.enabled(),
                "Liquid placeholder text",
            )
        });
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("settings.liquid.placeholder", &response);
    });
    settings_control_row(ui, "Formatted prose", |ui| {
        for mode in FormattedText::ALL {
            let response = ui.selectable_value(&mut options.formatted_text, mode, mode.label());
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe(
                &format!("settings.liquid.formatted.{}", mode.label()),
                &response,
            );
            let _ = response;
        }
    });
    if let Err(error) = options.validate() {
        ui.colored_label(ui.visuals().error_fg_color, error);
        return;
    }
    ui.weak("Placeholder keeps a protected marker in the sentence; Split passages checks each side separately.");
    let key = ui.make_persistent_id("liquid-input-examples");
    let cached = ui
        .ctx()
        .data(|data| data.get_temp::<LiquidExamples>(key))
        .filter(|cached| cached.options == *options)
        .unwrap_or_else(|| {
            let sent = LIQUID_EXAMPLES.map(|(_, kind, source)| {
                Selection::with_prose_rules(
                    source,
                    kind,
                    0..source.chars().count(),
                    options.clone(),
                    None,
                )
                .map(|selection| {
                    selection
                        .fragments
                        .iter()
                        .map(|fragment| fragment.text.as_str())
                        .collect::<Vec<_>>()
                        .join("  |  ")
                })
                .unwrap_or_else(|_| "No prose sent".into())
            });
            let cached = LiquidExamples {
                options: options.clone(),
                sent,
            };
            ui.ctx()
                .data_mut(|data| data.insert_temp(key, cached.clone()));
            cached
        });
    for ((label, _, source), sent) in LIQUID_EXAMPLES.iter().zip(&cached.sent) {
        ui.horizontal_wrapped(|ui| {
            ui.weak(*label);
            ui.monospace(*source);
        });
        ui.horizontal_wrapped(|ui| {
            ui.weak("Sent");
            ui.monospace(sent);
        });
    }
}

pub(super) fn show_theme_color_controls(
    ui: &mut egui::Ui,
    transform: &mut crate::theme_transform::ThemeTransform,
) {
    show_theme_color_reset(ui, transform);
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut transform.invert, SettingsTarget::InvertColors.label());
        settings_slider(
            ui,
            SettingsTarget::HueShift.label(),
            egui::Slider::new(&mut transform.hue_shift_degrees, -180.0..=180.0)
                .integer()
                .suffix("°"),
        );
        let colors = &mut transform.colors;
        settings_hover_text(
            settings_slider(
                ui,
                "Luminosity",
                egui::Slider::new(&mut colors.luminosity, -100..=100).suffix("%"),
            ),
            LUMINOSITY_HINT,
        );
        settings_slider(
            ui,
            "Brightness",
            egui::Slider::new(&mut colors.brightness, -50..=50).suffix("%"),
        );
        settings_slider(
            ui,
            "Contrast",
            egui::Slider::new(&mut colors.contrast, 50..=150).suffix("%"),
        );
        settings_hover_text(
            settings_slider(
                ui,
                "Saturation",
                egui::Slider::new(&mut colors.saturation, 0..=200).suffix("%"),
            ),
            "0% makes the theme grayscale; 100% keeps its original saturation.",
        );
    });
}

pub(super) fn show_explorer_order_controls(ui: &mut egui::Ui, order: &mut ExplorerOrder) {
    // Earlier Settings rows can have wide intrinsic content. Anchor these
    // right-aligned controls to the visible window, not that overflow width.
    let top = ui.next_widget_position();
    let width = ui
        .available_width()
        .min((ui.clip_rect().right() - top.x).max(1.0));
    let bounds = Rect::from_min_size(top, Vec2::new(width, ui.available_height()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(bounds), |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(SettingsTarget::ExplorerOrder.label()).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if crate::app::icons::action_button_enabled(
                    ui,
                    *order != ExplorerOrder::default(),
                    "Reset panel order",
                )
                .clicked()
                {
                    *order = ExplorerOrder::default();
                }
            });
        });
        for (position, section) in order.sections().into_iter().enumerate() {
            ui.push_id(section.id(), |ui| {
                ui.horizontal(|ui| {
                    ui.label(section.title());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for (symbol, direction, destination) in [
                            (
                                "↓",
                                "down",
                                (position + 1 < ExplorerSection::ALL.len()).then_some(position + 1),
                            ),
                            ("↑", "up", position.checked_sub(1)),
                        ] {
                            let response = ui.add_enabled(
                                destination.is_some(),
                                egui::Button::new(symbol).min_size(Vec2::splat(24.0)),
                            );
                            let label = format!("Move {} {direction}", section.title());
                            response.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::Button,
                                    response.enabled(),
                                    &label,
                                )
                            });
                            if settings_hover_text(response, label).clicked()
                                && let Some(destination) = destination
                            {
                                order.move_to(section, destination);
                            }
                        }
                    });
                });
            });
        }
    });
}

/// Keep each palette on its own wrapping row so the controls remain usable in
/// narrow Settings windows. The preview uses the actual light/dark colors.
pub(super) fn show_bracket_controls(
    ui: &mut egui::Ui,
    settings: &mut crate::rainbow::RainbowBrackets,
) {
    use crate::rainbow::{BracketFamily, BracketPalette};
    ui.checkbox(
        &mut settings.enabled,
        SettingsTarget::RainbowBrackets.label(),
    );
    ui.add_enabled_ui(settings.enabled, |ui| {
        for family in BracketFamily::ALL {
            let selected = &mut settings.palettes[family as usize];
            ui.horizontal_wrapped(|ui| {
                let label = ui.label(family.label());
                egui::ComboBox::from_id_salt(("bracket-palette", family as usize))
                    .selected_text(selected.label())
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for palette in BracketPalette::ALL {
                            ui.selectable_value(selected, palette, palette.label());
                        }
                    })
                    .response
                    .labelled_by(label.id);
                for color in selected.colors(ui.visuals().dark_mode) {
                    ui.colored_label(color, "●");
                }
            });
        }
    });
}

fn show_tex_preferences(
    ui: &mut egui::Ui,
    settings: &mut crate::tex::settings::TexSettings,
    tools: &crate::tex::tools::TexTools,
    _app_settings: &AppSettings,
    target: &mut Option<SettingsTarget>,
) -> bool {
    use crate::tex::settings::{BuildDriver, BuildEngine, Formatter};
    use crate::tool_reference::ReferenceId;
    let mut clear_cache = false;
    settings_target_anchor(ui, SettingsTarget::TexBuildEngine, target);
    ui.checkbox(&mut settings.build_enabled, "Build TeX documents");
    ui.horizontal_wrapped(|ui| {
        ui.label("Build engine:");
        for engine in BuildEngine::ALL {
            ui.selectable_value(&mut settings.build_engine, engine, engine.label());
        }
        super::tool_reference::controls(
            ui,
            crate::tool_reference::ReferenceId::TexEngine,
            false,
            _app_settings,
        );
    });
    let system = settings.build_engine != BuildEngine::Tectonic;
    settings_target_anchor(ui, SettingsTarget::BiberCache, target);
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled_ui(system, |ui| {
            ui.label("Driver:");
            for driver in [BuildDriver::Latexmk, BuildDriver::Direct] {
                ui.selectable_value(&mut settings.build_driver, driver, driver.label());
            }
            ui.add_enabled(
                system && settings.build_driver == BuildDriver::Latexmk,
                egui::Checkbox::new(&mut settings.bibliography_enabled, "Build bibliography"),
            );
        });
        let reset = ui.add_enabled(
            tools.biber.is_some(),
            egui::Button::new("Clear Biber cache"),
        );
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("settings.tex.clear_biber_cache", &reset);
        clear_cache = reset.clicked();
    });
    if system {
        if let Some(path) = tools.distribution(settings.build_engine) {
            ui.weak(format!("Detected: {}", path.display()));
        } else {
            ui.weak("Not found. Install a TeX distribution such as MacTeX and refresh tools.");
        }
        if settings.build_driver == BuildDriver::Latexmk && tools.latexmk.is_none() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "latexmk not found. Install it with your TeX distribution or choose Direct engine.",
            );
        }
        if settings.build_driver == BuildDriver::Direct {
            ui.weak(
                "Direct engine runs basic TeX passes. Bibliography automation requires latexmk.",
            );
        }
        egui::CollapsingHeader::new("System compiler options").show(ui, |ui| {
            egui::Grid::new("system-compiler-options").num_columns(2).show(ui, |ui| {
                ui.label("Engine arguments");
                ui.add(egui::TextEdit::singleline(&mut settings.system_command.arguments).desired_width(f32::INFINITY)); ui.end_row();
                ui.label("Build environment (JSON)");
                ui.add(egui::TextEdit::singleline(&mut settings.system_command.environment).desired_width(f32::INFINITY)); ui.end_row();
                ui.label("Working directory");
                ui.add(egui::TextEdit::singleline(&mut settings.system_command.directory).desired_width(f32::INFINITY)); ui.end_row();
                for (name, id, tool) in [("latexmk", ReferenceId::Latexmk, &mut settings.latexmk), ("BibTeX", ReferenceId::Bibtex, &mut settings.bibtex)] {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{name} executable"));
                        super::tool_reference::controls(ui, id, false, _app_settings);
                    });
                    ui.add(egui::TextEdit::singleline(&mut tool.executable).hint_text("Automatic discovery").desired_width(f32::INFINITY)); ui.end_row();
                    ui.label(format!("{name} arguments"));
                    ui.add(egui::TextEdit::singleline(&mut tool.arguments).desired_width(f32::INFINITY)); ui.end_row();
                }
            });
            ui.weak("Arguments use shell-style quotes without evaluating shell commands. Bibliography tools inherit the build environment. The app owns watching and private output paths.");
        });
    }
    settings_disclosure(ui, SettingsTarget::BiberOptions, target, |ui| {
        egui::Grid::new("biber-options")
            .num_columns(2)
            .show(ui, |ui| {
                let label = ui
                    .horizontal_wrapped(|ui| {
                        let label = ui.label("Biber executable");
                        super::tool_reference::controls(
                            ui,
                            ReferenceId::Biber,
                            false,
                            _app_settings,
                        );
                        label
                    })
                    .inner;
                ui.add(
                    egui::TextEdit::singleline(&mut settings.biber.executable)
                        .hint_text("Automatic discovery")
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(label.id);
                ui.end_row();
                let label = ui.label("Biber arguments");
                ui.add(
                    egui::TextEdit::singleline(&mut settings.biber.arguments)
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(label.id);
                ui.end_row();
            });
    });
    ui.add_enabled_ui(!system, |ui| {
        ui.checkbox(&mut settings.only_cached, "Use cached TeX packages only");
    });
    ui.checkbox(&mut settings.synctex, "SyncTeX source/preview navigation");
    settings_target_anchor(ui, SettingsTarget::TexDiagnostics, target);
    ui.checkbox(
        &mut settings.show_underfull_box_warnings,
        "Show underfull box warnings",
    );
    ui.checkbox(&mut settings.texlab_enabled, "TexLab editor intelligence");
    ui.indent("texlab-features", |ui| {
        ui.checkbox(&mut settings.completion, "TeX completions");
        ui.checkbox(&mut settings.hover, "TeX hover documentation");
        ui.checkbox(&mut settings.diagnostics, "TexLab diagnostics");
    });
    settings_target_anchor(ui, SettingsTarget::TexFormatter, target);
    ui.horizontal_wrapped(|ui| {
        ui.label("TeX formatter:");
        for choice in [Formatter::Badness, Formatter::TexFmt, Formatter::Disabled] {
            ui.selectable_value(&mut settings.formatter, choice, choice.label());
        }
    });
    ui.add_enabled_ui(settings.formatter != Formatter::Disabled, |ui| {
        ui.checkbox(
            &mut settings.preserve_line_breaks,
            "Keep existing TeX line breaks",
        );
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Align & and operators when the first column is shorter than");
            ui.add(
                egui::DragValue::new(&mut settings.align_first_column_limit)
                    .range(0..=1000)
                    .suffix(" chars"),
            )
            .labelled_by(label.id)
            .on_hover_text(
                "Long equations indent at & or a continued binary operator. Set 0 to always indent.",
            );
        });
        ui.checkbox(&mut settings.align_row_breaks, r"Align row endings at \\");
        ui.checkbox(&mut settings.align_ampersands, "Align table columns at &");
        if settings.formatter == Formatter::Badness {
            ui.add_enabled_ui(!settings.preserve_line_breaks, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label("Wrap at column");
                    let mut width = settings
                        .badness_configuration
                        .get("lineWidth")
                        .and_then(|n| n.as_u64())
                        .unwrap_or(80);
                    let response = ui
                        .add(egui::DragValue::new(&mut width).range(0..=1000))
                        .labelled_by(label.id);
                    if response.changed() {
                        settings.badness_configuration["lineWidth"] = width.into();
                    }
                    ui.weak("0 disables width wrapping. Project settings take precedence.");
                });
            });
        }
    });
    ui.checkbox(&mut settings.lint, "Badness linting");
    settings_target_anchor(ui, SettingsTarget::EmbeddedTexTools, target);
    ui.checkbox(
        &mut settings.embedded_diagnostics,
        "Check TeX math in auto-miTeX documents",
    );
    ui.checkbox(
        &mut settings.embedded_formatting,
        "Use TeX formatter for auto-miTeX math",
    );
    ui.weak("The main buffer is built from the editor; included files are read from disk.");
    clear_cache
}

fn settings_disclosure(
    ui: &mut egui::Ui,
    target: SettingsTarget,
    pending: &mut Option<SettingsTarget>,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let reveal = *pending == Some(target);
    settings_target_anchor(ui, target, pending);
    egui::CollapsingHeader::new(target.label())
        .open(reveal.then_some(true))
        .show(ui, add_contents)
        .header_response
}

fn show_tex_number_hint_placement(ui: &mut egui::Ui, placement: &mut TexNumberHintPlacement) {
    settings_control_row(ui, SettingsTarget::TexNumberHints.label(), |ui| {
        ui.horizontal_wrapped(|ui| {
            let _inline = ui.selectable_value(placement, TexNumberHintPlacement::Inline, "Inline");
            let _hover = ui.selectable_value(placement, TexNumberHintPlacement::Hover, "On hover");
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            {
                crate::desktop_test::observe("settings.tex_number_hints.inline", &_inline);
                crate::desktop_test::observe("settings.tex_number_hints.hover", &_hover);
            }
        });
    });
}

fn image_appearance_preference(ui: &mut egui::Ui, settings: &mut AppSettings) {
    let _images = ui.checkbox(&mut settings.dark_images, SettingsTarget::DarkImages.label())
        .on_hover_text("Invert image colors when pages are dark. Light pages keep the original colors; image files are unchanged.");
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    if ui.is_rect_visible(_images.rect) {
        crate::desktop_test::observe("settings.dark_images", &_images);
    }
}

fn ignored_codes_editor(ui: &mut egui::Ui, ignored_codes: &mut Vec<String>) {
    ui.horizontal(|ui| {
        ui.label("Ignored diagnostic codes:");
        let id = ui.id().with("ignored-codes-draft");
        let mut codes = ui
            .ctx()
            .data(|data| data.get_temp::<(Vec<String>, String)>(id))
            .filter(|(original, _)| original == &*ignored_codes)
            .map(|(_, text)| text)
            .unwrap_or_else(|| ignored_codes.join(", "));
        if ui
            .add(egui::TextEdit::singleline(&mut codes).hint_text("e.g. redundant-script-braces"))
            .changed()
        {
            *ignored_codes = codes
                .split(',')
                .map(str::trim)
                .filter(|code| !code.is_empty())
                .map(str::to_owned)
                .collect();
        }
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, (ignored_codes.clone(), codes)));
    });
    ui.weak("Comma-separated codes, for this provider only. Empty means no exclusions.");
}

fn show_markdown_preamble(
    ui: &mut egui::Ui,
    preamble: &mut String,
    settings: &AppSettings,
    reveal: bool,
) {
    egui::CollapsingHeader::new(SettingsTarget::MarkdownPreamble.label())
        .open(reveal.then_some(true))
        .show(ui, |ui| {
            let (label, reset) = ui
                .horizontal_wrapped(|ui| {
                    (ui.strong("Typst source"), ui.small_button("Reset preamble"))
                })
                .inner;
            if reset.clicked() {
                *preamble = crate::compiler::DEFAULT_MARKDOWN_PREAMBLE.into();
            }
            ui.weak("Define render-markdown(body), where body is the Markdown source.");
            let _editor = egui::ScrollArea::vertical()
                .id_salt("markdown-preamble-scroll")
                .max_height(ui.text_style_height(&egui::TextStyle::Monospace) * 10.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    super::code_editor::editor(
                        ui,
                        "markdown-preamble",
                        preamble,
                        "typ",
                        settings,
                        6,
                    )
                })
                .inner
                .labelled_by(label.id);
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            {
                crate::desktop_test::observe("settings.markdown.preamble", &_editor);
                crate::desktop_test::observe("settings.markdown.reset", &reset);
            }
        });
}

fn configuration_editor(
    ui: &mut egui::Ui,
    kind: crate::toolchain::ToolKind,
    value: &mut serde_json::Value,
    app_settings: &AppSettings,
    ignored_codes: Option<&mut Vec<String>>,
    pending: &mut Option<SettingsTarget>,
) {
    use crate::toolchain::ToolKind;
    let mut ignored_codes = ignored_codes;
    let (target, example, docs) = match kind {
        ToolKind::Tinymist => (
            SettingsTarget::TinymistConfiguration,
            r#"{"formatterPrintWidth":100,"typstExtraArgs":["--input=mode=draft"]}"#,
            "https://github.com/Myriad-Dreamin/tinymist/blob/v0.15.14/crates/tinymist/src/config.rs",
        ),
        ToolKind::Texlab => (
            SettingsTarget::TexlabConfiguration,
            r#"{"texlab":{"diagnosticsDelay":500}}"#,
            "https://github.com/latex-lsp/texlab/wiki/Configuration#texlabdiagnosticsdelay",
        ),
        ToolKind::Badness => (
            SettingsTarget::BadnessConfiguration,
            r#"{"lineWidth":100,"indentWidth":4}"#,
            "https://github.com/jolars/badness/blob/v0.32.0/docs/src/guide/editor-setup.md",
        ),
        _ => unreachable!("only language servers have JSON configuration"),
    };
    let header = settings_disclosure(ui, target, pending, |ui| {
        super::settings_controls::documentation_link(ui, "Configuration options", docs);
        ui.weak("Example override:");
        ui.monospace(example);
        if kind == ToolKind::Tinymist {
            ui.weak("Use flat keys. typstExtraArgs accepts --input=KEY=VALUE options; the app controls the entry and preview connection.");
        }
        if let Some(codes) = ignored_codes.as_deref_mut() {
            ignored_codes_editor(ui, codes);
        }
        ui.weak(
            "These are the settings sent to the language server. Edit and apply to override them.",
        );
        let id = ui.id().with("configuration-draft");
        let mut text = ui
            .ctx()
            .data_mut(|data| data.get_temp::<(serde_json::Value, String)>(id))
            .map(|(base, text)| super::tool_drafts::rebase_json(&base, value, text))
            .unwrap_or_else(|| serde_json::to_string_pretty(value).unwrap());
        super::code_editor::editor(ui, "configuration-code", &mut text, "json", app_settings, 6);
        let parsed = if text.len() > 2_000_000 {
            Err("Configuration JSON exceeds 2 MB".to_owned())
        } else {
            serde_json::from_str::<serde_json::Value>(&text).map_err(|e| e.to_string())
        }
        .and_then(|v| {
            if v.is_object() {
                if kind == ToolKind::Tinymist {
                    crate::tinymist::validate_server_configuration(&v)?;
                }
                Ok(v)
            } else {
                Err("Configuration must be a JSON object".into())
            }
        });
        if ui
            .add_enabled(parsed.is_ok(), egui::Button::new("Apply configuration"))
            .clicked()
        {
            *value = parsed.as_ref().unwrap().clone();
        }
        if let Err(error) = parsed {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if ui.button("Reset configuration").clicked() {
            if let Some(codes) = ignored_codes {
                let defaults = crate::tex::settings::TexSettings::default();
                *codes = match kind {
                    ToolKind::Badness => defaults.badness_ignored_codes,
                    ToolKind::Texlab => defaults.texlab_ignored_codes,
                    _ => Vec::new(),
                };
            }
            *value = match kind {
                ToolKind::Tinymist => crate::tinymist::default_server_configuration(),
                ToolKind::Texlab => {
                    crate::tex::settings::TexSettings::default().texlab_configuration
                }
                ToolKind::Badness => {
                    crate::tex::settings::TexSettings::default().badness_configuration
                }
                _ => unreachable!(),
            };
            text = serde_json::to_string_pretty(value).unwrap();
        }
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, (value.clone(), text)));
    });
    header.on_hover_ui(|ui| {
        ui.label("Override this language server’s settings; the defaults are shown in the editor.");
        ui.monospace(example);
        super::settings_controls::documentation_link(ui, "Configuration options", docs);
    });
}

#[cfg(test)]
mod tests {
    use super::super::settings_controls::settings_status_has_detail;
    use super::super::{
        HoverTooltipOverlay, install_hover_runtime_config, settings_hover_tooltip_id,
        show_local_tooltip_card,
    };
    use super::*;
    use egui::{Color32, Pos2};
    use egui_kittest::{Harness, kittest::Queryable as _};
    use std::time::Duration;

    #[test]
    fn form_draft_rebases_browsed_binary_paths_without_losing_unfinished_fields() {
        use crate::settings::ToolMode;
        let base = AppSettings::default();
        let mut edited = base.clone();
        edited.theme_invert = true;
        edited.liquid_cache_directory = "unfinished".into();
        for tool in [
            &mut edited.typst,
            &mut edited.tinymist,
            &mut edited.tex.tectonic,
            &mut edited.tex.texlab,
            &mut edited.tex.badness,
            &mut edited.tex.tex_fmt,
        ] {
            tool.mode = ToolMode::Custom;
        }
        let mut draft = SettingsFormDraft {
            base: base.clone(),
            validation: edited.validate(),
            edited,
        };
        let mut current = base;
        current.line_wrap = false;
        current
            .last_opened_files
            .insert("workspace".into(), "current.typ".into());
        for tool in [
            &mut current.typst,
            &mut current.tinymist,
            &mut current.tex.tectonic,
            &mut current.tex.texlab,
            &mut current.tex.badness,
            &mut current.tex.tex_fmt,
        ] {
            tool.mode = ToolMode::Custom;
            tool.custom_path = "/selected/executable".into();
            tool.command.environment = r#"{"SELECTED":"yes"}"#.into();
        }
        current.validate().unwrap();
        draft.rebase(&current);
        assert!(draft.edited.theme_invert);
        assert!(!draft.edited.line_wrap);
        assert_eq!(draft.edited.last_opened_files, current.last_opened_files);
        assert_eq!(draft.edited.liquid_cache_directory, "unfinished");
        assert!(
            draft
                .validation
                .as_ref()
                .unwrap_err()
                .contains("liquid_cache_directory")
        );
        for tool in [
            &draft.edited.typst,
            &draft.edited.tinymist,
            &draft.edited.tex.tectonic,
            &draft.edited.tex.texlab,
            &draft.edited.tex.badness,
            &draft.edited.tex.tex_fmt,
        ] {
            assert_eq!(tool.mode, ToolMode::Custom);
            assert_eq!(tool.custom_path, "/selected/executable");
            assert_eq!(tool.command.environment, r#"{"SELECTED":"yes"}"#);
        }
        // An unchanged frame retains both the values and cached validation.
        let before = draft.edited.clone();
        let validation = draft.validation.clone();
        draft.rebase(&current);
        assert_eq!(draft.edited, before);
        assert_eq!(draft.validation_for(&before), validation);
    }

    #[test]
    fn unfinished_form_rebase_preserves_independent_tex_and_nested_ltex_changes() {
        let base = AppSettings::default();
        let mut edited = base.clone();
        edited.liquid_cache_directory = "unfinished".into();
        edited.tex.lint = false;
        edited.tex.texlab_configuration["texlab"]["diagnosticsDelay"] = 750.into();
        edited.ltex.follow_document_language = false;
        edited.ltex.configuration["dictionary"] = serde_json::json!({"en-GB":["Localword"]});
        edited.ltex.configuration["ltex-ls"]["logLevel"] = "fine".into();
        let mut draft = SettingsFormDraft {
            base: base.clone(),
            validation: edited.validate(),
            edited,
        };
        let mut current = base;
        current.tex.build_engine = crate::tex::settings::BuildEngine::PdfLatex;
        current.tex.texlab_configuration["texlab"]["completion"]["matcher"] = "prefix".into();
        current.ltex.configuration["disabledRules"] =
            serde_json::json!({"en-GB":["WHITESPACE_RULE"]});
        current.ltex.configuration["ltex-ls"]["logLevel"] = "info".into();
        assert_ne!(
            draft.base.ltex.configuration["ltex-ls"]["logLevel"],
            current.ltex.configuration["ltex-ls"]["logLevel"],
            "the external edit must actually change the committed leaf"
        );
        current.validate().unwrap();

        draft.rebase(&current);
        assert!(!draft.edited.tex.lint);
        assert_eq!(draft.edited.tex.build_engine, current.tex.build_engine);
        assert_eq!(
            draft.edited.tex.texlab_configuration["texlab"]["diagnosticsDelay"],
            750
        );
        assert_eq!(
            draft.edited.tex.texlab_configuration["texlab"]["completion"]["matcher"],
            "prefix"
        );
        assert!(!draft.edited.ltex.follow_document_language);
        assert_eq!(
            draft.edited.ltex.configuration["dictionary"]["en-GB"],
            serde_json::json!(["Localword"])
        );
        assert_eq!(
            draft.edited.ltex.configuration["disabledRules"],
            current.ltex.configuration["disabledRules"]
        );
        assert_eq!(
            draft.edited.ltex.configuration["ltex-ls"]["logLevel"],
            "info"
        );
        assert_eq!(draft.edited.liquid_cache_directory, "unfinished");
        assert!(
            draft
                .validation
                .as_ref()
                .unwrap_err()
                .contains("liquid_cache_directory")
        );
        let mut completed = draft.edited.clone();
        completed.liquid_cache_directory = "/finished/models".into();
        assert!(draft.validation_for(&completed).is_ok());
    }

    fn comment_controls_harness(
        width: f32,
    ) -> Harness<
        'static,
        (
            crate::comment_controls::Settings,
            Option<CommentControlsDraft>,
        ),
    > {
        Harness::builder()
            .with_size(Vec2::new(width, 460.0))
            .build_ui_state(
                |ui,
                 state: &mut (
                    crate::comment_controls::Settings,
                    Option<CommentControlsDraft>,
                )| {
                    comment_control_preferences(ui, &mut state.0, &mut state.1);
                },
                (crate::comment_controls::Settings::default(), None),
            )
    }

    #[test]
    fn comment_control_fields_preserve_invalid_drafts_and_apply_only_valid_independent_pairs() {
        let mut harness = comment_controls_harness(600.0);
        harness.run();
        let original = harness.state().0.clone();
        harness.get_by_label("Formatting off marker").click();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.key_press(egui::Key::Backspace);
        harness.run();
        assert_eq!(harness.state().0, original);
        assert!(
            harness
                .state()
                .1
                .as_ref()
                .unwrap()
                .value
                .formatting
                .off
                .is_empty()
        );
        harness
            .get_by_label("Formatting off marker")
            .type_text("layout: pause");
        harness.run();
        assert_eq!(harness.state().0.formatting.off, "layout: pause");
        assert_eq!(harness.state().0.diagnostics, original.diagnostics);
        let valid = harness.state().0.clone();
        harness.get_by_label("Formatting on marker").click();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness
            .get_by_label("Formatting on marker")
            .type_text("layout: pause");
        harness.run();
        assert_eq!(harness.state().0, valid);
        assert_eq!(
            harness.state().1.as_ref().unwrap().value.formatting.on,
            "layout: pause"
        );
        harness.get_by_label("Reset comment controls").click();
        harness.run();
        assert_eq!(harness.state().0, original);
        assert_eq!(harness.state().1.as_ref().unwrap().value, original);
    }

    #[test]
    fn comment_control_validation_is_visible_above_rows_in_a_constrained_viewport() {
        let mut harness = Harness::builder()
            .with_size(Vec2::new(600.0, 230.0))
            .build_ui_state(
                |ui,
                 state: &mut (
                    crate::comment_controls::Settings,
                    Option<CommentControlsDraft>,
                )| {
                    comment_control_preferences(ui, &mut state.0, &mut state.1);
                },
                (crate::comment_controls::Settings::default(), None),
            );
        harness.run();
        let configured = harness.state().0.clone();
        harness.get_by_label("Formatting off marker").click();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.key_press(egui::Key::Backspace);
        harness.run();
        let error = harness
            .state()
            .1
            .as_ref()
            .unwrap()
            .value
            .validate()
            .unwrap_err();
        let message = harness.get_by_label(&error).rect();
        assert!(
            message.top() >= 0.0 && message.bottom() <= 230.0,
            "{message:?}"
        );
        assert!(message.right() <= 600.0, "{message:?}");
        assert!(message.bottom() <= harness.get_by_label("Both off marker").rect().top());
        assert_eq!(
            harness.state().0,
            configured,
            "invalid input cannot be published"
        );
        // No input or settings publication is needed to keep the feedback
        // current once the single requested follow-up frame has painted it.
        harness.run();
        assert_eq!(harness.get_by_label(&error).rect(), message);
        assert_eq!(harness.state().0, configured);
    }

    #[test]
    fn comment_control_whitespace_equivalent_duplicates_stay_local_and_valid_text_is_preserved() {
        let mut harness = comment_controls_harness(600.0);
        harness.run();
        let original = harness.state().0.clone();
        let field = "Formatting off marker";
        harness.get_by_label(field).click();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label(field).type_text("t t t : o f f");
        harness.run();
        assert_eq!(harness.state().0, original);
        let draft = &harness.state().1.as_ref().unwrap().value;
        assert_eq!(draft.formatting.off, "t t t : o f f");
        harness.get_by_label(&draft.validate().unwrap_err());

        harness.get_by_label(field).click();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label(field).type_text("layout :  pause");
        harness.run();
        assert_eq!(harness.state().0.formatting.off, "layout :  pause");
        assert_eq!(harness.state().0.both, original.both);
        assert_eq!(harness.state().0.diagnostics, original.diagnostics);
        harness.run();
        assert_eq!(
            harness.state().1.as_ref().unwrap().value.formatting.off,
            "layout :  pause"
        );
    }

    #[test]
    fn comment_control_drafts_follow_explicit_external_settings_without_publishing_invalid_text() {
        let mut harness = comment_controls_harness(600.0);
        harness.run();
        harness
            .state_mut()
            .1
            .as_mut()
            .unwrap()
            .value
            .formatting
            .off
            .clear();
        harness.run();
        assert_eq!(
            harness.state().0,
            crate::comment_controls::Settings::default()
        );
        let external = crate::comment_controls::Settings {
            both: crate::comment_controls::Markers {
                off: "all: pause".into(),
                on: "all: resume".into(),
            },
            formatting: crate::comment_controls::Markers {
                off: "fmt: pause".into(),
                on: "fmt: resume".into(),
            },
            diagnostics: crate::comment_controls::Markers {
                off: "check: pause".into(),
                on: "check: resume".into(),
            },
        };
        harness.state_mut().0 = external.clone();
        harness.run();
        assert_eq!(harness.state().0, external);
        assert_eq!(harness.state().1.as_ref().unwrap().value, external);
        assert_eq!(harness.state().1.as_ref().unwrap().observed, external);
    }

    #[test]
    fn comment_controls_are_searchable_and_marker_fields_fit_narrow_settings() {
        for query in [
            "ttt",
            "fmt off",
            "diagnostic marker",
            "comment controls",
            "ttt: off",
            "%ttt:off",
            "//diag:off",
            "fmt: off/on",
            "%fmt:on",
            "diag: off",
        ] {
            assert!(settings_search_results(query).contains(&SettingsTarget::CommentControls));
        }
        assert_eq!(
            SettingsTarget::CommentControls.section(),
            SettingsSection::CommentControls
        );
        for width in [280.0, 360.0, 600.0] {
            let mut harness = comment_controls_harness(width);
            harness.run();
            let mut previous = None;
            for label in [
                "Both off marker",
                "Both on marker",
                "Formatting off marker",
                "Formatting on marker",
                "Diagnostics off marker",
                "Diagnostics on marker",
            ] {
                let rect = harness.get_by_label(label).rect();
                assert!(
                    rect.left() >= 0.0 && rect.right() <= width + 1.0,
                    "{label}: {rect:?}"
                );
                assert!(
                    rect.height() > 0.0 && rect.bottom() <= 460.0,
                    "{label}: {rect:?}"
                );
                if let Some(bottom) = previous {
                    assert!(rect.top() >= bottom, "marker fields overlap");
                }
                previous = Some(rect.bottom());
            }
        }
    }

    #[test]
    fn liquid_input_controls_edit_the_projection_policy_and_show_real_examples() {
        use crate::liquid_grammar::{FormattedText, InputOptions, ProtectedContent};
        use egui_kittest::kittest::NodeT as _;
        let mut harness = Harness::builder()
            .with_size(Vec2::new(800.0, 520.0))
            .build_ui_state(liquid_input_controls, InputOptions::default());
        harness.run();
        harness.get_by_label("TeX");
        harness.get_by_label("Typst");
        assert!(
            !harness
                .get_by_label("Liquid placeholder text")
                .accesskit_node()
                .is_disabled()
        );
        harness.get_by_label("Split passages").click();
        harness.run();
        assert_eq!(harness.state().protected_content, ProtectedContent::Split);
        assert!(
            harness
                .get_by_label("Liquid placeholder text")
                .accesskit_node()
                .is_disabled()
        );
        harness.get_by_label("Skip").click();
        harness.run();
        assert_eq!(harness.state().formatted_text, FormattedText::Skip);
        harness.get_by_label("Placeholder").click();
        harness.run();
        assert_eq!(harness.state().placeholder, "x");
        assert!(
            !harness
                .get_by_label("Liquid placeholder text")
                .accesskit_node()
                .is_disabled()
        );
    }

    #[test]
    fn reveal_and_typing_effect_controls_change_only_their_own_preferences() {
        let mut harness = Harness::builder()
            .with_size(Vec2::new(680.0, 620.0))
            .build_ui_state(
                |ui, settings: &mut AppSettings| {
                    reveal_animation_controls(
                        ui,
                        "Reveal in source",
                        &mut settings.source_reveal_animation,
                    );
                    editor_effect_controls(ui, &mut settings.editor_effects);
                },
                AppSettings::default(),
            );
        harness.run();
        harness
            .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Reveal in source")
            .click();
        harness.run();
        assert!(!harness.state().source_reveal_animation.enabled);
        harness
            .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Reveal in source")
            .click();
        harness.run();
        harness.get_by_label("Spotlight").click();
        harness.run();
        assert_eq!(
            harness.state().source_reveal_animation.style,
            RevealStyle::Spotlight
        );
        harness.get_by_label("Editor effects").click();
        harness.run();
        harness
            .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Density")
            .click();
        harness.run();
        harness.get_by_label("High").click();
        harness.run();
        assert!(harness.state().editor_effects.enabled);
        assert_eq!(
            harness.state().editor_effects.density,
            ParticleDensity::High
        );
        assert_eq!(
            harness.state().preview_reveal_animation,
            RevealAnimation::default()
        );
        assert_eq!(harness.state().source_reveal_animation.duration_ms, 900);
        assert_eq!(harness.state().source_reveal_animation.size_percent, 100);
    }

    #[test]
    fn per_action_effect_controls_select_styles_and_toggle_independently() {
        let mut harness = Harness::builder()
            .with_size(Vec2::new(680.0, 620.0))
            .build_ui_state(
                |ui, settings: &mut AppSettings| {
                    editor_effect_controls(ui, &mut settings.editor_effects);
                },
                AppSettings::default(),
            );
        harness.run();
        let typing_rect = harness
            .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Typing")
            .rect();
        let mut previous_bottom = typing_rect.top();
        for action in EditorAction::ALL {
            let row = harness
                .get_by_role_and_label(egui::accesskit::Role::ComboBox, action.label())
                .rect();
            assert_eq!(row.left(), typing_rect.left());
            assert_eq!(row.width(), typing_rect.width());
            assert!(row.top() >= previous_bottom);
            previous_bottom = row.bottom();
            for kind in ["shake", "flash", "glow"] {
                let toggle = harness
                    .get_by_role_and_label(
                        egui::accesskit::Role::CheckBox,
                        &format!("{} {kind}", action.label()),
                    )
                    .rect();
                assert!(toggle.left() > row.right());
                assert!((toggle.center().y - row.center().y).abs() < 1.0);
            }
        }
        assert!(previous_bottom - typing_rect.top() < 400.0);
        for (index, action) in EditorAction::ALL.into_iter().enumerate() {
            let style = ParticleStyle::ALL[index % ParticleStyle::ALL.len()];
            harness
                .get_by_role_and_label(egui::accesskit::Role::ComboBox, action.label())
                .click();
            harness.run();
            harness.get_by_label(style.label()).click();
            harness.run();
            for kind in ["shake", "flash", "glow"] {
                harness
                    .get_by_role_and_label(
                        egui::accesskit::Role::CheckBox,
                        &format!("{} {kind}", action.label()),
                    )
                    .click();
                harness.run();
            }
            let value = *harness.state().editor_effects.actions.get(action);
            assert_eq!(value.particles, Some(style));
            assert!(value.shake && value.flash && value.glow);
            for other in EditorAction::ALL.into_iter().skip(index + 1) {
                assert_eq!(
                    *harness.state().editor_effects.actions.get(other),
                    Default::default()
                );
            }
            assert!(!harness.state().editor_effects.enabled);
        }
        harness
            .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Copy")
            .click();
        harness.run();
        harness.get_by_label("Off").click();
        harness.run();
        assert_eq!(harness.state().editor_effects.actions.copy.particles, None);
        assert!(harness.state().editor_effects.actions.copy.shake);
        assert!(
            harness
                .state()
                .editor_effects
                .actions
                .paste
                .particles
                .is_some()
        );
        let serialized = serde_json::to_string(harness.state()).unwrap();
        let restored = crate::settings_json::parse(&serialized).unwrap();
        assert_eq!(restored, *harness.state());
    }

    #[test]
    fn unified_effect_controls_keep_individual_preferences_and_allow_lingering_only() {
        let mut initial = AppSettings::default();
        initial.editor_effects.actions.paste.particles = Some(ParticleStyle::Railgun);
        initial.editor_effects.actions.paste.lingering = Some(LingeringStyle::Embers);
        let paste = initial.editor_effects.actions.paste;
        let mut harness = Harness::builder()
            .with_size(Vec2::new(680.0, 620.0))
            .build_ui_state(
                |ui, settings: &mut AppSettings| {
                    editor_effect_controls(ui, &mut settings.editor_effects);
                },
                initial,
            );
        harness.run();
        harness.get_by_label("Same effects for all actions").click();
        harness.run();
        assert!(harness.query_by_label("Paste lingering").is_none());
        harness
            .get_by_role_and_label(egui::accesskit::Role::ComboBox, "All actions lingering")
            .click();
        harness.run();
        harness.get_by_label("Smoke").click();
        harness.run();
        harness
            .get_by_role_and_label(egui::accesskit::Role::ComboBox, "All actions")
            .click();
        harness.run();
        harness.get_by_label("Off").click();
        harness.run();
        harness.get_by_label("Cursor afterburner").click();
        harness.run();
        let effects = harness.state().editor_effects;
        assert!(effects.same_for_all && effects.cursor_afterburner);
        assert!(!effects.enabled);
        for action in EditorAction::ALL {
            assert_eq!(effects.effect(action).particles, None);
            assert_eq!(
                effects.effect(action).lingering,
                Some(LingeringStyle::Smoke)
            );
            assert!(effects.effect(action).gpu_enabled());
        }
        assert_eq!(effects.actions.paste, paste);
        harness.get_by_label("Same effects for all actions").click();
        harness.run();
        harness.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Paste lingering");
        assert_eq!(
            *harness.state().editor_effects.effect(EditorAction::Paste),
            paste
        );
        let serialized = serde_json::to_string(harness.state()).unwrap();
        assert_eq!(
            crate::settings_json::parse(&serialized).unwrap(),
            *harness.state()
        );
    }

    #[test]
    fn narrow_effect_controls_keep_every_action_and_toggle_inside_the_window() {
        for font_size in [14.0, 20.0] {
            let mut harness = Harness::builder()
                // Include the extra trail and scaling row in this unscrolled
                // harness. Production Settings scrolls vertically.
                .with_size(Vec2::new(360.0, 1650.0))
                .build_ui_state(
                    move |ui, settings: &mut AppSettings| {
                        for font in ui.style_mut().text_styles.values_mut() {
                            font.size = font_size;
                        }
                        editor_effect_controls(ui, &mut settings.editor_effects);
                    },
                    AppSettings::default(),
                );
            harness.run();
            for rect in [
                harness
                    .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Cursor trail")
                    .rect(),
                harness
                    .get_by_label("Scale particles with edit size")
                    .rect(),
            ] {
                assert!(
                    rect.left() >= 0. && rect.right() <= 360.,
                    "{font_size}: {rect:?}"
                );
            }
            for action in EditorAction::ALL {
                let particles = harness
                    .get_by_role_and_label(egui::accesskit::Role::ComboBox, action.label())
                    .rect();
                assert!(
                    particles.left() >= 0.0 && particles.right() <= 360.0,
                    "{} particle selector at {font_size}: {particles:?}",
                    action.label()
                );
                let lingering = harness
                    .get_by_role_and_label(
                        egui::accesskit::Role::ComboBox,
                        &format!("{} lingering", action.label()),
                    )
                    .rect();
                assert!(
                    lingering.left() >= 0.0 && lingering.right() <= 360.0,
                    "{} lingering selector at {font_size}: {lingering:?}",
                    action.label()
                );
                for kind in ["shake", "flash", "glow"] {
                    let label = format!("{} {kind}", action.label());
                    let toggle =
                        harness.get_by_role_and_label(egui::accesskit::Role::CheckBox, &label);
                    let rect = toggle.rect();
                    assert!(
                        rect.left() >= 0.0 && rect.right() <= 360.0,
                        "{label} at {font_size}: {rect:?}"
                    );
                    toggle.click();
                    harness.run();
                    let value = harness.state().editor_effects.actions.get(action);
                    assert!(match kind {
                        "shake" => value.shake,
                        "flash" => value.flash,
                        "glow" => value.glow,
                        _ => unreachable!(),
                    });
                }
            }
        }
    }

    #[test]
    fn documentation_link_queues_the_exact_url_without_opening_a_browser() {
        let mut harness = Harness::builder().build_ui(|ui| {
            super::super::settings_controls::documentation_link(
                ui,
                "Options",
                "https://badness.dev/reference/cli.html#options",
            );
        });
        harness.run();
        harness.get_by_label("Options").click();
        harness.run();
        let id = egui::Id::new(("settings-documentation", harness.ctx.viewport_id()));
        assert_eq!(
            harness
                .ctx
                .data_mut(|data| data.remove_temp::<String>(id))
                .as_deref(),
            Some("https://badness.dev/reference/cli.html#options")
        );
    }

    #[test]
    fn image_appearance_toggle_keeps_pdf_and_comfy_choices() {
        let mut harness = Harness::builder().build_ui_state(
            |ui, settings: &mut AppSettings| image_appearance_preference(ui, settings),
            AppSettings::default(),
        );
        harness.run();
        harness
            .get_by_label("Apply dark page appearance to images")
            .click();
        harness.run();
        assert!(!harness.state().dark_images);
        assert_eq!(
            harness.state().document_theme,
            DocumentTheme::FollowInterface
        );
        assert!(harness.state().comfy_background);
        assert!(!harness.state().comfy_text);
        harness
            .get_by_label("Apply dark page appearance to images")
            .click();
        harness.run();
        assert!(harness.state().dark_images);
    }

    #[test]
    fn tex_number_hint_placement_is_searchable_and_persists_the_chosen_mode() {
        let target = SettingsTarget::TexNumberHints;
        assert_eq!(target.section(), SettingsSection::TexTools);
        for query in ["label numbers", "inlay hints", r"\eqref hover"] {
            assert!(settings_search_results(query).contains(&target), "{query}");
        }

        let base = AppSettings::default();
        assert_eq!(
            base.tex_number_hint_placement,
            TexNumberHintPlacement::Inline
        );
        let mut harness = Harness::builder().build_ui_state(
            show_tex_number_hint_placement,
            base.tex_number_hint_placement,
        );
        harness.run();
        harness.get_by_label("On hover").click();
        harness.run();

        let mut active = base.clone();
        active.apply_edits(
            &base,
            AppSettings {
                tex_number_hint_placement: *harness.state(),
                ..base.clone()
            },
        );
        assert_eq!(
            active.tex_number_hint_placement,
            TexNumberHintPlacement::Hover
        );
        assert_eq!(active.tex, base.tex);
        let mut json = serde_json::to_value(&active).unwrap();
        assert_eq!(json["tex_number_hint_placement"], "hover");
        assert_eq!(
            serde_json::from_value::<AppSettings>(json.clone()).unwrap(),
            active
        );
        json.as_object_mut()
            .unwrap()
            .remove("tex_number_hint_placement");
        assert_eq!(
            serde_json::from_value::<AppSettings>(json)
                .unwrap()
                .tex_number_hint_placement,
            TexNumberHintPlacement::Inline
        );

        harness.get_by_label("Inline").click();
        harness.run();
        assert_eq!(*harness.state(), TexNumberHintPlacement::Inline);
    }

    #[test]
    fn markdown_preamble_is_searchable_and_reset_restores_defaults() {
        let target = SettingsTarget::MarkdownPreamble;
        assert_eq!(target.section(), SettingsSection::TypstTools);
        assert!(settings_search_results("markdown preamble").contains(&target));

        let settings = AppSettings::default();
        let mut harness = Harness::builder()
            .with_size(Vec2::new(1000.0, 900.0))
            .build_ui_state(
                |ui, preamble: &mut String| show_markdown_preamble(ui, preamble, &settings, false),
                "#let render-markdown(body) = [Custom #body]".into(),
            );
        theme::configure_test_fonts(&harness.ctx);
        harness.run();
        harness.get_by_label("Markdown preamble").click();
        harness.run();
        harness.get_by_label("Reset preamble").click();
        harness.run();
        assert_eq!(harness.state(), &settings.markdown_preamble);
    }

    #[test]
    fn tinymist_configuration_editor_applies_valid_json_and_resets_visible_defaults() {
        use egui_kittest::kittest::by;
        let mut harness = Harness::builder()
            .with_size(Vec2::new(1000.0, 900.0))
            .build_ui_state(
                |ui, settings: &mut AppSettings| {
                    let original = settings.clone();
                    configuration_editor(
                        ui,
                        crate::toolchain::ToolKind::Tinymist,
                        &mut settings.tinymist_configuration,
                        &original,
                        None,
                        &mut None,
                    );
                },
                AppSettings::default(),
            );
        theme::configure_test_fonts(&harness.ctx);
        harness.run();
        harness
            .get_by_label("Tinymist configuration (JSON)")
            .click();
        harness.run();
        harness
            .get(by().role(egui::accesskit::Role::MultilineTextInput))
            .focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness
            .get(by().role(egui::accesskit::Role::MultilineTextInput))
            .type_text(r#"{"formatterMode":"invalid"}"#);
        harness.run();
        let defaults = crate::tinymist::default_server_configuration();
        assert_eq!(harness.state().tinymist_configuration, defaults);
        assert!(
            harness
                .query_by_label("formatterMode: choose typstyle, typstfmt, disable")
                .is_some()
        );
        harness
            .get(by().role(egui::accesskit::Role::MultilineTextInput))
            .focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness
            .get(by().role(egui::accesskit::Role::MultilineTextInput))
            .type_text(r#"{"formatterPrintWidth":100}"#);
        harness.run();
        harness.get_by_label("Apply configuration").click();
        harness.run();
        assert_eq!(
            harness.state().tinymist_configuration["formatterPrintWidth"],
            100
        );
        harness.get_by_label("Reset configuration").click();
        harness.run();
        assert_eq!(harness.state().tinymist_configuration, defaults);
    }

    #[test]
    fn provider_reset_restores_quiet_defaults_and_only_its_ignored_codes() {
        use crate::{tex::settings::TexSettings, toolchain::ToolKind};
        for kind in [ToolKind::Badness, ToolKind::Texlab] {
            let mut initial = AppSettings::default();
            initial.tex.badness_ignored_codes = vec!["custom-badness".into()];
            initial.tex.texlab_ignored_codes = vec!["custom-texlab".into()];
            initial.tex.badness_configuration = serde_json::json!({"lineWidth":99});
            initial.tex.texlab_configuration =
                serde_json::json!({"texlab":{"diagnosticsDelay":999}});
            let mut expected = initial.clone();
            let defaults = TexSettings::default();
            match kind {
                ToolKind::Badness => {
                    expected.tex.badness_configuration = defaults.badness_configuration;
                    expected.tex.badness_ignored_codes = defaults.badness_ignored_codes;
                }
                ToolKind::Texlab => {
                    expected.tex.texlab_configuration = defaults.texlab_configuration;
                    expected.tex.texlab_ignored_codes = defaults.texlab_ignored_codes;
                }
                _ => unreachable!(),
            }
            let mut harness = Harness::builder()
                .with_size(Vec2::new(1000.0, 900.0))
                .build_ui_state(
                    move |ui, settings: &mut AppSettings| {
                        let original = settings.clone();
                        let (configuration, codes) = match kind {
                            ToolKind::Badness => (
                                &mut settings.tex.badness_configuration,
                                &mut settings.tex.badness_ignored_codes,
                            ),
                            ToolKind::Texlab => (
                                &mut settings.tex.texlab_configuration,
                                &mut settings.tex.texlab_ignored_codes,
                            ),
                            _ => unreachable!(),
                        };
                        configuration_editor(
                            ui,
                            kind,
                            configuration,
                            &original,
                            Some(codes),
                            &mut None,
                        );
                    },
                    initial,
                );
            theme::configure_test_fonts(&harness.ctx);
            harness.run();
            harness
                .get_by_label(&format!("{} configuration (JSON)", kind.label()))
                .click();
            harness.run();
            harness.get_by_label("Reset configuration").click();
            harness.run();
            assert_eq!(
                *harness.state(),
                expected,
                "{} reset must remain provider-specific",
                kind.label()
            );
        }
    }

    #[test]
    fn ignored_diagnostic_codes_keep_the_comma_while_typing() {
        use crate::tex::settings::TexSettings;
        use egui_kittest::kittest::by;
        let mut harness = Harness::builder()
            .with_size(Vec2::new(900.0, 1200.0))
            .build_ui_state(
                |ui, settings: &mut TexSettings| {
                    ignored_codes_editor(ui, &mut settings.badness_ignored_codes)
                },
                TexSettings::default(),
            );
        harness.run();
        harness
            .get(by().role(egui::accesskit::Role::TextInput))
            .focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness
            .get(by().role(egui::accesskit::Role::TextInput))
            .type_text("first,");
        harness.run();
        harness
            .get(by().role(egui::accesskit::Role::TextInput))
            .type_text(" second");
        harness.run();
        assert_eq!(harness.state().badness_ignored_codes, ["first", "second"]);
    }

    #[test]
    fn underfull_box_preference_is_editable_and_independent_for_every_compiler() {
        use crate::tex::settings::{BuildEngine, TexSettings};
        let tools = crate::tex::tools::TexTools::resolve(&TexSettings::default());
        let mut harness = Harness::builder()
            .with_size(Vec2::new(900.0, 1400.0))
            .build_ui_state(
                move |ui, settings: &mut TexSettings| {
                    show_tex_preferences(ui, settings, &tools, &AppSettings::default(), &mut None);
                },
                TexSettings::default(),
            );
        harness.run();
        assert!(!harness.state().show_underfull_box_warnings);
        for engine in BuildEngine::ALL {
            harness.get_by_label(engine.label()).click();
            harness.run();
            let original = harness.state().clone();
            harness.get_by_label("Show underfull box warnings").click();
            harness.run();
            let mut expected = original.clone();
            expected.show_underfull_box_warnings = true;
            assert_eq!(*harness.state(), expected);
            assert_eq!(
                serde_json::to_value(harness.state()).unwrap()["show_underfull_box_warnings"],
                true
            );
            harness.get_by_label("Show underfull box warnings").click();
            harness.run();
            assert_eq!(*harness.state(), original);
        }
    }

    #[test]
    fn compiler_engine_driver_and_bibliography_controls_preserve_independent_choices() {
        use crate::tex::settings::{BuildDriver, BuildEngine, TexSettings};
        use egui_kittest::kittest::{NodeT as _, by};
        let mut tools = crate::tex::tools::TexTools::resolve(&TexSettings::default());
        tools.latexmk = Some("/test/latexmk".into());
        tools.biber = Some("/test/biber".into());
        let mut harness = Harness::builder()
            .with_size(Vec2::new(900.0, 800.0))
            .build_ui_state(
                move |ui, settings: &mut TexSettings| {
                    assert!(!show_tex_preferences(
                        ui,
                        settings,
                        &tools,
                        &AppSettings::default(),
                        &mut None,
                    ));
                },
                TexSettings::default(),
            );
        harness.run();
        for label in ["latexmk", "Direct engine", "Build bibliography"] {
            assert!(
                harness.get_by_label(label).accesskit_node().is_disabled(),
                "{label}"
            );
        }
        let initial = harness.state().clone();
        harness.get_by_label("Direct engine").click();
        harness.run();
        harness.get_by_label("Build bibliography").click();
        harness.run();
        assert_eq!(
            *harness.state(),
            initial,
            "Tectonic cannot change system-only choices"
        );
        harness.get_by_label("Biber options").click();
        harness.run_steps(6);
        for label in ["Biber executable", "Biber arguments"] {
            let field = harness.get(by().label(label).role(egui::accesskit::Role::TextInput));
            assert!(!field.accesskit_node().is_disabled(), "{label}");
        }
        harness.get_by_label("pdfLaTeX").click();
        harness.run();
        assert_eq!(harness.state().build_engine, BuildEngine::PdfLatex);
        assert_eq!(harness.state().build_driver, BuildDriver::Latexmk);
        for label in ["latexmk", "Direct engine", "Build bibliography"] {
            assert!(
                !harness.get_by_label(label).accesskit_node().is_disabled(),
                "{label}"
            );
        }
        let driver = harness.get_by_label("Driver:").rect();
        let latexmk = harness.get_by_label("latexmk").rect();
        let direct = harness.get_by_label("Direct engine").rect();
        let bibliography = harness.get_by_label("Build bibliography").rect();
        assert!(driver.right() <= latexmk.left() && latexmk.right() <= direct.left());
        assert!(direct.right() <= bibliography.left());
        assert!(
            (driver.center().y - bibliography.center().y).abs() <= 1.0,
            "driver and bibliography should share a compact row: {driver:?} {bibliography:?}"
        );

        harness.get_by_label("Build bibliography").click();
        harness.run();
        let mut expected = initial.clone();
        expected.build_engine = BuildEngine::PdfLatex;
        expected.bibliography_enabled = false;
        assert_eq!(
            *harness.state(),
            expected,
            "the bibliography toggle must only change itself"
        );
        harness.get_by_label("Direct engine").click();
        harness.run();
        expected.build_driver = BuildDriver::Direct;
        assert_eq!(*harness.state(), expected);
        assert!(
            harness
                .get_by_label("Build bibliography")
                .accesskit_node()
                .is_disabled()
        );
        harness.get_by_label("Build bibliography").click();
        harness.run();
        assert_eq!(
            *harness.state(),
            expected,
            "disabled bibliography controls cannot toggle"
        );
        harness.get_by_label("latexmk").click();
        harness.run();
        expected.build_driver = BuildDriver::Latexmk;
        assert_eq!(
            *harness.state(),
            expected,
            "switching back must retain the bibliography choice"
        );
        harness.get_by_label("Build bibliography").click();
        harness.run();
        expected.bibliography_enabled = true;
        assert_eq!(*harness.state(), expected);
        for engine in [
            BuildEngine::XeLatex,
            BuildEngine::LuaLatex,
            BuildEngine::Tectonic,
        ] {
            harness.get_by_label(engine.label()).click();
            harness.run();
            expected.build_engine = engine;
            assert_eq!(
                *harness.state(),
                expected,
                "engine changes preserve all other preferences"
            );
            for label in ["latexmk", "Direct engine", "Build bibliography"] {
                assert_eq!(
                    harness.get_by_label(label).accesskit_node().is_disabled(),
                    engine == BuildEngine::Tectonic,
                    "{} / {label}",
                    engine.label()
                );
            }
        }
    }

    #[test]
    fn revealing_a_tool_option_opens_its_disclosure_without_editing_preferences() {
        use crate::tex::settings::TexSettings;
        let original = TexSettings::default();
        let tools = crate::tex::tools::TexTools::resolve(&original);
        let mut harness = Harness::builder()
            .with_size(Vec2::new(900.0, 900.0))
            .build_ui_state(
                move |ui, (settings, pending): &mut (TexSettings, Option<SettingsTarget>)| {
                    show_tex_preferences(ui, settings, &tools, &AppSettings::default(), pending);
                },
                (original.clone(), None),
            );
        harness.run();
        assert!(harness.query_by_label("Biber executable").is_none());
        harness.state_mut().1 = Some(SettingsTarget::BiberOptions);
        harness.run_steps(6);
        harness.get_by_role_and_label(egui::accesskit::Role::TextInput, "Biber executable");
        assert_eq!(harness.state(), &(original, None));
    }

    #[test]
    fn compiler_cache_reset_requires_a_click_and_an_available_biber() {
        use crate::tex::settings::TexSettings;
        use egui_kittest::kittest::NodeT as _;
        let mut tools = crate::tex::tools::TexTools::resolve(&TexSettings::default());
        tools.biber = Some("/test/biber".into());
        let mut harness = Harness::builder()
            .with_size(Vec2::new(900.0, 800.0))
            .build_ui_state(
                |ui, state: &mut (TexSettings, crate::tex::tools::TexTools, usize)| {
                    if show_tex_preferences(
                        ui,
                        &mut state.0,
                        &state.1,
                        &AppSettings::default(),
                        &mut None,
                    ) {
                        state.2 += 1;
                    }
                },
                (TexSettings::default(), tools, 0),
            );
        harness.run();
        let preferences = harness.state().0.clone();
        assert_eq!(
            harness.state().2,
            0,
            "idle frames cannot request cache deletion"
        );
        assert!(
            !harness
                .get_by_label("Clear Biber cache")
                .accesskit_node()
                .is_disabled()
        );
        harness.get_by_label("Clear Biber cache").click();
        harness.run();
        assert_eq!(harness.state().2, 1);
        harness.run_steps(4);
        assert_eq!(
            harness.state().2,
            1,
            "a click must not repeat across later frames"
        );
        assert_eq!(
            harness.state().0,
            preferences,
            "cache reset does not edit compiler settings"
        );

        harness.state_mut().1.biber = None;
        harness.run();
        assert!(
            harness
                .get_by_label("Clear Biber cache")
                .accesskit_node()
                .is_disabled()
        );
        harness.get_by_label("Clear Biber cache").click();
        harness.run();
        assert_eq!(
            harness.state().2,
            1,
            "missing Biber cannot request cache deletion"
        );
        assert_eq!(harness.state().0, preferences);
        harness.state_mut().1.biber = Some("/test/biber".into());
        harness.run();
        assert_eq!(
            harness.state().2,
            1,
            "discovery alone cannot request cache deletion"
        );
        harness.get_by_label("Clear Biber cache").click();
        harness.run();
        assert_eq!(harness.state().2, 2);
        assert_eq!(harness.state().0, preferences);
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "fresh offscreen Glow compiler-controls review; no desktop activation or input"]
    fn compiler_preferences_framebuffer_review() {
        use crate::tex::settings::{BuildEngine, TexSettings};
        let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(".tiptoptyp/screenshots/agent-review/integrations");
        for (name, dark) in [("light", false), ("dark", true)] {
            let context = egui::Context::default();
            let imported = crate::builtin_themes::find(if dark {
                "catppuccin-mocha"
            } else {
                "catppuccin-latte"
            })
            .unwrap();
            theme::set_imported_palette(&context, Some((dark, imported.palette)));
            theme::configure_styles(&context);
            context.set_theme(if dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
            let mut settings = TexSettings {
                build_engine: BuildEngine::PdfLatex,
                ..Default::default()
            };
            let mut tools = crate::tex::tools::TexTools::resolve(&settings);
            tools.latexmk = Some("/test/latexmk".into());
            tools.biber = Some("/test/biber".into());
            let mut renderer = crate::test_framebuffer::Framebuffer::new([900, 620]);
            for step in 0..8 {
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 620.0))),
                        time: Some(step as f64 / 60.0),
                        ..Default::default()
                    },
                    |ui| {
                        ui.painter()
                            .rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);
                        ui.heading("TeX compiler");
                        assert!(!show_tex_preferences(
                            ui,
                            &mut settings,
                            &tools,
                            &AppSettings::default(),
                            &mut None,
                        ));
                    },
                );
                let path = (step == 7).then(|| directory.join(format!("compiler-{name}.png")));
                renderer.render(&context, output, path.as_deref());
            }
        }
    }

    #[test]
    fn tex_controls_keep_build_intelligence_format_and_lint_independent() {
        use crate::tex::settings::{Formatter, TexSettings};
        let tools = crate::tex::tools::TexTools::resolve(&TexSettings::default());
        let mut harness = Harness::builder()
            .with_size(Vec2::new(700.0, 600.0))
            .build_ui_state(
                |ui, settings: &mut TexSettings| {
                    show_tex_preferences(ui, settings, &tools, &AppSettings::default(), &mut None);
                },
                TexSettings::default(),
            );
        harness.run();
        harness.get_by_label("Build TeX documents").click();
        harness.run();
        assert!(!harness.state().build_enabled);
        assert!(harness.state().texlab_enabled && harness.state().lint);
        harness.get_by_label("TexLab editor intelligence").click();
        harness.run();
        assert!(!harness.state().texlab_enabled);
        assert!(harness.state().lint);
        harness.get_by_label("tex-fmt").click();
        harness.run();
        assert_eq!(harness.state().formatter, Formatter::TexFmt);
        assert!(harness.state().needs_badness());
        harness.get_by_label("Badness linting").click();
        harness.run();
        assert!(!harness.state().needs_badness());
        harness.get_by_label("TeX completions").click();
        harness.run();
        assert!(!harness.state().completion);
        assert!(harness.state().hover && harness.state().diagnostics);
    }

    #[test]
    fn settings_renderer_emits_actions_without_mutating_live_preferences_or_services() {
        use crate::preview::ServiceState;
        use crate::toolchain::{ToolKind, ToolOrigin};
        let captures = CaptureController::disabled_for_tests();
        let fonts = FontCatalog::default();
        let font_configuration = theme::FontConfiguration {
            custom_ui_loaded: false,
            custom_editor_loaded: false,
            weighted_ui_loaded: false,
            ui_weight_support: None,
            code_weight_support: None,
            editor_weight_support: theme::FontWeightSupport::Discrete {
                values: vec![400],
                default: 400,
            },
        };
        let typst = ToolResolution {
            bundled_program: None,
            command: Default::default(),
            kind: ToolKind::Typst,
            program: "typst".into(),
            origin: ToolOrigin::Bundled,
            fallback_reason: None,
        };
        let tinymist = ToolResolution {
            bundled_program: None,
            command: Default::default(),
            kind: ToolKind::Tinymist,
            program: "tinymist".into(),
            origin: ToolOrigin::Bundled,
            fallback_reason: None,
        };
        let mut harness = Harness::builder()
            .with_size(Vec2::new(700.0, 4000.0))
            .build_ui_state(
                move |ui,
                      state: &mut (
                    SettingsUiState,
                    AppSettings,
                    Vec<SettingsAction>,
                    Option<AppSettings>,
                )| {
                    SettingsPanel {
                        state: &mut state.0,
                        settings: &state.1,
                        pending_settings: state.3.as_ref(),
                        theme_override: None,
                        snapshot_scene: None,
                        font_catalog: &fonts,
                        font_catalog_scanning: false,
                        font_configuration: &font_configuration,
                        typst_tool: &typst,
                        tinymist_tool: &tinymist,
                        tex_tools: &crate::tex::tools::TexTools::resolve(
                            &crate::tex::settings::TexSettings::default(),
                        ),
                        status: SettingsStatus {
                            spelling_words: Arc::from([]),
                            backend_label: "PDFium",
                            preview_failure: None,
                            requested_backend: PreviewPreference::Interactive,
                            interactive_active: false,
                            resource_repair_component: None,
                            resource_repair_busy: false,
                            resource_repair_status: None,
                            capabilities: CapabilitySnapshot {
                                editing: ServiceState::Ready("ready".into()),
                                lsp: ServiceState::Failed("failure".into()),
                                interactive_preview: ServiceState::Failed("failure".into()),
                                pdf_generation: ServiceState::Ready("ready".into()),
                                pdf_rendering: ServiceState::Failed(
                                    "PDF page decoding failed".into(),
                                ),
                                link_extraction: ServiceState::Ready("ready".into()),
                            },
                        },
                        project_root: Path::new("."),
                        captures: &captures,
                        actions: &mut state.2,
                    }
                    .show(ui);
                },
                (
                    SettingsUiState::default(),
                    AppSettings {
                        preview_preference: PreviewPreference::Interactive,
                        ..AppSettings::default()
                    },
                    Vec::new(),
                    None,
                ),
            );
        harness.run();
        fn category(
            harness: &mut Harness<
                '_,
                (
                    SettingsUiState,
                    AppSettings,
                    Vec<SettingsAction>,
                    Option<AppSettings>,
                ),
            >,
            section: SettingsSection,
        ) {
            use egui_kittest::kittest::by;
            harness
                .get(
                    by().label(section.title())
                        .role(egui::accesskit::Role::Button),
                )
                .click();
            harness.run();
            assert_eq!(harness.state().0.category, section);
        }
        category(&mut harness, SettingsSection::TypstTools);
        harness.get_by_label("Shared with TeX tools");
        harness.get_by_label("Browse Typst packages…");
        assert!(
            harness
                .query_by_label("Keep existing TeX line breaks")
                .is_none()
        );
        category(&mut harness, SettingsSection::TexTools);
        harness.get_by_label("Shared with Typst tools");
        harness.get_by_label("Keep existing TeX line breaks");
        assert!(harness.query_by_label("Browse Typst packages…").is_none());
        for capability in ["Editing", "LSP", "Interactive", "PDF", "Rendering", "Links"] {
            harness.get_by_label(capability);
        }
        assert!(
            harness.state().2.is_empty(),
            "idle Settings must not emit updates"
        );
        category(&mut harness, SettingsSection::CommentControls);
        for label in [
            "Both off marker",
            "Both on marker",
            "Formatting off marker",
            "Formatting on marker",
            "Diagnostics off marker",
            "Diagnostics on marker",
        ] {
            harness.get_by_label(label);
        }
        assert!(
            harness.state().2.is_empty(),
            "opening comment controls must not change settings"
        );
        category(&mut harness, SettingsSection::Snippets);
        harness.get_by_label("Edit snippets…").click();
        harness.run();
        assert!(
            harness
                .state()
                .2
                .iter()
                .any(|action| matches!(action, SettingsAction::ShowSnippets))
        );
        assert!(
            harness.query_by_label("Snippet source").is_none(),
            "the manager belongs to its own window"
        );
        harness.state_mut().2.clear();
        category(&mut harness, SettingsSection::Preview);
        harness
            .get_by_label("Tinymist partial (experimental)")
            .click();
        harness.run();
        assert_eq!(
            harness.state().1.preview_preference,
            PreviewPreference::Interactive
        );
        assert!(harness.state().2.iter().any(|action| matches!(action,
            SettingsAction::Update(settings) if settings.preview_preference == PreviewPreference::InteractivePartial)));
        harness.state_mut().2.clear();
        if cfg!(target_os = "macos") {
            harness.get_by_label("Smooth Tinymist zoom").click();
            harness.run();
            assert!(harness.state().2.iter().any(|action| matches!(action,
                SettingsAction::Update(settings) if !settings.preview_zoom_snapshot)));
        } else {
            // Native snapshot support is disabled on other platforms.
            harness.get_by_label("Smooth Tinymist zoom");
            assert!(harness.state().2.is_empty());
        }
        harness.state_mut().2.clear();
        harness
            .get_by_label("Follow Typst edits in preview")
            .click();
        harness.run();
        assert!(harness.state().1.preview_follow_edits);
        assert!(harness.state().2.iter().any(|action| {
            matches!(action, SettingsAction::Update(settings) if !settings.preview_follow_edits)
        }));
        harness.state_mut().2.clear();
        harness.get_by_label("Follow TeX edits in preview").click();
        harness.run();
        assert!(!harness.state().1.tex_preview_follow_edits);
        assert!(harness.state().1.preview_follow_edits);
        assert!(harness.state().2.iter().any(|action| {
            matches!(action, SettingsAction::Update(settings) if settings.tex_preview_follow_edits && settings.preview_follow_edits)
        }));
        harness.state_mut().2.clear();
        category(&mut harness, SettingsSection::Editor);
        harness.get_by_label("Spaces").click();
        harness.run();
        assert!(harness.state().2.iter().any(|action| matches!(action, SettingsAction::Update(settings) if settings.indent_spaces == 0)));
        harness.state_mut().2.clear();
        category(&mut harness, SettingsSection::Writing);
        harness
            .get_by_label(SettingsTarget::AsciiPunctuation.label())
            .click();
        harness.run();
        assert!(harness.state().2.iter().any(|action| matches!(action, SettingsAction::Update(settings) if settings.ascii_punctuation)));
        harness.state_mut().2.clear();
        category(&mut harness, SettingsSection::Preview);
        harness.get_by_label("Retry Tinymist").click();
        harness.run();
        assert!(
            harness
                .state()
                .2
                .iter()
                .any(|a| matches!(a, SettingsAction::RetryTinymist))
        );
        harness.state_mut().2.clear();
        category(&mut harness, SettingsSection::Appearance);
        assert!(
            harness.query_by_label("Invert colors").is_none(),
            "advanced colors start collapsed"
        );
        harness.state_mut().0.scroll_target = Some(SettingsTarget::InvertColors);
        harness.run();
        harness.get_by_label("Invert colors").click();
        harness.run();
        assert!(!harness.state().1.theme_invert);
        assert!(
            harness
                .state()
                .2
                .iter()
                .any(|a| matches!(a, SettingsAction::Update(settings) if settings.theme_invert))
        );
        harness.state_mut().2.clear();
        harness.get_by_label("Fixed tab width").click();
        harness.run();
        assert!(
            harness
                .state()
                .2
                .iter()
                .any(|a| matches!(a, SettingsAction::Update(settings) if settings.fixed_tab_width))
        );
        harness.state_mut().2.clear();
        harness
            .get_by_label(SettingsTarget::FloatingStatusHistory.label())
            .click();
        harness.run();
        assert!(harness.state().1.floating_status_history);
        assert!(harness.state().2.iter().any(|action| matches!(
            action,
            SettingsAction::Update(settings) if !settings.floating_status_history
        )));
        harness.state_mut().2.clear();
        category(&mut harness, SettingsSection::Editor);
        harness.get_by_label("Side-by-side").click();
        harness.run();
        assert!(harness.state().2.iter().any(
            |a| matches!(a, SettingsAction::Update(settings) if settings.git_diff_style
                == crate::settings::GitDiffStyle::SideBySide)
        ));
        harness.state_mut().2.clear();
        category(&mut harness, SettingsSection::Appearance);
        harness.get_by_label("Overrides…").click();
        harness.run();
        assert!(
            harness
                .state()
                .2
                .iter()
                .any(|a| matches!(a, SettingsAction::ShowOverrides { .. }))
        );
        // A pending edit is already queued: idle frames must not enqueue it again.
        harness.state_mut().2.clear();
        let mut pending = harness.state().1.clone();
        pending.theme_invert = true;
        harness.state_mut().3 = Some(pending);
        harness.run();
        assert!(harness.state().2.is_empty());
        // Changing back to the live value must still cancel that pending edit.
        harness.get_by_label("Invert colors").click();
        harness.run();
        assert!(harness.state().2.iter().any(|action| matches!(action,
            SettingsAction::Update(settings) if !settings.theme_invert)));
    }

    #[test]
    fn delay_label_and_slider_wrap_as_one_control() {
        for width in [320.0, 360.0, 500.0, 620.0] {
            for delay in [250, 750, 5_000] {
                let mut harness = Harness::builder()
                    .with_size(Vec2::new(width, 220.0))
                    .build_ui_state(
                        |ui, delay| {
                            ui.horizontal_wrapped(|ui| {
                                ui.add_sized([width - 180.0, 20.0], egui::Button::new("Before"));
                                settings_slider_enabled(
                                    ui,
                                    "Auto-save delay",
                                    true,
                                    egui::Slider::new(delay, 250..=5_000)
                                        .suffix(" ms")
                                        .logarithmic(true),
                                );
                            });
                        },
                        delay,
                    );
                harness.run();
                let before = harness
                    .get_by_role_and_label(egui::accesskit::Role::Button, "Before")
                    .rect();
                let label = harness
                    .get_by_role_and_label(egui::accesskit::Role::Label, "Auto-save delay")
                    .rect();
                let slider = harness
                    .get_by_role_and_label(egui::accesskit::Role::Slider, "Auto-save delay")
                    .rect();
                assert!(
                    label.top() >= before.bottom(),
                    "width={width} label={label:?} before={before:?}"
                );
                assert!((label.center().y - slider.center().y).abs() < 1.0);
                assert!(label.right() <= slider.left());
                assert!(slider.right() <= width);
            }
        }
    }

    #[test]
    fn status_chips_wrap_intact_and_stay_within_the_window() {
        for width in [320.0, 360.0, 500.0, 620.0] {
            let mut harness = Harness::builder()
                .with_size(Vec2::new(width, 260.0))
                .build_ui(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([width - 75.0, 20.0], egui::Button::new("Before"));
                        for (name, status) in [
                            ("Tinymist", "Bundled"),
                            ("Watcher", "Starting"),
                            ("Syntax", "Ready"),
                        ] {
                            show_status_chip(ui, name, status, "status detail", Color32::GREEN);
                        }
                    });
                });
            harness.run();
            for (name, status) in [
                ("Tinymist", "Bundled"),
                ("Watcher", "Starting"),
                ("Syntax", "Ready"),
            ] {
                let name = harness
                    .get_by_role_and_label(egui::accesskit::Role::Label, name)
                    .rect();
                let status = harness
                    .get_by_role_and_label(egui::accesskit::Role::Label, status)
                    .rect();
                assert!(
                    (name.center().y - status.center().y).abs() < 1.0,
                    "width={width}: {name:?} {status:?}"
                );
                assert!(status.right() <= width && name.left() >= 0.0);
            }
            assert!(
                harness.get_by_label("Tinymist").rect().top()
                    >= harness.get_by_label("Before").rect().bottom()
            );
        }
    }

    #[test]
    fn each_theme_slot_lists_matching_themes_first_and_accepts_the_other_mode() {
        for appearance in [egui::Theme::Light, egui::Theme::Dark] {
            let mut harness = Harness::builder()
                .with_size(Vec2::new(360.0, 1600.0))
                .build_ui_state(
                    |ui, choice| show_theme_choices(ui, choice, appearance),
                    ColorThemeChoice::builtin("tiptop-light"),
                );
            harness.run();
            let light = harness.get_by_label("Light themes").rect();
            let dark = harness.get_by_label("Dark themes").rect();
            assert_eq!(light.top() < dark.top(), appearance == egui::Theme::Light);
            let target = builtin_themes::default_for_mode(appearance == egui::Theme::Light);
            harness.get_by_label(target.name).click();
            harness.run();
            assert_eq!(*harness.state(), ColorThemeChoice::builtin(target.id));
        }
    }

    #[test]
    fn color_controls_edit_and_reset_without_overflow() {
        for width in [320.0, 500.0, 700.0] {
            let mut harness = Harness::builder()
                .with_size(Vec2::new(width, 360.0))
                .build_ui_state(
                    show_theme_color_controls,
                    crate::theme_transform::ThemeTransform::default(),
                );
            harness.run();
            harness.get_by_label("Invert colors").click();
            harness.run_steps(4);
            assert!(harness.state().invert);
            for label in [
                "Hue shift",
                "Luminosity",
                "Brightness",
                "Contrast",
                "Saturation",
            ] {
                let slider = harness.get_by_role_and_label(egui::accesskit::Role::Slider, label);
                let label_rect = harness
                    .get_by_role_and_label(egui::accesskit::Role::Label, label)
                    .rect();
                assert!((slider.rect().center().y - label_rect.center().y).abs() < 1.0);
                assert!(slider.rect().right() <= width);
                let pos = Pos2::new(
                    slider.rect().left() + slider.rect().width() * 0.75,
                    slider.rect().center().y,
                );
                harness.event(egui::Event::PointerMoved(pos));
                for pressed in [true, false] {
                    harness.event(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                // Hover cards deliberately request animation frames.
                harness.run_steps(4);
            }
            assert_ne!(*harness.state(), Default::default());
            assert_ne!(harness.state().hue_shift_degrees, 0.0);
            assert_ne!(harness.state().colors.luminosity, 0);
            assert_ne!(harness.state().colors.brightness, 0);
            assert_ne!(harness.state().colors.contrast, 100);
            assert_ne!(harness.state().colors.saturation, 100);
            harness.get_by_label("Reset colors").click();
            harness.run_steps(4);
            assert_eq!(*harness.state(), Default::default());
        }
    }

    #[test]
    fn unified_color_reset_also_handles_only_inversion_or_hue() {
        for transform in [
            crate::theme_transform::ThemeTransform::new(true, 0.0),
            crate::theme_transform::ThemeTransform::new(false, 30.0),
        ] {
            let mut harness =
                Harness::builder().build_ui_state(show_theme_color_controls, transform);
            harness.run();
            harness.get_by_label("Reset colors").click();
            harness.run_steps(4);
            assert_eq!(*harness.state(), Default::default());
        }
    }

    #[test]
    fn only_nonobvious_color_controls_offer_hints() {
        let mut harness = Harness::builder()
            .with_size(Vec2::new(500.0, 400.0))
            .build_ui(|ui| {
                install_hover_runtime_config(ui.ctx(), Duration::ZERO);
                let id = settings_hover_tooltip_id(ui.ctx());
                ui.ctx()
                    .data_mut(|data| data.remove::<HoverTooltipOverlay>(id));
                show_theme_color_controls(ui, &mut Default::default());
            });
        for (label, expected) in [
            ("Luminosity", true),
            ("Brightness", false),
            ("Contrast", false),
            ("Saturation", true),
            ("Hue shift", false),
        ] {
            let rect = harness
                .get_by_role_and_label(egui::accesskit::Role::Slider, label)
                .rect();
            harness.hover_at(rect.center());
            harness.run_steps(4);
            let id = settings_hover_tooltip_id(&harness.ctx);
            let hint = harness
                .ctx
                .data(|data| data.get_temp::<HoverTooltipOverlay>(id));
            assert_eq!(hint.is_some(), expected, "{label}");
        }
    }

    #[test]
    fn status_hints_skip_repeated_labels_but_keep_diagnostics() {
        for detail in [
            "",
            "Ready",
            " ready. ",
            "Watcher",
            "Watcher Ready",
            "Watcher: Ready",
        ] {
            assert!(
                !settings_status_has_detail("Watcher", "Ready", detail),
                "{detail}"
            );
        }
        for detail in [
            "Watching 4 files",
            "Bundled 0.15.1 · /path/to/typst",
            "Connection timed out; retrying",
        ] {
            assert!(settings_status_has_detail("Watcher", "Ready", detail));
        }
        let mut harness = Harness::builder().build_ui_state(
            |ui, detail| {
                install_hover_runtime_config(ui.ctx(), Duration::ZERO);
                let id = settings_hover_tooltip_id(ui.ctx());
                ui.ctx()
                    .data_mut(|data| data.remove::<HoverTooltipOverlay>(id));
                show_status_chip(ui, "Watcher", "Ready", detail, Color32::GREEN);
            },
            "Ready".to_owned(),
        );
        harness.hover_at(harness.get_by_label("Watcher").rect().center());
        harness.run_steps(4);
        let id = settings_hover_tooltip_id(&harness.ctx);
        assert!(
            harness
                .ctx
                .data(|data| data.get_temp::<HoverTooltipOverlay>(id))
                .is_none()
        );
        *harness.state_mut() = "Watching 4 files".to_owned();
        harness.run_steps(4);
        assert_eq!(
            harness
                .ctx
                .data(|data| data.get_temp::<HoverTooltipOverlay>(id))
                .unwrap()
                .detail,
            "Watching 4 files".into()
        );
    }

    #[test]
    fn local_hints_fit_content_and_shrink_after_long_messages() {
        for width in [320.0, 360.0, 500.0, 700.0] {
            let mut harness = Harness::builder()
                .with_size(Vec2::new(width, 400.0))
                .build_ui_state(
                    |ui, state: &mut (String, Rect)| {
                        state.1 = show_local_tooltip_card(
                            ui.ctx(),
                            Pos2::new(width - 30.0, 365.0),
                            &state.0,
                            1.0,
                        );
                    },
                    ("Move Files up".to_owned(), Rect::NOTHING),
                );
            harness.run();
            let short = harness.state().1;
            assert!(short.width() < 150.0 && short.height() < 50.0, "{short:?}");
            for detail in [
                LUMINOSITY_HINT.to_owned(),
                format!("/{}tool.typ", "a-long-directory/".repeat(25)),
                "A useful diagnostic detail.\n".repeat(40),
                "Move Files up".to_owned(),
            ] {
                harness.state_mut().0 = detail;
                harness.run();
                let card = harness.state().1;
                let bounds = harness.ctx.content_rect().shrink(theme::SPACE.small);
                assert!(
                    bounds.expand(1.0).contains_rect(card),
                    "width={width} card={card:?} bounds={bounds:?}"
                );
            }
            assert_eq!(harness.state().1.size(), short.size());
        }
    }
}

#[cfg(test)]
#[path = "settings_writing_tests.rs"]
mod writing_tests;
