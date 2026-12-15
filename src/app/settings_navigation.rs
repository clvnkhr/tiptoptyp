//! Transient Settings navigation; categories never alter saved preferences.
use super::{SettingsSection, SettingsTarget};
use eframe::egui;
use std::sync::LazyLock;

struct SearchEntry {
    target: SettingsTarget,
    label: Vec<String>,
    aliases: Vec<String>,
}

impl SearchEntry {
    fn new(target: SettingsTarget) -> Self {
        let mut aliases = search_words(target.search_text()).collect::<Vec<_>>();
        aliases.extend(search_words(target.section().title()));
        if target == SettingsTarget::Autofix {
            for &rule in crate::tex::autofix::Rule::ALL {
                for text in [rule.id(), rule.label(), rule.description()] {
                    aliases.extend(search_words(text));
                }
            }
        }
        Self {
            target,
            label: search_words(target.label()).collect(),
            aliases,
        }
    }

    fn rank(&self, terms: &[String]) -> Option<(u8, usize, usize)> {
        let mut missing_from_label = 0;
        let mut partial_matches = 0;
        for term in terms {
            if let Some(quality) = word_match(&self.label, term) {
                partial_matches += quality;
            } else {
                missing_from_label += 1;
                partial_matches += word_match(&self.aliases, term)?;
            }
        }
        let label_rank = if self.label == terms {
            0
        } else if self.label.starts_with(terms) {
            1
        } else if self.label.windows(terms.len()).any(|words| words == terms) {
            2
        } else if missing_from_label == 0 {
            3
        } else {
            4
        };
        Some((label_rank, missing_from_label, partial_matches))
    }
}

fn search_words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

fn word_match(words: &[String], term: &str) -> Option<usize> {
    if words.iter().any(|word| word == term) {
        Some(0)
    } else if words.iter().any(|word| word.starts_with(term)) {
        Some(1)
    } else if words.iter().any(|word| word.contains(term)) {
        Some(2)
    } else {
        None
    }
}

pub(super) fn search(query: &str) -> Vec<SettingsTarget> {
    let terms: Vec<_> = search_words(query).collect();
    if terms.is_empty() {
        return Vec::new();
    }
    static CATALOG: LazyLock<Vec<SearchEntry>> = LazyLock::new(|| {
        SettingsTarget::ALL
            .into_iter()
            .map(SearchEntry::new)
            .collect()
    });
    let mut matches = CATALOG
        .iter()
        .filter_map(|entry| entry.rank(&terms).map(|rank| (rank, entry.target)))
        .collect::<Vec<_>>();
    matches.sort_by_key(|(rank, _)| *rank);
    matches.into_iter().map(|(_, target)| target).collect()
}

#[derive(Default)]
pub(super) struct SearchResults {
    query: String,
    matches: Vec<SettingsTarget>,
    selected: usize,
    composing: bool,
}

impl SearchResults {
    pub(super) fn update_for(
        &mut self,
        query: &str,
        detached: Option<super::settings_window::ToolWindow>,
    ) -> bool {
        if self.query == query {
            return false;
        }
        self.query.clear();
        self.query.push_str(query);
        self.matches = search(query);
        if let Some(tool) = detached {
            self.matches.retain(|target| {
                target.section() == tool.section()
                    || matches!(
                        target,
                        SettingsTarget::RefreshBinaryStatus
                            | SettingsTarget::ToolchainStatus
                            | SettingsTarget::ProjectRoot
                            | SettingsTarget::UiScreenshots
                    )
            });
        }
        self.selected = 0;
        true
    }

    pub(super) fn matches(&self) -> &[SettingsTarget] {
        &self.matches
    }

    pub(super) fn selected(&self) -> Option<SettingsTarget> {
        self.matches.get(self.selected).copied()
    }

    pub(super) fn consume_navigation(
        &mut self,
        input: &mut egui::InputState,
        search_focused: bool,
    ) -> (bool, bool) {
        if !input.focused || !search_focused {
            self.composing = false;
            return (false, false);
        }
        // Let the input method use arrows and Return to choose a candidate.
        let mut composing = self.composing;
        for event in &input.events {
            match event {
                egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                    self.composing = !text.is_empty();
                    composing = true;
                }
                egui::Event::Ime(egui::ImeEvent::Commit(_)) => {
                    self.composing = false;
                    composing = true;
                }
                _ => {}
            }
        }
        if composing {
            return (false, false);
        }

        let previous = self.selected;
        let mut submit = false;
        input.events.retain(|event| {
            let egui::Event::Key {
                key,
                modifiers,
                pressed: true,
                repeat,
                ..
            } = event
            else {
                return true;
            };
            if modifiers.any() {
                return true;
            }
            match key {
                egui::Key::ArrowUp if !self.matches.is_empty() => {
                    self.selected = self.selected.saturating_sub(1);
                }
                egui::Key::ArrowDown if !self.matches.is_empty() => {
                    self.selected = (self.selected + 1).min(self.matches.len() - 1);
                }
                egui::Key::Enter => submit |= !*repeat,
                _ => return true,
            }
            false
        });
        (self.selected != previous, submit)
    }
}

fn focus_target_id(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::new(("settings-keyboard-target", viewport))
}

pub(super) fn request_target_focus(context: &egui::Context, target: SettingsTarget) {
    let id = focus_target_id(context.viewport_id());
    context.data_mut(|data| data.insert_temp(id, target));
}

pub(super) fn clear_target_focus(context: &egui::Context, viewport: egui::ViewportId) {
    context.data_mut(|data| data.remove::<SettingsTarget>(focus_target_id(viewport)));
}

pub(super) fn focus_target(ui: &mut egui::Ui, target: SettingsTarget, rect: egui::Rect) {
    let request = focus_target_id(ui.ctx().viewport_id());
    let should_focus = ui.data_mut(|data| {
        if data.get_temp::<SettingsTarget>(request) == Some(target) {
            data.remove::<SettingsTarget>(request);
            true
        } else {
            false
        }
    });
    if should_focus {
        // Register a stop for this pass so egui can advance to the next actual
        // control in the form. The anchor never becomes part of normal Tab order.
        let anchor = ui.make_persistent_id(("settings-focus-anchor", target.id()));
        ui.memory_mut(|memory| {
            memory.request_focus(anchor);
            memory.move_focus(egui::FocusDirection::Next);
        });
        ui.interact(rect, anchor, egui::Sense::focusable_noninteractive());
    }
}

/// Measure what the real buttons draw, including their actual frame margins.
/// This keeps category labels intact when the interface font or scale changes.
pub(super) fn rail_width(ui: &egui::Ui) -> f32 {
    let style = ui.style().button_style(
        &egui::widget_style::Classes::default(),
        egui::widget_style::WidgetState::Inactive,
    );
    let font = style.text_style.font_id;
    let label_width = SettingsSection::ALL
        .into_iter()
        .map(|section| {
            ui.fonts_mut(|fonts| {
                fonts.layout_no_wrap(section.title().into(), font.clone(), egui::Color32::WHITE)
            })
            .size()
            .x
        })
        .fold(0.0_f32, f32::max);
    (label_width + style.frame.inner_margin.sum().x).ceil()
}
pub(super) fn uses_rail(width: f32) -> bool {
    width >= 680.0
}

pub(super) fn rail(ui: &mut egui::Ui, selected: &mut SettingsSection) {
    let width = rail_width(ui);
    ui.set_width(width);
    for section in SettingsSection::ALL {
        let response = ui.add_sized(
            [width, ui.spacing().interact_size.y],
            egui::Button::new((section.title(), egui::Atom::grow()))
                .selected(*selected == section)
                .frame_when_inactive(*selected == section)
                .gap(0.0)
                .wrap_mode(egui::TextWrapMode::Extend),
        );
        observe(section, &response);
        if response.clicked() {
            *selected = section;
        }
    }
}

pub(super) fn scrolling_rail(ui: &mut egui::Ui, selected: &mut SettingsSection) {
    ui.scope(|ui| {
        // Let short windows scroll the category list without reserving a new
        // horizontal column or covering the measured labels with a wide bar.
        let scroll = &mut ui.spacing_mut().scroll;
        scroll.floating = true;
        scroll.floating_allocated_width = 0.0;
        scroll.bar_width = scroll.floating_width;
        scroll.content_margin = egui::Margin::ZERO;
        egui::ScrollArea::vertical()
            .id_salt("settings-category-rail")
            .auto_shrink([false, false])
            .show(ui, |ui| rail(ui, selected));
    });
}

pub(super) fn selector(ui: &mut egui::Ui, selected: &mut SettingsSection) {
    let response = egui::ComboBox::from_id_salt("settings-category")
        .width(105.0)
        .selected_text(selected.title())
        .show_ui(ui, |ui| {
            for section in SettingsSection::ALL {
                let response = ui.selectable_value(selected, section, section.title());
                observe(section, &response);
            }
        })
        .response;
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe("settings.category.selector", &response);
    let _ = response;
}
fn observe(section: SettingsSection, response: &egui::Response) {
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe(&format!("settings.category.{}", section.title()), response);
    let _ = (section, response);
}

pub(super) fn route_target(
    selected: &mut SettingsSection,
    colors_open: &mut bool,
    target: SettingsTarget,
) {
    *selected = target.section();
    if matches!(
        target,
        SettingsTarget::InvertColors | SettingsTarget::HueShift | SettingsTarget::ThemeColors
    ) {
        *colors_open = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Vec2;
    use egui_kittest::{Harness, kittest::Queryable as _};

    #[test]
    fn autofixing_has_a_dedicated_category_and_owns_liquid_fix_setup() {
        assert!(
            SettingsSection::ALL
                .iter()
                .any(|section| section.title() == "Autofixing")
        );
        assert_eq!(SettingsTarget::LiquidFix.section().title(), "Autofixing");
    }

    #[test]
    fn common_searches_rank_the_specific_control_first() {
        use SettingsTarget::*;
        for (query, target) in [
            ("tex-fmt", TexFormatter),
            ("LaTeX formatter", TexFormatter),
            ("Tectonic", TexBuildEngine),
            ("formatterProseWrap", TinymistConfiguration),
            ("sort BibTeX entries", BibtexEditor),
            ("clear Biber cache", BiberCache),
            ("label prefix", TexLabelPrefixes),
            ("label number hints", TexNumberHints),
            ("%ttt: off", CommentControls),
            ("Markdown PDF", MarkdownPreamble),
            ("reduce memory in inactive windows", ParkInactiveWindows),
            ("background parking timeout", ParkInactiveAfter),
            ("vim mode", VimMode),
            ("vim key bindings", VimKeyBindings),
        ] {
            assert_eq!(search(query).first(), Some(&target), "{query:?}");
        }
    }

    #[test]
    fn autofix_rules_and_liquid_model_setup_are_searchable_in_their_new_category() {
        for query in [
            "autofix",
            "eqref",
            "ref",
            "tilde",
            "nbsp",
            "TeX fixes",
            "Autofix on manual save",
            "Autofix on autosave",
        ] {
            assert!(
                super::super::settings_search_results(query).contains(&SettingsTarget::Autofix),
                "{query}"
            );
        }
        for &rule in crate::tex::autofix::Rule::ALL {
            assert!(
                super::super::settings_search_results(rule.label())
                    .contains(&SettingsTarget::Autofix),
                "{}",
                rule.label()
            );
            assert!(
                super::super::settings_search_results(rule.id()).contains(&SettingsTarget::Autofix),
                "{}",
                rule.id()
            );
        }
        for query in ["fix model", "Liquid fix", "autofixing download"] {
            assert!(
                super::super::settings_search_results(query).contains(&SettingsTarget::LiquidFix),
                "{query}"
            );
        }
        assert_eq!(
            SettingsTarget::Autofix.section(),
            SettingsSection::Autofixing
        );
        assert_eq!(
            SettingsTarget::LiquidGrammar.section(),
            SettingsSection::Grammar
        );
    }

    #[test]
    fn every_search_target_has_a_visible_category_and_colors_reveal_only_when_needed() {
        for target in SettingsTarget::ALL {
            let mut selected = SettingsSection::Templates;
            let mut colors = false;
            route_target(&mut selected, &mut colors, target);
            assert!(SettingsSection::ALL.contains(&selected));
            assert_eq!(selected, target.section());
            assert_eq!(
                colors,
                matches!(
                    target,
                    SettingsTarget::InvertColors
                        | SettingsTarget::HueShift
                        | SettingsTarget::ThemeColors
                )
            );
        }
    }
    #[test]
    fn categories_select_without_changing_preferences() {
        let mut harness = Harness::builder()
            .with_size(Vec2::new(140.0, 360.0))
            .build_ui_state(rail, SettingsSection::Appearance);
        harness.run();
        for section in SettingsSection::ALL {
            harness.get_by_label(section.title()).click();
            harness.run();
            assert_eq!(*harness.state(), section);
        }
    }
    #[test]
    fn rail_is_left_aligned_and_fits_exactly_the_widest_label_at_each_font_scale() {
        for font_size in [12.0, 19.0, 28.0] {
            for scale in [1.0, 2.0] {
                let mut harness = Harness::builder()
                    .with_size(Vec2::new(350.0, 500.0))
                    .build_ui_state(rail, SettingsSection::Appearance);
                harness.ctx.set_pixels_per_point(scale);
                harness.ctx.style_mut_of(harness.ctx.theme(), |style| {
                    style.text_styles.insert(
                        egui::TextStyle::Button,
                        egui::FontId::proportional(font_size),
                    );
                });
                harness.run();
                let rows = SettingsSection::ALL.map(|section| {
                    let button = harness.get_by_label(section.title()).rect();
                    let text = harness
                        .output()
                        .shapes
                        .iter()
                        .find_map(|shape| {
                            if let egui::Shape::Text(text) = &shape.shape
                                && text.galley.job.text == section.title()
                            {
                                Some(text)
                            } else {
                                None
                            }
                        })
                        .expect("every category paints its complete label");
                    assert!(
                        button
                            .contains_rect(egui::Rect::from_min_size(text.pos, text.galley.size())),
                        "{font_size}px at {scale}x clips {}: {button:?}",
                        section.title()
                    );
                    (button, text.pos.x, text.galley.size().x)
                });
                for (button, text_left, _) in rows {
                    assert!((button.width() - rows[0].0.width()).abs() < 0.01);
                    assert!(
                        (text_left - rows[0].1).abs() < 0.01,
                        "category text must align left"
                    );
                }
                let widest = rows.into_iter().map(|row| row.2).fold(0.0_f32, f32::max);
                let margin = harness
                    .ctx
                    .style_of(harness.ctx.theme())
                    .button_style(
                        &egui::widget_style::Classes::default(),
                        egui::widget_style::WidgetState::Inactive,
                    )
                    .frame
                    .inner_margin
                    .sum()
                    .x;
                assert!(
                    (rows[0].0.width() - widest - margin).abs() < 1.01,
                    "rail must not reserve excess blank width"
                );
            }
        }
    }

    #[test]
    fn narrow_window_uses_a_selector_instead_of_squeezing_the_form() {
        assert!(!uses_rail(400.0));
        assert!(!uses_rail(679.0));
        assert!(uses_rail(680.0));
    }
}
