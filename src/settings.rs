use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
};

use eframe::{Storage, egui};
use serde::{Deserialize, Serialize};

use crate::{
    app::vim::VimBindings,
    explorer::ExplorerOrder,
    shortcuts::{ShortcutBindings, ShortcutOverrides},
    syntax_theme::TypstOverrideThemes,
};

const UPDATED_LAYOUT_DEFAULTS: &str = "tiptoptyp.layout_defaults.v2";
const STORAGE_KEY: &str = "tiptoptyp.settings.v1";
pub(crate) const MAX_SETTINGS_JSON_BYTES: usize = 2_000_000;
pub(crate) const INACTIVE_PARKING_MS: std::ops::RangeInclusive<u32> = 500..=3_600_000;

#[derive(Debug)]
pub(crate) struct SettingsLoadError {
    message: String,
}

impl std::fmt::Display for SettingsLoadError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "Settings are invalid or incompatible with this build: {}. Stored preferences are unchanged",
            self.message
        )
    }
}

impl std::error::Error for SettingsLoadError {}
fn default_liquid_threads() -> u8 {
    4
}

pub(crate) const DEFAULT_HOVER_DELAY_MS: u64 = 300;
pub(crate) const MAX_RECENT_WORKSPACES: usize = 20;
pub(crate) const SYSTEM_THEME_ID: &str = "system";
pub(crate) const DEFAULT_UI_SCALE_PERCENT: u16 = 100;
pub(crate) const DEFAULT_UI_FONT_WEIGHT: u16 = 400;

/// The interface appearance selected by the user.
///
/// This is deliberately owned by tiptoptyp rather than inferred from egui's
/// persisted memory, so the Settings panel remains the single source of truth.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum InterfaceTheme {
    #[default]
    System,
    Light,
    Dark,
}

impl InterfaceTheme {
    pub(crate) const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::System => "Follow system",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    pub(crate) fn resolve(
        self,
        system_theme: Option<egui::Theme>,
        fallback: egui::Theme,
    ) -> egui::Theme {
        match self {
            Self::System => system_theme.unwrap_or(fallback),
            Self::Light => egui::Theme::Light,
            Self::Dark => egui::Theme::Dark,
        }
    }

    pub(crate) fn fallback_reason(self, system_theme: Option<egui::Theme>) -> Option<&'static str> {
        (self == Self::System && system_theme.is_none())
            .then_some("System appearance is unavailable; using the dark fallback")
    }
}

/// One color-scheme source for a particular interface appearance.
///
/// Keeping the source as an enum prevents a stale imported path from silently
/// overriding a built-in selection. `AppSettings` owns one choice for light
/// appearance and another for dark appearance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "source", content = "value", rename_all = "snake_case")]
pub(crate) enum ColorThemeChoice {
    Builtin(String),
    Sublime(String),
}

impl ColorThemeChoice {
    pub(crate) fn builtin(id: impl Into<String>) -> Self {
        Self::Builtin(id.into())
    }

    pub(crate) fn sublime(path: impl Into<String>) -> Self {
        Self::Sublime(path.into())
    }
}

/// Page colours are independent from the surrounding application chrome.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum DocumentTheme {
    #[default]
    FollowInterface,
    Light,
    Dark,
}

impl DocumentTheme {
    pub(crate) const ALL: [Self; 3] = [Self::FollowInterface, Self::Light, Self::Dark];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::FollowInterface => "Follow interface",
            Self::Light => "Light pages",
            Self::Dark => "Dark pages",
        }
    }

    pub(crate) fn resolve(self, interface_theme: egui::Theme) -> egui::Theme {
        match self {
            Self::FollowInterface => interface_theme,
            Self::Light => egui::Theme::Light,
            Self::Dark => egui::Theme::Dark,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum PreviewPreference {
    Pdfium,
    Interactive,
    #[default]
    InteractivePartial,
}

/// Mouse gesture used for an explicit source-to-preview jump.
///
/// Keeping this separate from automatic cursor synchronization makes the
/// interaction deliberate and gives trackpad users a gesture that does not
/// require a modifier key.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SourcePreviewTrigger {
    Click,
    #[default]
    DoubleClick,
    ModifierClick,
    Disabled,
}

impl SourcePreviewTrigger {
    pub(crate) const ALL: [Self; 4] = [
        Self::Click,
        Self::DoubleClick,
        Self::ModifierClick,
        Self::Disabled,
    ];

    pub(crate) fn click() -> Self {
        Self::Click
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Click => "Click",
            Self::DoubleClick => "Double-click",
            #[cfg(target_os = "macos")]
            Self::ModifierClick => "Command-click",
            #[cfg(not(target_os = "macos"))]
            Self::ModifierClick => "Control-click",
            Self::Disabled => "Disabled",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum RevealStyle {
    #[default]
    Rings,
    Pulse,
    Spotlight,
}
impl RevealStyle {
    pub(crate) const ALL: [Self; 3] = [Self::Rings, Self::Pulse, Self::Spotlight];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Rings => "Rings",
            Self::Pulse => "Pulse",
            Self::Spotlight => "Spotlight",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct RevealAnimation {
    pub(crate) enabled: bool,
    pub(crate) style: RevealStyle,
    pub(crate) duration_ms: u16,
    pub(crate) size_percent: u16,
}
impl Default for RevealAnimation {
    fn default() -> Self {
        Self {
            enabled: true,
            style: RevealStyle::Rings,
            duration_ms: 900,
            size_percent: 100,
        }
    }
}
impl RevealAnimation {
    pub(crate) fn validate(self) -> Result<(), String> {
        if !(250..=2000).contains(&self.duration_ms) {
            return Err("duration_ms: choose a duration between 250 and 2000 milliseconds".into());
        }
        if !(50..=200).contains(&self.size_percent) {
            return Err("size_percent: choose a size between 50 and 200 percent".into());
        }
        Ok(())
    }
    pub(crate) fn normalized(self) -> Self {
        Self {
            duration_ms: self.duration_ms.clamp(250, 2000),
            size_percent: self.size_percent.clamp(50, 200),
            ..self
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ParticleDensity {
    Low,
    #[default]
    Medium,
    High,
}
impl ParticleDensity {
    pub(crate) const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ParticleStyle {
    #[default]
    Explosion,
    Shotgun,
    Flamethrower,
    Railgun,
    Plasma,
}
impl ParticleStyle {
    pub(crate) const ALL: [Self; 5] = [
        Self::Explosion,
        Self::Shotgun,
        Self::Flamethrower,
        Self::Railgun,
        Self::Plasma,
    ];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Explosion => "Explosion",
            Self::Shotgun => "Shotgun",
            Self::Flamethrower => "Flamethrower",
            Self::Railgun => "Railgun",
            Self::Plasma => "Plasma",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum LingeringStyle {
    Smoke,
    Embers,
}
impl LingeringStyle {
    pub(crate) const ALL: [Self; 2] = [Self::Smoke, Self::Embers];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Smoke => "Smoke",
            Self::Embers => "Embers",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum EditorAction {
    #[default]
    Typing,
    Newline,
    Indent,
    Delete,
    Comment,
    Undo,
    Redo,
    Copy,
    Cut,
    Paste,
}
impl EditorAction {
    pub(crate) const ALL: [Self; 10] = [
        Self::Typing,
        Self::Newline,
        Self::Indent,
        Self::Delete,
        Self::Comment,
        Self::Undo,
        Self::Redo,
        Self::Copy,
        Self::Cut,
        Self::Paste,
    ];
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Typing => "Typing",
            Self::Newline => "Newline",
            Self::Indent => "Indent",
            Self::Delete => "Delete",
            Self::Comment => "Comment",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::Copy => "Copy",
            Self::Cut => "Cut",
            Self::Paste => "Paste",
        }
    }
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Typing => "typing",
            Self::Newline => "newline",
            Self::Indent => "indent",
            Self::Delete => "delete",
            Self::Comment => "comment",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::Copy => "copy",
            Self::Cut => "cut",
            Self::Paste => "paste",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ActionEffectSettings {
    pub(crate) particles: Option<ParticleStyle>,
    pub(crate) lingering: Option<LingeringStyle>,
    pub(crate) shake: bool,
    pub(crate) flash: bool,
    pub(crate) glow: bool,
}
impl Default for ActionEffectSettings {
    fn default() -> Self {
        Self {
            particles: Some(ParticleStyle::Explosion),
            lingering: None,
            shake: false,
            flash: false,
            glow: false,
        }
    }
}
impl ActionEffectSettings {
    pub(crate) const fn enabled(self) -> bool {
        self.gpu_enabled() || self.shake || self.flash || self.glow
    }

    pub(crate) const fn gpu_enabled(self) -> bool {
        self.particles.is_some() || self.lingering.is_some()
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct EditorActionEffects {
    pub(crate) typing: ActionEffectSettings,
    pub(crate) newline: ActionEffectSettings,
    pub(crate) indent: ActionEffectSettings,
    pub(crate) delete: ActionEffectSettings,
    pub(crate) comment: ActionEffectSettings,
    pub(crate) undo: ActionEffectSettings,
    pub(crate) redo: ActionEffectSettings,
    pub(crate) copy: ActionEffectSettings,
    pub(crate) cut: ActionEffectSettings,
    pub(crate) paste: ActionEffectSettings,
}
impl EditorActionEffects {
    pub(crate) const fn get(&self, action: EditorAction) -> &ActionEffectSettings {
        match action {
            EditorAction::Typing => &self.typing,
            EditorAction::Newline => &self.newline,
            EditorAction::Indent => &self.indent,
            EditorAction::Delete => &self.delete,
            EditorAction::Comment => &self.comment,
            EditorAction::Undo => &self.undo,
            EditorAction::Redo => &self.redo,
            EditorAction::Copy => &self.copy,
            EditorAction::Cut => &self.cut,
            EditorAction::Paste => &self.paste,
        }
    }
    pub(crate) const fn get_mut(&mut self, action: EditorAction) -> &mut ActionEffectSettings {
        match action {
            EditorAction::Typing => &mut self.typing,
            EditorAction::Newline => &mut self.newline,
            EditorAction::Indent => &mut self.indent,
            EditorAction::Delete => &mut self.delete,
            EditorAction::Comment => &mut self.comment,
            EditorAction::Undo => &mut self.undo,
            EditorAction::Redo => &mut self.redo,
            EditorAction::Copy => &mut self.copy,
            EditorAction::Cut => &mut self.cut,
            EditorAction::Paste => &mut self.paste,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CursorTrail {
    #[default]
    Jet,
    Ribbon,
    Stardust,
    Ripple,
}
impl CursorTrail {
    pub(crate) const ALL: [Self; 4] = [Self::Jet, Self::Ribbon, Self::Stardust, Self::Ripple];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Jet => "Jet",
            Self::Ribbon => "Ribbon",
            Self::Stardust => "Stardust",
            Self::Ripple => "Ripple",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct EditorEffectSettings {
    pub(crate) enabled: bool,
    pub(crate) same_for_all: bool,
    pub(crate) cursor_afterburner: bool,
    pub(crate) cursor_trail: CursorTrail,
    pub(crate) scale_with_edit: bool,
    pub(crate) density: ParticleDensity,
    pub(crate) actions: EditorActionEffects,
}
impl EditorEffectSettings {
    pub(crate) const fn effect(&self, action: EditorAction) -> &ActionEffectSettings {
        self.actions.get(if self.same_for_all {
            EditorAction::Typing
        } else {
            action
        })
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ToolMode {
    #[default]
    Bundled,
    Custom,
}

impl ToolMode {
    pub(crate) const ALL: [Self; 2] = [Self::Bundled, Self::Custom];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Bundled => "Bundled",
            Self::Custom => "Custom path",
        }
    }
}

/// One executable choice. Keeping the last custom path while Bundled is
/// selected makes it possible to switch between the two without re-browsing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ToolPreference {
    #[serde(default)]
    pub(crate) command: crate::tool_command::CommandCustomization,
    pub(crate) mode: ToolMode,
    pub(crate) custom_path: String,
}

impl Default for ToolPreference {
    fn default() -> Self {
        Self {
            command: Default::default(),
            mode: ToolMode::Bundled,
            custom_path: String::new(),
        }
    }
}

impl ToolPreference {
    pub(crate) fn for_tool(kind: crate::toolchain::ToolKind) -> Self {
        Self {
            command: crate::tool_command::CommandCustomization::for_tool(kind),
            ..Default::default()
        }
    }

    fn deserialize_for<'de, D: serde::Deserializer<'de>>(
        kind: crate::toolchain::ToolKind,
        deserializer: D,
    ) -> Result<Self, D::Error> {
        let mut value = serde_json::Value::deserialize(deserializer)?;
        if let Some(object) = value.as_object_mut() {
            let command = object
                .entry("command")
                .or_insert_with(|| serde_json::json!({}));
            if let Some(command) = command.as_object_mut() {
                command
                    .entry("argv")
                    .or_insert_with(|| serde_json::json!(kind.default_arguments()));
            }
        }
        serde_path_to_error::deserialize(value).map_err(|error| {
            serde::de::Error::custom(format!(
                "{}.{}: {}",
                kind.binary_name(),
                error.path(),
                error.inner()
            ))
        })
    }
}

macro_rules! tool_preference_deserializer {
    ($name:ident, $kind:ident) => {
        pub(crate) fn $name<'de, D: serde::Deserializer<'de>>(
            deserializer: D,
        ) -> Result<ToolPreference, D::Error> {
            ToolPreference::deserialize_for(crate::toolchain::ToolKind::$kind, deserializer)
        }
    };
}
tool_preference_deserializer!(deserialize_typst_preference, Typst);
tool_preference_deserializer!(deserialize_tinymist_preference, Tinymist);
tool_preference_deserializer!(deserialize_tectonic_preference, Tectonic);
tool_preference_deserializer!(deserialize_texlab_preference, Texlab);
tool_preference_deserializer!(deserialize_badness_preference, Badness);
tool_preference_deserializer!(deserialize_tex_fmt_preference, TexFmt);

impl PreviewPreference {
    pub(crate) const fn is_interactive(self) -> bool {
        matches!(self, Self::Interactive | Self::InteractivePartial)
    }

    pub(crate) const ALL: [Self; 3] = [Self::Interactive, Self::InteractivePartial, Self::Pdfium];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Interactive => "Tinymist (Typst only)",
            Self::InteractivePartial => "Tinymist partial (experimental)",
            Self::Pdfium => "PDFium",
        }
    }
}

/// Presentation used for Git diffs in the Explorer and hunk popups.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum GitDiffStyle {
    /// A conventional unified diff with one source column.
    #[default]
    Unified,
    /// Old and new lines are shown in two aligned columns.
    SideBySide,
}

impl GitDiffStyle {
    pub(crate) const ALL: [Self; 2] = [Self::Unified, Self::SideBySide];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Unified => "Single column",
            Self::SideBySide => "Side-by-side",
        }
    }
}

fn default_indent_spaces() -> u8 {
    2
}

/// Auto uses literal top-level Typst text language settings; English defaults to UK.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum WritingLanguage {
    #[default]
    Auto,
    British,
    American,
}
impl WritingLanguage {
    pub(crate) const ALL: [Self; 3] = [Self::Auto, Self::British, Self::American];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (document; UK fallback)",
            Self::British => "English (UK)",
            Self::American => "English (US)",
        }
    }
}

/// Exactly one offline recognizer runs for each drawing, in either document language.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HandwritingEngine {
    Detypify,
    #[default]
    Detexify,
}
impl HandwritingEngine {
    pub(crate) const ALL: [Self; 2] = [Self::Detypify, Self::Detexify];
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Detypify => "Detypify",
            Self::Detexify => "Detexify",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct HandwritingSettings {
    pub(crate) engine: HandwritingEngine,
    pub(crate) prefer_typst_names: bool,
    pub(crate) prefer_math_mode: bool,
}
impl Default for HandwritingSettings {
    fn default() -> Self {
        Self {
            engine: HandwritingEngine::default(),
            prefer_typst_names: true,
            prefer_math_mode: true,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TexNumberHintPlacement {
    #[default]
    Inline,
    Hover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct TexInlineHintSettings {
    pub(crate) citation_summaries: bool,
    pub(crate) label_counts: bool,
    pub(crate) resolved_paths: bool,
}

impl Default for TexInlineHintSettings {
    fn default() -> Self {
        Self {
            citation_summaries: true,
            label_counts: true,
            resolved_paths: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct FloatingStatus {
    pub(crate) max_lines: u8,
    pub(crate) max_opacity_percent: u8,
    pub(crate) hold_seconds: u8,
    pub(crate) fade_seconds: u8,
    pub(crate) rise_px: u8,
}

impl Default for FloatingStatus {
    fn default() -> Self {
        Self {
            max_lines: 4,
            max_opacity_percent: 90,
            hold_seconds: 3,
            fade_seconds: 3,
            rise_px: 8,
        }
    }
}

impl FloatingStatus {
    pub(crate) fn validate(self) -> Result<(), String> {
        for (key, value, range) in [
            ("max_lines", self.max_lines, 1..=12),
            ("max_opacity_percent", self.max_opacity_percent, 1..=100),
            ("hold_seconds", self.hold_seconds, 0..=60),
            ("fade_seconds", self.fade_seconds, 1..=30),
            ("rise_px", self.rise_px, 0..=32),
        ] {
            if !range.contains(&value) {
                return Err(format!(
                    "floating_status.{key} must be between {} and {}",
                    range.start(),
                    range.end()
                ));
            }
        }
        Ok(())
    }
}

/// Persisted user choices for the current settings schema.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ToolbarStyle {
    Text,
    TextAndIcons,
    #[default]
    Icons,
}

impl ToolbarStyle {
    pub(crate) const ALL: [Self; 3] = [Self::Text, Self::TextAndIcons, Self::Icons];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Text => "Text only",
            Self::TextAndIcons => "Text and icons",
            Self::Icons => "Icons only",
        }
    }
}

pub(crate) const MAX_OVERLEAF_STORAGE_PREFERENCES: usize = 32;

/// Storage belongs to a project, independently of its recent-project ordering.
/// An explicit directory is the project root. Only the shared app cache has children.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct OverleafStoragePreference {
    pub(crate) keep_local_copy: bool,
    pub(crate) directory: Option<String>,
}

impl Default for OverleafStoragePreference {
    fn default() -> Self {
        Self {
            keep_local_copy: true,
            directory: None,
        }
    }
}

impl OverleafStoragePreference {
    /// Validate without probing or creating directories on the UI thread.
    pub(crate) fn normalized(mut self) -> Result<Self, String> {
        if let Some(directory) = self.directory.as_mut() {
            if directory.trim().is_empty() {
                return Err("directory: enter an absolute folder path, or use null for the default location".into());
            }
            if directory.len() > 4096 || directory.chars().any(char::is_control) {
                return Err(
                    "directory: use a folder path of at most 4096 bytes without control characters"
                        .into(),
                );
            }
            let path = Path::new(directory);
            if !path.is_absolute() {
                return Err(
                    "directory: enter an absolute folder path, such as /Users/me/Overleaf".into(),
                );
            }
            let mut normalized = PathBuf::new();
            for component in path.components() {
                match component {
                    Component::CurDir => {}
                    Component::ParentDir => {
                        if !matches!(
                            normalized.components().next_back(),
                            Some(Component::RootDir | Component::Prefix(_))
                        ) {
                            normalized.pop();
                        }
                    }
                    _ => normalized.push(component.as_os_str()),
                }
            }
            *directory = normalized.to_string_lossy().into_owned();
        }
        Ok(self)
    }
}

/// Persisted user choices for the current settings schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AppSettings {
    pub(crate) interface_theme: InterfaceTheme,
    #[serde(default)]
    pub(crate) window_background: crate::window_background::Settings,
    #[serde(default)]
    pub(crate) source_reveal_animation: RevealAnimation,
    #[serde(default)]
    pub(crate) preview_reveal_animation: RevealAnimation,
    #[serde(default)]
    pub(crate) editor_effects: EditorEffectSettings,
    /// Color scheme used whenever the effective interface appearance is light.
    pub(crate) light_theme: ColorThemeChoice,
    /// Color scheme used whenever the effective interface appearance is dark.
    pub(crate) dark_theme: ColorThemeChoice,
    /// Applied before hue rotation to the complete semantic and syntax palette.
    pub(crate) theme_invert: bool,
    /// Whole-theme hue rotation, in degrees, applied after optional inversion.
    pub(crate) theme_hue_shift_degrees: i16,
    #[serde(default)]
    pub(crate) theme_colors: crate::theme_transform::ThemeColorAdjustments,
    #[serde(default)]
    pub(crate) workspace_themes: BTreeMap<String, ColorThemeChoice>,
    pub(crate) document_theme: DocumentTheme,
    /// Apply the selected dark page appearance to opened images.
    #[serde(default = "default_true")]
    pub(crate) dark_images: bool,
    #[serde(default = "default_true")]
    pub(crate) comfy_background: bool,
    #[serde(default)]
    pub(crate) comfy_text: bool,
    #[serde(default)]
    pub(crate) preview_preference: PreviewPreference,
    #[serde(default = "default_true")]
    pub(crate) preview_zoom_snapshot: bool,
    #[serde(default)]
    pub(crate) git_diff_style: GitDiffStyle,
    pub(crate) line_wrap: bool,
    #[serde(default)]
    pub(crate) vim_mode: bool,
    #[serde(default)]
    pub(crate) vim_key_bindings: VimBindings,
    #[serde(default)]
    pub(crate) independent_main_dividers: bool,
    #[serde(default = "default_true")]
    pub(crate) park_inactive_windows: bool,
    #[serde(default = "default_park_inactive_after_ms")]
    pub(crate) park_inactive_after_ms: u32,
    #[serde(default = "crate::editor_decoration::enabled")]
    pub(crate) indentation_guides: bool,
    #[serde(default = "crate::editor_decoration::default_guide")]
    pub(crate) indentation_guide_character: String,
    #[serde(default)]
    pub(crate) highlight_local_uses: bool,
    #[serde(default = "crate::editor_decoration::default_rules")]
    pub(crate) highlight_rules: Vec<crate::editor_decoration::HighlightRule>,
    pub(crate) line_numbers: bool,
    #[serde(default)]
    pub(crate) english_grammar: bool,
    #[serde(default)]
    pub(crate) snippets: Vec<crate::snippets::Snippet>,
    #[serde(default = "crate::snippet_presets::defaults")]
    pub(crate) snippet_presets: Vec<crate::snippets::Snippet>,
    #[serde(default = "crate::document_templates::defaults")]
    pub(crate) templates: Vec<crate::document_templates::Template>,
    #[serde(default)]
    pub(crate) writing_language: WritingLanguage,
    #[serde(default)]
    pub(crate) harper_dictionary: String,
    #[serde(default)]
    pub(crate) harper_ignore_capitalized_names: bool,
    #[serde(default)]
    pub(crate) harper_rule_overrides: crate::writing::RuleOverrides,
    #[serde(default)]
    pub(crate) tex_prose_rules: crate::writing::prose_rules::TexProseRules,
    #[serde(default)]
    pub(crate) tex_label_prefixes: crate::tex::labels::Prefixes,
    #[serde(default)]
    pub(crate) tex_number_hint_placement: TexNumberHintPlacement,
    #[serde(default)]
    pub(crate) tex_inline_hints: TexInlineHintSettings,
    #[serde(default)]
    pub(crate) ltex: crate::ltex::LtexSettings,
    #[serde(default)]
    pub(crate) liquid_cache_directory: String,
    #[serde(default = "default_liquid_threads")]
    pub(crate) liquid_threads: u8,
    #[serde(default)]
    pub(crate) liquid_input: crate::liquid_grammar::InputOptions,
    #[serde(default)]
    pub(crate) handwriting: HandwritingSettings,
    #[serde(default)]
    pub(crate) unicode_warnings: bool,
    #[serde(default = "default_true")]
    pub(crate) sticky_context_rows: bool,
    #[serde(default = "default_true")]
    pub(crate) auto_pair_delimiters: bool,
    #[serde(default = "default_indent_spaces")]
    pub(crate) indent_spaces: u8,
    #[serde(default)]
    pub(crate) ascii_punctuation: bool,
    #[serde(default = "default_true")]
    pub(crate) format_after_math_conversion: bool,
    #[serde(default)]
    pub(crate) comment_controls: crate::comment_controls::Settings,
    #[serde(default)]
    pub(crate) autofix: crate::tex::autofix::Settings,
    #[serde(default)]
    pub(crate) autofix_on_manual_save: bool,
    #[serde(default = "default_true")]
    pub(crate) autofix_ltex: bool,
    #[serde(default)]
    pub(crate) ltex_autofix_rules: crate::ltex::autofix::Settings,
    #[serde(default)]
    pub(crate) bibliography: crate::citation_import::bibtex::EditorSettings,
    #[serde(default = "default_true")]
    pub(crate) citation_canonical_keys: bool,
    #[serde(default = "default_citation_key_pattern")]
    pub(crate) citation_key_pattern: String,
    #[serde(default)]
    pub(crate) autofix_on_autosave: bool,
    #[serde(default)]
    pub(crate) mitex_auto_enable: bool,
    #[serde(default = "default_mitex_version")]
    pub(crate) mitex_version: String,
    #[serde(default)]
    pub(crate) rainbow_brackets: crate::rainbow::RainbowBrackets,
    #[serde(default)]
    pub(crate) explorer_order: ExplorerOrder,
    pub(crate) source_preview_trigger: SourcePreviewTrigger,
    #[serde(default = "SourcePreviewTrigger::click")]
    pub(crate) preview_source_trigger: SourcePreviewTrigger,
    #[serde(default = "default_true")]
    pub(crate) preview_reading_mode: bool,
    #[serde(default = "default_true")]
    pub(crate) preview_follow_edits: bool,
    #[serde(default)]
    pub(crate) tex_preview_follow_edits: bool,
    pub(crate) auto_save: bool,
    pub(crate) auto_save_delay_ms: u64,
    pub(crate) hover_delay_ms: u64,
    /// Scale applied to the application chrome and editor UI.
    pub(crate) ui_scale_percent: u16,
    /// Use the editor's monospace family for interface text as well.
    pub(crate) ui_font_monospace: bool,
    /// A face path used to identify the selected system or workspace UI family.
    pub(crate) ui_font_path: Option<String>,
    /// OpenType family selected from `ui_font_path`. Keeping the family name
    /// lets collections and separately installed weight faces act as one font.
    pub(crate) ui_font_family: Option<String>,
    /// Face used as the persisted fallback until the font catalog is ready.
    pub(crate) ui_font_face_index: u32,
    /// OpenType weight used by proportional, monospace, and custom UI fonts.
    pub(crate) ui_font_weight: u16,
    /// Optional system or workspace family used by the source editor.
    pub(crate) code_font_path: Option<String>,
    pub(crate) code_font_family: Option<String>,
    pub(crate) code_font_face_index: u32,
    /// Base OpenType weight used by ordinary editor text. Syntax roles retain
    /// their relative emphasis around this value.
    pub(crate) code_font_weight: u16,
    /// Keep the in-window File/Edit/View controls visible beside the document
    /// title. Native macOS menus remain available when this is disabled.
    pub(crate) titlebar_menus: bool,
    #[serde(default)]
    pub(crate) toolbar_style: ToolbarStyle,
    /// Group the five workspace layout actions in one title-bar menu.
    #[serde(default = "default_true")]
    pub(crate) compact_layout_controls: bool,
    #[serde(default = "default_true")]
    pub(crate) floating_status_history: bool,
    #[serde(default)]
    pub(crate) floating_status: FloatingStatus,
    #[serde(default = "default_true")]
    pub(crate) status_input: bool,
    /// Give every document tab the same width instead of sizing it to its name.
    #[serde(default)]
    pub(crate) fixed_tab_width: bool,
    /// User changes from the current platform's built-in command bindings.
    /// Action IDs and chords are normalized after deserialization.
    #[serde(default, skip_serializing_if = "ShortcutOverrides::is_empty")]
    pub(crate) shortcut_overrides: ShortcutOverrides,
    /// Optional Typst-only style layers for each interface appearance.
    pub(crate) typst_overrides: TypstOverrideThemes,
    /// Verified Overleaf project URLs, newest first. Authentication stays in WebKit.
    #[serde(default, deserialize_with = "deserialize_overleaf_projects")]
    pub(crate) overleaf_projects: Vec<String>,
    /// Detached destinations are local until a reviewed link is accepted.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(crate) detached_overleaf_copies: std::collections::BTreeSet<std::path::PathBuf>,
    /// Project-specific local copies. The default keeps a copy in Application Support.
    #[serde(default, deserialize_with = "deserialize_overleaf_storage")]
    pub(crate) overleaf_storage: BTreeMap<String, OverleafStoragePreference>,
    /// Most recently used canonical workspace roots, newest first.
    pub(crate) recent_workspaces: Vec<String>,
    /// Last successfully opened source document, keyed by canonical project root.
    pub(crate) last_opened_files: BTreeMap<String, String>,
    #[serde(deserialize_with = "deserialize_typst_preference")]
    pub(crate) typst: ToolPreference,
    #[serde(default = "default_markdown_preamble")]
    pub(crate) markdown_preamble: String,
    #[serde(deserialize_with = "deserialize_tinymist_preference")]
    pub(crate) tinymist: ToolPreference,
    #[serde(default = "crate::tinymist::default_server_configuration")]
    pub(crate) tinymist_configuration: serde_json::Value,
    #[serde(default)]
    pub(crate) tex: crate::tex::settings::TexSettings,
    /// Independent comparison tool: changing these options must not restart TeX services.
    #[serde(default)]
    pub(crate) latexdiff: crate::tex::diff::Settings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            interface_theme: InterfaceTheme::System,
            window_background: crate::window_background::Settings::default(),
            source_reveal_animation: RevealAnimation::default(),
            preview_reveal_animation: RevealAnimation::default(),
            editor_effects: EditorEffectSettings::default(),
            light_theme: ColorThemeChoice::builtin("tiptop-light"),
            dark_theme: ColorThemeChoice::builtin("tiptop-dark"),
            theme_invert: false,
            theme_hue_shift_degrees: 0,
            theme_colors: Default::default(),
            workspace_themes: BTreeMap::new(),
            comfy_background: true,
            comfy_text: false,
            document_theme: DocumentTheme::FollowInterface,
            dark_images: true,
            preview_preference: PreviewPreference::default(),
            preview_zoom_snapshot: true,
            git_diff_style: GitDiffStyle::Unified,
            line_wrap: true,
            vim_mode: false,
            vim_key_bindings: VimBindings::default(),
            independent_main_dividers: false,
            park_inactive_windows: true,
            park_inactive_after_ms: default_park_inactive_after_ms(),
            indentation_guides: true,
            indentation_guide_character: crate::editor_decoration::default_guide(),
            highlight_local_uses: false,
            highlight_rules: crate::editor_decoration::default_rules(),
            line_numbers: true,
            english_grammar: false,
            snippets: Vec::new(),
            snippet_presets: crate::snippet_presets::defaults(),
            templates: crate::document_templates::defaults(),
            writing_language: WritingLanguage::Auto,
            harper_dictionary: String::new(),
            harper_ignore_capitalized_names: false,
            harper_rule_overrides: Default::default(),
            tex_prose_rules: Default::default(),
            tex_label_prefixes: Default::default(),
            tex_number_hint_placement: TexNumberHintPlacement::default(),
            tex_inline_hints: TexInlineHintSettings::default(),
            ltex: Default::default(),
            liquid_cache_directory: String::new(),
            liquid_threads: default_liquid_threads(),
            liquid_input: Default::default(),
            handwriting: HandwritingSettings::default(),
            unicode_warnings: false,
            sticky_context_rows: true,
            auto_pair_delimiters: true,
            indent_spaces: 2,
            ascii_punctuation: false,
            format_after_math_conversion: true,
            comment_controls: Default::default(),
            autofix: Default::default(),
            autofix_on_manual_save: false,
            autofix_ltex: true,
            ltex_autofix_rules: Default::default(),
            bibliography: Default::default(),
            citation_canonical_keys: true,
            citation_key_pattern: default_citation_key_pattern(),
            autofix_on_autosave: false,
            mitex_auto_enable: false,
            mitex_version: default_mitex_version(),
            rainbow_brackets: crate::rainbow::RainbowBrackets::default(),
            explorer_order: ExplorerOrder::default(),
            source_preview_trigger: SourcePreviewTrigger::DoubleClick,
            preview_source_trigger: SourcePreviewTrigger::Click,
            preview_reading_mode: true,
            preview_follow_edits: true,
            tex_preview_follow_edits: false,
            auto_save: true,
            auto_save_delay_ms: 750,
            hover_delay_ms: DEFAULT_HOVER_DELAY_MS,
            ui_scale_percent: DEFAULT_UI_SCALE_PERCENT,
            ui_font_monospace: false,
            ui_font_path: None,
            ui_font_family: None,
            ui_font_face_index: 0,
            ui_font_weight: DEFAULT_UI_FONT_WEIGHT,
            code_font_path: None,
            code_font_family: None,
            code_font_face_index: 0,
            code_font_weight: DEFAULT_UI_FONT_WEIGHT,
            titlebar_menus: false,
            toolbar_style: ToolbarStyle::default(),
            compact_layout_controls: true,
            floating_status_history: true,
            floating_status: Default::default(),
            status_input: true,
            fixed_tab_width: false,
            shortcut_overrides: ShortcutOverrides::default(),
            typst_overrides: TypstOverrideThemes::default(),
            overleaf_projects: Vec::new(),
            detached_overleaf_copies: Default::default(),
            overleaf_storage: BTreeMap::new(),
            recent_workspaces: Vec::new(),
            last_opened_files: BTreeMap::new(),
            typst: ToolPreference::for_tool(crate::toolchain::ToolKind::Typst),
            markdown_preamble: default_markdown_preamble(),
            tinymist: ToolPreference::for_tool(crate::toolchain::ToolKind::Tinymist),
            tinymist_configuration: crate::tinymist::default_server_configuration(),
            tex: crate::tex::settings::TexSettings::default(),
            latexdiff: crate::tex::diff::Settings::default(),
        }
    }
}

const fn default_true() -> bool {
    true
}

const fn default_park_inactive_after_ms() -> u32 {
    60_000
}

fn default_citation_key_pattern() -> String {
    crate::citation_import::bibtex::DEFAULT_KEY_PATTERN.to_owned()
}

fn default_mitex_version() -> String {
    "0.2.7".into()
}

fn default_markdown_preamble() -> String {
    crate::compiler::DEFAULT_MARKDOWN_PREAMBLE.into()
}

impl AppSettings {
    /// Apply only the fields changed in an independently rendered Settings
    /// window. Preserve newer document history and edits from sibling windows.
    pub(crate) fn apply_edits(&mut self, base: &Self, edited: Self) {
        for workspace in base.workspace_themes.keys() {
            if !edited.workspace_themes.contains_key(workspace) {
                self.workspace_themes.remove(workspace);
            }
        }
        for (workspace, theme) in &edited.workspace_themes {
            if base.workspace_themes.get(workspace) != Some(theme) {
                self.workspace_themes
                    .insert(workspace.clone(), theme.clone());
            }
        }
        // Merge each project independently: two windows can change different
        // storage choices while project history continues updating separately.
        for url in base.overleaf_storage.keys() {
            if !edited.overleaf_storage.contains_key(url) {
                self.overleaf_storage.remove(url);
            }
        }
        for (url, preference) in &edited.overleaf_storage {
            if base.overleaf_storage.get(url) != Some(preference)
                && (self.overleaf_storage.contains_key(url)
                    || self.overleaf_storage.len() < MAX_OVERLEAF_STORAGE_PREFERENCES)
            {
                self.overleaf_storage
                    .insert(url.clone(), preference.clone());
            }
        }
        for key in base.vim_key_bindings.keys() {
            if !edited.vim_key_bindings.contains_key(key) {
                self.vim_key_bindings.remove(key);
            }
        }
        for (key, binding) in &edited.vim_key_bindings {
            if base.vim_key_bindings.get(key) != Some(binding) {
                self.vim_key_bindings.insert(key.clone(), binding.clone());
            }
        }
        // Rule toggles from separate Settings windows merge independently.
        for &rule in crate::tex::autofix::Rule::ALL {
            if rule.enabled(&edited.autofix) != rule.enabled(&base.autofix) {
                rule.set_enabled(&mut self.autofix, rule.enabled(&edited.autofix));
            }
        }
        self.tex_label_prefixes
            .apply_edits(&base.tex_label_prefixes, &edited.tex_label_prefixes);
        self.ltex_autofix_rules
            .apply_edits(&base.ltex_autofix_rules, &edited.ltex_autofix_rules);
        macro_rules! merge {
            ($($field:ident),+ $(,)?) => {
                // Exhaustive destructuring makes adding a setting without
                // considering deferred edits a compile error.
                let Self { overleaf_storage: _, workspace_themes: _, autofix: _, ltex_autofix_rules: _, tex_label_prefixes: _, vim_key_bindings: _, $($field),+ } = edited;
                $(if $field != base.$field { self.$field = $field; })+
            };
        }
        merge!(
            interface_theme,
            window_background,
            source_reveal_animation,
            preview_reveal_animation,
            editor_effects,
            light_theme,
            dark_theme,
            theme_invert,
            theme_hue_shift_degrees,
            theme_colors,
            document_theme,
            dark_images,
            comfy_background,
            comfy_text,
            preview_preference,
            preview_zoom_snapshot,
            git_diff_style,
            line_wrap,
            vim_mode,
            independent_main_dividers,
            park_inactive_windows,
            park_inactive_after_ms,
            indentation_guides,
            indentation_guide_character,
            highlight_local_uses,
            highlight_rules,
            line_numbers,
            english_grammar,
            snippets,
            snippet_presets,
            templates,
            writing_language,
            harper_dictionary,
            harper_ignore_capitalized_names,
            harper_rule_overrides,
            tex_prose_rules,
            tex_number_hint_placement,
            tex_inline_hints,
            ltex,
            liquid_cache_directory,
            liquid_threads,
            liquid_input,
            handwriting,
            unicode_warnings,
            sticky_context_rows,
            auto_pair_delimiters,
            indent_spaces,
            ascii_punctuation,
            format_after_math_conversion,
            comment_controls,
            autofix_on_manual_save,
            autofix_ltex,
            bibliography,
            citation_canonical_keys,
            citation_key_pattern,
            autofix_on_autosave,
            mitex_auto_enable,
            mitex_version,
            rainbow_brackets,
            explorer_order,
            source_preview_trigger,
            preview_source_trigger,
            preview_reading_mode,
            preview_follow_edits,
            tex_preview_follow_edits,
            auto_save,
            auto_save_delay_ms,
            hover_delay_ms,
            ui_scale_percent,
            ui_font_monospace,
            ui_font_path,
            ui_font_family,
            ui_font_face_index,
            ui_font_weight,
            code_font_path,
            code_font_family,
            code_font_face_index,
            code_font_weight,
            titlebar_menus,
            toolbar_style,
            compact_layout_controls,
            floating_status_history,
            floating_status,
            status_input,
            fixed_tab_width,
            shortcut_overrides,
            typst_overrides,
            overleaf_projects,
            detached_overleaf_copies,
            recent_workspaces,
            last_opened_files,
            typst,
            markdown_preamble,
            tinymist,
            tinymist_configuration,
            tex,
            latexdiff,
        );
    }

    pub(crate) fn color_theme(&self, appearance: egui::Theme) -> &ColorThemeChoice {
        match appearance {
            egui::Theme::Light => &self.light_theme,
            egui::Theme::Dark => &self.dark_theme,
        }
    }

    pub(crate) fn color_theme_mut(&mut self, appearance: egui::Theme) -> &mut ColorThemeChoice {
        match appearance {
            egui::Theme::Light => &mut self.light_theme,
            egui::Theme::Dark => &mut self.dark_theme,
        }
    }

    /// Remember a successfully connected project without persisting browser
    /// cookies, credentials, or a URL containing an access token.
    pub(crate) fn remember_overleaf_project(&mut self, url: &str) -> Result<(), String> {
        let project = crate::overleaf::ProjectUrl::parse(url)?;
        let canonical = project.url().to_owned();
        let mut projects = normalize_overleaf_projects(&self.overleaf_projects)?;
        projects.retain(|value| value != &canonical);
        projects.insert(0, canonical);
        projects.truncate(8);
        self.overleaf_projects = projects;
        Ok(())
    }

    pub(crate) fn overleaf_storage_preference(
        &self,
        url: &str,
    ) -> Result<OverleafStoragePreference, String> {
        let project = crate::overleaf::ProjectUrl::parse(url)?;
        Ok(self
            .overleaf_storage
            .get(project.url())
            .cloned()
            .unwrap_or_default())
    }

    pub(crate) fn set_overleaf_storage_preference(
        &mut self,
        url: &str,
        preference: OverleafStoragePreference,
    ) -> Result<(), String> {
        let project = crate::overleaf::ProjectUrl::parse(url)?;
        let preference = preference.normalized()?;
        if preference == OverleafStoragePreference::default() {
            self.overleaf_storage.remove(project.url());
            return Ok(());
        }
        if !self.overleaf_storage.contains_key(project.url())
            && self.overleaf_storage.len() >= MAX_OVERLEAF_STORAGE_PREFERENCES
        {
            return Err(format!(
                "overleaf_storage: keep settings for at most {MAX_OVERLEAF_STORAGE_PREFERENCES} projects"
            ));
        }
        self.overleaf_storage
            .insert(project.url().to_owned(), preference);
        Ok(())
    }

    /// Move a successfully opened workspace to the front of the recent list.
    ///
    /// Canonicalize the root once at the point it enters MRU history so path
    /// aliases cannot create duplicate workspace entries.
    pub(crate) fn remember_workspace(&mut self, workspace: &Path) {
        let workspace = normalize_workspace_root(workspace)
            .to_string_lossy()
            .into_owned();
        if workspace.is_empty() {
            return;
        }

        self.recent_workspaces
            .retain(|candidate| candidate != &workspace);
        self.recent_workspaces.insert(0, workspace);
        self.recent_workspaces.truncate(MAX_RECENT_WORKSPACES);
    }

    /// Return displayable workspace roots without mutating persisted history.
    /// Missing entries can become valid again when a removable volume returns.
    pub(crate) fn existing_recent_workspaces(&self) -> Vec<PathBuf> {
        let mut roots = Vec::new();
        for workspace in &self.recent_workspaces {
            let workspace = PathBuf::from(workspace);
            if workspace.is_dir() && !roots.contains(&workspace) {
                roots.push(workspace);
            }
        }
        roots
    }

    pub(crate) fn forget_workspace(&mut self, workspace: &Path) {
        let workspace = normalize_workspace_root(workspace)
            .to_string_lossy()
            .into_owned();
        self.recent_workspaces.retain(|candidate| {
            normalize_workspace_root(Path::new(candidate)).to_string_lossy() != workspace
        });
    }

    pub(crate) fn load(storage: Option<&dyn Storage>) -> Result<Self, SettingsLoadError> {
        let Some(serialized) = storage.and_then(|storage| storage.get_string(STORAGE_KEY)) else {
            let settings = Self::default();
            settings.validate().map_err(|message| SettingsLoadError {
                message: format!("built-in defaults: {message}"),
            })?;
            return Ok(settings);
        };
        let mut settings =
            crate::settings_json::parse(&serialized).map_err(|message| SettingsLoadError {
                message: format!("{STORAGE_KEY}.{message}"),
            })?;
        if let Some(storage) = storage {
            // Earlier versions persisted even untouched defaults. Apply the new
            // values once, without rewriting later choices or imported JSON.
            if storage.get_string(UPDATED_LAYOUT_DEFAULTS).is_none() {
                if settings.floating_status.max_opacity_percent == 80 {
                    settings.floating_status.max_opacity_percent =
                        FloatingStatus::default().max_opacity_percent;
                }
                if settings.tex.align_first_column_limit == 10 {
                    settings.tex.align_first_column_limit =
                        Self::default().tex.align_first_column_limit;
                }
            }
            for (old, new) in crate::folder_moves::stored_moves(storage) {
                settings.relocate_folder(&old, &new)
            }
        }
        settings.normalize_workspace_history();
        settings.shortcut_overrides.normalize();
        Ok(settings)
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        crate::settings_json::validate(self)
    }

    pub(crate) fn background_parking_timeout(&self) -> Option<std::time::Duration> {
        self.park_inactive_windows
            .then(|| std::time::Duration::from_millis(u64::from(self.park_inactive_after_ms)))
    }

    fn normalize_workspace_history(&mut self) {
        let mut recent = Vec::new();
        for workspace in std::mem::take(&mut self.recent_workspaces) {
            let normalized = normalize_workspace_root(Path::new(&workspace))
                .to_string_lossy()
                .into_owned();
            if !normalized.is_empty() && !recent.contains(&normalized) {
                recent.push(normalized);
            }
        }
        recent.truncate(MAX_RECENT_WORKSPACES);
        self.recent_workspaces = recent;

        self.last_opened_files =
            normalize_workspace_map(std::mem::take(&mut self.last_opened_files));
        self.workspace_themes = normalize_workspace_map(std::mem::take(&mut self.workspace_themes));
    }

    pub(crate) fn save(&self, storage: &mut dyn Storage) -> Result<(), String> {
        let mut normalized = self.clone();
        normalized.normalize_workspace_history();
        normalized.shortcut_overrides.normalize();
        crate::writing::alphabetize_dictionary(&mut normalized.harper_dictionary);
        let serialized = serde_json::to_string(&normalized).map_err(|error| error.to_string())?;
        if serialized.len() > MAX_SETTINGS_JSON_BYTES {
            return Err("Settings exceed 2 MB and could not be saved. Your previously saved settings are unchanged.".into());
        }
        self.validate().map_err(|error| {
            format!("Settings could not be saved: {error}. Your previously saved settings are unchanged.")
        })?;
        Self::load(Some(storage))
            .map_err(|error| format!("Refusing to replace incompatible saved settings: {error}"))?;
        crate::folder_moves::save(storage, &normalized.recent_workspaces);
        storage.set_string(STORAGE_KEY, serialized);
        storage.set_string(UPDATED_LAYOUT_DEFAULTS, "1".into());
        Ok(())
    }

    pub(crate) fn effective_shortcuts(&self) -> ShortcutBindings {
        ShortcutBindings::current(&self.shortcut_overrides)
    }
}

fn deserialize_overleaf_storage<'de, D>(
    deserializer: D,
) -> Result<BTreeMap<String, OverleafStoragePreference>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let preferences = BTreeMap::<String, OverleafStoragePreference>::deserialize(deserializer)?;
    if preferences.len() > MAX_OVERLEAF_STORAGE_PREFERENCES {
        return Err(serde::de::Error::custom(format!(
            "keep storage settings for at most {MAX_OVERLEAF_STORAGE_PREFERENCES} projects"
        )));
    }
    preferences
        .into_iter()
        .enumerate()
        .map(|(index, (url, preference))| {
            let field = format!("Overleaf storage entry {}", index + 1);
            let project = crate::overleaf::ProjectUrl::parse(&url)
                .map_err(|error| serde::de::Error::custom(format!("{field}: {error}")))?;
            if project.url() != url {
                return Err(serde::de::Error::custom(format!(
                    "{field}: use the canonical project URL {}",
                    project.url()
                )));
            }
            let preference = preference
                .normalized()
                .map_err(|error| serde::de::Error::custom(format!("{field}.{error}")))?;
            Ok((url, preference))
        })
        .collect()
}

fn deserialize_overleaf_projects<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let values = Vec::<String>::deserialize(deserializer)?;
    normalize_overleaf_projects(&values).map_err(serde::de::Error::custom)
}

fn normalize_overleaf_projects(values: &[String]) -> Result<Vec<String>, String> {
    let mut projects = Vec::new();
    // Validate every supplied entry, including those beyond the history limit;
    // invalid options should produce an error instead of disappearing silently.
    for (index, value) in values.iter().enumerate() {
        let project = crate::overleaf::ProjectUrl::parse(value)
            .map_err(|error| format!("Overleaf project {}: {error}", index + 1))?;
        if projects.len() < 8 && !projects.iter().any(|url| url == project.url()) {
            projects.push(project.url().to_owned());
        }
    }
    Ok(projects)
}

/// Canonicalize workspace roots when possible and otherwise normalize their
/// lexical form without touching the filesystem. The fallback keeps startup
/// useful for roots that have temporarily disappeared.
pub(crate) fn normalize_workspace_root(path: &Path) -> PathBuf {
    let absolute = path.canonicalize().unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_owned()
        } else {
            std::env::current_dir()
                .map(|directory| directory.join(path))
                .unwrap_or_else(|_| path.to_owned())
        }
    });
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(
                    normalized.components().next_back(),
                    Some(Component::RootDir | Component::Prefix(_))
                ) {
                    normalized.pop();
                }
            }
            _ => normalized.push(component.as_os_str()),
        }
    }
    normalized
}

fn normalize_workspace_map<V>(map: BTreeMap<String, V>) -> BTreeMap<String, V> {
    let mut normalized = BTreeMap::new();
    for (workspace, file) in map {
        let workspace = normalize_workspace_root(Path::new(&workspace))
            .to_string_lossy()
            .into_owned();
        normalized.entry(workspace).or_insert(file);
    }
    normalized
}

#[cfg(test)]
mod tests {
    #[test]
    fn oversized_settings_save_preserves_all_existing_storage() {
        let mut storage = MemoryStorage::default();
        let baseline = AppSettings::default();
        baseline.save(&mut storage).unwrap();
        storage.set_string("unrelated.preferences", "keep this".into());
        let previous = storage.0.clone();
        let mut oversized = baseline.clone();
        oversized.harper_dictionary = "x".repeat(MAX_SETTINGS_JSON_BYTES);
        assert!(oversized.save(&mut storage).unwrap_err().contains("2 MB"));
        assert_eq!(storage.0, previous);
        assert_eq!(AppSettings::load(Some(&storage)).unwrap(), baseline);
    }

    #[test]
    fn invariant_saved_settings_enforce_the_same_input_budget_as_the_json_editor() {
        let serialized = format!(
            "{}{}",
            " ".repeat(MAX_SETTINGS_JSON_BYTES),
            serde_json::to_string(&AppSettings::default()).unwrap()
        );
        let mut storage = MemoryStorage::default();
        storage.set_string(STORAGE_KEY, serialized.clone());
        let error = AppSettings::load(Some(&storage)).unwrap_err();
        assert!(error.message.contains("2 MB"));
        assert!(AppSettings::default().save(&mut storage).is_err());
        assert_eq!(
            storage.get_string(STORAGE_KEY).as_deref(),
            Some(serialized.as_str())
        );
    }

    #[test]
    fn invalid_persisted_numeric_choices_fail_instead_of_being_reinterpreted() {
        for (field, value) in [
            ("ui_scale_percent", 0),
            ("ui_scale_percent", 65535),
            ("auto_save_delay_ms", 0),
            ("auto_save_delay_ms", 65535),
            ("hover_delay_ms", 65535),
            ("indent_spaces", 255),
            ("liquid_threads", 0),
            ("liquid_threads", 255),
            ("theme_hue_shift_degrees", -32768),
            ("theme_hue_shift_degrees", 32767),
        ] {
            let mut settings = serde_json::to_value(AppSettings::default()).unwrap();
            settings[field] = value.into();
            assert_saved_settings_rejected(settings, field);
        }
    }

    #[test]
    fn deferred_comment_control_edits_preserve_unrelated_newer_choices() {
        let base = AppSettings::default();
        let mut current = base.clone();
        current.line_wrap = !base.line_wrap;
        let mut edited = base.clone();
        edited.comment_controls.formatting.off = "fmt: stop".into();
        edited.comment_controls.diagnostics.on = "checks: resume".into();
        current.apply_edits(&base, edited.clone());
        assert_ne!(current.line_wrap, base.line_wrap);
        assert_eq!(current.comment_controls, edited.comment_controls);
    }

    use std::collections::HashMap;

    use super::*;
    use crate::{
        shortcuts::{ShortcutAction, ShortcutChord},
        sublime_theme::Rgba,
        syntax_theme::TypstSyntaxRole,
        theme,
    };

    #[derive(Default)]
    struct MemoryStorage(HashMap<String, String>);

    #[test]
    fn previous_layout_defaults_change_once_and_preserve_custom_values() {
        let mut storage = MemoryStorage::default();
        let mut settings = AppSettings::default();
        for (opacity, limit, expected) in [(80, 10, (90, 15)), (67, 25, (67, 25))] {
            settings.floating_status.max_opacity_percent = opacity;
            settings.tex.align_first_column_limit = limit;
            settings.save(&mut storage).unwrap();
            storage.0.remove(UPDATED_LAYOUT_DEFAULTS);
            let updated = AppSettings::load(Some(&storage)).unwrap();
            assert_eq!(
                (
                    updated.floating_status.max_opacity_percent,
                    updated.tex.align_first_column_limit
                ),
                expected
            );
            settings.save(&mut storage).unwrap();
            let saved = AppSettings::load(Some(&storage)).unwrap();
            assert_eq!(
                (
                    saved.floating_status.max_opacity_percent,
                    saved.tex.align_first_column_limit
                ),
                (opacity, limit)
            );
        }
    }

    impl Storage for MemoryStorage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }

        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }

        fn flush(&mut self) {}
    }

    fn assert_saved_settings_rejected(value: serde_json::Value, field: &str) {
        let serialized = value.to_string();
        let mut storage = MemoryStorage::default();
        storage.set_string(STORAGE_KEY, serialized.clone());
        storage.set_string("unrelated.preferences", "keep this".into());
        let previous = storage.0.clone();
        let editor_error = crate::settings_json::parse(&serialized).unwrap_err();
        assert!(editor_error.contains(field), "{field}: {editor_error}");
        let error = AppSettings::load(Some(&storage)).unwrap_err();
        assert_eq!(error.message, format!("{STORAGE_KEY}.{editor_error}"));
        assert!(AppSettings::default().save(&mut storage).is_err());
        assert_eq!(
            storage.0, previous,
            "rejected preferences must stay byte-for-byte intact"
        );
        if let Ok(invalid) = serde_json::from_value::<AppSettings>(value)
            && invalid.validate().is_err()
        {
            let mut valid_storage = MemoryStorage::default();
            AppSettings::default().save(&mut valid_storage).unwrap();
            let previous = valid_storage.0.clone();
            assert!(invalid.save(&mut valid_storage).is_err());
            assert_eq!(valid_storage.0, previous);
        }
    }

    #[test]
    fn built_in_defaults_validate_and_roundtrip_every_persistence_boundary() {
        let defaults = AppSettings::default();
        defaults.validate().unwrap();
        let source = serde_json::to_string(&defaults).unwrap();
        assert_eq!(crate::settings_json::parse(&source).unwrap(), defaults);
        let mut storage = MemoryStorage::default();
        defaults.save(&mut storage).unwrap();
        assert_eq!(AppSettings::load(Some(&storage)).unwrap(), defaults);
    }

    #[test]
    fn vim_preferences_preserve_existing_settings_and_validate_mappings() {
        let previous = AppSettings {
            auto_save: false,
            line_wrap: false,
            ..AppSettings::default()
        };
        assert!(!previous.vim_mode);
        assert!(previous.vim_key_bindings.is_empty());
        let mut legacy = serde_json::to_value(&previous).unwrap();
        let object = legacy.as_object_mut().unwrap();
        object.remove("vim_mode");
        object.remove("vim_key_bindings");
        let mut storage = MemoryStorage::default();
        storage.set_string(STORAGE_KEY, legacy.to_string());
        assert_eq!(AppSettings::load(Some(&storage)).unwrap(), previous);

        let enabled = AppSettings {
            vim_mode: true,
            vim_key_bindings: VimBindings::from([
                ("insert:jk".into(), "<Esc>".into()),
                ("normal:H".into(), "0".into()),
            ]),
            ..previous
        };
        enabled.save(&mut storage).unwrap();
        assert_eq!(AppSettings::load(Some(&storage)).unwrap(), enabled);

        let mut invalid = serde_json::to_value(enabled).unwrap();
        invalid["vim_key_bindings"] = serde_json::json!({"bogus:jk": "<Esc>"});
        assert_saved_settings_rejected(invalid, "vim_key_bindings");
    }

    #[test]
    fn deferred_vim_binding_edits_merge_independent_sequences() {
        let base = AppSettings {
            vim_key_bindings: VimBindings::from([("insert:jk".into(), "<Esc>".into())]),
            ..AppSettings::default()
        };
        let mut live = base.clone();
        live.vim_key_bindings.insert("normal:H".into(), "0".into());
        let mut edited = base.clone();
        edited.vim_mode = true;
        edited.vim_key_bindings.remove("insert:jk");
        edited
            .vim_key_bindings
            .insert("normal:L".into(), "$".into());

        live.apply_edits(&base, edited);
        assert!(live.vim_mode);
        assert_eq!(
            live.vim_key_bindings,
            VimBindings::from([
                ("normal:H".into(), "0".into()),
                ("normal:L".into(), "$".into()),
            ])
        );
        live.validate().unwrap();
    }

    #[test]
    fn background_parking_preferences_default_and_roundtrip_independently() {
        use std::time::Duration;

        let base = AppSettings::default();
        assert_eq!(
            base.background_parking_timeout(),
            Some(Duration::from_secs(60))
        );
        let mut legacy = serde_json::to_value(&base).unwrap();
        let object = legacy.as_object_mut().unwrap();
        object.remove("park_inactive_windows");
        object.remove("park_inactive_after_ms");
        assert_eq!(
            crate::settings_json::parse(&legacy.to_string()).unwrap(),
            base
        );

        let mut live = AppSettings {
            park_inactive_windows: false,
            ..base.clone()
        };
        let edited = AppSettings {
            park_inactive_after_ms: 500,
            ..base.clone()
        };
        live.apply_edits(&base, edited);
        assert_eq!(live.background_parking_timeout(), None);
        let mut storage = MemoryStorage::default();
        live.save(&mut storage).unwrap();
        let mut restored = AppSettings::load(Some(&storage)).unwrap();
        assert_eq!(restored, live);
        restored.park_inactive_windows = true;
        assert_eq!(
            restored.background_parking_timeout(),
            Some(Duration::from_millis(500))
        );

        let mut json = serde_json::to_value(&base).unwrap();
        for millis in [0, 499, 3_600_001] {
            json["park_inactive_after_ms"] = serde_json::json!(millis);
            assert!(
                crate::settings_json::parse(&json.to_string())
                    .unwrap_err()
                    .contains("park_inactive_after_ms")
            );
        }
    }

    #[test]
    fn markdown_preamble_has_a_default_and_rejects_incomplete_typst() {
        let defaults = AppSettings::default();
        assert_eq!(
            defaults.markdown_preamble,
            crate::compiler::DEFAULT_MARKDOWN_PREAMBLE
        );
        let mut value = serde_json::to_value(&defaults).unwrap();
        value.as_object_mut().unwrap().remove("markdown_preamble");
        assert_eq!(
            crate::settings_json::parse(&value.to_string()).unwrap(),
            defaults
        );
        for invalid in [
            serde_json::json!(false),
            serde_json::json!(" \n"),
            serde_json::json!("#let render-markdown(body) = ["),
        ] {
            value["markdown_preamble"] = invalid;
            assert_saved_settings_rejected(value.clone(), "markdown_preamble");
        }
    }

    #[test]
    fn autofix_save_triggers_default_off_and_persist_independently() {
        let defaults = AppSettings::default();
        assert!(!defaults.autofix_on_manual_save);
        assert!(!defaults.autofix_on_autosave);
        for field in ["autofix_on_manual_save", "autofix_on_autosave"] {
            let mut missing = serde_json::to_value(&defaults).unwrap();
            missing.as_object_mut().unwrap().remove(field);
            assert_eq!(
                crate::settings_json::parse(&missing.to_string()).unwrap(),
                defaults
            );
            let mut invalid = serde_json::to_value(&defaults).unwrap();
            invalid[field] = serde_json::json!("true");
            assert_saved_settings_rejected(invalid, field);
        }
        for manual in [true, false] {
            for automatic in [true, false] {
                let mut settings = defaults.clone();
                settings.autofix_on_manual_save = manual;
                settings.autofix_on_autosave = automatic;
                let mut storage = MemoryStorage::default();
                settings.save(&mut storage).unwrap();
                let restored = AppSettings::load(Some(&storage)).unwrap();
                assert_eq!(restored, settings);
                assert_eq!(restored.autofix, defaults.autofix);
            }
        }
    }

    #[test]
    fn deferred_autofix_save_edits_preserve_the_other_trigger_and_newer_rules() {
        use crate::tex::autofix::Rule;
        let base = AppSettings::default();
        let mut current = base.clone();
        current.line_wrap = !base.line_wrap;
        current.autofix_on_autosave = true;
        Rule::ReferenceTies.set_enabled(&mut current.autofix, false);
        let mut edited = base.clone();
        edited.autofix_on_manual_save = true;
        current.apply_edits(&base, edited);
        assert!(current.autofix_on_manual_save);
        assert!(current.autofix_on_autosave);
        assert_ne!(current.line_wrap, base.line_wrap);
        assert!(!Rule::ReferenceTies.enabled(&current.autofix));
        let mut other = base.clone();
        Rule::StraightQuotes.set_enabled(&mut other.autofix, true);
        current.apply_edits(&base, other);
        assert!(current.autofix_on_manual_save);
        assert!(current.autofix_on_autosave);
        assert!(Rule::StraightQuotes.enabled(&current.autofix));
        assert!(!Rule::ReferenceTies.enabled(&current.autofix));

        let base = current.clone();
        current.autofix_on_manual_save = false;
        let mut edited = base.clone();
        edited.autofix_on_autosave = false;
        current.apply_edits(&base, edited);
        assert!(!current.autofix_on_manual_save);
        assert!(!current.autofix_on_autosave);
    }

    #[test]
    fn saved_tool_configurations_fail_the_same_validation_as_editor_input() {
        for (path, invalid, field) in [
            (
                "/tinymist_configuration/formatterProseWrap",
                serde_json::json!(false),
                "tinymist_configuration",
            ),
            (
                "/ltex/configuration/checkFrequency",
                serde_json::json!("edit"),
                "ltex",
            ),
            ("/ltex/idle_timeout_seconds", serde_json::json!(0), "ltex"),
            (
                "/tex/texlab_configuration",
                serde_json::json!([]),
                "tex.texlab_configuration",
            ),
            (
                "/tex/badness_configuration",
                serde_json::json!([]),
                "tex.badness_configuration",
            ),
            (
                "/comment_controls/both/off",
                serde_json::json!(""),
                "comment_controls",
            ),
        ] {
            let mut settings = serde_json::to_value(AppSettings::default()).unwrap();
            *settings.pointer_mut(path).unwrap() = invalid;
            assert_saved_settings_rejected(settings, field);
        }
    }

    #[test]
    fn invalid_in_memory_settings_cannot_replace_valid_saved_preferences() {
        let mut storage = MemoryStorage::default();
        let baseline = AppSettings::default();
        baseline.save(&mut storage).unwrap();
        storage.set_string("unrelated.preferences", "keep this".into());
        let previous = storage.0.clone();
        for invalid in [serde_json::json!(false), serde_json::json!("unknown")] {
            let mut settings = baseline.clone();
            settings.tinymist_configuration["formatterProseWrap"] = invalid;
            assert!(
                settings
                    .save(&mut storage)
                    .unwrap_err()
                    .contains("formatterProseWrap")
            );
            assert_eq!(storage.0, previous);
        }
    }

    #[test]
    fn retired_saved_keys_are_rejected_instead_of_ignored() {
        let mut settings = serde_json::to_value(AppSettings::default()).unwrap();
        settings["retired_setting"] = true.into();
        assert_saved_settings_rejected(settings, "retired_setting");
    }

    #[test]
    fn viewport_zoom_cache_defaults_on_and_can_be_overridden_in_json() {
        let mut value = serde_json::to_value(AppSettings::default()).unwrap();
        assert_eq!(value["preview_zoom_snapshot"], true);
        value["preview_zoom_snapshot"] = false.into();
        let disabled = serde_json::from_value::<AppSettings>(value.clone()).unwrap();
        assert!(!disabled.preview_zoom_snapshot);
        value
            .as_object_mut()
            .unwrap()
            .remove("preview_zoom_snapshot");
        assert!(
            serde_json::from_value::<AppSettings>(value)
                .unwrap()
                .preview_zoom_snapshot
        );
    }

    #[test]
    fn preview_backends_have_no_retired_compatibility_aliases() {
        assert_eq!(
            PreviewPreference::default(),
            PreviewPreference::InteractivePartial
        );
        for retired in ["PdfJs", "Native"] {
            assert!(
                serde_json::from_value::<PreviewPreference>(serde_json::json!(retired)).is_err()
            );
        }
        assert_eq!(PreviewPreference::ALL.len(), 3);
    }

    #[test]
    fn partial_tinymist_is_a_separate_persisted_preview_choice() {
        assert_eq!(
            PreviewPreference::default(),
            PreviewPreference::InteractivePartial
        );
        assert!(PreviewPreference::Interactive.is_interactive());
        assert!(PreviewPreference::InteractivePartial.is_interactive());
        assert!(!PreviewPreference::Pdfium.is_interactive());
        assert_ne!(
            PreviewPreference::Interactive.label(),
            PreviewPreference::InteractivePartial.label()
        );
        assert!(
            PreviewPreference::InteractivePartial
                .label()
                .contains("experimental")
        );
        for preference in PreviewPreference::ALL {
            let json = serde_json::to_value(preference).unwrap();
            assert_eq!(
                serde_json::from_value::<PreviewPreference>(json).unwrap(),
                preference
            );
        }
    }

    #[test]
    fn preview_default_applies_only_when_no_choice_is_stored() {
        assert_eq!(
            AppSettings::load(None).unwrap().preview_preference,
            PreviewPreference::InteractivePartial
        );
        let mut storage = MemoryStorage::default();
        assert_eq!(
            AppSettings::load(Some(&storage))
                .unwrap()
                .preview_preference,
            PreviewPreference::InteractivePartial
        );
        let mut value = serde_json::to_value(AppSettings::default()).unwrap();
        value.as_object_mut().unwrap().remove("preview_preference");
        storage.set_string(STORAGE_KEY, value.to_string());
        assert_eq!(
            AppSettings::load(Some(&storage))
                .unwrap()
                .preview_preference,
            PreviewPreference::InteractivePartial
        );
        assert_eq!(
            crate::settings_json::parse(&value.to_string())
                .unwrap()
                .preview_preference,
            PreviewPreference::InteractivePartial
        );
        for preference in PreviewPreference::ALL {
            value["preview_preference"] = serde_json::to_value(preference).unwrap();
            storage.set_string(STORAGE_KEY, value.to_string());
            assert_eq!(
                AppSettings::load(Some(&storage))
                    .unwrap()
                    .preview_preference,
                preference
            );
            assert_eq!(
                crate::settings_json::parse(&value.to_string())
                    .unwrap()
                    .preview_preference,
                preference
            );
        }
    }

    #[test]
    fn defaults_follow_the_system_and_interface() {
        let settings = AppSettings::default();
        assert_eq!(settings.interface_theme, InterfaceTheme::System);
        assert_eq!(
            settings.light_theme,
            ColorThemeChoice::builtin("tiptop-light")
        );
        assert_eq!(
            settings.dark_theme,
            ColorThemeChoice::builtin("tiptop-dark")
        );
        assert!(!settings.theme_invert);
        assert_eq!(settings.theme_hue_shift_degrees, 0);
        assert_eq!(settings.document_theme, DocumentTheme::FollowInterface);
        assert!(settings.dark_images);
        assert!(settings.comfy_background);
        assert!(!settings.comfy_text);
        assert!(!settings.titlebar_menus);
        let mut stored = serde_json::to_value(&settings).unwrap();
        stored.as_object_mut().unwrap().remove("dark_images");
        stored.as_object_mut().unwrap().remove("comfy_background");
        let omitted: AppSettings = serde_json::from_value(stored.clone()).unwrap();
        assert!(omitted.dark_images && omitted.comfy_background);
        stored["dark_images"] = false.into();
        stored["comfy_background"] = false.into();
        stored["titlebar_menus"] = true.into();
        let explicit: AppSettings = serde_json::from_value(stored).unwrap();
        assert!(!explicit.dark_images && !explicit.comfy_background);
        assert!(explicit.titlebar_menus);
        assert_eq!(
            settings.preview_preference,
            PreviewPreference::InteractivePartial
        );
        assert_eq!(settings.indent_spaces, 2);
        assert!(!settings.ascii_punctuation);
        assert!(settings.line_wrap);
        assert!(settings.line_numbers);
        assert_eq!(
            settings.source_preview_trigger,
            SourcePreviewTrigger::DoubleClick
        );
        assert!(settings.auto_save);
        assert!(settings.preview_follow_edits);
        assert!(!settings.tex_preview_follow_edits);
        assert_eq!(settings.auto_save_delay_ms, 750);
        assert!(!settings.fixed_tab_width);
        assert_eq!(settings.hover_delay_ms, DEFAULT_HOVER_DELAY_MS);
        assert_eq!(settings.typst_overrides, TypstOverrideThemes::default());
        assert!(settings.shortcut_overrides.is_empty());
        assert!(settings.effective_shortcuts().conflicts().is_empty());
        assert!(settings.last_opened_files.is_empty());
        assert!(settings.recent_workspaces.is_empty());
        assert!(settings.overleaf_projects.is_empty());
        assert_eq!(settings.typst.mode, ToolMode::Bundled);
        assert_eq!(settings.tinymist.mode, ToolMode::Bundled);
    }

    #[test]
    fn system_theme_resolves_without_oscillating_explicit_choices() {
        assert_eq!(
            InterfaceTheme::System.resolve(Some(egui::Theme::Light), egui::Theme::Dark),
            egui::Theme::Light
        );
        assert_eq!(
            InterfaceTheme::System.resolve(Some(egui::Theme::Dark), egui::Theme::Dark),
            egui::Theme::Dark
        );
        assert_eq!(
            InterfaceTheme::Dark.resolve(Some(egui::Theme::Light), egui::Theme::Light),
            egui::Theme::Dark
        );
        assert_eq!(
            InterfaceTheme::Light.resolve(Some(egui::Theme::Dark), egui::Theme::Dark),
            egui::Theme::Light
        );
    }

    #[test]
    fn unknown_system_theme_has_an_explicit_fallback_status() {
        assert_eq!(
            InterfaceTheme::System.resolve(None, egui::Theme::Dark),
            egui::Theme::Dark
        );
        assert!(InterfaceTheme::System.fallback_reason(None).is_some());
        assert!(
            InterfaceTheme::System
                .fallback_reason(Some(egui::Theme::Light))
                .is_none()
        );
        assert!(InterfaceTheme::Dark.fallback_reason(None).is_none());
    }

    #[test]
    fn document_theme_can_follow_or_override_the_interface() {
        assert_eq!(
            DocumentTheme::FollowInterface.resolve(egui::Theme::Light),
            egui::Theme::Light
        );
        assert_eq!(
            DocumentTheme::Dark.resolve(egui::Theme::Light),
            egui::Theme::Dark
        );
        assert_eq!(
            DocumentTheme::Light.resolve(egui::Theme::Dark),
            egui::Theme::Light
        );
    }

    #[test]
    fn persisted_settings_round_trip_and_partial_schemas_are_rejected() {
        let mut typst_overrides = TypstOverrideThemes::default();
        let light_function = typst_overrides
            .for_dark_mut(false)
            .get_mut_or_default(TypstSyntaxRole::Function);
        light_function.foreground = Some(Rgba::rgb(24, 80, 196));
        light_function.weight = Some(theme::FONT_WEIGHT_BOLD);
        let dark_comment = typst_overrides
            .for_dark_mut(true)
            .get_mut_or_default(TypstSyntaxRole::Comment);
        dark_comment.background = Some(Rgba::from_rgba(12, 18, 28, 180));
        dark_comment.italic = Some(false);
        let expected = AppSettings {
            window_background: crate::window_background::Settings::default(),
            source_reveal_animation: RevealAnimation::default(),
            preview_reveal_animation: RevealAnimation::default(),
            editor_effects: EditorEffectSettings::default(),
            tex: Default::default(),
            latexdiff: Default::default(),
            interface_theme: InterfaceTheme::Light,
            light_theme: ColorThemeChoice::builtin("catppuccin-latte"),
            dark_theme: ColorThemeChoice::sublime("/themes/Example.sublime-color-scheme"),
            theme_invert: true,
            theme_hue_shift_degrees: -45,
            theme_colors: crate::theme_transform::ThemeColorAdjustments {
                luminosity: 20,
                brightness: -10,
                contrast: 115,
                saturation: 80,
            },
            workspace_themes: BTreeMap::from([(
                "/scoped-theme-test".into(),
                ColorThemeChoice::builtin("catppuccin-latte"),
            )]),
            comfy_background: false,
            comfy_text: false,
            document_theme: DocumentTheme::Dark,
            dark_images: true,
            preview_preference: PreviewPreference::Pdfium,
            preview_zoom_snapshot: false,
            git_diff_style: GitDiffStyle::Unified,
            line_wrap: false,
            vim_mode: true,
            vim_key_bindings: VimBindings::from([("insert:jk".into(), "<Esc>".into())]),
            independent_main_dividers: true,
            park_inactive_windows: false,
            park_inactive_after_ms: 120_000,
            indentation_guides: false,
            indentation_guide_character: "┆".into(),
            highlight_local_uses: true,
            highlight_rules: crate::editor_decoration::default_rules(),
            line_numbers: false,
            english_grammar: false,
            snippets: Vec::new(),
            snippet_presets: crate::snippet_presets::defaults(),
            templates: crate::document_templates::defaults(),
            writing_language: WritingLanguage::Auto,
            harper_dictionary: String::new(),
            harper_ignore_capitalized_names: false,
            harper_rule_overrides: Default::default(),
            tex_prose_rules: Default::default(),
            tex_label_prefixes: Default::default(),
            tex_number_hint_placement: TexNumberHintPlacement::Inline,
            tex_inline_hints: TexInlineHintSettings::default(),
            ltex: Default::default(),
            liquid_cache_directory: String::new(),
            liquid_threads: default_liquid_threads(),
            liquid_input: Default::default(),
            handwriting: HandwritingSettings::default(),
            unicode_warnings: false,
            sticky_context_rows: false,
            auto_pair_delimiters: false,
            indent_spaces: 4,
            ascii_punctuation: true,
            format_after_math_conversion: false,
            comment_controls: crate::comment_controls::Settings {
                both: crate::comment_controls::Markers {
                    off: "all: stop".into(),
                    on: "all: resume".into(),
                },
                formatting: crate::comment_controls::Markers {
                    off: "format: stop".into(),
                    on: "format: resume".into(),
                },
                diagnostics: crate::comment_controls::Markers {
                    off: "checks: stop".into(),
                    on: "checks: resume".into(),
                },
            },
            autofix: Default::default(),
            autofix_on_manual_save: true,
            autofix_ltex: false,
            ltex_autofix_rules: Default::default(),
            bibliography: Default::default(),
            citation_canonical_keys: true,
            citation_key_pattern: default_citation_key_pattern(),
            autofix_on_autosave: true,
            mitex_auto_enable: true,
            mitex_version: "0.2.7".into(),
            rainbow_brackets: crate::rainbow::RainbowBrackets {
                enabled: false,
                palettes: [crate::rainbow::BracketPalette::Orchid; 4],
            },
            explorer_order: {
                let mut order = ExplorerOrder::default();
                order.move_to(crate::explorer::ExplorerSection::Tags, 0);
                order
            },
            source_preview_trigger: SourcePreviewTrigger::ModifierClick,
            preview_source_trigger: SourcePreviewTrigger::Disabled,
            preview_reading_mode: false,
            preview_follow_edits: false,
            tex_preview_follow_edits: true,
            auto_save: false,
            auto_save_delay_ms: 1_500,
            hover_delay_ms: 450,
            ui_scale_percent: 115,
            ui_font_monospace: true,
            ui_font_path: Some("/fonts/Example.ttf".to_owned()),
            ui_font_family: Some("Example Sans".to_owned()),
            ui_font_face_index: 2,
            ui_font_weight: 550,
            code_font_path: Some("/fonts/ExampleCode.ttf".to_owned()),
            code_font_family: Some("Example Code".to_owned()),
            code_font_face_index: 1,
            code_font_weight: 450,
            titlebar_menus: false,
            toolbar_style: ToolbarStyle::Icons,
            compact_layout_controls: false,
            floating_status_history: false,
            floating_status: FloatingStatus {
                max_lines: 8,
                max_opacity_percent: 52,
                ..Default::default()
            },
            status_input: false,
            fixed_tab_width: true,
            shortcut_overrides: ShortcutOverrides::default(),
            typst_overrides,
            last_opened_files: BTreeMap::from([(
                "/workspace".to_owned(),
                "/workspace/main.typ".to_owned(),
            )]),
            detached_overleaf_copies: Default::default(),
            overleaf_projects: vec![
                "https://www.overleaf.com/project/0123456789abcdef01234567".into(),
            ],
            overleaf_storage: BTreeMap::from([(
                "https://www.overleaf.com/project/0123456789abcdef01234567".into(),
                OverleafStoragePreference {
                    keep_local_copy: true,
                    directory: Some("/workspace/overleaf".into()),
                },
            )]),
            recent_workspaces: vec!["/workspace".to_owned()],
            typst: ToolPreference {
                command: crate::tool_command::CommandCustomization::for_tool(
                    crate::toolchain::ToolKind::Typst,
                ),
                mode: ToolMode::Custom,
                custom_path: "/opt/typst".to_owned(),
            },
            markdown_preamble: "#let render-markdown(body) = [Custom — #body]\n".into(),
            tinymist: ToolPreference {
                command: crate::tool_command::CommandCustomization::for_tool(
                    crate::toolchain::ToolKind::Tinymist,
                ),
                mode: ToolMode::Custom,
                custom_path: "/opt/tinymist".to_owned(),
            },
            tinymist_configuration: serde_json::json!({"formatterPrintWidth":100}),
        };
        let mut storage = MemoryStorage::default();
        expected.save(&mut storage).unwrap();
        assert_eq!(AppSettings::load(Some(&storage)).unwrap(), expected);

        storage.set_string(STORAGE_KEY, r#"{"interface_theme":"Dark"}"#.to_owned());
        assert!(AppSettings::load(Some(&storage)).is_err());
    }

    #[test]
    fn invalid_persisted_font_weights_fail_instead_of_being_clamped() {
        for (field, value) in [("ui_font_weight", 0), ("code_font_weight", 5000)] {
            let mut settings = serde_json::to_value(AppSettings::default()).unwrap();
            settings[field] = value.into();
            assert_saved_settings_rejected(settings, field);
        }
    }

    #[test]
    fn shortcut_overrides_round_trip_and_resolve_from_settings() {
        let mut settings = AppSettings::default();
        settings.shortcut_overrides.set(
            ShortcutAction::Save,
            Some(ShortcutChord::parse("Primary+Shift+K").unwrap()),
        );
        settings
            .shortcut_overrides
            .set(ShortcutAction::ExportPdf, None);
        let mut storage = MemoryStorage::default();
        settings.save(&mut storage).unwrap();

        let restored = AppSettings::load(Some(&storage)).unwrap();
        assert_eq!(restored, settings);
        let shortcuts = restored.effective_shortcuts();
        assert_eq!(
            shortcuts
                .binding(ShortcutAction::Save)
                .unwrap()
                .config_string(),
            "Primary+Shift+K"
        );
        assert_eq!(shortcuts.binding(ShortcutAction::ExportPdf), None);
    }

    #[test]
    fn loading_settings_rejects_invalid_shortcuts_without_dropping_them() {
        for overrides in [
            serde_json::json!({"edit.find":"Primary+NoSuchKey"}),
            serde_json::json!({"future.action":"Primary+Q"}),
        ] {
            let mut settings = serde_json::to_value(AppSettings::default()).unwrap();
            settings["shortcut_overrides"] = overrides;
            assert_saved_settings_rejected(settings, "shortcut_overrides");
        }
    }

    #[test]
    fn theme_slots_round_trip_without_reinterpretation() {
        let mut settings = AppSettings {
            interface_theme: InterfaceTheme::System,
            light_theme: ColorThemeChoice::builtin("catppuccin-mocha"),
            dark_theme: ColorThemeChoice::builtin("paper-light"),
            ..AppSettings::default()
        };
        let mut storage = MemoryStorage::default();
        settings.save(&mut storage).unwrap();
        settings.interface_theme = InterfaceTheme::System;

        assert_eq!(AppSettings::load(Some(&storage)).unwrap(), settings);
    }

    #[test]
    fn missing_builtin_themes_fail_without_replacing_the_chosen_theme() {
        let mut settings = serde_json::to_value(AppSettings::default()).unwrap();
        settings["dark_theme"] = serde_json::json!({"source":"builtin", "value":"missing-theme"});
        assert_saved_settings_rejected(settings, "missing-theme");
    }

    #[test]
    fn invalid_persisted_color_adjustments_fail_without_changing_preferences() {
        let settings = AppSettings {
            auto_save: false,
            theme_colors: crate::theme_transform::ThemeColorAdjustments {
                luminosity: -500,
                brightness: 300,
                contrast: 0,
                saturation: 999,
            },
            ..Default::default()
        };
        assert_saved_settings_rejected(serde_json::to_value(&settings).unwrap(), "theme_colors");
    }

    #[test]
    fn recording_recent_workspaces_is_mru_deduplicated_and_bounded() {
        let mut settings = AppSettings::default();
        for index in 0..25 {
            settings.remember_workspace(Path::new(&format!("/workspace/{index}")));
        }

        assert_eq!(settings.recent_workspaces.len(), MAX_RECENT_WORKSPACES);
        assert_eq!(settings.recent_workspaces[0], "/workspace/24");
        assert_eq!(settings.recent_workspaces[19], "/workspace/5");

        settings.remember_workspace(Path::new("/workspace/7"));
        assert_eq!(settings.recent_workspaces.len(), MAX_RECENT_WORKSPACES);
        assert_eq!(settings.recent_workspaces[0], "/workspace/7");
        assert_eq!(
            settings
                .recent_workspaces
                .iter()
                .filter(|path| path.as_str() == "/workspace/7")
                .count(),
            1
        );

        settings.forget_workspace(Path::new("/workspace/7/../7"));
        assert!(
            !settings
                .recent_workspaces
                .iter()
                .any(|path| path == "/workspace/7")
        );
    }

    #[test]
    fn saving_normalizes_deduplicates_and_bounds_workspace_history() {
        let mut settings = AppSettings {
            recent_workspaces: (0..25).map(|index| format!("/workspace/{index}")).collect(),
            ..AppSettings::default()
        };
        settings
            .recent_workspaces
            .insert(1, "/workspace/0/../0".to_owned());
        let mut storage = MemoryStorage::default();

        settings.save(&mut storage).unwrap();
        let restored = AppSettings::load(Some(&storage)).unwrap();

        assert_eq!(restored.recent_workspaces.len(), MAX_RECENT_WORKSPACES);
        assert_eq!(restored.recent_workspaces[0], "/workspace/0");
        assert_eq!(
            restored
                .recent_workspaces
                .iter()
                .filter(|path| path.as_str() == "/workspace/0")
                .count(),
            1
        );
    }

    #[test]
    fn workspace_aliases_are_normalized_before_entering_history() {
        let temp = tempfile::tempdir().expect("create temporary workspace root");
        let root = temp.path().join("project");
        let nested = root.join("chapters");
        std::fs::create_dir_all(&nested).expect("create project folders");

        let mut settings = AppSettings::default();
        settings.remember_workspace(&root);
        settings.remember_workspace(&nested.join(".."));

        assert_eq!(settings.recent_workspaces.len(), 1);
        assert_eq!(
            PathBuf::from(&settings.recent_workspaces[0]),
            root.canonicalize().unwrap()
        );
    }

    #[test]
    fn existing_recent_workspaces_only_returns_directories_in_mru_order() {
        let temp = tempfile::tempdir().expect("create temporary workspace root");
        let first = temp.path().join("first");
        let second = temp.path().join("second");
        let file = temp.path().join("not-a-folder.typ");
        std::fs::create_dir(&first).expect("create first workspace");
        std::fs::create_dir(&second).expect("create second workspace");
        std::fs::write(&file, "= document").expect("create ordinary file");

        let settings = AppSettings {
            recent_workspaces: vec![
                second.to_string_lossy().into_owned(),
                file.to_string_lossy().into_owned(),
                first.to_string_lossy().into_owned(),
                temp.path().join("missing").to_string_lossy().into_owned(),
            ],
            ..AppSettings::default()
        };

        assert_eq!(settings.existing_recent_workspaces(), vec![second, first]);
    }

    #[test]
    fn missing_settings_are_normal_but_corrupt_input_prevents_replacement() {
        let mut storage = MemoryStorage::default();
        assert_eq!(AppSettings::load(None).unwrap(), AppSettings::default());
        assert_eq!(
            AppSettings::load(Some(&storage)).unwrap(),
            AppSettings::default()
        );
        for rejected in ["not json", r#"{"interface_theme":"unknown"}"#] {
            storage.set_string(STORAGE_KEY, rejected.to_owned());
            let previous = storage.0.clone();
            let error = AppSettings::load(Some(&storage)).unwrap_err();
            assert!(error.to_string().contains("invalid or incompatible"));
            assert!(!error.to_string().contains("Using defaults"));
            assert!(AppSettings::default().save(&mut storage).is_err());
            assert_eq!(storage.0, previous);
        }
    }

    #[test]
    fn git_diff_style_persists_and_old_settings_default_to_single_column() {
        let mut storage = MemoryStorage::default();
        let settings = AppSettings {
            git_diff_style: GitDiffStyle::SideBySide,
            ..AppSettings::default()
        };
        settings.save(&mut storage).unwrap();
        assert_eq!(
            AppSettings::load(Some(&storage)).unwrap().git_diff_style,
            GitDiffStyle::SideBySide
        );

        let mut value: serde_json::Value = serde_json::from_str(
            &storage
                .get_string(STORAGE_KEY)
                .expect("settings were persisted"),
        )
        .unwrap();
        value.as_object_mut().unwrap().remove("git_diff_style");
        storage.set_string(STORAGE_KEY, serde_json::to_string(&value).unwrap());
        assert_eq!(
            AppSettings::load(Some(&storage)).unwrap().git_diff_style,
            GitDiffStyle::Unified
        );
    }

    #[test]
    fn motion_settings_defaults_roundtrip_and_merge_independently() {
        let defaults = AppSettings::default();
        assert_eq!(
            defaults.source_reveal_animation,
            RevealAnimation {
                enabled: true,
                style: RevealStyle::Rings,
                duration_ms: 900,
                size_percent: 100
            }
        );
        assert_eq!(
            defaults.preview_reveal_animation,
            defaults.source_reveal_animation
        );
        assert_eq!(
            defaults.editor_effects,
            EditorEffectSettings {
                enabled: false,
                same_for_all: false,
                cursor_afterburner: false,
                cursor_trail: CursorTrail::Jet,
                scale_with_edit: false,
                density: ParticleDensity::Medium,
                actions: EditorActionEffects::default()
            }
        );
        let mut value = serde_json::to_value(&defaults).unwrap();
        for key in [
            "source_reveal_animation",
            "preview_reveal_animation",
            "editor_effects",
        ] {
            value.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(
            serde_json::from_value::<AppSettings>(value).unwrap(),
            defaults
        );
        let mut source = defaults.clone();
        source.source_reveal_animation = RevealAnimation {
            enabled: false,
            style: RevealStyle::Spotlight,
            duration_ms: 1250,
            size_percent: 150,
        };
        let mut preview = defaults.clone();
        preview.preview_reveal_animation.style = RevealStyle::Pulse;
        preview.editor_effects.enabled = true;
        preview.editor_effects.density = ParticleDensity::High;
        preview.editor_effects.actions.paste = ActionEffectSettings {
            particles: Some(ParticleStyle::Shotgun),
            lingering: Some(LingeringStyle::Smoke),
            shake: true,
            flash: true,
            glow: true,
        };
        let mut current = defaults.clone();
        current.apply_edits(&defaults, source);
        let effects = preview.editor_effects;
        current.apply_edits(&defaults, preview);
        assert!(!current.source_reveal_animation.enabled);
        assert_eq!(
            current.source_reveal_animation.style,
            RevealStyle::Spotlight
        );
        assert_eq!(current.preview_reveal_animation.style, RevealStyle::Pulse);
        assert!(current.editor_effects.enabled);
        assert_eq!(current.editor_effects.density, ParticleDensity::High);
        assert_eq!(current.editor_effects.actions.paste, effects.actions.paste);
        let mut storage = MemoryStorage::default();
        current.save(&mut storage).unwrap();
        assert_eq!(AppSettings::load(Some(&storage)).unwrap(), current);
    }

    #[test]
    fn per_action_effects_persist_independently_and_allow_every_effect_to_be_disabled() {
        let mut settings = AppSettings::default();
        let mut storage = MemoryStorage::default();
        let off = ActionEffectSettings {
            particles: None,
            lingering: None,
            shake: false,
            flash: false,
            glow: false,
        };
        assert!(!off.enabled());
        for action in EditorAction::ALL {
            for style in ParticleStyle::ALL.into_iter().map(Some).chain([None]) {
                let effects = ActionEffectSettings {
                    particles: style,
                    lingering: None,
                    shake: true,
                    flash: true,
                    glow: true,
                };
                assert!(effects.enabled());
                *settings.editor_effects.actions.get_mut(action) = effects;
                settings.save(&mut storage).unwrap();
                let loaded = AppSettings::load(Some(&storage)).unwrap();
                assert_eq!(*loaded.editor_effects.actions.get(action), effects);
                assert_eq!(loaded, settings);
                assert!(!loaded.editor_effects.enabled);
            }
            *settings.editor_effects.actions.get_mut(action) = off;
        }
        assert!(
            EditorAction::ALL.into_iter().all(|action| !settings
                .editor_effects
                .actions
                .get(action)
                .enabled())
        );
        settings.save(&mut storage).unwrap();
        assert_eq!(AppSettings::load(Some(&storage)).unwrap(), settings);

        let mut value = serde_json::to_value(&settings).unwrap();
        value["editor_effects"]
            .as_object_mut()
            .unwrap()
            .remove("actions");
        let loaded: AppSettings = serde_json::from_value(value).unwrap();
        assert_eq!(
            loaded.editor_effects.actions,
            EditorActionEffects::default()
        );
        assert!(!loaded.editor_effects.enabled);
    }

    #[test]
    fn unified_effects_preserve_individual_choices_and_lingering_can_run_alone() {
        let mut settings = AppSettings::default();
        let defaults = settings.editor_effects;
        assert!(!defaults.same_for_all && !defaults.cursor_afterburner);
        assert!(
            EditorAction::ALL
                .into_iter()
                .all(|a| defaults.effect(a).lingering.is_none())
        );
        let paste = ActionEffectSettings {
            particles: Some(ParticleStyle::Railgun),
            lingering: Some(LingeringStyle::Embers),
            glow: true,
            ..Default::default()
        };
        settings.editor_effects.actions.paste = paste;
        settings.editor_effects.same_for_all = true;
        settings.editor_effects.cursor_afterburner = true;
        settings.editor_effects.actions.typing.lingering = Some(LingeringStyle::Smoke);
        for action in EditorAction::ALL {
            assert_eq!(
                settings.editor_effects.effect(action),
                &settings.editor_effects.actions.typing
            );
        }
        let mut storage = MemoryStorage::default();
        settings.save(&mut storage).unwrap();
        let mut restored = AppSettings::load(Some(&storage)).unwrap();
        assert_eq!(restored, settings);
        assert_eq!(restored.editor_effects.actions.paste, paste);
        restored.editor_effects.same_for_all = false;
        assert_eq!(restored.editor_effects.effect(EditorAction::Paste), &paste);
        assert!(
            !restored.editor_effects.enabled,
            "new options do not enable the master switch"
        );
        for style in LingeringStyle::ALL {
            let alone = ActionEffectSettings {
                particles: None,
                lingering: Some(style),
                shake: false,
                flash: false,
                glow: false,
            };
            assert!(alone.enabled() && alone.gpu_enabled());
            assert!(
                !ActionEffectSettings {
                    lingering: None,
                    ..alone
                }
                .enabled()
            );
        }
    }

    #[test]
    fn invalid_persisted_motion_ranges_fail_without_rewriting_the_choice() {
        for (name, duration, size) in [
            ("source_reveal_animation", 0, 65535),
            ("preview_reveal_animation", 65535, 0),
        ] {
            let mut settings = serde_json::to_value(AppSettings::default()).unwrap();
            settings[name]["duration_ms"] = duration.into();
            settings[name]["size_percent"] = size.into();
            assert_saved_settings_rejected(settings, name);
        }
    }

    #[test]
    fn grammar_provider_defaults_use_ltex_without_enabling_harper() {
        let defaults = AppSettings::default();
        assert!(!defaults.english_grammar);
        assert!(defaults.ltex.enabled);
        assert_eq!(defaults.ltex.mode, ToolMode::Bundled);
        assert_eq!(AppSettings::load(None).unwrap(), defaults);
        assert_eq!(
            AppSettings::load(Some(&MemoryStorage::default())).unwrap(),
            defaults
        );

        let mut missing = serde_json::to_value(&defaults).unwrap();
        missing.as_object_mut().unwrap().remove("english_grammar");
        missing.as_object_mut().unwrap().remove("ltex");
        let restored: AppSettings = serde_json::from_value(missing).unwrap();
        assert!(!restored.english_grammar);
        assert!(restored.ltex.enabled);
        assert_eq!(restored.ltex, defaults.ltex);

        let mut missing_enabled = serde_json::to_value(&defaults).unwrap();
        missing_enabled["ltex"]
            .as_object_mut()
            .unwrap()
            .remove("enabled");
        let restored: AppSettings = serde_json::from_value(missing_enabled).unwrap();
        assert!(restored.ltex.enabled);
    }

    #[test]
    fn explicit_grammar_provider_choices_persist_independently() {
        for harper in [false, true] {
            for ltex in [false, true] {
                let settings = AppSettings {
                    english_grammar: harper,
                    ltex: crate::ltex::LtexSettings {
                        enabled: ltex,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut storage = MemoryStorage::default();
                settings.save(&mut storage).unwrap();
                let restored = AppSettings::load(Some(&storage)).unwrap();
                assert_eq!(restored.english_grammar, harper);
                assert_eq!(restored.ltex.enabled, ltex);
            }
        }
    }

    #[test]
    fn harper_rule_profile_roundtrips_rejects_invalid_json_and_merges_independently() {
        let base = AppSettings::default();
        assert!(!base.english_grammar);
        assert!(!base.harper_ignore_capitalized_names);
        let mut edited = base.clone();
        let mut rules = serde_json::to_value(&edited.harper_rule_overrides).unwrap();
        rules["NoFrenchSpaces"] = serde_json::json!(true);
        edited.harper_rule_overrides = serde_json::from_value(rules).unwrap();
        let saved = serde_json::to_string(&edited).unwrap();
        assert_eq!(crate::settings_json::parse(&saved).unwrap(), edited);
        let mut current = base.clone();
        current.harper_dictionary = "Romito".into();
        current.writing_language = WritingLanguage::American;
        current.apply_edits(&base, edited.clone());
        assert_eq!(current.harper_rule_overrides, edited.harper_rule_overrides);
        assert_eq!(current.harper_dictionary, "Romito");
        assert_eq!(current.writing_language, WritingLanguage::American);
        let mut other_edit = base.clone();
        other_edit.harper_ignore_capitalized_names = true;
        current.apply_edits(&base, other_edit);
        assert_eq!(
            current.harper_rule_overrides, edited.harper_rule_overrides,
            "a stale window that did not edit rules must retain newer overrides"
        );
        let mut value = serde_json::to_value(&base).unwrap();
        value["harper_rule_overrides"] = serde_json::json!({"SpellChek": false});
        let error = crate::settings_json::parse(&value.to_string()).unwrap_err();
        assert!(error.contains("harper_rule_overrides") && error.contains("SpellChek"));
        value["harper_rule_overrides"] = serde_json::json!({"SpellCheck": "false"});
        assert!(
            crate::settings_json::parse(&value.to_string())
                .unwrap_err()
                .contains("harper_rule_overrides")
        );
    }

    #[test]
    fn settings_load_and_save_keep_the_dictionary_alphabetical() {
        let settings = AppSettings {
            harper_dictionary: "Zorn\nÉvariste\ngagliardo\nAbel\n".into(),
            ..AppSettings::default()
        };
        let expected = "Abel\nÉvariste\ngagliardo\nZorn\n";
        let mut storage = MemoryStorage::default();
        storage.set_string(STORAGE_KEY, serde_json::to_string(&settings).unwrap());
        assert_eq!(
            AppSettings::load(Some(&storage)).unwrap().harper_dictionary,
            expected
        );
        settings.save(&mut storage).unwrap();
        let raw: AppSettings =
            serde_json::from_str(&storage.get_string(STORAGE_KEY).unwrap()).unwrap();
        assert_eq!(raw.harper_dictionary, expected);
    }

    #[test]
    fn harper_personal_settings_default_persist_and_merge_independently() {
        let original = AppSettings::default();
        assert!(original.harper_dictionary.is_empty());
        assert!(!original.harper_ignore_capitalized_names);
        let mut edited = original.clone();
        edited.harper_dictionary = "Qzorthal\nMacDonald\nÉvariste".into();
        edited.harper_ignore_capitalized_names = true;
        let decoded: AppSettings =
            serde_json::from_str(&serde_json::to_string(&edited).unwrap()).unwrap();
        assert_eq!(decoded, edited);
        let mut current = original.clone();
        current.writing_language = WritingLanguage::American;
        current.apply_edits(&original, edited);
        assert_eq!(current.writing_language, WritingLanguage::American);
        assert_eq!(current.harper_dictionary, "Qzorthal\nMacDonald\nÉvariste");
        assert!(current.harper_ignore_capitalized_names);
        let base = current.clone();
        let mut edited = base.clone();
        edited.harper_ignore_capitalized_names = false;
        current.harper_dictionary = "newer entry".into();
        current.apply_edits(&base, edited);
        assert_eq!(current.harper_dictionary, "newer entry");
        assert!(!current.harper_ignore_capitalized_names);
    }

    #[test]
    fn compact_layout_controls_default_on_persist_and_merge_without_overwriting_newer_edits() {
        let base = AppSettings::default();
        assert!(base.compact_layout_controls);
        let mut edited = base.clone();
        edited.compact_layout_controls = false;
        let mut storage = MemoryStorage::default();
        edited.save(&mut storage).unwrap();
        assert!(
            !AppSettings::load(Some(&storage))
                .unwrap()
                .compact_layout_controls
        );

        let mut value = serde_json::to_value(&edited).unwrap();
        value
            .as_object_mut()
            .unwrap()
            .remove("compact_layout_controls");
        storage.set_string(STORAGE_KEY, value.to_string());
        assert!(
            AppSettings::load(Some(&storage))
                .unwrap()
                .compact_layout_controls
        );

        let mut current = base.clone();
        current.line_numbers = false;
        current.apply_edits(&base, edited);
        assert!(!current.compact_layout_controls);
        assert!(!current.line_numbers);
        let mut unrelated = base.clone();
        unrelated.auto_save = false;
        current.apply_edits(&base, unrelated);
        assert!(!current.compact_layout_controls);
    }

    #[test]
    fn preview_follow_edits_defaults_on_persists_off_and_merges_independently() {
        let base = AppSettings::default();
        let mut edited = base.clone();
        edited.preview_follow_edits = false;
        let mut storage = MemoryStorage::default();
        edited.save(&mut storage).unwrap();
        assert!(
            !AppSettings::load(Some(&storage))
                .unwrap()
                .preview_follow_edits
        );

        let mut value = serde_json::to_value(&edited).unwrap();
        value
            .as_object_mut()
            .unwrap()
            .remove("preview_follow_edits");
        storage.set_string(STORAGE_KEY, value.to_string());
        assert!(
            AppSettings::load(Some(&storage))
                .unwrap()
                .preview_follow_edits
        );

        let mut current = base.clone();
        current.line_numbers = false;
        current.apply_edits(&base, edited);
        assert!(!current.preview_follow_edits);
        assert!(
            !current.line_numbers,
            "preserve other windows' newer settings"
        );
        let mut unrelated = base.clone();
        unrelated.auto_save = false;
        current.apply_edits(&base, unrelated);
        assert!(
            !current.preview_follow_edits,
            "an unchanged stale toggle must not overwrite it"
        );
    }

    #[test]
    fn tex_preview_follow_edits_defaults_off_persists_and_merges_independently() {
        let base = AppSettings::default();
        assert!(!base.tex_preview_follow_edits);
        assert!(base.preview_follow_edits);
        let mut edited = base.clone();
        edited.tex_preview_follow_edits = true;
        let mut storage = MemoryStorage::default();
        edited.save(&mut storage).unwrap();
        let loaded = AppSettings::load(Some(&storage)).unwrap();
        assert!(loaded.tex_preview_follow_edits);
        assert!(loaded.preview_follow_edits);

        let mut value = serde_json::to_value(&edited).unwrap();
        value
            .as_object_mut()
            .unwrap()
            .remove("tex_preview_follow_edits");
        storage.set_string(STORAGE_KEY, value.to_string());
        let loaded = AppSettings::load(Some(&storage)).unwrap();
        assert!(!loaded.tex_preview_follow_edits);
        assert!(loaded.preview_follow_edits);

        let mut current = base.clone();
        current.preview_follow_edits = false;
        current.apply_edits(&base, edited);
        assert!(current.tex_preview_follow_edits);
        assert!(!current.preview_follow_edits);
        let mut unrelated = base.clone();
        unrelated.auto_save = false;
        current.apply_edits(&base, unrelated);
        assert!(current.tex_preview_follow_edits);
        assert!(!current.preview_follow_edits);
        assert!(!current.auto_save);
    }

    #[test]
    fn overleaf_storage_defaults_persist_and_reset_without_changing_project_history() {
        let project = "https://www.overleaf.com/project/0123456789abcdef01234567";
        let mut settings = AppSettings::default();
        assert!(settings.overleaf_storage.is_empty());
        assert_eq!(
            settings.overleaf_storage_preference(project).unwrap(),
            OverleafStoragePreference::default()
        );
        let preference = OverleafStoragePreference {
            keep_local_copy: false,
            directory: Some("/workspace/one/../overleaf/".into()),
        };
        settings
            .set_overleaf_storage_preference(project, preference)
            .unwrap();
        settings.remember_overleaf_project(project).unwrap();
        let expected = OverleafStoragePreference {
            keep_local_copy: false,
            directory: Some("/workspace/overleaf".into()),
        };
        assert_eq!(
            settings.overleaf_storage_preference(project).unwrap(),
            expected
        );
        let mut storage = MemoryStorage::default();
        settings.save(&mut storage).unwrap();
        assert_eq!(
            AppSettings::load(Some(&storage))
                .unwrap()
                .overleaf_storage_preference(project)
                .unwrap(),
            expected
        );
        settings
            .set_overleaf_storage_preference(
                "https://WWW.OVERLEAF.COM/project/0123456789ABCDEF01234567/",
                OverleafStoragePreference::default(),
            )
            .unwrap();
        assert!(settings.overleaf_storage.is_empty());
        assert_eq!(settings.overleaf_projects, [project]);
        let mut value = serde_json::to_value(settings).unwrap();
        value.as_object_mut().unwrap().remove("overleaf_storage");
        assert!(
            crate::settings_json::parse(&value.to_string())
                .unwrap()
                .overleaf_storage
                .is_empty()
        );
    }

    #[test]
    fn overleaf_storage_merges_different_projects_and_history_independently() {
        let first = "https://www.overleaf.com/project/000000000000000000000001";
        let second = "https://www.overleaf.com/project/000000000000000000000002";
        let preference = OverleafStoragePreference {
            keep_local_copy: false,
            directory: None,
        };
        let base = AppSettings::default();
        let mut current = base.clone();
        current
            .set_overleaf_storage_preference(first, preference.clone())
            .unwrap();
        current.remember_overleaf_project(first).unwrap();
        let mut edited = base.clone();
        edited
            .set_overleaf_storage_preference(second, preference.clone())
            .unwrap();
        current.apply_edits(&base, edited);
        assert_eq!(current.overleaf_storage.len(), 2);
        assert_eq!(current.overleaf_projects, [first]);
        let base = current.clone();
        let mut reset_first = base.clone();
        reset_first
            .set_overleaf_storage_preference(first, OverleafStoragePreference::default())
            .unwrap();
        let changed = OverleafStoragePreference {
            keep_local_copy: true,
            directory: Some("/workspace/other".into()),
        };
        current
            .set_overleaf_storage_preference(second, changed.clone())
            .unwrap();
        current.apply_edits(&base, reset_first);
        assert_eq!(
            current.overleaf_storage_preference(first).unwrap(),
            OverleafStoragePreference::default()
        );
        assert_eq!(
            current.overleaf_storage_preference(second).unwrap(),
            changed
        );
    }

    #[test]
    fn overleaf_storage_rejects_unsafe_paths_and_urls_atomically() {
        let project = "https://www.overleaf.com/project/0123456789abcdef01234567";
        let mut settings = AppSettings::default();
        for directory in [
            "",
            " ",
            "relative",
            "~/Overleaf",
            "/workspace/\nsecrets",
            "/workspace/\0",
        ] {
            let invalid = OverleafStoragePreference {
                keep_local_copy: true,
                directory: Some(directory.into()),
            };
            assert!(
                settings
                    .set_overleaf_storage_preference(project, invalid)
                    .unwrap_err()
                    .contains("directory")
            );
            assert!(settings.overleaf_storage.is_empty());
        }
        for url in [
            "not a URL",
            "https://www.overleaf.com/project/0123456789abcdef01234567?token=secret",
            "https://me:secret@www.overleaf.com/project/0123456789abcdef01234567",
        ] {
            assert!(
                settings
                    .set_overleaf_storage_preference(url, OverleafStoragePreference::default())
                    .is_err()
            );
            assert!(settings.overleaf_storage_preference(url).is_err());
        }
    }

    #[test]
    fn overleaf_storage_json_reports_project_and_directory_errors_and_normalizes_paths() {
        let project = "https://www.overleaf.com/project/0123456789abcdef01234567";
        let mut value = serde_json::to_value(AppSettings::default()).unwrap();
        value["overleaf_storage"] =
            serde_json::json!({project: {"directory": "/workspace/a/../overleaf"}});
        let parsed = crate::settings_json::parse(&value.to_string()).unwrap();
        let preference = parsed.overleaf_storage_preference(project).unwrap();
        assert!(preference.keep_local_copy);
        assert_eq!(preference.directory.as_deref(), Some("/workspace/overleaf"));
        for entry in [
            serde_json::json!({project: {"directory": "relative"}}),
            serde_json::json!({project: {"directory": ""}}),
            serde_json::json!({project: {"keep_local_copy": "sometimes"}}),
            serde_json::json!({project: {"mystery": true}}),
            serde_json::json!({format!("{project}/"): {}}),
            serde_json::json!({format!("{project}?token=secret"): {}}),
        ] {
            value["overleaf_storage"] = entry;
            let error = crate::settings_json::parse(&value.to_string()).unwrap_err();
            assert!(error.contains("overleaf_storage"), "{error}");
            let mut storage = MemoryStorage::default();
            storage.set_string(STORAGE_KEY, value.to_string());
            assert!(AppSettings::load(Some(&storage)).is_err());
        }
    }

    #[test]
    fn overleaf_storage_preferences_are_bounded_without_dropping_existing_choices() {
        let mut settings = AppSettings::default();
        let preference = OverleafStoragePreference {
            keep_local_copy: false,
            directory: None,
        };
        for index in 0..MAX_OVERLEAF_STORAGE_PREFERENCES {
            settings
                .set_overleaf_storage_preference(
                    &format!("https://www.overleaf.com/project/{index:024x}"),
                    preference.clone(),
                )
                .unwrap();
        }
        let extra = "https://www.overleaf.com/project/ffffffffffffffffffffffff";
        assert!(
            settings
                .set_overleaf_storage_preference(extra, preference.clone())
                .unwrap_err()
                .contains("at most 32")
        );
        assert_eq!(
            settings.overleaf_storage.len(),
            MAX_OVERLEAF_STORAGE_PREFERENCES
        );
        // Existing projects remain editable when the map is full.
        settings
            .set_overleaf_storage_preference(
                "https://www.overleaf.com/project/000000000000000000000000",
                OverleafStoragePreference {
                    directory: Some("/workspace/overleaf".into()),
                    ..preference.clone()
                },
            )
            .unwrap();
        let mut value = serde_json::to_value(settings).unwrap();
        value["overleaf_storage"][extra] = serde_json::to_value(preference).unwrap();
        let error = crate::settings_json::parse(&value.to_string()).unwrap_err();
        assert!(
            error.contains("overleaf_storage") && error.contains("at most 32"),
            "{error}"
        );
    }

    #[test]
    fn overleaf_history_is_canonical_bounded_unique_and_independently_merged() {
        let mut settings = AppSettings::default();
        assert!(settings.overleaf_projects.is_empty());
        for index in 0..12 {
            settings
                .remember_overleaf_project(&format!(
                    "https://www.overleaf.com/project/{index:024x}/"
                ))
                .unwrap();
        }
        assert_eq!(settings.overleaf_projects.len(), 8);
        assert!(settings.overleaf_projects[0].ends_with("00000000000000000000000b"));
        settings
            .remember_overleaf_project("https://WWW.OVERLEAF.COM/project/00000000000000000000000A/")
            .unwrap();
        assert_eq!(settings.overleaf_projects.len(), 8);
        assert_eq!(
            settings.overleaf_projects[0],
            "https://www.overleaf.com/project/00000000000000000000000a"
        );
        let mut storage = MemoryStorage::default();
        settings.save(&mut storage).unwrap();
        assert_eq!(
            AppSettings::load(Some(&storage)).unwrap().overleaf_projects,
            settings.overleaf_projects
        );
        let base = AppSettings::default();
        let mut current = base.clone();
        current.auto_save = false;
        current.apply_edits(&base, settings.clone());
        assert!(!current.auto_save);
        assert_eq!(current.overleaf_projects, settings.overleaf_projects);
        let mut unrelated = base.clone();
        unrelated.line_wrap = false;
        current.apply_edits(&base, unrelated);
        assert_eq!(current.overleaf_projects, settings.overleaf_projects);
    }

    #[test]
    fn overleaf_history_json_rejects_invalid_and_credential_bearing_urls_with_field_errors() {
        let mut value = serde_json::to_value(AppSettings::default()).unwrap();
        value.as_object_mut().unwrap().remove("overleaf_projects");
        assert!(
            crate::settings_json::parse(&value.to_string())
                .unwrap()
                .overleaf_projects
                .is_empty()
        );
        for invalid in [
            "https://www.overleaf.com/project/no",
            "http://www.overleaf.com/project/0123456789abcdef01234567",
            "https://user:secret@www.overleaf.com/project/0123456789abcdef01234567",
            "https://www.overleaf.com/project/0123456789abcdef01234567?token=secret",
        ] {
            value["overleaf_projects"] = serde_json::json!([invalid]);
            let error = crate::settings_json::parse(&value.to_string()).unwrap_err();
            assert!(
                error.contains("overleaf_projects") && error.contains("Overleaf project 1"),
                "{error}"
            );
            let mut storage = MemoryStorage::default();
            storage.set_string(STORAGE_KEY, value.to_string());
            assert!(AppSettings::load(Some(&storage)).is_err());
        }
        let mut projects: Vec<String> = (0..10)
            .map(|index| format!("https://overleaf.example/project/{index:024x}"))
            .collect();
        projects.insert(1, projects[0].clone());
        value["overleaf_projects"] = serde_json::json!(projects);
        let parsed = crate::settings_json::parse(&value.to_string()).unwrap();
        assert_eq!(parsed.overleaf_projects.len(), 8);
        projects.push("not a URL".into());
        value["overleaf_projects"] = serde_json::json!(projects);
        assert!(
            crate::settings_json::parse(&value.to_string()).is_err(),
            "even a truncated invalid history entry must be explained"
        );
    }
}

#[cfg(test)]
mod autofix_preference_tests {
    use super::*;
    use crate::tex::autofix::Rule;
    #[test]
    fn independent_autofix_rule_edits_merge_across_stale_settings_windows() {
        let base = AppSettings::default();
        let mut first = base.clone();
        let mut second = base.clone();
        Rule::ReferenceTies.set_enabled(&mut first.autofix, false);
        Rule::StraightQuotes.set_enabled(&mut second.autofix, true);
        let mut current = base.clone();
        current.line_wrap = !base.line_wrap;
        current.apply_edits(&base, first);
        current.apply_edits(&base, second);
        assert!(!Rule::ReferenceTies.enabled(&current.autofix));
        assert!(Rule::StraightQuotes.enabled(&current.autofix));
        assert_ne!(current.line_wrap, base.line_wrap);
        let encoded = serde_json::to_string(&current).unwrap();
        assert_eq!(
            serde_json::from_str::<AppSettings>(&encoded).unwrap(),
            current
        );
    }
}
