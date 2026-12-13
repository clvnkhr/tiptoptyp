use eframe::egui::{self, Pos2, Rect, Vec2};
use std::{
    any::{Any, TypeId},
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    screenshot::CaptureController,
    shortcuts::{
        ShortcutAction, ShortcutBindings, ShortcutChord, ShortcutOverrides, ShortcutPlatform,
    },
    theme,
};

/// Parent-routed edit commands precede native input already waiting in the child.
/// Appending Select All after its first text chunk would select that chunk and
/// let the next chunk replace it. Drain once before the owning field paints.
pub(crate) fn deliver_queued_edit_events(context: &egui::Context, queued: &mut Vec<egui::Event>) {
    deliver_queued_edit_events_to(context, context.viewport_id(), queued);
}

pub(crate) fn deliver_queued_edit_events_to(
    context: &egui::Context,
    viewport: egui::ViewportId,
    queued: &mut Vec<egui::Event>,
) {
    if !queued.is_empty() {
        context.input_mut_for(viewport, |input| {
            input.events.splice(0..0, queued.drain(..));
        });
    }
}

/// Editing events belong to the field paint, not a later parent pass.
/// TextEdit reads events without removing them; retire only the delivered
/// commands, retaining unrelated input for the parent window's router.
#[must_use]
pub(crate) struct OwnedEditEvents {
    context: egui::Context,
    viewport: egui::ViewportId,
    owned: Vec<egui::Event>,
    deferred: Vec<egui::Event>,
}

impl OwnedEditEvents {
    pub(crate) fn new(
        context: &egui::Context,
        owned: Vec<egui::Event>,
        deferred: Vec<egui::Event>,
    ) -> Self {
        Self {
            context: context.clone(),
            viewport: context.viewport_id(),
            owned,
            deferred,
        }
    }
}

impl Drop for OwnedEditEvents {
    fn drop(&mut self) {
        if self.owned.is_empty() && self.deferred.is_empty() {
            return;
        }
        self.context.input_mut_for(self.viewport, |input| {
            for event in &self.owned {
                if let Some(index) = input.events.iter().position(|candidate| candidate == event) {
                    input.events.remove(index);
                }
            }
            input.events.append(&mut self.deferred);
        });
    }
}

pub(crate) fn begin_queued_edit_events(
    context: &egui::Context,
    queued: &mut Vec<egui::Event>,
) -> OwnedEditEvents {
    let owned = queued.clone();
    deliver_queued_edit_events(context, queued);
    OwnedEditEvents::new(context, owned, Vec::new())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChildViewRole {
    Persistent,
    Modal,
    DismissOnBlur,
    Tooltip,
}

impl ChildViewRole {
    fn focus_policy(self) -> FocusPolicy {
        match self {
            Self::Persistent => FocusPolicy::Preserve,
            Self::Modal => FocusPolicy::SuspendOnBlur,
            Self::DismissOnBlur => FocusPolicy::DismissOnBlur,
            Self::Tooltip => FocusPolicy::InteractiveHandoff,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FocusPolicy {
    Preserve,
    SuspendOnBlur,
    DismissOnBlur,
    InteractiveHandoff,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ChildViewBounds {
    Persistent { inner: Vec2, minimum: Vec2 },
    Fixed { position: Pos2, size: Vec2 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ChildViewSpec {
    id_salt: &'static str,
    title: &'static str,
    role: ChildViewRole,
    bounds: ChildViewBounds,
    capture_target: &'static str,
    active: bool,
    mouse_passthrough: bool,
    visible: Option<bool>,
    dormant_host: bool,
    maximizable: bool,
    sync_native_theme: bool,
}

impl ChildViewSpec {
    pub(crate) fn persistent(
        id_salt: &'static str,
        title: &'static str,
        inner: impl Into<Vec2>,
        minimum: impl Into<Vec2>,
        capture_target: &'static str,
    ) -> Self {
        Self {
            id_salt,
            title,
            role: ChildViewRole::Persistent,
            bounds: ChildViewBounds::Persistent {
                inner: inner.into(),
                minimum: minimum.into(),
            },
            capture_target,
            active: true,
            mouse_passthrough: false,
            visible: None,
            dormant_host: false,
            maximizable: true,
            sync_native_theme: true,
        }
    }

    pub(crate) fn modal(
        id_salt: &'static str,
        title: &'static str,
        owner: Rect,
        capture_target: &'static str,
    ) -> Self {
        Self {
            id_salt,
            title,
            role: ChildViewRole::Modal,
            bounds: ChildViewBounds::Fixed {
                position: owner.min,
                size: owner.size(),
            },
            capture_target,
            active: true,
            mouse_passthrough: false,
            visible: None,
            dormant_host: false,
            maximizable: true,
            sync_native_theme: true,
        }
    }

    pub(crate) fn dismiss_on_blur(
        id_salt: &'static str,
        title: &'static str,
        position: Pos2,
        size: Vec2,
        capture_target: &'static str,
    ) -> Self {
        Self {
            id_salt,
            title,
            role: ChildViewRole::DismissOnBlur,
            bounds: ChildViewBounds::Fixed { position, size },
            capture_target,
            active: true,
            mouse_passthrough: false,
            visible: None,
            dormant_host: false,
            maximizable: true,
            sync_native_theme: true,
        }
    }

    pub(crate) fn tooltip(
        id_salt: &'static str,
        title: &'static str,
        position: Pos2,
        size: Vec2,
        active: bool,
        capture_target: &'static str,
    ) -> Self {
        Self {
            id_salt,
            title,
            role: ChildViewRole::Tooltip,
            bounds: ChildViewBounds::Fixed { position, size },
            capture_target,
            active,
            mouse_passthrough: false,
            visible: None,
            dormant_host: false,
            maximizable: true,
            sync_native_theme: true,
        }
    }

    /// A fixed, modeless tool surface above native document content.
    pub(crate) fn modeless_popup(
        id_salt: &'static str,
        title: &'static str,
        bounds: Rect,
        active: bool,
        capture_target: &'static str,
    ) -> Self {
        Self {
            role: ChildViewRole::Persistent,
            ..Self::tooltip(
                id_salt,
                title,
                bounds.min,
                bounds.size(),
                active,
                capture_target,
            )
        }
    }

    pub(crate) fn with_visible(mut self, visible: bool) -> Self {
        self.visible = Some(visible);
        self
    }

    pub(crate) fn with_dormant_hosting(mut self, dormant_host: bool) -> Self {
        self.dormant_host = dormant_host;
        self
    }

    pub(crate) fn without_maximizing(mut self) -> Self {
        self.maximizable = false;
        self
    }

    pub(crate) fn without_native_theme_sync(mut self) -> Self {
        self.sync_native_theme = false;
        self
    }

    fn suspend_when_inactive(mut self, active: Option<bool>, automated_capture: bool) -> Self {
        if self.role == ChildViewRole::Persistent
            && matches!(self.bounds, ChildViewBounds::Fixed { .. })
        {
            self.visible =
                Some(self.visible != Some(false) && (automated_capture || active != Some(false)));
        }
        self
    }

    fn viewport(self) -> egui::ViewportBuilder {
        let viewport = match self.bounds {
            ChildViewBounds::Persistent { inner, minimum } => crate::window_policy::document()
                .with_title(self.title)
                .with_inner_size(inner)
                .with_min_inner_size(minimum),
            ChildViewBounds::Fixed { position, size } => {
                let builder = theme::popup_viewport_builder(self.title)
                    .with_position(position)
                    .with_inner_size(size)
                    .with_active(self.active)
                    .with_mouse_passthrough(self.mouse_passthrough);
                // Modeless controls resize with their content. Conflicting old
                // min/max constraints must not fight an expand/collapse update.
                if self.role == ChildViewRole::Persistent {
                    builder
                } else {
                    builder.with_min_inner_size(size).with_max_inner_size(size)
                }
            }
        };
        let mut viewport = decorate_child_viewport(viewport);
        if !self.maximizable {
            viewport = viewport
                .with_maximize_button(false)
                .with_maximized(false)
                .with_fullscreen(false);
        }
        viewport.visible = self.visible;
        viewport
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ChildViewInput {
    pub(crate) focused: Option<bool>,
    pub(crate) close_requested: bool,
    pub(crate) cancel_pressed: bool,
}

pub(crate) struct ChildViewHost;

#[derive(Clone)]
struct CancelShortcut {
    overrides: ShortcutOverrides,
    chord: Option<ShortcutChord>,
}

fn cancel_shortcut_id(owner: egui::ViewportId) -> egui::Id {
    egui::Id::new(("child-view-cancel-shortcut", owner))
}

pub(crate) use crate::window_host::Lifecycle as ChildViewLifecycle;
use crate::window_host::Token as LifecycleToken;

fn begin_lifecycle(
    context: &egui::Context,
    id: egui::ViewportId,
    spec: ChildViewSpec,
) -> Option<LifecycleToken> {
    crate::window_host::set_management_owner(
        context,
        id,
        matches!(spec.bounds, ChildViewBounds::Fixed { .. }).then_some(context.viewport_id()),
    );
    crate::window_host::show(
        context,
        id,
        context.viewport_id(),
        spec.visible != Some(false),
        spec.dormant_host,
    )
}
fn callback_is_live(context: &egui::Context, token: LifecycleToken) -> bool {
    crate::window_host::live(context, token)
}

struct ChildPaint {
    token: LifecycleToken,
    owner: egui::ViewportId,
    spec: ChildViewSpec,
    appearance: egui::Theme,
    captures: CaptureController,
    style: std::sync::Arc<egui::Style>,
}
impl ChildPaint {
    fn paint(
        &self,
        ui: &mut egui::Ui,
        class: egui::ViewportClass,
        mut body: impl FnMut(&mut egui::Ui, ChildViewInput),
    ) {
        if !callback_is_live(ui.ctx(), self.token) {
            return;
        }
        let _span = crate::performance::span(self.spec.capture_target);
        self.captures
            .begin_viewport(ui.ctx(), self.spec.capture_target);
        ui.set_style(self.style.clone());
        if matches!(self.spec.bounds, ChildViewBounds::Persistent { .. }) {
            theme::apply_compact_tool_spacing(ui);
            crate::window_background::prepare_tool(ui);
        }
        if self.spec.sync_native_theme && class != egui::ViewportClass::EmbeddedWindow {
            sync_native_theme(ui.ctx(), self.appearance);
        }
        let cancel_pressed = ChildViewHost::cancel_pressed(ui.ctx(), self.owner);
        let input = ui.ctx().input(|input| ChildViewInput {
            focused: input.viewport().focused,
            close_requested: input.viewport().close_requested(),
            cancel_pressed,
        });
        crate::frame_monitor::with_tool_caret(ui, |ui| body(ui, input));
        // The destination now has a live viewport and native binding. A focus
        // intent sent before this paint would be lost, or race popup closure.
        let focus = ui
            .ctx()
            .data_mut(|data| data.remove_temp::<bool>(focus_on_show_id(self.token.id)))
            .unwrap_or(false);
        if focus {
            let active = crate::native_window::application_active(ui.ctx()).unwrap_or_else(|| {
                ui.ctx().input(|input| {
                    input.raw.viewports.values().any(|viewport| {
                        viewport.focused == Some(true) && viewport.visible() != Some(false)
                    })
                })
            });
            if active {
                crate::window_host::focus(
                    ui.ctx(),
                    self.token.id,
                    crate::window_host::FocusCause::UserAction,
                );
            }
        }
        self.captures
            .end_glow_viewport(ui, self.spec.capture_target);
    }
}

fn focus_on_show_id(id: egui::ViewportId) -> egui::Id {
    egui::Id::new(("child-focus-on-show", id))
}

#[derive(Clone, Default)]
struct PresentationInputs(HashMap<TypeId, Arc<dyn Any + Send + Sync>>);

fn presentation_id(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::new(("child-presentation-input", viewport))
}

fn discard_child_input(context: &egui::Context, viewport: egui::ViewportId) {
    context.data_mut(|data| {
        data.remove::<bool>(focus_on_show_id(viewport));
        data.remove::<PresentationInputs>(presentation_id(viewport));
    });
}

impl ChildViewHost {
    pub(crate) fn publish_cancel_shortcut(context: &egui::Context, overrides: &ShortcutOverrides) {
        let id = cancel_shortcut_id(context.viewport_id());
        context.data_mut(|data| {
            if data
                .get_temp_mut_or_default::<Option<CancelShortcut>>(id)
                .as_ref()
                .is_some_and(|current| current.overrides == *overrides)
            {
                return;
            }
            data.insert_temp(
                id,
                Some(CancelShortcut {
                    overrides: overrides.clone(),
                    chord: ShortcutBindings::current(overrides)
                        .binding(ShortcutAction::CancelDialog),
                }),
            );
        });
    }

    pub(crate) fn cancel_pressed(context: &egui::Context, owner: egui::ViewportId) -> bool {
        let chord = context.data_mut(|data| {
            data.get_temp_mut_or_default::<Option<CancelShortcut>>(cancel_shortcut_id(owner))
                .as_ref()
                .map_or(Some(ShortcutChord::key_only(egui::Key::Escape)), |cancel| {
                    cancel.chord
                })
        });
        chord.is_some_and(|chord| {
            context.input(|input| {
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key { key, modifiers, pressed: true, repeat: false, .. }
                            if chord.matches_exact(*key, *modifiers, ShortcutPlatform::current())
                    )
                })
            })
        })
    }

    /// Hand a completed user command to its child once that exact child paints.
    /// This does not activate the owner or poll while a child is being created.
    pub(crate) fn request_focus_on_show(context: &egui::Context, salt: &'static str) {
        let id = scoped_child_viewport_id(context, salt);
        context.data_mut(|data| data.insert_temp(focus_on_show_id(id), true));
        context.request_repaint_of(id);
        context.request_repaint();
    }

    /// Notify a child only when a field of its parent-owned presentation changes.
    pub(crate) fn update_input<T: PartialEq + Send + Sync + 'static>(
        context: &egui::Context,
        salt: &'static str,
        input: T,
    ) -> bool {
        let child = scoped_child_viewport_id(context, salt);
        let changed = context.data_mut(|data| {
            let previous = &mut data
                .get_temp_mut_or_default::<PresentationInputs>(presentation_id(child))
                .0;
            let kind = TypeId::of::<T>();
            if previous
                .get(&kind)
                .and_then(|value| value.downcast_ref::<T>())
                == Some(&input)
            {
                return false;
            }
            previous.insert(kind, Arc::new(input));
            true
        });
        if changed {
            context.request_repaint_of(child);
        }
        changed
    }

    /// Independent child painting avoids an editor paint and a nested GL
    /// buffer swap for every child event. The caller owns input invalidation
    /// and returns application actions separately from viewport-local state.
    pub(crate) fn show_deferred(
        context: &egui::Context,
        captures: &CaptureController,
        spec: ChildViewSpec,
        appearance: egui::Theme,
        style: &std::sync::Arc<egui::Style>,
        body: impl Fn(&mut egui::Ui, ChildViewInput) + Send + Sync + 'static,
    ) {
        // An automated framebuffer request must be able to paint its target even
        // while another app is foreground. Ordinary interaction still hides it.
        let automated_capture =
            captures.closes_after_captures() && captures.has_pending_for(spec.capture_target);
        let spec = spec.suspend_when_inactive(
            crate::native_window::application_active(context),
            automated_capture,
        );
        let id = scoped_child_viewport_id(context, spec.id_salt);
        let Some(token) = begin_lifecycle(context, id, spec) else {
            return;
        };
        Self::update_input(
            context,
            spec.id_salt,
            (token, spec, appearance, style.clone()),
        );
        if captures.has_pending_for(spec.capture_target) {
            context.request_repaint_of(id);
        }
        let paint = ChildPaint {
            token,
            owner: context.viewport_id(),
            spec,
            appearance,
            captures: captures.clone(),
            style: style.clone(),
        };
        crate::viewport_fonts::show_deferred(context, id, spec.viewport(), move |ui, class| {
            paint.paint(ui, class, |ui, input| body(ui, input));
        });
    }

    /// Applies the host-owned viewport, style, native theme and capture
    /// lifecycle, leaving the body responsible only for view-specific UI and
    /// actions.
    pub(crate) fn show_embedded_or_test(
        context: &egui::Context,
        captures: &CaptureController,
        spec: ChildViewSpec,
        appearance: egui::Theme,
        style: &std::sync::Arc<egui::Style>,
        mut body: impl FnMut(&mut egui::Ui, ChildViewInput),
    ) {
        // An automated framebuffer request must be able to paint its target even
        // while another app is foreground. Ordinary interaction still hides it.
        let automated_capture =
            captures.closes_after_captures() && captures.has_pending_for(spec.capture_target);
        let spec = spec.suspend_when_inactive(
            crate::native_window::application_active(context),
            automated_capture,
        );
        debug_assert!(matches!(
            (spec.role, spec.role.focus_policy()),
            (ChildViewRole::Persistent, FocusPolicy::Preserve)
                | (ChildViewRole::Modal, FocusPolicy::SuspendOnBlur)
                | (ChildViewRole::DismissOnBlur, FocusPolicy::DismissOnBlur)
                | (ChildViewRole::Tooltip, FocusPolicy::InteractiveHandoff)
        ));
        let id = scoped_child_viewport_id(context, spec.id_salt);
        let Some(token) = begin_lifecycle(context, id, spec) else {
            return;
        };
        let viewport = spec.viewport();
        let paint = ChildPaint {
            token,
            owner: context.viewport_id(),
            spec,
            appearance,
            captures: captures.clone(),
            style: style.clone(),
        };
        crate::viewport_fonts::show_embedded_or_test(context, id, viewport, |ui, class| {
            paint.paint(ui, class, &mut body);
        });
    }

    pub(crate) fn hide(context: &egui::Context, salt: &'static str) {
        let id = scoped_child_viewport_id(context, salt);
        context.data_mut(|data| data.remove::<bool>(focus_on_show_id(id)));
        if crate::window_host::transition(context, id, ChildViewLifecycle::TemporarilyHidden) {
            context.send_viewport_cmd_to(id, egui::ViewportCommand::Visible(false));
        }
    }

    pub(crate) fn close(context: &egui::Context, salt: &'static str) {
        Self::close_viewport(context, scoped_child_viewport_id(context, salt));
    }

    pub(crate) fn close_viewport(context: &egui::Context, id: egui::ViewportId) {
        discard_child_input(context, id);
        if crate::window_host::transition(context, id, ChildViewLifecycle::DurablyClosed) {
            context.send_viewport_cmd_to(id, egui::ViewportCommand::Close);
            crate::font_preview::dispose_viewport(context, id);
        }
    }

    pub(crate) fn dormant_owner(context: &egui::Context) {
        let owner = context.viewport_id();
        context.data_mut(|data| data.remove::<Option<CancelShortcut>>(cancel_shortcut_id(owner)));
        let closed = crate::window_host::retire_owner(context, owner);
        for id in closed {
            discard_child_input(context, id);
            context.send_viewport_cmd_to(id, egui::ViewportCommand::Close);
            crate::font_preview::dispose_viewport(context, id);
        }
    }

    pub(crate) fn resume_owner(context: &egui::Context) {
        let owner = context.viewport_id();
        crate::window_host::resume_owner(context, owner);
    }
}

pub(crate) fn sync_native_theme(context: &egui::Context, appearance: egui::Theme) {
    let id = viewport_scoped_id(context, "native-child-theme");
    let changed = context.data_mut(|data| {
        let previous = data.get_temp::<egui::Theme>(id);
        data.insert_temp(id, appearance);
        previous != Some(appearance)
    });
    // Commands request another repaint even when the OS value is unchanged.
    // The frame counter restarts when egui recreates a closed viewport; its
    // context data can outlive that window, so a reopened child must sync again.
    if changed || context.cumulative_frame_nr() == 0 {
        context.send_viewport_cmd(egui::ViewportCommand::SetTheme(theme::native_theme(
            appearance,
        )));
    }
}

pub(crate) fn viewport_scoped_id(context: &egui::Context, salt: &'static str) -> egui::Id {
    egui::Id::new((context.viewport_id(), salt))
}

pub(crate) fn scoped_child_viewport_id(
    context: &egui::Context,
    salt: &'static str,
) -> egui::ViewportId {
    child_viewport_id(context.viewport_id(), salt)
}

pub(crate) fn child_viewport_id(owner: egui::ViewportId, salt: &'static str) -> egui::ViewportId {
    egui::ViewportId::from_hash_of((owner, salt))
}

fn decorate_child_viewport(viewport: egui::ViewportBuilder) -> egui::ViewportBuilder {
    #[cfg(not(target_os = "macos"))]
    {
        viewport.with_decorations(false)
    }
    #[cfg(target_os = "macos")]
    {
        viewport
    }
}

pub(crate) const POPUP_BLUR_GRACE: Duration = Duration::from_millis(120);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum PopupFocus {
    #[default]
    AwaitingFocus,
    Focused,
    BlurGrace(Instant),
}

impl PopupFocus {
    pub(crate) fn observe(&mut self, focused: Option<bool>, now: Instant) -> bool {
        match (focused, *self) {
            (Some(true), _) => {
                *self = Self::Focused;
                false
            }
            (Some(false), Self::Focused) => {
                *self = Self::BlurGrace(now);
                false
            }
            (Some(false), Self::BlurGrace(since)) => {
                now.saturating_duration_since(since) >= POPUP_BLUR_GRACE
            }
            _ => false,
        }
    }

    pub(crate) fn blur_started(self) -> Option<Instant> {
        match self {
            Self::BlurGrace(since) => Some(since),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ModalFocus {
    #[default]
    AwaitingFocus,
    Focused,
    Suspended,
}

impl ModalFocus {
    pub(crate) fn observe(&mut self, focused: Option<bool>) {
        *self = match (*self, focused) {
            (Self::AwaitingFocus, Some(true)) => Self::Focused,
            (Self::Focused, Some(false)) => Self::Suspended,
            (state, _) => state,
        };
    }
    pub(crate) fn suspended(self) -> bool {
        self == Self::Suspended
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn modal_focus_requires_initial_admission_and_explicit_resume_after_suspension() {
        use super::ModalFocus;
        let mut focus = ModalFocus::default();
        focus.observe(Some(false));
        assert!(!focus.suspended());
        focus.observe(Some(true));
        focus.observe(None);
        assert_eq!(focus, ModalFocus::Focused);
        focus.observe(Some(false));
        assert!(focus.suspended());
        focus.observe(Some(true));
        assert!(
            focus.suspended(),
            "only the owner may resume a suspended modal"
        );
        focus = ModalFocus::default();
        focus.observe(Some(true));
        assert_eq!(focus, ModalFocus::Focused);
    }

    #[test]
    fn modeless_popups_hide_when_application_deactivates_without_closing() {
        let spec = super::ChildViewSpec::modeless_popup(
            "controls",
            "Controls",
            eframe::egui::Rect::from_min_size(
                eframe::egui::Pos2::ZERO,
                eframe::egui::vec2(360.0, 100.0),
            ),
            false,
            "controls",
        );
        assert_eq!(
            spec.suspend_when_inactive(Some(false), false)
                .viewport()
                .visible,
            Some(false)
        );
        assert_eq!(
            spec.suspend_when_inactive(Some(true), false)
                .viewport()
                .visible,
            Some(true)
        );
        assert_eq!(
            spec.suspend_when_inactive(None, false).viewport().visible,
            Some(true)
        );
        assert_eq!(
            spec.suspend_when_inactive(Some(false), true)
                .viewport()
                .visible,
            Some(true),
            "an automated capture can render while the app is inactive"
        );
        assert_eq!(
            spec.with_visible(false)
                .suspend_when_inactive(Some(false), true)
                .viewport()
                .visible,
            Some(false),
            "capture never revives an explicitly hidden target"
        );
        let document = super::ChildViewSpec::persistent(
            "settings",
            "Settings",
            [600.0, 400.0],
            [300.0, 200.0],
            "settings",
        );
        assert_eq!(
            document
                .suspend_when_inactive(Some(false), false)
                .viewport()
                .visible,
            None
        );
    }

    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[test]
    fn settings_allows_native_maximize_without_forcing_window_state() {
        let viewport = ChildViewSpec::persistent(
            "settings",
            "Settings",
            [600.0, 400.0],
            [300.0, 200.0],
            "settings",
        )
        .viewport();
        assert_eq!(viewport.maximize_button, Some(true));
        assert_eq!(viewport.maximized, None);
        assert_eq!(viewport.fullscreen, None);
    }

    #[test]
    fn modeless_tool_surfaces_use_popup_alpha_without_blur_dismissal() {
        let spec = ChildViewSpec::modeless_popup(
            "find",
            "Find",
            Rect::from_min_size(Pos2::ZERO, Vec2::new(620.0, 90.0)),
            false,
            "find-replace",
        );
        assert_eq!(spec.role.focus_policy(), FocusPolicy::Preserve);
        let viewport = spec.viewport();
        assert_eq!(viewport.transparent, Some(true));
        assert_eq!(viewport.decorations, Some(false));
        assert_eq!(viewport.active, Some(false));
        assert_eq!(viewport.min_inner_size, None);
        assert_eq!(viewport.max_inner_size, None);
        assert_eq!(viewport.resizable, Some(false));
    }

    #[test]
    fn deferred_tooltip_does_not_paint_during_parent_frames() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        let context = egui::Context::default();
        context.set_embed_viewports(false);
        let paints = Arc::new(AtomicUsize::new(0));
        let captures = CaptureController::disabled_for_tests();
        let child = scoped_child_viewport_id(&context, "test-tooltip");
        let register = || {
            context.run_ui(egui::RawInput::default(), |ui| {
                let paints = paints.clone();
                ChildViewHost::show_deferred(
                    ui.ctx(),
                    &captures,
                    ChildViewSpec::tooltip(
                        "test-tooltip",
                        "Tooltip",
                        Pos2::ZERO,
                        Vec2::new(200.0, 100.0),
                        false,
                        "diagnostic",
                    ),
                    egui::Theme::Dark,
                    &ui.ctx().style_of(egui::Theme::Dark),
                    move |ui, _| {
                        paints.fetch_add(1, Ordering::Relaxed);
                        ui.label("Independent popup");
                    },
                );
            })
        };
        let mut output = register();
        assert_eq!(paints.load(Ordering::Relaxed), 0);
        let viewport = &output.viewport_output[&child];
        assert!(viewport.class == egui::ViewportClass::Deferred);
        let callback = viewport.viewport_ui_cb.clone().unwrap();
        output.textures_delta.clear();
        let mut input = egui::RawInput {
            viewport_id: child,
            ..Default::default()
        };
        input.viewports.insert(
            child,
            egui::ViewportInfo {
                parent: Some(egui::ViewportId::ROOT),
                ..Default::default()
            },
        );
        context
            .run_ui(input, |ui| callback(ui))
            .drop_without_applying_deltas();
        assert!(paints.load(Ordering::Relaxed) > 0);
        let count = paints.load(Ordering::Relaxed);
        for _ in 0..10 {
            register().drop_without_applying_deltas();
        }
        assert_eq!(
            paints.load(Ordering::Relaxed),
            count,
            "editor frames must not render the child"
        );
    }

    #[test]
    fn requested_child_focus_waits_for_its_live_paint_and_is_consumed_once() {
        let context = egui::Context::default();
        context.set_embed_viewports(false);
        let captures = CaptureController::disabled_for_tests();
        let target = scoped_child_viewport_id(&context, "destination");
        let other = scoped_child_viewport_id(&context, "unrelated");
        let register = || {
            context.run_ui(egui::RawInput::default(), |ui| {
                for salt in ["destination", "unrelated"] {
                    ChildViewHost::show_deferred(
                        ui.ctx(),
                        &captures,
                        ChildViewSpec::persistent(
                            salt,
                            "Tool",
                            [500.0, 400.0],
                            [300.0, 200.0],
                            "settings",
                        ),
                        egui::Theme::Dark,
                        &ui.ctx().style_of(egui::Theme::Dark),
                        |ui, _| {
                            ui.label("Tool body");
                        },
                    );
                }
            })
        };
        let request = context.run_ui(egui::RawInput::default(), |ui| {
            ChildViewHost::request_focus_on_show(ui.ctx(), "destination")
        });
        assert!(
            !request
                .viewport_output
                .values()
                .any(|output| output.commands.contains(&egui::ViewportCommand::Focus))
        );
        request.drop_without_applying_deltas();
        let output = register();
        let target_callback = output.viewport_output[&target]
            .viewport_ui_cb
            .clone()
            .unwrap();
        let other_callback = output.viewport_output[&other]
            .viewport_ui_cb
            .clone()
            .unwrap();
        output.drop_without_applying_deltas();
        let paint = |id, callback: &egui::DeferredViewportUiCallback| {
            let mut input = egui::RawInput {
                viewport_id: id,
                ..Default::default()
            };
            input
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .focused = Some(true);
            input.viewports.insert(
                id,
                egui::ViewportInfo {
                    parent: Some(egui::ViewportId::ROOT),
                    focused: Some(false),
                    ..Default::default()
                },
            );
            context.run_ui(input, |ui| callback(ui))
        };
        let output = paint(other, &*other_callback);
        assert!(
            !output
                .viewport_output
                .values()
                .any(|output| output.commands.contains(&egui::ViewportCommand::Focus)),
            "unrelated child cannot consume the destination's intent"
        );
        output.drop_without_applying_deltas();
        for first in [true, false] {
            let output = paint(target, &*target_callback);
            let focus = output
                .viewport_output
                .iter()
                .flat_map(|(id, output)| {
                    output.commands.iter().filter_map(move |command| {
                        (*command == egui::ViewportCommand::Focus).then_some(*id)
                    })
                })
                .collect::<Vec<_>>();
            assert_eq!(focus, if first { vec![target] } else { Vec::new() });
            output.drop_without_applying_deltas();
        }
        context
            .run_ui(egui::RawInput::default(), |ui| {
                ChildViewHost::request_focus_on_show(ui.ctx(), "destination");
                ChildViewHost::close(ui.ctx(), "destination");
            })
            .drop_without_applying_deltas();
        let output = register();
        let reopened = output.viewport_output[&target]
            .viewport_ui_cb
            .clone()
            .unwrap();
        output.drop_without_applying_deltas();
        let output = paint(target, &*reopened);
        assert!(
            !output
                .viewport_output
                .values()
                .any(|output| output.commands.contains(&egui::ViewportCommand::Focus)),
            "closing clears a queued handoff before reopening"
        );
        output.drop_without_applying_deltas();
        context
            .run_ui(egui::RawInput::default(), |ui| {
                ChildViewHost::request_focus_on_show(ui.ctx(), "destination")
            })
            .drop_without_applying_deltas();
        let mut background = egui::RawInput {
            viewport_id: target,
            ..Default::default()
        };
        background
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .focused = Some(false);
        background.viewports.insert(
            target,
            egui::ViewportInfo {
                parent: Some(egui::ViewportId::ROOT),
                focused: Some(false),
                ..Default::default()
            },
        );
        let output = context.run_ui(background, |ui| reopened(ui));
        assert!(
            !output
                .viewport_output
                .values()
                .any(|output| output.commands.contains(&egui::ViewportCommand::Focus)),
            "switching apps cancels the handoff without stealing focus"
        );
        output.drop_without_applying_deltas();
        let output = paint(target, &*reopened);
        assert!(
            !output
                .viewport_output
                .values()
                .any(|output| output.commands.contains(&egui::ViewportCommand::Focus)),
            "cancelled handoff cannot raise the child later"
        );
        output.drop_without_applying_deltas();
    }

    #[test]
    fn persistent_child_settles_and_reapplies_native_theme_after_change_or_reopen() {
        let context = egui::Context::default();
        context.set_embed_viewports(false);
        let captures = CaptureController::disabled_for_tests();
        let outputs = Rc::new(RefCell::new(Vec::new()));
        let child_outputs = outputs.clone();
        egui::Context::set_immediate_viewport_renderer(move |context, mut child| {
            let mut input = egui::RawInput {
                viewport_id: child.ids.this,
                ..Default::default()
            };
            input.viewports.insert(
                child.ids.this,
                egui::ViewportInfo {
                    parent: Some(child.ids.parent),
                    ..Default::default()
                },
            );
            let mut output = context.run_ui(input, |ui| (child.viewport_ui_cb)(ui));
            let viewport = &output.viewport_output[&child.ids.this];
            child_outputs
                .borrow_mut()
                .push((viewport.commands.clone(), viewport.repaint_delay));
            output.textures_delta.clear();
        });
        let render = |appearance: Option<egui::Theme>| {
            let mut output = context.run_ui(egui::RawInput::default(), |ui| {
                ui.label("Editor");
                if let Some(appearance) = appearance {
                    ChildViewHost::show_embedded_or_test(
                        ui.ctx(),
                        &captures,
                        ChildViewSpec::persistent(
                            "settings",
                            "Settings",
                            [500.0, 560.0],
                            [360.0, 300.0],
                            "settings",
                        ),
                        appearance,
                        &ui.ctx().style_of(appearance),
                        |ui, _| {
                            ui.label("Idle Settings");
                        },
                    );
                }
            });
            // Commands from immediate children are delivered with the parent output.
            let child_id = scoped_child_viewport_id(&context, "settings");
            if let Some(child) = output.viewport_output.get(&child_id)
                && let Some((commands, _)) = outputs.borrow_mut().last_mut()
            {
                commands.extend(child.commands.clone());
            }
            output.textures_delta.clear();
        };
        for _ in 0..6 {
            render(Some(egui::Theme::Dark));
        }
        let (commands, delay) = outputs.borrow().last().unwrap().clone();
        assert!(
            !commands
                .iter()
                .any(|command| matches!(command, egui::ViewportCommand::SetTheme(_))),
            "idle frame sent {commands:?}"
        );
        assert_eq!(delay, Duration::MAX, "idle child scheduled another repaint");
        outputs.borrow_mut().clear();
        render(Some(egui::Theme::Light));
        assert!(
            outputs
                .borrow()
                .iter()
                .any(|(commands, _)| commands.iter().any(|command| matches!(
                    command,
                    egui::ViewportCommand::SetTheme(egui::SystemTheme::Light)
                )))
        );
        for _ in 0..3 {
            render(None);
        }
        outputs.borrow_mut().clear();
        render(Some(egui::Theme::Light));
        assert!(
            outputs
                .borrow()
                .iter()
                .any(|(commands, _)| commands.iter().any(|command| matches!(
                    command,
                    egui::ViewportCommand::SetTheme(egui::SystemTheme::Light)
                ))),
            "recreated child needs its native appearance restored"
        );
    }

    #[test]
    fn modal_spec_tracks_its_owner_viewport_exactly() {
        let owner = Rect::from_min_size(Pos2::new(20.0, 40.0), Vec2::new(900.0, 600.0));
        let spec = ChildViewSpec::modal("modal", "Modal", owner, "modal");
        let ChildViewBounds::Fixed { position, size } = spec.bounds else {
            panic!("modal must have fixed owner-relative bounds");
        };
        assert_eq!(position, owner.min);
        assert_eq!(size, owner.size());
        assert_eq!(spec.role.focus_policy(), FocusPolicy::SuspendOnBlur);
    }

    #[test]
    fn persistent_spec_keeps_requested_minimum() {
        let spec = ChildViewSpec::persistent(
            "settings",
            "Settings",
            Vec2::new(800.0, 700.0),
            Vec2::new(480.0, 360.0),
            "settings",
        );
        let ChildViewBounds::Persistent { inner, minimum } = spec.bounds else {
            panic!("settings must remain a persistent child");
        };
        assert_eq!(inner, Vec2::new(800.0, 700.0));
        assert_eq!(minimum, Vec2::new(480.0, 360.0));
        assert_eq!(spec.role.focus_policy(), FocusPolicy::Preserve);
    }

    #[test]
    fn hide_reopen_close_and_late_callbacks_have_distinct_lifecycles() {
        let context = egui::Context::default();
        let id = scoped_child_viewport_id(&context, "lifecycle");
        let spec = ChildViewSpec::tooltip(
            "lifecycle",
            "Lifecycle",
            Pos2::ZERO,
            Vec2::splat(100.0),
            true,
            "lifecycle",
        );
        let first = begin_lifecycle(&context, id, spec).unwrap();
        assert!(callback_is_live(&context, first));

        ChildViewHost::hide(&context, "lifecycle");
        assert!(!callback_is_live(&context, first));
        let reopened = begin_lifecycle(&context, id, spec).unwrap();
        assert!(callback_is_live(&context, reopened));
        assert_eq!(first.generation, reopened.generation);

        ChildViewHost::close(&context, "lifecycle");
        assert!(!callback_is_live(&context, first));
        assert!(!callback_is_live(&context, reopened));
        let recreated = begin_lifecycle(&context, id, spec).unwrap();
        assert!(callback_is_live(&context, recreated));
        assert_ne!(reopened.generation, recreated.generation);
    }

    #[test]
    fn dormant_owner_keeps_only_explicit_native_hosts_alive() {
        let context = egui::Context::default();
        let transient_id = scoped_child_viewport_id(&context, "transient");
        let hosted_id = scoped_child_viewport_id(&context, "hosted");
        let transient = begin_lifecycle(
            &context,
            transient_id,
            ChildViewSpec::dismiss_on_blur(
                "transient",
                "Transient",
                Pos2::ZERO,
                Vec2::splat(20.0),
                "transient",
            ),
        )
        .unwrap();
        let hosted = begin_lifecycle(
            &context,
            hosted_id,
            ChildViewSpec::persistent(
                "hosted",
                "Hosted",
                Vec2::splat(100.0),
                Vec2::splat(50.0),
                "hosted",
            )
            .with_dormant_hosting(true),
        )
        .unwrap();
        ChildViewHost::dormant_owner(&context);
        assert!(!callback_is_live(&context, transient));
        assert!(callback_is_live(&context, hosted));
        assert!(
            begin_lifecycle(
                &context,
                transient_id,
                ChildViewSpec::dismiss_on_blur(
                    "transient",
                    "Transient",
                    Pos2::ZERO,
                    Vec2::splat(20.0),
                    "transient",
                ),
            )
            .is_none()
        );
        ChildViewHost::resume_owner(&context);
        assert!(
            begin_lifecycle(
                &context,
                transient_id,
                ChildViewSpec::dismiss_on_blur(
                    "transient",
                    "Transient",
                    Pos2::ZERO,
                    Vec2::splat(20.0),
                    "transient",
                ),
            )
            .is_some()
        );
    }
}
