use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use eframe::egui::{Rect, TextureHandle, Vec2, emath::GuiRounding as _};

use crate::{
    compiler::ArtifactKey, diagnostics::Diagnostic, image_residency::ResidencyLease,
    pdf::PREVIEW_DPI, settings::PreviewPreference, theme::METRICS,
};

pub const PDF_POINTS_PER_PREVIEW_PIXEL: f32 = 72.0 / PREVIEW_DPI;
pub const PAGE_MARGIN: f32 = METRICS.preview.page_margin;
pub const PAGE_GAP: f32 = METRICS.preview.page_gap;

/// Metadata that distinguishes an uninterrupted zoom from scrolling or a new anchor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ZoomOriginState<K> {
    pub(crate) document: K,
    pub(crate) viewport: Rect,
    pub(crate) pointer: Vec2,
    pub(crate) pixels_per_point: f32,
    pub(crate) zoom: f32,
    pub(crate) offset: Vec2,
}

#[derive(Debug, Clone)]
pub(crate) struct ZoomOrigin<K> {
    previous: Option<ZoomOriginState<K>>,
}

impl<K> Default for ZoomOrigin<K> {
    fn default() -> Self {
        Self { previous: None }
    }
}

impl<K: PartialEq> ZoomOrigin<K> {
    pub(crate) fn continues(&self, input: &ZoomOriginState<K>) -> bool {
        self.previous.as_ref() == Some(input)
    }

    pub(crate) fn basis(&self, input: &ZoomOriginState<K>) -> Vec2 {
        if self.continues(input) {
            // Retain subpixel precision through the burst instead of accumulating
            // the ScrollArea's physical-pixel rounding on every zoom event.
            input.offset
        } else {
            // egui 0.36 ScrollArea rounds its content origin, not its saved offset.
            // Start from the point actually painted before this zoom.
            let painted_origin = (input.viewport.min - input.offset)
                .round_to_pixels(input.pixels_per_point)
                .round_ui();
            input.viewport.min - painted_origin
        }
    }

    pub(crate) fn record(&mut self, state: ZoomOriginState<K>) {
        self.previous = Some(state);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreviewStatus {
    Waiting,
    Compiling,
    Ready(Duration),
    Error,
}

pub(crate) struct ResidentPreviewTexture {
    pub(crate) raster_size: [usize; 2],
    pub(crate) rgba: Arc<[u8]>,
    pub(crate) texture: TextureHandle,
    pub(crate) lease: ResidencyLease,
}

impl ResidentPreviewTexture {
    pub(crate) fn is_usable(&self) -> bool {
        self.lease.is_resident()
            && self
                .raster_size
                .iter()
                .copied()
                .try_fold(4_usize, usize::checked_mul)
                == Some(self.rgba.len())
    }
}

pub(crate) struct PreviewTexture {
    /// Logical layout size. Images may deliberately differ from PDF raster
    /// pixels so one image pixel maps to one UI point at 100%.
    pub(crate) size: [usize; 2],
    pub(crate) resident: Option<ResidentPreviewTexture>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ServiceState {
    Disabled(String),
    Starting(String),
    Ready(String),
    Degraded(String),
    Failed(String),
    Unsupported(String),
}

impl ServiceState {
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Disabled(_) => "Disabled",
            Self::Starting(_) => "Starting",
            Self::Ready(_) => "Ready",
            Self::Degraded(_) => "Degraded",
            Self::Failed(_) => "Failed",
            Self::Unsupported(_) => "Unsupported",
        }
    }

    pub(crate) fn detail(&self) -> &str {
        match self {
            Self::Disabled(detail)
            | Self::Starting(detail)
            | Self::Ready(detail)
            | Self::Degraded(detail)
            | Self::Failed(detail)
            | Self::Unsupported(detail) => detail,
        }
    }

    pub(crate) fn is_ready(&self) -> bool {
        matches!(self, Self::Ready(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreviewBackend {
    Interactive,
    Pdfium,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreviewStatusSnapshot<'a> {
    pub(crate) requested_backend: PreviewPreference,
    pub(crate) effective_backend: PreviewBackend,
    pub(crate) interactive_requested: bool,
    pub(crate) should_attempt_native: bool,
    pub(crate) native_ready: bool,
    pub(crate) canonical_artifact_available: bool,
    pub(crate) interactive_transitioning: bool,
    failure_state: Option<&'a ServiceState>,
}

impl PreviewStatusSnapshot<'_> {
    pub(crate) fn backend_label(&self) -> &'static str {
        match self.effective_backend {
            PreviewBackend::Interactive
                if self.requested_backend == PreviewPreference::InteractivePartial =>
            {
                "Tinymist partial"
            }
            PreviewBackend::Interactive => "Tinymist",
            PreviewBackend::Pdfium => "PDFium",
        }
    }

    pub(crate) fn failure_reason(&self) -> Option<String> {
        self.failure_state
            .map(|state| format!("{}: {}", state.label(), state.detail()))
    }
}

#[derive(Debug)]
pub(crate) enum PreviewTransitionEvent<'a> {
    Failure(&'a crate::tinymist::TinymistEvent, Instant),
    RecoveryTick(Instant),
    Restart {
        preserve_surface: bool,
    },
    PreviewEntryChanged,
    Stop,
    PauseChanged {
        generation: Option<crate::tinymist::Generation>,
        paused: bool,
    },
    RenderRequested,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PreviewEffect {
    StopAttempt(crate::tinymist::Generation),
    StopService,
    RestartService {
        preserve_surface: bool,
    },
    SetRefresh {
        generation: crate::tinymist::Generation,
        refresh: crate::tinymist::PreviewRefresh,
    },
    ScheduleCompile,
    RepaintAfter(Duration),
    DiscardLanguageRequests,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreviewTransition {
    pub(crate) handled: bool,
    pub(crate) effects: Vec<PreviewEffect>,
}

/// Owns compiled artifacts, image textures, diagnostics, and navigation requests.
/// Artifact comparisons use the complete `ArtifactKey`, so a previous dependency
/// build with the same editor revision
/// cannot become current again.
pub(crate) struct PreviewController {
    pub(crate) recovery:
        tiptoptyp_core::recovery::Recovery<crate::tinymist::Generation, std::time::Instant>,
    pub(crate) requested_backend: PreviewPreference,
    pub(crate) tinymist_preview_enabled: bool,
    pub(crate) connection:
        tiptoptyp_core::connection::Connection<crate::tinymist::Generation, url::Url>,
    pub(crate) tinymist_state: ServiceState,
    pub(crate) webview_state: ServiceState,
    pub(crate) status: PreviewStatus,
    compile_started: Option<(crate::tinymist::Generation, String, std::time::Instant)>,
    pub(crate) raw_diagnostics: String,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) editor_diagnostics: Vec<Diagnostic>,
    pub(crate) tinymist_diagnostics: Vec<Diagnostic>,
    pub(crate) diagnostics_generation: u64,
    pub(crate) content: tiptoptyp_core::preview::PreviewContent<PreviewTexture>,
    compiled_tex_labels: Option<Arc<crate::tex::labels::CompiledLabels>>,
    pub(crate) visible_page: usize,
    pub(crate) zoom: f32,
    pub(crate) fit_width: bool,
    pub(crate) requested_zoom: Option<f32>,
    pub(crate) requested_page: Option<usize>,
    pub(crate) dark: bool,
    was_visible: bool,
}

impl PreviewController {
    /// Readiness is admitted by both the attempt and connection owners before
    /// it may reset recovery or change user-visible status.
    pub(crate) fn initialized(&mut self, generation: crate::tinymist::Generation) -> bool {
        if !self.recovery.accepts(generation) || !self.connection.initialized(generation) {
            return false;
        }
        self.tinymist_state = if self.tinymist_preview_enabled {
            ServiceState::Starting("Starting Tinymist preview server".to_owned())
        } else {
            self.recovery.recovered(generation);
            ServiceState::Ready("Tinymist LSP is ready".to_owned())
        };
        true
    }

    pub(crate) fn preview_ready(
        &mut self,
        generation: crate::tinymist::Generation,
        url: &str,
        reusing_webview: bool,
    ) -> Result<bool, &'static str> {
        if !self.tinymist_preview_enabled
            || !self.recovery.accepts(generation)
            || !self.connection.is_ready_for(generation)
        {
            return Ok(false);
        }
        let endpoint = url::Url::parse(url).map_err(|_| "Invalid preview endpoint")?;
        if !self.connection.connect(generation, endpoint) {
            return Ok(false);
        }
        self.recovery.recovered(generation);
        self.tinymist_state = ServiceState::Ready("LSP and preview server are ready".to_owned());
        if matches!(self.status, PreviewStatus::Waiting) {
            self.status = PreviewStatus::Ready(Duration::ZERO);
        }
        self.webview_state = ServiceState::Starting(if reusing_webview {
            "Loading the pinned entry in the existing preview".to_owned()
        } else {
            "Embedding the vector preview".to_owned()
        });
        Ok(true)
    }

    pub(crate) fn visibility_changed(
        &mut self,
        visible: bool,
        requested: bool,
    ) -> PreviewTransition {
        let became_visible = !std::mem::replace(&mut self.was_visible, visible) && visible;
        let mut transition = if self.tinymist_preview_enabled != requested {
            self.transition(PreviewTransitionEvent::Restart {
                preserve_surface: false,
            })
        } else {
            PreviewTransition {
                handled: true,
                effects: Vec::new(),
            }
        };
        if became_visible {
            transition.effects.push(PreviewEffect::ScheduleCompile);
        }
        transition
    }

    pub(crate) fn suspend_document(&mut self, reason: &str) {
        self.tinymist_preview_enabled = false;
        self.was_visible = false;
        self.recovery.reset();
        self.connection.suspend(false);
        self.tinymist_state = ServiceState::Disabled(reason.to_owned());
        self.webview_state = ServiceState::Disabled(reason.to_owned());
    }

    pub(crate) fn transition(&mut self, event: PreviewTransitionEvent<'_>) -> PreviewTransition {
        use tiptoptyp_core::recovery::Failure;
        let effects = match event {
            PreviewTransitionEvent::Failure(event, now) => {
                let Some(outcome) = self.receive_tinymist_failure(event, now) else {
                    return PreviewTransition {
                        handled: false,
                        effects: Vec::new(),
                    };
                };
                match outcome {
                    Failure::Ignored => Vec::new(),
                    Failure::Waiting { deadline, .. } => vec![
                        PreviewEffect::StopAttempt(event.generation()),
                        PreviewEffect::DiscardLanguageRequests,
                        PreviewEffect::RepaintAfter(deadline.saturating_duration_since(now)),
                    ],
                    Failure::Exhausted => vec![
                        PreviewEffect::StopAttempt(event.generation()),
                        PreviewEffect::DiscardLanguageRequests,
                    ],
                    Failure::Permanent => vec![
                        PreviewEffect::StopService,
                        PreviewEffect::DiscardLanguageRequests,
                    ],
                }
            }
            PreviewTransitionEvent::RecoveryTick(now) => {
                if self.recovery.take_retry(now) {
                    vec![PreviewEffect::RestartService {
                        preserve_surface: true,
                    }]
                } else if let Some(deadline) = self.recovery.deadline() {
                    vec![PreviewEffect::RepaintAfter(
                        deadline.saturating_duration_since(now),
                    )]
                } else {
                    Vec::new()
                }
            }
            PreviewTransitionEvent::Restart { preserve_surface } => {
                self.recovery.reset();
                vec![PreviewEffect::RestartService { preserve_surface }]
            }
            PreviewTransitionEvent::PreviewEntryChanged => {
                self.recovery.reset();
                vec![PreviewEffect::RestartService {
                    preserve_surface: true,
                }]
            }
            PreviewTransitionEvent::Stop => vec![PreviewEffect::StopService],
            PreviewTransitionEvent::PauseChanged { generation, paused } => generation
                .map(|generation| PreviewEffect::SetRefresh {
                    generation,
                    refresh: if paused {
                        crate::tinymist::PreviewRefresh::OnSave
                    } else {
                        crate::tinymist::PreviewRefresh::OnType
                    },
                })
                .into_iter()
                .collect(),
            PreviewTransitionEvent::RenderRequested => vec![PreviewEffect::ScheduleCompile],
        };
        PreviewTransition {
            handled: true,
            effects,
        }
    }

    /// Measure server notification intervals, not UI queue delay. Repeated
    /// word-count/status reports must not restart or erase a completed timing.
    pub(crate) fn compile_status(
        &mut self,
        generation: crate::tinymist::Generation,
        path: String,
        status: crate::tinymist::CompileStatus,
        received: std::time::Instant,
    ) {
        use crate::tinymist::CompileStatus;
        match status {
            CompileStatus::Compiling => {
                if !self
                    .compile_started
                    .as_ref()
                    .is_some_and(|(g, p, _)| *g == generation && *p == path)
                {
                    self.compile_started = Some((generation, path, received));
                }
                self.status = PreviewStatus::Compiling;
            }
            CompileStatus::CompileSuccess | CompileStatus::CompileError => {
                let elapsed = self
                    .compile_started
                    .take()
                    .filter(|(g, p, _)| *g == generation && *p == path)
                    .map(|(_, _, start)| received.saturating_duration_since(start));
                if status == CompileStatus::CompileError {
                    self.status = PreviewStatus::Error;
                } else if let Some(elapsed) = elapsed {
                    self.status = PreviewStatus::Ready(elapsed);
                }
            }
        }
    }

    /// Translate protocol failures into one recovery transition. Formatting,
    /// navigation, and hover errors do not restart an otherwise healthy server.
    pub(crate) fn receive_tinymist_failure(
        &mut self,
        event: &crate::tinymist::TinymistEvent,
        now: std::time::Instant,
    ) -> Option<tiptoptyp_core::recovery::Failure<std::time::Instant>> {
        use crate::tinymist::TinymistEvent;
        use tiptoptyp_core::recovery::Failure;
        let detail = match event {
            TinymistEvent::Error {
                stage,
                message,
                fatal,
                ..
            } if *fatal
                || *stage == "preview"
                || *stage == crate::tinymist::CONFIGURATION_ERROR_STAGE =>
            {
                if *stage == crate::tinymist::CONFIGURATION_ERROR_STAGE {
                    message.clone()
                } else {
                    format!("{stage}: {message}")
                }
            }
            TinymistEvent::Stopped { reason, .. } => reason.clone(),
            _ => return None,
        };
        let permanent = matches!(
            event,
            TinymistEvent::Error { stage, .. }
                if *stage == crate::tinymist::CONFIGURATION_ERROR_STAGE
        );
        let outcome = if permanent {
            self.recovery.failed_permanently(event.generation())
        } else {
            self.recovery.failed(event.generation(), now)
        };
        match outcome {
            Failure::Ignored => {}
            Failure::Waiting { failures, .. } => {
                self.connection.suspend(true);
                self.tinymist_state = ServiceState::Starting(format!(
                    "Attempt {failures}/5 failed: {detail}. Retrying in 1 second"
                ));
                if self.tinymist_preview_enabled
                    && !(self.connection.endpoint().is_some() && self.webview_state.is_ready())
                {
                    self.webview_state =
                        ServiceState::Starting("Waiting to restart Tinymist".to_owned());
                }
            }
            Failure::Exhausted => {
                self.connection.stop();
                self.tinymist_state =
                    ServiceState::Failed(format!("Five consecutive failures: {detail}"));
                self.webview_state =
                    ServiceState::Failed("Tinymist retry limit reached".to_owned());
            }
            Failure::Permanent => {
                self.connection.stop();
                let message = format!("Invalid Tinymist configuration: {detail}");
                self.tinymist_state = ServiceState::Failed(message.clone());
                self.webview_state = ServiceState::Failed(message);
            }
        }
        Some(outcome)
    }

    pub(crate) fn new(dark: bool, requested_backend: PreviewPreference) -> Self {
        Self {
            recovery: Default::default(),
            requested_backend,
            tinymist_preview_enabled: false,
            connection: Default::default(),
            tinymist_state: ServiceState::Starting("Launching Tinymist LSP".to_owned()),
            webview_state: ServiceState::Starting(
                "Waiting for Tinymist's preview server".to_owned(),
            ),
            status: PreviewStatus::Waiting,
            compile_started: None,
            raw_diagnostics: String::new(),
            diagnostics: Vec::new(),
            editor_diagnostics: Vec::new(),
            tinymist_diagnostics: Vec::new(),
            diagnostics_generation: 0,
            content: Default::default(),
            compiled_tex_labels: None,
            visible_page: 0,
            zoom: 1.0,
            fit_width: true,
            requested_zoom: None,
            requested_page: None,
            dark,
            was_visible: false,
        }
    }

    pub(crate) fn mark_diagnostics_changed(&mut self) {
        self.diagnostics_generation = self.diagnostics_generation.wrapping_add(1);
    }

    pub(crate) fn set_diagnostics(&mut self, raw: String, diagnostics: Vec<Diagnostic>) {
        self.raw_diagnostics = raw;
        self.diagnostics = diagnostics;
        self.mark_diagnostics_changed();
    }

    pub(crate) fn accept_compiler_artifact(
        &mut self,
        key: ArtifactKey,
        pdf: Arc<[u8]>,
        labels: Option<Arc<crate::tex::labels::CompiledLabels>>,
    ) {
        self.content.accept_artifact(key, pdf);
        self.compiled_tex_labels = labels;
    }

    #[cfg(test)]
    pub(crate) fn accept_artifact(&mut self, key: ArtifactKey, pdf: Arc<[u8]>) {
        self.accept_compiler_artifact(key, pdf, None);
    }

    pub(crate) fn compiled_tex_labels(&self) -> Option<&crate::tex::labels::CompiledLabels> {
        self.content.artifact_key()?;
        self.compiled_tex_labels.as_deref()
    }

    pub(crate) fn replace_asset(
        &mut self,
        key: ArtifactKey,
        pdf: Option<Arc<[u8]>>,
        pages: Vec<PreviewTexture>,
    ) {
        self.content.replace_asset(key, pdf, pages);
        self.compiled_tex_labels = None;
        self.visible_page = self
            .visible_page
            .min(self.content.pages().len().saturating_sub(1));
        self.status = PreviewStatus::Ready(Duration::ZERO);
    }

    pub(crate) fn render_dark(&self) -> bool {
        self.dark
    }

    pub(crate) fn bump_appearance(&mut self, dark: bool) {
        self.dark = dark;
    }

    pub(crate) fn has_resident_pages(&self) -> bool {
        self.content.pages().iter().any(|page| {
            page.resident
                .as_ref()
                .is_some_and(ResidentPreviewTexture::is_usable)
        })
    }

    pub(crate) fn clear_for_document(
        &mut self,
        document_revision: u64,
        preserve_designated_preview: bool,
    ) {
        if preserve_designated_preview {
            // Both halves retain the same generation while being rebound to
            // the newly active child document's revision.
            self.content.rebind_revision(document_revision);
            return;
        }

        self.editor_diagnostics.clear();
        self.tinymist_diagnostics.clear();
        self.clear_compiled_artifact();
    }

    pub(crate) fn clear_compiled_artifact(&mut self) {
        self.content.clear();
        self.compiled_tex_labels = None;
        self.compile_started = None;
        self.visible_page = 0;
        self.raw_diagnostics.clear();
        self.diagnostics.clear();
        self.mark_diagnostics_changed();
    }

    pub(crate) fn set_requested_backend(&mut self, preference: PreviewPreference) {
        self.requested_backend = preference;
    }

    pub(crate) fn interactive_requested(
        &self,
        interactive_source_supported: bool,
        platform_supported: bool,
    ) -> bool {
        interactive_source_supported
            && self.requested_backend.is_interactive()
            && platform_supported
    }

    pub(crate) fn interactive_active(
        &self,
        interactive_source_supported: bool,
        platform_supported: bool,
    ) -> bool {
        self.interactive_requested(interactive_source_supported, platform_supported)
            && self.connection.endpoint().is_some()
            && self.webview_state.is_ready()
    }

    pub(crate) fn should_attempt_interactive(
        &self,
        interactive_source_supported: bool,
        platform_supported: bool,
    ) -> bool {
        self.interactive_requested(interactive_source_supported, platform_supported)
            && self.connection.endpoint().is_some()
            && !matches!(
                self.webview_state,
                ServiceState::Failed(_) | ServiceState::Unsupported(_)
            )
    }

    pub(crate) fn interactive_transitioning(
        &self,
        interactive_source_supported: bool,
        platform_supported: bool,
    ) -> bool {
        self.interactive_requested(interactive_source_supported, platform_supported)
            && matches!(
                self.tinymist_state,
                ServiceState::Starting(_) | ServiceState::Ready(_)
            )
            && !matches!(
                self.webview_state,
                ServiceState::Failed(_) | ServiceState::Unsupported(_)
            )
    }

    pub(crate) fn status_snapshot(
        &self,
        interactive_source_supported: bool,
        preview_visible: bool,
        platform_supported: bool,
        document_revision: u64,
    ) -> PreviewStatusSnapshot<'_> {
        let native_ready =
            self.interactive_active(interactive_source_supported, platform_supported);
        let interactive_requested =
            self.interactive_requested(interactive_source_supported, platform_supported);
        PreviewStatusSnapshot {
            requested_backend: self.requested_backend,
            effective_backend: self.effective_backend(interactive_source_supported),
            interactive_requested,
            should_attempt_native: self
                .should_attempt_interactive(interactive_source_supported, platform_supported),
            native_ready,
            canonical_artifact_available: self.content.pdf().is_some()
                && self
                    .content
                    .artifact_key()
                    .is_some_and(|key| key.revision == document_revision),
            interactive_transitioning: self
                .interactive_transitioning(interactive_source_supported, platform_supported),
            failure_state: if interactive_source_supported
                && preview_visible
                && self.requested_backend.is_interactive()
                && self.effective_backend(interactive_source_supported)
                    == PreviewBackend::Interactive
                && self.interactive_unavailable()
            {
                Some(
                    if matches!(
                        self.webview_state,
                        ServiceState::Failed(_) | ServiceState::Unsupported(_)
                    ) {
                        &self.webview_state
                    } else {
                        &self.tinymist_state
                    },
                )
            } else {
                None
            },
        }
    }

    fn effective_backend(&self, interactive_source_supported: bool) -> PreviewBackend {
        if interactive_source_supported && self.requested_backend.is_interactive() {
            PreviewBackend::Interactive
        } else {
            PreviewBackend::Pdfium
        }
    }

    fn interactive_unavailable(&self) -> bool {
        (self.connection.endpoint().is_none()
            && matches!(
                self.tinymist_state,
                ServiceState::Disabled(_)
                    | ServiceState::Degraded(_)
                    | ServiceState::Failed(_)
                    | ServiceState::Unsupported(_)
            ))
            || matches!(
                self.webview_state,
                ServiceState::Failed(_) | ServiceState::Unsupported(_)
            )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageGeometry {
    pub index: usize,
    pub top: f32,
    pub size: Vec2,
}

impl PageGeometry {
    pub fn bottom(self) -> f32 {
        self.top + self.size.y
    }
}

/// Computes a stable, continuous vertical stack for the native preview.
///
/// Pages are centred independently so mixed page sizes work as expected. The
/// `top` values never depend on build status or diagnostics, which lets the UI
/// preserve its scroll offset when a new successful build replaces the pages.
pub fn page_stack_geometry(
    raster_sizes: impl IntoIterator<Item = [usize; 2]>,
    zoom: f32,
) -> Vec<PageGeometry> {
    let scale = zoom * PDF_POINTS_PER_PREVIEW_PIXEL;
    let mut top = PAGE_MARGIN;
    raster_sizes
        .into_iter()
        .enumerate()
        .map(|(index, [width, height])| {
            let size = Vec2::new(width as f32 * scale, height as f32 * scale);
            let geometry = PageGeometry { index, top, size };
            top += size.y + PAGE_GAP;
            geometry
        })
        .collect()
}

pub fn stack_height(pages: &[PageGeometry]) -> f32 {
    pages
        .last()
        .map_or(PAGE_MARGIN * 2.0, |page| page.bottom() + PAGE_MARGIN)
}

pub fn visible_page(pages: &[PageGeometry], scroll_y: f32, viewport_height: f32) -> usize {
    if pages.is_empty() {
        return 0;
    }
    let viewport_center = scroll_y + viewport_height * 0.5;
    pages
        .iter()
        .min_by(|left, right| {
            let left_distance = (left.top + left.size.y * 0.5 - viewport_center).abs();
            let right_distance = (right.top + right.size.y * 0.5 - viewport_center).abs();
            left_distance.total_cmp(&right_distance)
        })
        .map_or(0, |page| page.index)
}

/// A preview-only dark transform. The original pixels and exported PDF remain
/// untouched, so switching mode is lossless.
pub fn dark_preview_rgba(rgba: &[u8]) -> Vec<u8> {
    let [red_percent, green_percent, blue_percent] = METRICS.preview.dark_transform_rgb_percent;
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| {
            // A slightly blue-black inversion is more comfortable than a raw
            // photographic negative for predominantly black-on-white pages.
            let red = (255_u16.saturating_sub(pixel[0] as u16) * red_percent / 100) as u8;
            let green = (255_u16.saturating_sub(pixel[1] as u16) * green_percent / 100) as u8;
            let blue = (255_u16.saturating_sub(pixel[2] as u16) * blue_percent / 100) as u8;
            [red, green, blue, pixel[3]]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_origin_keeps_subpixels_only_for_its_unchanged_output() {
        let input = ZoomOriginState {
            document: 7_u64,
            viewport: Rect::from_min_size(eframe::egui::pos2(3.0, 4.0), Vec2::splat(500.0)),
            pointer: Vec2::new(150.0, 250.0),
            pixels_per_point: 1.0,
            zoom: 1.0,
            offset: Vec2::new(100.3, 200.4),
        };
        let mut origin = ZoomOrigin::default();
        assert!(!origin.continues(&input));
        assert_eq!(origin.basis(&input), Vec2::new(100.0, 200.0));
        origin.record(input);
        assert!(origin.continues(&input));
        assert_eq!(origin.basis(&input), input.offset);
        for changed in [
            ZoomOriginState {
                document: 8,
                ..input
            },
            ZoomOriginState {
                viewport: input.viewport.translate(Vec2::X),
                ..input
            },
            ZoomOriginState {
                pointer: input.pointer + Vec2::X,
                ..input
            },
            ZoomOriginState {
                pixels_per_point: 2.0,
                ..input
            },
            ZoomOriginState { zoom: 1.1, ..input },
            ZoomOriginState {
                offset: input.offset + Vec2::X,
                ..input
            },
        ] {
            assert!(!origin.continues(&changed), "{changed:?}");
            let expected = changed.viewport.min
                - (changed.viewport.min - changed.offset)
                    .round_to_pixels(changed.pixels_per_point)
                    .round_ui();
            assert_eq!(origin.basis(&changed), expected, "{changed:?}");
            assert_ne!(origin.basis(&changed), changed.offset, "{changed:?}");
        }
    }

    #[test]
    fn rejected_ready_notifications_never_reset_the_five_attempt_budget() {
        use crate::tinymist::{Generation, TinymistEvent};
        let mut preview = PreviewController::new(false, PreviewPreference::Interactive);
        preview.tinymist_preview_enabled = true;
        let mut now = Instant::now();
        for attempt in 1..=5 {
            let generation = Generation(attempt);
            preview.recovery.started(generation);
            preview.connection.start(generation);
            assert_eq!(
                preview.preview_ready(generation, "http://127.0.0.1:1234", false),
                Ok(false),
                "not initialized"
            );
            assert!(preview.initialized(generation));
            assert!(!preview.initialized(generation), "duplicate initialization");
            assert_eq!(
                preview.preview_ready(Generation(0), "not a URL", false),
                Ok(false),
                "stale event"
            );
            let message = preview
                .preview_ready(generation, "not a URL", false)
                .unwrap_err();
            assert!(preview.connection.endpoint().is_none());
            let failure = TinymistEvent::Error {
                generation,
                stage: "preview",
                message: message.into(),
                fatal: false,
            };
            let transition = preview.transition(PreviewTransitionEvent::Failure(&failure, now));
            assert!(!transition.effects.contains(&PreviewEffect::ScheduleCompile));
            assert!(
                preview
                    .transition(PreviewTransitionEvent::Failure(&failure, now))
                    .effects
                    .is_empty()
            );
            if attempt < 5 {
                now += tiptoptyp_core::recovery::RETRY_DELAY;
                assert_eq!(
                    preview
                        .transition(PreviewTransitionEvent::RecoveryTick(now))
                        .effects,
                    vec![PreviewEffect::RestartService {
                        preserve_surface: true
                    }]
                );
            }
        }
        assert!(
            preview
                .tinymist_state
                .detail()
                .contains("Five consecutive failures")
        );
    }

    #[test]
    fn readiness_is_generation_owned_and_lsp_only_never_embeds_a_preview() {
        use crate::tinymist::Generation;
        let mut preview = PreviewController::new(false, PreviewPreference::Interactive);
        preview.tinymist_preview_enabled = true;
        preview.recovery.started(Generation(1));
        preview.connection.start(Generation(1));
        assert!(preview.initialized(Generation(1)));
        assert_eq!(
            preview.preview_ready(Generation(1), "http://127.0.0.1:1234", false),
            Ok(true)
        );
        let endpoint = preview.connection.endpoint().cloned();
        preview.connection.suspend(true);
        preview.recovery.started(Generation(2));
        preview.connection.start(Generation(2));
        assert_eq!(preview.connection.endpoint(), endpoint.as_ref());
        assert_eq!(
            preview.preview_ready(Generation(1), "http://127.0.0.1:4321", true),
            Ok(false)
        );
        assert!(!preview.initialized(Generation(1)));
        assert!(preview.initialized(Generation(2)));
        // Equal URL does not mean equal server: this still admits a handoff.
        assert_eq!(
            preview.preview_ready(Generation(2), "http://127.0.0.1:1234", true),
            Ok(true)
        );
        assert!(preview.webview_state.detail().contains("existing preview"));
        preview.suspend_document("No tab is open");
        assert!(preview.connection.endpoint().is_none());
        assert_eq!(
            preview.preview_ready(Generation(2), "http://127.0.0.1:1234", true),
            Ok(false)
        );
        preview.tinymist_preview_enabled = false;
        preview.recovery.started(Generation(3));
        preview.connection.start(Generation(3));
        assert!(preview.initialized(Generation(3)));
        assert_eq!(
            preview.preview_ready(Generation(3), "http://127.0.0.1:1234", false),
            Ok(false)
        );
        assert_eq!(preview.tinymist_state.detail(), "Tinymist LSP is ready");
        assert!(preview.connection.endpoint().is_none());
    }

    #[test]
    fn unchanged_visibility_has_no_effects_or_repaint_requests() {
        let mut preview = PreviewController::new(false, PreviewPreference::Interactive);
        assert!(preview.visibility_changed(false, false).effects.is_empty());
        assert_eq!(
            preview.visibility_changed(true, true).effects,
            vec![
                PreviewEffect::RestartService {
                    preserve_surface: false
                },
                PreviewEffect::ScheduleCompile,
            ]
        );
        // The restart adapter installs the requested service configuration.
        preview.tinymist_preview_enabled = true;
        for _ in 0..100 {
            assert!(preview.visibility_changed(true, true).effects.is_empty());
        }
        assert_eq!(
            preview.visibility_changed(false, false).effects,
            vec![PreviewEffect::RestartService {
                preserve_surface: false
            }]
        );
        preview.tinymist_preview_enabled = false;
        for _ in 0..100 {
            assert!(preview.visibility_changed(false, false).effects.is_empty());
        }
        preview.tinymist_preview_enabled = true;
        preview.suspend_document("No document window is open");
        for _ in 0..100 {
            assert!(
                preview.visibility_changed(false, false).effects.is_empty(),
                "a suspended document must not repeatedly request restarts"
            );
        }
    }

    #[test]
    fn interactive_compile_timing_uses_one_matching_cycle_and_ignores_duplicate_reports() {
        use crate::tinymist::{CompileStatus::*, Generation};
        let mut preview = PreviewController::new(false, PreviewPreference::Interactive);
        let start = std::time::Instant::now();
        preview.compile_status(Generation(1), "/main.typ".into(), CompileSuccess, start);
        assert_eq!(
            preview.status,
            PreviewStatus::Waiting,
            "no fabricated startup timing"
        );
        preview.compile_status(Generation(1), "/main.typ".into(), Compiling, start);
        preview.compile_status(
            Generation(1),
            "/main.typ".into(),
            Compiling,
            start + Duration::from_millis(5),
        );
        preview.compile_status(
            Generation(1),
            "/main.typ".into(),
            CompileSuccess,
            start + Duration::from_millis(18),
        );
        assert_eq!(
            preview.status,
            PreviewStatus::Ready(Duration::from_millis(18))
        );
        preview.compile_status(
            Generation(1),
            "/main.typ".into(),
            CompileSuccess,
            start + Duration::from_secs(1),
        );
        assert_eq!(
            preview.status,
            PreviewStatus::Ready(Duration::from_millis(18))
        );
        preview.compile_status(Generation(1), "/main.typ".into(), Compiling, start);
        preview.compile_status(
            Generation(2),
            "/main.typ".into(),
            CompileSuccess,
            start + Duration::from_secs(1),
        );
        assert!(
            !matches!(preview.status, PreviewStatus::Ready(_)),
            "never time across server generations"
        );
        preview.compile_status(Generation(2), "/other.typ".into(), Compiling, start);
        preview.compile_status(Generation(2), "/other.typ".into(), CompileError, start);
        assert_eq!(preview.status, PreviewStatus::Error);
    }

    #[test]
    fn invalid_configuration_fails_once_with_the_cause_and_only_explicit_restart_recovers() {
        use crate::tinymist::{CONFIGURATION_ERROR_STAGE, Generation, TinymistEvent};
        use tiptoptyp_core::recovery::Failure;
        let mut preview = PreviewController::new(false, PreviewPreference::InteractivePartial);
        let generation = Generation(7);
        let now = Instant::now();
        preview.tinymist_preview_enabled = true;
        preview.recovery.started(generation);
        preview.connection.start(generation);
        let failure = TinymistEvent::Error {
            generation,
            stage: CONFIGURATION_ERROR_STAGE,
            message: "tinymist_configuration.formatterProseWrap: choose none, fill, sentence"
                .into(),
            fatal: true,
        };
        let transition = preview.transition(PreviewTransitionEvent::Failure(&failure, now));
        assert!(transition.handled);
        assert_eq!(
            transition.effects,
            vec![
                PreviewEffect::StopService,
                PreviewEffect::DiscardLanguageRequests,
            ]
        );
        for state in [&preview.tinymist_state, &preview.webview_state] {
            let ServiceState::Failed(message) = state else {
                panic!("invalid configuration must be visible as an immediate failure");
            };
            assert!(message.contains("formatterProseWrap"));
            assert!(message.contains("none, fill, sentence"));
            assert!(!message.contains("retry limit"));
            assert!(!message.contains("Five consecutive"));
        }
        assert_eq!(preview.recovery.deadline(), None);
        assert!(!preview.connection.is_ready());
        assert!(!preview.initialized(generation));
        assert_eq!(
            preview.receive_tinymist_failure(&failure, now),
            Some(Failure::Ignored)
        );
        let stopped = TinymistEvent::Stopped {
            generation,
            code: None,
            reason: "same failed attempt stopped".into(),
        };
        assert_eq!(
            preview.receive_tinymist_failure(&stopped, now),
            Some(Failure::Ignored)
        );
        for seconds in [1, 30, 600] {
            assert!(
                preview
                    .transition(PreviewTransitionEvent::RecoveryTick(
                        now + Duration::from_secs(seconds)
                    ))
                    .effects
                    .is_empty()
            );
        }
        let restart = preview.transition(PreviewTransitionEvent::Restart {
            preserve_surface: false,
        });
        assert_eq!(
            restart.effects,
            vec![PreviewEffect::RestartService {
                preserve_surface: false
            }]
        );
        let corrected = Generation(8);
        preview.recovery.started(corrected);
        preview.connection.start(corrected);
        assert!(preview.initialized(corrected));
        assert!(preview.recovery.accepts(corrected));
        assert_eq!(
            preview.receive_tinymist_failure(&failure, now),
            Some(Failure::Ignored)
        );
    }

    #[test]
    fn protocol_failures_exhaust_without_changing_the_selected_backend() {
        use crate::tinymist::{Generation, TinymistEvent};
        use tiptoptyp_core::recovery::{Failure, RETRY_DELAY};
        let mut preview = PreviewController::new(false, PreviewPreference::Interactive);
        preview.tinymist_preview_enabled = true;
        let mut now = std::time::Instant::now();
        for attempt in 1..=5 {
            let generation = Generation(attempt);
            preview.recovery.started(generation);
            preview.connection.start(generation);
            let failure = TinymistEvent::Error {
                generation,
                stage: if attempt % 2 == 0 {
                    "initialize"
                } else {
                    "preview"
                },
                message: "test failure".to_owned(),
                fatal: attempt % 2 == 0,
            };
            let result = preview.receive_tinymist_failure(&failure, now).unwrap();
            assert_eq!(
                preview.receive_tinymist_failure(
                    &TinymistEvent::Stopped {
                        generation,
                        code: None,
                        reason: "same failed process exited".to_owned(),
                    },
                    now
                ),
                Some(Failure::Ignored)
            );
            assert_eq!(
                preview
                    .status_snapshot(true, true, true, 0)
                    .effective_backend,
                PreviewBackend::Interactive,
            );
            if attempt < 5 {
                assert!(matches!(result, Failure::Waiting { .. }));
                assert!(preview.interactive_transitioning(true, true));
                assert!(!preview.recovery.take_retry(now));
                now += RETRY_DELAY;
                assert!(preview.recovery.take_retry(now));
                assert!(!preview.recovery.take_retry(now));
            } else {
                assert_eq!(result, Failure::Exhausted);
                assert!(!preview.interactive_transitioning(true, true));
                assert!(!preview.interactive_active(true, true));
                assert!(matches!(preview.tinymist_state, ServiceState::Failed(_)));
            }
        }
    }

    #[test]
    fn retry_keeps_existing_display_but_rejects_readiness_and_unrelated_errors() {
        use crate::tinymist::{Generation, TinymistEvent};
        use tiptoptyp_core::recovery::Failure;
        let mut preview = PreviewController::new(false, PreviewPreference::Interactive);
        let generation = Generation(1);
        let now = std::time::Instant::now();
        preview.tinymist_preview_enabled = true;
        preview.recovery.started(generation);
        preview.connection.start(generation);
        preview.connection.initialized(generation);
        preview.connection.connect(
            generation,
            url::Url::parse("http://127.0.0.1:1234").unwrap(),
        );
        preview.webview_state = ServiceState::Ready("display".into());
        for stage in ["formatting", "navigation", "hover"] {
            assert_eq!(
                preview.receive_tinymist_failure(
                    &TinymistEvent::Error {
                        generation,
                        stage,
                        message: "optional feature failed".into(),
                        fatal: false,
                    },
                    now
                ),
                None
            );
        }
        assert!(matches!(
            preview.receive_tinymist_failure(
                &TinymistEvent::Stopped {
                    generation,
                    code: None,
                    reason: "process exited".into(),
                },
                now
            ),
            Some(Failure::Waiting { failures: 1, .. })
        ));
        assert!(!preview.connection.is_ready());
        assert!(preview.interactive_active(true, true));
        assert!(!preview.recovery.recovered(generation));
    }

    #[test]
    fn transitions_emit_each_recovery_render_and_repaint_effect_once() {
        use crate::tinymist::{Generation, TinymistEvent};
        use tiptoptyp_core::recovery::RETRY_DELAY;
        let mut preview = PreviewController::new(false, PreviewPreference::Interactive);
        preview.tinymist_preview_enabled = true;
        let mut now = Instant::now();

        for attempt in 1..=5 {
            let generation = Generation(attempt);
            preview.recovery.started(generation);
            let failure = TinymistEvent::Stopped {
                generation,
                code: None,
                reason: "test failure".into(),
            };
            let transition = preview.transition(PreviewTransitionEvent::Failure(&failure, now));
            assert!(transition.handled);
            assert_eq!(
                transition
                    .effects
                    .iter()
                    .filter(|effect| matches!(effect, PreviewEffect::StopAttempt(_)))
                    .count(),
                1
            );
            assert_eq!(
                transition
                    .effects
                    .iter()
                    .filter(|effect| matches!(effect, PreviewEffect::DiscardLanguageRequests))
                    .count(),
                1
            );
            let duplicate = preview.transition(PreviewTransitionEvent::Failure(&failure, now));
            assert!(duplicate.handled);
            assert!(duplicate.effects.is_empty());
            if attempt < 5 {
                assert_eq!(
                    transition
                        .effects
                        .iter()
                        .filter(|effect| matches!(effect, PreviewEffect::RepaintAfter(_)))
                        .count(),
                    1
                );
                assert!(
                    !transition
                        .effects
                        .iter()
                        .any(|effect| matches!(effect, PreviewEffect::ScheduleCompile))
                );
                let idle = preview.transition(PreviewTransitionEvent::RecoveryTick(now));
                assert!(matches!(
                    idle.effects.as_slice(),
                    [PreviewEffect::RepaintAfter(_)]
                ));
                now += RETRY_DELAY;
                let retry = preview.transition(PreviewTransitionEvent::RecoveryTick(now));
                assert_eq!(
                    retry.effects,
                    vec![PreviewEffect::RestartService {
                        preserve_surface: true
                    }]
                );
            } else {
                assert_eq!(
                    transition
                        .effects
                        .iter()
                        .filter(|effect| matches!(effect, PreviewEffect::ScheduleCompile))
                        .count(),
                    0
                );
                assert!(
                    !transition
                        .effects
                        .iter()
                        .any(|effect| matches!(effect, PreviewEffect::RepaintAfter(_)))
                );
                assert!(
                    preview
                        .transition(PreviewTransitionEvent::RecoveryTick(now))
                        .effects
                        .is_empty(),
                    "exhausted recovery must not leave an idle repaint loop"
                );
            }
        }

        assert_eq!(
            preview
                .transition(PreviewTransitionEvent::PreviewEntryChanged)
                .effects,
            vec![PreviewEffect::RestartService {
                preserve_surface: true
            }]
        );
        assert_eq!(
            preview
                .transition(PreviewTransitionEvent::PauseChanged {
                    generation: Some(Generation(8)),
                    paused: true,
                })
                .effects,
            vec![PreviewEffect::SetRefresh {
                generation: Generation(8),
                refresh: crate::tinymist::PreviewRefresh::OnSave,
            }]
        );
        assert_eq!(
            preview
                .transition(PreviewTransitionEvent::RenderRequested)
                .effects,
            vec![PreviewEffect::ScheduleCompile]
        );
        preview.recovery.started(Generation(9));
        let recovering_export = preview.transition(PreviewTransitionEvent::RenderRequested);
        assert_eq!(
            recovering_export.effects,
            vec![PreviewEffect::ScheduleCompile],
            "an export render remains one bounded request during recovery"
        );
        assert_eq!(
            preview
                .transition(PreviewTransitionEvent::Restart {
                    preserve_surface: false,
                })
                .effects,
            vec![PreviewEffect::RestartService {
                preserve_surface: false,
            }]
        );
        assert_eq!(
            preview.transition(PreviewTransitionEvent::Stop).effects,
            vec![PreviewEffect::StopService]
        );
    }

    fn key(revision: u64, generation: u64) -> ArtifactKey {
        ArtifactKey {
            revision,
            generation,
        }
    }

    #[test]
    fn pages_form_a_continuous_monotonic_stack() {
        let pages = page_stack_geometry([[100, 200], [120, 250], [90, 180]], 1.0);
        assert_eq!(pages.len(), 3);
        for pair in pages.windows(2) {
            assert_eq!(pair[1].top, pair[0].bottom() + PAGE_GAP);
            assert!(pair[1].top > pair[0].top);
        }
        assert_eq!(stack_height(&pages), pages[2].bottom() + PAGE_MARGIN);
    }

    #[test]
    fn visible_page_uses_viewport_centre() {
        let pages = page_stack_geometry([[100, 100], [100, 100], [100, 100]], 1.0);
        assert_eq!(visible_page(&pages, 0.0, 60.0), 0);
        assert_eq!(visible_page(&pages, pages[1].top, 60.0), 1);
        assert_eq!(visible_page(&pages, pages[2].top, 60.0), 2);
    }

    #[test]
    fn dark_transform_preserves_alpha_and_is_reversible_from_original() {
        let source = [255, 255, 255, 17, 0, 0, 0, 255];
        let dark = dark_preview_rgba(&source);
        assert_eq!(dark[3], 17);
        assert_eq!(dark[7], 255);
        assert!(dark[0] < 16);
        assert!(dark[4] > 220);
        assert_eq!(source, [255, 255, 255, 17, 0, 0, 0, 255]);
    }

    #[test]
    fn rebinding_a_designated_preview_does_not_promote_an_old_generation() {
        let mut preview = PreviewController::new(false, PreviewPreference::Pdfium);
        preview
            .content
            .replace_asset(key(4, 11), Some(Arc::from(&b"old"[..])), vec![]);
        preview
            .content
            .accept_artifact(key(4, 12), Arc::from(&b"new"[..]));

        preview.clear_for_document(5, true);

        assert_eq!(preview.content.artifact_key(), Some(key(5, 12)));
        assert_eq!(preview.content.raster_key(), Some(key(5, 11)));
    }

    #[test]
    fn partial_preview_uses_interactive_ownership_and_reports_its_mode() {
        let mut preview = PreviewController::new(false, PreviewPreference::default());
        assert_eq!(
            preview.requested_backend,
            PreviewPreference::InteractivePartial
        );
        assert!(preview.interactive_requested(true, true));
        assert!(!preview.interactive_requested(false, true));
        assert!(!preview.interactive_requested(true, false));
        assert_eq!(
            preview.status_snapshot(true, true, true, 0).backend_label(),
            "Tinymist partial"
        );
        assert_eq!(
            preview
                .status_snapshot(false, true, true, 0)
                .backend_label(),
            "PDFium"
        );
        preview.set_requested_backend(PreviewPreference::Interactive);
        assert_eq!(
            preview.status_snapshot(true, true, true, 0).backend_label(),
            "Tinymist"
        );
    }

    #[test]
    fn selected_backend_never_changes_on_failure_or_platform_capability() {
        assert_eq!(
            PreviewPreference::default(),
            PreviewPreference::InteractivePartial
        );
        for supported in [false, true] {
            for preference in PreviewPreference::ALL {
                let mut preview = PreviewController::new(false, preference);
                preview.tinymist_state = ServiceState::Failed("unavailable".into());
                let status = preview.status_snapshot(true, true, supported, 0);
                assert_eq!(
                    status.effective_backend,
                    if preference.is_interactive() {
                        PreviewBackend::Interactive
                    } else {
                        PreviewBackend::Pdfium
                    }
                );
                assert_eq!(
                    status.failure_reason().is_some(),
                    preference.is_interactive()
                );
                assert_eq!(
                    preview
                        .status_snapshot(false, true, supported, 0)
                        .effective_backend,
                    PreviewBackend::Pdfium
                );
            }
        }
    }

    #[test]
    fn requested_and_effective_backends_expose_failure_state() {
        let mut preview = PreviewController::new(false, PreviewPreference::Interactive);
        preview.tinymist_state = ServiceState::Failed("server stopped".to_owned());
        preview.accept_artifact(key(7, 1), Arc::from(&b"pdf"[..]));
        let status = preview.status_snapshot(true, true, true, 0);
        assert_eq!(status.effective_backend, PreviewBackend::Interactive);
        assert!(!status.canonical_artifact_available);
        assert_eq!(status.backend_label(), "Tinymist");
        assert!(
            status
                .failure_reason()
                .is_some_and(|reason| reason.contains("server stopped"))
        );

        preview.connection.start(crate::tinymist::Generation(1));
        preview
            .connection
            .initialized(crate::tinymist::Generation(1));
        preview.connection.connect(
            crate::tinymist::Generation(1),
            url::Url::parse("http://127.0.0.1:23625").unwrap(),
        );
        let status = preview.status_snapshot(true, true, true, 7);
        assert!(status.canonical_artifact_available);
        preview.webview_state = ServiceState::Ready("loaded".to_owned());
        let status = preview.status_snapshot(true, true, true, 0);
        assert_eq!(status.effective_backend, PreviewBackend::Interactive);
        assert!(status.failure_reason().is_none());

        preview.recovery.started(crate::tinymist::Generation(2));
        let failure = crate::tinymist::TinymistEvent::Stopped {
            generation: crate::tinymist::Generation(2),
            code: None,
            reason: "restart".to_owned(),
        };
        let now = Instant::now();
        preview.transition(PreviewTransitionEvent::Failure(&failure, now));
        let recovering = preview.status_snapshot(true, true, true, 7);
        assert!(
            recovering.native_ready,
            "the retained surface remains usable"
        );
        assert!(recovering.interactive_transitioning);
        assert_eq!(recovering.effective_backend, PreviewBackend::Interactive);
    }

    #[test]
    fn a_pdf_only_engine_uses_pdfium_without_claiming_an_interactive_failure() {
        let mut preview = PreviewController::new(false, PreviewPreference::Interactive);
        preview.accept_artifact(key(7, 1), Arc::from(&b"pdf"[..]));
        let status = preview.status_snapshot(false, true, true, 7);
        assert_eq!(status.effective_backend, PreviewBackend::Pdfium);
        assert_eq!(status.backend_label(), "PDFium");
        assert!(status.canonical_artifact_available);
        assert!(!status.interactive_requested);
        assert!(!status.should_attempt_native);
        assert!(!status.interactive_transitioning);
        assert!(status.failure_reason().is_none());
    }
}
