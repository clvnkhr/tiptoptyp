//! The Resources page scans only on entry, refresh or a completed install.
//! Removal stays in the settings owner even if the user navigates away.
use super::settings_panel::SettingsAction;
use crate::{
    downloads::{Inventory, Item},
    settings::AppSettings,
    worker::{LatestJob, LatestJobPoll},
};
use eframe::egui;

#[derive(Default)]
pub(super) struct Resources {
    state: State,
    job: LatestJob<Inventory>,
    folder: String,
    installing: bool,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Scanning,
    Ready(Inventory),
    Confirm(Inventory, usize),
    Removing(String),
    Failed(String),
}

impl Resources {
    pub(super) fn poll(&mut self, visible: bool, actions: &mut Vec<SettingsAction>) {
        match self.job.poll() {
            LatestJobPoll::Ready(inventory) => {
                if let State::Removing(label) = &self.state {
                    actions.push(SettingsAction::ResourceNotice(Ok(format!(
                        "Deleted {label}"
                    ))));
                }
                if !inventory.errors.is_empty() {
                    actions.push(SettingsAction::ResourceNotice(Err(inventory
                        .errors
                        .join("\n"))));
                }
                self.state = State::Ready(inventory);
            }
            LatestJobPoll::Failed(message) => {
                actions.push(SettingsAction::ResourceNotice(Err(message.clone())));
                self.state = State::Failed(message);
            }
            _ => {}
        }
        if !visible {
            self.leave();
        }
    }

    pub(super) fn leave(&mut self) {
        if !matches!(self.state, State::Removing(_)) {
            self.job.supersede();
            self.state = State::Idle;
        }
    }

    fn start(
        &mut self,
        ui: &egui::Ui,
        settings: &AppSettings,
        remove: Option<Item>,
        actions: &mut Vec<SettingsAction>,
    ) {
        self.folder.clone_from(&settings.liquid_cache_directory);
        let folder = self.folder.clone();
        let ltex = settings.ltex.enabled;
        self.state = match &remove {
            Some(item) => State::Removing(item.label.clone()),
            None => State::Scanning,
        };
        if let Err(message) =
            self.job
                .start_and_repaint("downloaded-resources", ui.ctx(), move || {
                    if let Some(item) = remove {
                        item.remove(&folder, ltex)?;
                    }
                    Inventory::scan(&folder)
                })
        {
            actions.push(SettingsAction::ResourceNotice(Err(message.clone())));
            self.state = State::Failed(message);
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut AppSettings,
        installing: bool,
        actions: &mut Vec<SettingsAction>,
    ) {
        let changed =
            self.folder != settings.liquid_cache_directory || self.installing != installing;
        let busy = self.job.is_running();
        let refresh = ui
            .horizontal_wrapped(|ui| {
                ui.strong("Downloaded resources");
                ui.add_enabled(!busy && !installing, egui::Button::new("Refresh"))
                    .clicked()
            })
            .inner;
        if !busy && (refresh || changed || matches!(self.state, State::Idle)) {
            self.installing = installing;
            self.start(ui, settings, None, actions);
        }
        let mut confirm = None;
        let mut delete = None;
        let mut cancel = false;
        let pending = match &self.state {
            State::Confirm(_, i) => Some(*i),
            _ => None,
        };
        match &self.state {
            State::Ready(inventory) | State::Confirm(inventory, _) => {
                if inventory.items.is_empty() && inventory.errors.is_empty() {
                    ui.weak("No downloaded models or helpers.");
                }
                for error in &inventory.errors {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                for (i, item) in inventory.items.iter().enumerate() {
                    ui.separator();
                    let in_use = item.active_ltex() && settings.ltex.enabled;
                    ui.horizontal_wrapped(|ui| {
                        ui.label(&item.label)
                            .on_hover_text(item.root.display().to_string());
                        if let Some(time) = item.previous_installation() {
                            ui.weak(super::version_history::timestamp(time));
                        }
                        ui.strong(format!("{:.1} MB", item.bytes() as f64 / 1e6));
                        if pending == Some(i) {
                            if ui.button("Cancel").clicked() {
                                cancel = true;
                            }
                            if ui
                                .add_enabled(
                                    !in_use && !installing,
                                    egui::Button::new("Delete files"),
                                )
                                .clicked()
                            {
                                delete = Some(item.clone());
                            }
                        } else if ui
                            .add_enabled(!installing && !in_use, egui::Button::new("Delete…"))
                            .clicked()
                        {
                            confirm = Some(i);
                        }
                    });
                    if pending == Some(i) {
                        ui.label(egui::RichText::new(item.root.display().to_string()).small());
                    }
                    if in_use
                        && ui
                            .small_button("Turn off LTeX+ to allow deletion")
                            .clicked()
                    {
                        settings.ltex.enabled = false;
                    }
                }
            }
            State::Idle | State::Scanning => {
                ui.weak("Checking installed files…");
            }
            State::Removing(name) => {
                ui.label(format!("Deleting {name}…"));
            }
            State::Failed(message) => {
                ui.colored_label(ui.visuals().error_fg_color, message);
            }
        }
        if let Some(item) = delete {
            self.start(ui, settings, Some(item), actions);
        } else if (cancel || confirm.is_some())
            && let State::Ready(inventory) | State::Confirm(inventory, _) =
                std::mem::take(&mut self.state)
        {
            self.state = if let Some(i) = confirm {
                State::Confirm(inventory, i)
            } else {
                State::Ready(inventory)
            };
        }
        ui.separator();
        if ui.button("Manage installed Typst packages…").clicked() {
            actions.push(SettingsAction::InstalledPackages);
        }
        if ui.button("Clear Biber cache…").clicked() {
            actions.push(SettingsAction::ClearBiberCache);
        }
    }
}
