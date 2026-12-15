//! The last completed quit, stored separately from shared preferences.
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{launch::LaunchMode, settings::ColorThemeChoice};

use super::ActiveSession;

const STORAGE_KEY: &str = "tiptoptyp.document_windows";

#[derive(Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct WindowLayout {
    pub(crate) workspace: PathBuf,
    pub(crate) documents: Vec<PathBuf>,
    pub(crate) active_file: Option<PathBuf>,
    pub(crate) preview_file: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) theme: Option<ColorThemeChoice>,
}

#[derive(Default)]
pub(super) enum QuitSnapshot {
    #[default]
    Idle,
    Confirming(Vec<(ActiveSession, Option<u64>)>),
    Committed(Vec<WindowLayout>),
}

impl QuitSnapshot {
    pub(super) fn write(&self, storage: &mut dyn eframe::Storage) -> Result<(), String> {
        if let Self::Committed(windows) = self {
            let encoded = serde_json::to_string(windows)
                .map_err(|error| format!("Could not save the open windows: {error}"))?;
            storage.set_string(STORAGE_KEY, encoded);
        }
        Ok(())
    }
}

pub(super) fn restore(
    storage: Option<&dyn eframe::Storage>,
    launch_mode: LaunchMode,
    explicit_target: bool,
) -> Vec<WindowLayout> {
    if explicit_target || launch_mode != LaunchMode::Interactive {
        return Vec::new();
    }
    let Some(contents) = storage.and_then(|storage| storage.get_string(STORAGE_KEY)) else {
        return Vec::new();
    };
    let mut windows: Vec<WindowLayout> = match serde_json::from_str(&contents) {
        Ok(windows) => windows,
        Err(error) => {
            eprintln!("tiptoptyp: could not restore open windows: {error}");
            return Vec::new();
        }
    };
    if let Some(storage) = storage {
        for (old, new) in crate::folder_moves::stored_moves(storage) {
            for window in &mut windows {
                for path in std::iter::once(&mut window.workspace)
                    .chain(&mut window.documents)
                    .chain(&mut window.active_file)
                    .chain(&mut window.preview_file)
                {
                    crate::folder_moves::rebase(path, &old, &new);
                }
            }
        }
    }
    windows.retain(|window| window.workspace.is_absolute() && window.workspace.is_dir());
    for window in &mut windows {
        if let Some(theme) = &window.theme
            && let Err(error) = crate::settings_json::validate_theme_choice(theme)
        {
            eprintln!("tiptoptyp: could not restore a window theme: {error}");
            window.theme = None;
        }
    }
    windows
}
