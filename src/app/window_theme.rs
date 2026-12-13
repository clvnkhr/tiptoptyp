use super::{settings_controls::color_theme_choice_label, *};
use crate::builtin_themes;

pub(super) const SALT: &str = "tiptoptyp-window-theme";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ThemeScope {
    Window,
    Workspace,
}

impl EditorApp {
    pub(super) fn open_window_theme(&mut self, context: &egui::Context) {
        self.window_theme_scope = Some(ThemeScope::Window);
        ChildViewHost::request_focus_on_show(context, SALT);
    }

    pub(super) fn close_window_theme(&mut self, context: &egui::Context) {
        self.window_theme_scope = None;
        ChildViewHost::close(context, SALT);
        crate::window_host::return_focus(context);
    }

    pub(super) fn show_window_theme(&mut self, context: &egui::Context) {
        if self.window_theme_scope.is_none() {
            return;
        }
        let Some(owner) = context.input(|input| input.viewport().inner_rect) else {
            return;
        };
        let appearance = context.theme();
        let style = context.style_of(appearance);
        let settings = self.pending_settings.as_ref().unwrap_or(&self.settings);
        ChildViewHost::update_input(
            context,
            SALT,
            (
                owner,
                self.workspace_root.clone(),
                self.window_theme.clone(),
                self.workspace_root
                    .to_str()
                    .and_then(|root| settings.workspace_themes.get(root))
                    .cloned(),
                settings.light_theme.clone(),
                settings.dark_theme.clone(),
            ),
        );
        self.show_owned_child(
            context,
            ChildViewSpec::modal(SALT, "Window Theme", owner, "window-theme"),
            appearance,
            &style,
            move |app, ui, input| {
                let Some(mut scope) = app.window_theme_scope else {
                    return;
                };
                let style = ui.style().clone();
                let settings = app.pending_settings.as_ref().unwrap_or(&app.settings);
                let workspace = app
                    .workspace_root
                    .to_str()
                    .filter(|root| Path::new(root).is_absolute());
                let inherited = workspace.and_then(|root| settings.workspace_themes.get(root));
                let imported = [&settings.light_theme, &settings.dark_theme];
                let mut window_theme = app.window_theme.clone();
                let mut workspace_theme = inherited.cloned();
                let mut close = input.close_requested || input.cancel_pressed;
                let label = app
                    .workspace_root
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map_or_else(
                        || "This workspace".to_owned(),
                        |name| format!("Workspace · {name}"),
                    );
                egui::Area::new(viewport_scoped_id(ui.ctx(), "window-theme-card"))
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ui.ctx(), |ui| {
                        theme::dialog_card_frame(&style).show(ui, |ui| {
                            theme::apply_compact_tool_spacing(ui);
                            ui.set_width((owner.width() - 48.0).clamp(1.0, 388.0));
                            ui.heading("Window Theme");
                            ui.horizontal(|ui| {
                                let window = ui.selectable_value(
                                    &mut scope,
                                    ThemeScope::Window,
                                    "This window",
                                );
                                observe("scope", "window", &window);
                                ui.add_enabled_ui(workspace.is_some(), |ui| {
                                    let workspace = ui.selectable_value(
                                        &mut scope,
                                        ThemeScope::Workspace,
                                        &label,
                                    );
                                    observe("scope", "workspace", &workspace);
                                });
                            });
                            egui::ScrollArea::vertical()
                                .id_salt(match scope {
                                    ThemeScope::Window => "window",
                                    ThemeScope::Workspace => "workspace",
                                })
                                .max_height((owner.height() - 136.0).clamp(24.0, 244.0))
                                .show(ui, |ui| match scope {
                                    ThemeScope::Window => theme_list(
                                        ui,
                                        "window",
                                        &mut window_theme,
                                        "Use workspace theme",
                                        imported,
                                    ),
                                    ThemeScope::Workspace => theme_list(
                                        ui,
                                        "workspace",
                                        &mut workspace_theme,
                                        "Use default theme",
                                        imported,
                                    ),
                                });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    close |= super::icons::action_button(ui, "Done").clicked();
                                },
                            );
                        });
                    });

                let workspace_change = workspace
                    .filter(|_| workspace_theme.as_ref() != inherited)
                    .map(|root| (root.to_owned(), workspace_theme));
                if app.window_theme_scope != Some(scope) {
                    app.window_theme_scope = Some(scope);
                    ui.ctx().request_repaint();
                }
                let window_change = window_theme != app.window_theme;
                if close || window_change || workspace_change.is_some() {
                    app.after_child_paint(ui.ctx(), move |app, context| {
                        if window_change {
                            app.window_theme = window_theme;
                            context.request_repaint();
                        }
                        if let Some((workspace, choice)) = workspace_change {
                            let mut edited = app.settings_snapshot();
                            if let Some(choice) = choice {
                                edited.workspace_themes.insert(workspace, choice);
                            } else {
                                edited.workspace_themes.remove(&workspace);
                            }
                            app.queue_settings(edited, context);
                        }
                        if close {
                            app.close_window_theme(context);
                        }
                    });
                }
            },
        );
    }
}

fn theme_list(
    ui: &mut egui::Ui,
    scope: &'static str,
    choice: &mut Option<ColorThemeChoice>,
    inherit: &'static str,
    imported: [&ColorThemeChoice; 2],
) {
    let reset = ui.selectable_value(choice, None, inherit);
    observe(scope, "inherit", &reset);
    for (index, imported_choice) in imported.into_iter().enumerate() {
        if matches!(imported_choice, ColorThemeChoice::Sublime(_))
            && (index == 0 || imported_choice != imported[0])
        {
            ui.selectable_value(
                choice,
                Some(imported_choice.clone()),
                color_theme_choice_label(imported_choice),
            );
        }
    }
    for dark in [false, true] {
        builtin_choice(ui, scope, choice, builtin_themes::default_for_mode(dark));
    }
    for dark in [false, true] {
        ui.separator();
        ui.strong(if dark { "Dark themes" } else { "Light themes" });
        let default = builtin_themes::default_for_mode(dark).id;
        for builtin in builtin_themes::for_mode(dark).filter(|theme| theme.id != default) {
            builtin_choice(ui, scope, choice, builtin);
        }
    }
}

fn builtin_choice(
    ui: &mut egui::Ui,
    scope: &'static str,
    choice: &mut Option<ColorThemeChoice>,
    builtin: &builtin_themes::BuiltinTheme,
) {
    let selected =
        matches!(choice.as_ref(), Some(ColorThemeChoice::Builtin(id)) if id == builtin.id);
    let option = ui.selectable_label(selected, builtin.name);
    observe(scope, builtin.id, &option);
    if option.clicked() {
        *choice = Some(ColorThemeChoice::builtin(builtin.id));
    }
}

fn observe(_scope: &str, _name: &str, _response: &egui::Response) {
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    if _response.interact_rect.is_positive() {
        crate::desktop_test::observe(&format!("window_theme.{_scope}.{_name}"), _response);
    }
}
