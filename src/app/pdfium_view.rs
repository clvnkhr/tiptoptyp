//! Persistent egui PDFium viewer. New visible regions commit as a single batch.
use super::pdfium_render_settle::{Geometry, SettleState};
use super::*;
use crate::pdfium::{
    Batch, Catalog, Character, LinkTarget, Reply, Request, RequestKey, SearchKey, Worker,
};
use std::collections::BTreeMap;

#[path = "pdf_link_preview.rs"]
mod links;
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(super) use links::WebHover;
#[path = "pdfium_state.rs"]
mod state;
use state::{Navigation, PositionIntent, Rendering, Scroll, Searching};

const PDF_PAGE_GAP: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct PageContextLocation {
    revision: u64,
    page: usize,
    point: Vec2,
}

impl PageContextLocation {
    fn capture(
        response: &egui::Response,
        revision: u64,
        page: usize,
        page_rect: Rect,
        zoom: f32,
    ) -> Option<Self> {
        let pointer = response.interact_pointer_pos()?;
        (zoom.is_finite() && zoom > 0.0 && page_rect.contains(pointer)).then(|| Self {
            revision,
            page,
            point: (pointer - page_rect.min) / zoom,
        })
    }

    fn current(self, revision: u64, page: usize) -> Option<Self> {
        (self.revision == revision && self.page == page).then_some(self)
    }
}

fn page_context_menu(
    response: &egui::Response,
    location: Option<PageContextLocation>,
    characters: &[Character],
) {
    response.context_menu(|ui| {
        if let Some(location) = location {
            let reveal = ui.button("Reveal in Source");
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe("preview.Reveal in Source", &reveal);
            if reveal.clicked() {
                let id = viewport_scoped_id(ui.ctx(), "pdf-synctex");
                ui.ctx().data_mut(|data| {
                    data.insert_temp(id, (location.page, location.point.x, location.point.y));
                });
                ui.close();
            }
        }
        if ui.button("Copy page text").clicked() {
            ui.ctx()
                .copy_text(characters.iter().map(|c| c.value).collect());
            ui.close();
        }
    });
}

fn reveal_scroll_offset(target: Pos2, viewport: Vec2) -> Vec2 {
    egui::vec2(
        (target.x - viewport.x * 0.5).max(0.0),
        (target.y - viewport.y * 0.382).max(0.0),
    )
}

#[derive(Default)]
struct SearchMatches {
    query: Arc<str>,
    ranges: Vec<std::ops::Range<usize>>,
    #[cfg(test)]
    rebuilds: usize,
}

impl SearchMatches {
    fn for_query(
        &mut self,
        characters: &[Character],
        query: &Arc<str>,
    ) -> &[std::ops::Range<usize>] {
        if !Arc::ptr_eq(&self.query, query) {
            if self.query != *query {
                self.ranges = matching_characters(characters, query);
                #[cfg(test)]
                {
                    self.rebuilds += 1;
                }
            }
            // Every resident shares the view's query instead of retaining a
            // separate copy, even for a large pasted search.
            self.query = Arc::clone(query);
        }
        &self.ranges
    }
}

struct Resident {
    texture: egui::TextureHandle,
    characters: Vec<Character>,
    links: Vec<(Rect, LinkTarget)>,
    search_matches: SearchMatches,
}

struct PdfReveal {
    page: usize,
    point: Vec2,
    expected_pdf: Option<Arc<[u8]>>,
    attention: EditorAttention,
}

impl PdfReveal {
    fn obsolete(
        &self,
        bytes: &Arc<[u8]>,
        now: Instant,
        animation: crate::settings::RevealAnimation,
    ) -> bool {
        let attention = &self.attention;
        !animation.enabled
            || attention
                .animation
                .is_some_and(|previous| previous != animation.normalized())
            || ((attention.started.is_some() || attention.fixed_elapsed.is_some())
                && self
                    .expected_pdf
                    .as_ref()
                    .is_some_and(|expected| !Arc::ptr_eq(expected, bytes) && **expected != **bytes))
            || (attention.fixed_elapsed.is_none()
                && attention.started.map_or_else(
                    || now.saturating_duration_since(attention.armed_at) >= Duration::from_secs(2),
                    |start| {
                        now.saturating_duration_since(start)
                            >= Duration::from_millis(u64::from(animation.normalized().duration_ms))
                    },
                ))
    }
}

pub(super) struct PdfiumView {
    trigger: SourcePreviewTrigger,
    hover: links::Hover,
    hit: Option<links::Hit>,
    worker: Option<Worker>,
    path: PathBuf,
    bytes: Option<Arc<[u8]>>,
    revision: u64,
    active_revision: u64,
    rendering: Rendering,
    settle: SettleState,
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    render_requests: u64,
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    render_admissions: u64,
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    settling: bool,
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    page_geometry: Option<(usize, Rect, Rect, f32, u64)>,
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    source_position: Option<(usize, Vec2, u64)>,
    catalog: Option<Arc<Catalog>>,
    residents: BTreeMap<usize, Resident>,
    active_scale: u32,
    palette: (Color32, Color32),
    zoom: f32,
    fit: bool,
    page: usize,
    navigation: Navigation,
    reveal: Option<PdfReveal>,
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    reveal_observation: Option<serde_json::Value>,
    anchor: (usize, f32),
    search: Searching,
    selection: Option<(usize, usize, usize)>,
    context_location: Option<PageContextLocation>,
    error: Option<String>,
    layout_zoom: f32,
    tops: Vec<f32>,
    height: f32,
    page_focus: Option<egui::Id>,
    scroll_owner: Option<egui::Id>,
    zoom_origin: crate::preview::ZoomOrigin<u64>,
    pinch_anchor: Option<PageZoomAnchor>,
    controls_open: bool,
    back: Vec<(usize, f32)>,
    forward: Vec<(usize, f32)>,
}

impl Default for PdfiumView {
    fn default() -> Self {
        Self {
            trigger: SourcePreviewTrigger::Click,
            hover: Default::default(),
            hit: None,
            worker: None,
            path: PathBuf::new(),
            bytes: None,
            revision: 0,
            active_revision: 0,
            rendering: Rendering::default(),
            settle: SettleState::default(),
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            render_requests: 0,
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            render_admissions: 0,
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            settling: false,
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            page_geometry: None,
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            source_position: None,
            catalog: None,
            residents: BTreeMap::new(),
            active_scale: 0,
            palette: (Color32::WHITE, Color32::BLACK),
            zoom: 1.0,
            fit: true,
            page: 0,
            navigation: Navigation::default(),
            reveal: None,
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            reveal_observation: None,
            anchor: (0, 0.0),
            search: Searching::default(),
            selection: None,
            context_location: None,
            error: None,
            layout_zoom: 0.0,
            tops: Vec::new(),
            height: 0.0,
            page_focus: None,
            scroll_owner: None,
            zoom_origin: Default::default(),
            pinch_anchor: None,
            controls_open: false,
            back: Vec::new(),
            forward: Vec::new(),
        }
    }
}

impl PdfiumView {
    #[cfg(test)]
    pub(super) fn page_focus_id_for_tests(marker: &str) -> egui::Id {
        egui::Id::new(("focused-pdfium-test-page", marker))
    }

    #[cfg(test)]
    pub(super) fn focus_for_tests(&mut self, context: &egui::Context, marker: &str) {
        let id = Self::page_focus_id_for_tests(marker);
        self.page_focus = Some(id);
        context.memory_mut(|memory| memory.request_focus(id));
    }

    pub(super) fn has_focus(&self, context: &egui::Context) -> bool {
        context.input(|i| i.focused)
            && self
                .page_focus
                .is_some_and(|id| context.memory(|m| m.has_focus(id)))
    }

    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn inspected_palette(&self) -> [[u8; 4]; 2] {
        [self.palette.0.to_array(), self.palette.1.to_array()]
    }

    pub(super) fn command(
        &mut self,
        command: AppCommand,
        context: &egui::Context,
        force_find: bool,
    ) -> bool {
        let focused = self
            .page_focus
            .is_some_and(|id| context.memory(|m| m.focused()) == Some(id));
        if command == AppCommand::Find && (focused || force_find) {
            self.controls_open = true;
            context.request_repaint();
            return true;
        }
        if !focused {
            return false;
        }
        match command {
            AppCommand::Copy => {
                if let Some((page, a, b)) = self.selection
                    && let Some(resident) = self.residents.get(&page)
                {
                    context.copy_text(
                        resident.characters[a.min(b)..=a.max(b)]
                            .iter()
                            .map(|c| c.value)
                            .collect(),
                    );
                }
                true
            }
            AppCommand::SelectAll => {
                if let Some(resident) = self.residents.get(&self.page)
                    && !resident.characters.is_empty()
                {
                    self.selection = Some((self.page, 0, resident.characters.len() - 1));
                }
                true
            }
            _ => false,
        }
    }
    pub(super) fn activity(&self) -> crate::activity::Activity {
        use crate::activity::Activity;
        if let Some(error) = &self.error {
            Activity::Failed(error.clone())
        } else if self.bytes.is_none() {
            Activity::Inactive("Not in use")
        } else if let Some(error) = self.search.error(self.revision) {
            Activity::Failed(format!("PDF Find failed. {error}"))
        } else if !self.service_ready() || self.search.pending() {
            Activity::Running
        } else {
            Activity::Idle
        }
    }
    pub(super) fn service_state(&self) -> ServiceState {
        if let Some(error) = &self.error {
            ServiceState::Failed(error.clone())
        } else if self.service_ready() {
            ServiceState::Ready("PDFium preview ready".into())
        } else {
            ServiceState::Starting("Preparing PDFium preview".into())
        }
    }

    fn service_ready(&self) -> bool {
        self.ready()
            || (self.rendering.target().is_none()
                && self.catalog.is_some()
                && self.active_revision == self.revision)
    }

    fn release_raster(&mut self) {
        self.hover = Default::default();
        self.hit = None;
        if self.rendering.target().is_none() && self.residents.is_empty() {
            return;
        }
        // Bytes, catalog, navigation and Find belong to the document. Only
        // pixels and in-flight raster work belong to this hidden surface.
        if let Some(worker) = &self.worker {
            worker.cancel_render();
        }
        self.rendering = Rendering::default();
        self.residents.clear();
    }

    pub(super) fn ready_for(&self, bytes: Option<&Arc<[u8]>>) -> bool {
        self.ready()
            && bytes
                .zip(self.bytes.as_ref())
                .is_some_and(|(expected, displayed)| Arc::ptr_eq(expected, displayed))
    }

    pub(super) fn ready(&self) -> bool {
        self.bytes.is_some()
            && self
                .rendering
                .target()
                .is_some_and(|key| self.reusable(key) && key.scale == self.active_scale)
    }

    // Reuse at any scale: resizing is GPU geometry until the final sharp batch.
    fn reusable(&self, key: &RequestKey) -> bool {
        self.active_revision == key.revision
            && self.palette == key.palette
            && !self.residents.is_empty()
            && self.catalog.as_ref().is_some_and(|catalog| {
                key.pages.iter().all(|page| {
                    self.residents
                        .contains_key(&(*page).min(catalog.sizes.len() - 1))
                })
            })
    }

    fn missing_page_request(&self, key: &RequestKey) -> Request {
        let mut resident_pages = Vec::new();
        if self.active_revision == key.revision
            && self.active_scale == key.scale
            && self.palette == key.palette
            && let Some(catalog) = &self.catalog
        {
            resident_pages.extend(key.pages.iter().filter_map(|page| {
                let page = (*page).min(catalog.sizes.len() - 1);
                self.residents.contains_key(&page).then_some(page)
            }));
        }
        Request {
            key: key.clone(),
            bytes: self.bytes.as_ref().unwrap().clone(),
            resident_pages,
        }
    }

    fn retain_demand(&mut self, key: &RequestKey, last_page: usize) {
        self.residents.retain(|index, _| {
            key.pages
                .iter()
                .any(|page| (*page).min(last_page) == *index)
        });
    }

    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn inspected_render(&self) -> serde_json::Value {
        serde_json::json!({
            "revision": self.revision,
            "active_revision": self.active_revision,
            "source_position": self.source_position.map(|(page, point, revision)| serde_json::json!({
                "page": page, "point": [point.x, point.y], "revision": revision,
            })),
            "render_phase": self.rendering.phase(),
            "search_phase": self.search.phase(),
            "requested_scale": self.rendering.requested().map(|key| key.scale),
            "desired_scale": self.rendering.target().map(|key| key.scale),
            "active_scale": self.active_scale,
            "link_window": self.hover.inspected_window(),
            "resident_count": self.residents.len(),
            "requests": self.render_requests,
            "admissions": self.render_admissions,
            "settling": self.settling,
            "search_pending": self.search.pending(),
            "page_geometry": self.page_geometry.map(|(page, rect, interact, zoom, frame)| serde_json::json!({
                "page": page, "rect": [rect.left(), rect.top(), rect.width(), rect.height()],
                "interact": [interact.left(), interact.top(), interact.width(), interact.height()],
                "zoom": zoom, "frame": frame,
            })),
        })
    }
    #[cfg(test)]
    pub(super) fn requested_page(&self) -> Option<usize> {
        self.navigation.page()
    }

    pub(super) fn reveal_position(&mut self, page: usize, x: f32, y: f32, explicit: bool) {
        self.reveal_position_for_pdf(page, x, y, explicit, self.bytes.clone());
    }

    pub(super) fn reveal_position_for_pdf(
        &mut self,
        page: usize,
        x: f32,
        y: f32,
        explicit: bool,
        expected_pdf: Option<Arc<[u8]>>,
    ) {
        self.clear_reveal();
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        self.navigation.wait_for_position(
            page,
            egui::vec2(x, y),
            if explicit {
                PositionIntent::Manual
            } else {
                PositionIntent::Automatic
            },
            expected_pdf.clone(),
        );
        if explicit {
            self.reveal = Some(PdfReveal {
                page,
                point: egui::vec2(x, y),
                expected_pdf,
                attention: EditorAttention::arm(0),
            });
        }
    }

    pub(super) fn snapshot_reveal(&mut self, page: usize, x: f32, y: f32, elapsed: Duration) {
        self.reveal_position(page, x, y, true);
        if let Some(reveal) = self.reveal.as_mut() {
            reveal.attention = EditorAttention::snapshot(0, elapsed);
        }
    }

    pub(super) fn clear_reveal(&mut self) {
        self.reveal = None;
        self.navigation.clear_position();
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        {
            self.reveal_observation = None;
            self.source_position = None;
        }
    }

    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn inspected_reveal(&self) -> serde_json::Value {
        self.reveal_observation.clone().unwrap_or_else(|| {
            serde_json::json!({
                "active": false, "pending": self.reveal.is_some(),
            })
        })
    }

    pub(super) fn cancel_automatic_follow(&mut self) {
        if self.navigation.automatic_pending() {
            self.clear_reveal();
        }
    }

    fn apply_pending_position(&mut self) {
        let Some(pending) = self
            .navigation
            .take_ready_position(self.active_revision == self.revision, self.bytes.as_ref())
        else {
            return;
        };
        let page = pending.page;
        if let Some(size) = self
            .catalog
            .as_ref()
            .and_then(|catalog| catalog.sizes.get(page))
        {
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            {
                self.source_position = Some((page, pending.coordinate, self.active_revision));
            }
            push_history(&mut self.back, self.anchor);
            self.forward.clear();
            self.anchor = (page, (pending.coordinate.y / size[1]).clamp(0.0, 1.0));
            self.navigation.restore_point(Some(pending.coordinate));
        } else {
            self.navigation.go_to_page(page);
        }
    }
    pub(super) fn go_to_page(&mut self, page: usize) {
        self.clear_reveal();
        self.navigation.go_to_page(page);
    }

    pub(super) fn zoom(&mut self, action: PreviewZoomAction) {
        self.zoom_origin = Default::default();
        match action {
            PreviewZoomAction::Reset => self.fit = true,
            PreviewZoomAction::In => {
                self.zoom = (self.zoom * 1.2).min(8.0);
                self.fit = false;
            }
            PreviewZoomAction::Out => {
                self.zoom = (self.zoom / 1.2).max(0.15);
                self.fit = false;
            }
        }
        self.navigation.restore();
    }

    fn accept(&mut self, batch: Batch, key: &RequestKey, ui: &egui::Ui) {
        let changed = self.active_revision != key.revision;
        if changed || self.palette != key.palette {
            self.hover = links::Hover::Idle;
        }
        if changed || self.active_scale != key.scale || self.palette != key.palette {
            self.residents.clear();
        }
        if changed {
            self.selection = None;
            self.navigation.restore();
            self.layout_zoom = 0.0;
        }
        for page in batch.pages {
            let texture = ui.ctx().load_texture(
                format!("pdfium-{}-{}", key.revision, page.index),
                egui::ImageData::Color(page.image),
                egui::TextureOptions::LINEAR,
            );
            self.residents.insert(
                page.index,
                Resident {
                    texture,
                    characters: page.characters,
                    links: page.links,
                    search_matches: SearchMatches::default(),
                },
            );
        }
        // A batch completes the entire demanded region. Retaining exactly that
        // region bounds GPU memory, including pages reused from the last batch.
        self.retain_demand(key, batch.catalog.sizes.len() - 1);
        self.catalog = Some(batch.catalog);
        self.active_revision = key.revision;
        self.active_scale = key.scale;
        self.palette = key.palette;
        self.error = None;
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        {
            self.render_admissions += 1;
        }
    }

    fn prepare_path(&mut self, path: PathBuf, bytes: &Arc<[u8]>) {
        if self.bytes.is_some() && self.path != path {
            // A source jump may open a previously hidden preview. Preserve only
            // navigation bound to the incoming PDF; retire the former document.
            let matches = self.navigation.expected_matches(bytes);
            let navigation = self.navigation.transfer_pending(bytes);
            let reveal = matches.then(|| self.reveal.take()).flatten();
            *self = Self {
                navigation,
                reveal,
                ..Default::default()
            };
        }
        self.path = path;
    }

    fn update_reveal_options(
        &mut self,
        bytes: &Arc<[u8]>,
        now: Instant,
        animation: crate::settings::RevealAnimation,
    ) {
        let Some(reveal) = &self.reveal else {
            return;
        };
        if !animation.enabled
            || reveal
                .attention
                .animation
                .is_some_and(|previous| previous != animation.normalized())
        {
            // Effects preferences control feedback, never the pending SyncTeX jump.
            self.reveal = None;
        } else if reveal.obsolete(bytes, now, animation) {
            self.clear_reveal();
        }
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
        path: PathBuf,
        bytes: Arc<[u8]>,
        palette: (Color32, Color32),
        can_reveal_source: bool,
        animation: crate::settings::RevealAnimation,
    ) -> Option<String> {
        self.prepare_path(path, &bytes);
        self.hit = None;
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        {
            self.reveal_observation = None;
            self.page_geometry = None;
        }
        self.update_reveal_options(&bytes, Instant::now(), animation);
        if self
            .bytes
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(old, &bytes) && **old != *bytes)
        {
            self.revision += 1;
            self.bytes = Some(bytes.clone());
            self.rendering = Rendering::default();
            self.error = None;
            self.search.clear_pages();
            self.context_location = None;
        }
        // Adopt equal-byte Arcs so repeated frames take the pointer fast path.
        self.bytes = Some(bytes);
        let worker = self
            .worker
            .get_or_insert_with(|| Worker::start(crate::worker::RepaintTarget::current(ui.ctx())));
        worker.retarget(ui.ctx().viewport_id());
        let (reply, search) = worker.poll();
        if let Some(reply) = reply {
            self.rendering.receive(reply);
        }
        // Catalog metadata is small and needed to calculate the current fit
        // scale. Pixels wait until AFTER layout, so an old width never uploads.
        if let Some(Ok(batch)) = self.rendering.reply().map(|reply| &reply.result)
            && self
                .catalog
                .as_ref()
                .is_none_or(|old| !Arc::ptr_eq(old, &batch.catalog))
        {
            self.catalog = Some(batch.catalog.clone());
            self.layout_zoom = 0.0;
            self.zoom_origin = Default::default();
            self.navigation.restore();
        }
        self.apply_pending_position();
        if let Some(reply) = search {
            match reply.result {
                Ok(pages) => self.accept_search(reply.key, pages),
                Err(error) => {
                    self.search.accept(reply.key, self.revision, Err(error));
                }
            }
        }
        // Stale pixels may remain visible while a replacement PDF is being
        // rendered. Their coordinates must never be queried against its map.
        let can_reveal_source = can_reveal_source && self.active_revision == self.revision;
        if !can_reveal_source {
            self.context_location = None;
        }
        let mut link = None;
        let available = ui.available_rect_before_wrap();
        let mut demand = vec![self.page];
        if let Some(catalog) = self.catalog.clone() {
            let widest = catalog.sizes.iter().map(|s| s[0]).fold(1.0f32, f32::max);
            let old_zoom = self.zoom;
            let mut zoomed_tops = None;
            if self.fit {
                self.zoom = fit_width_zoom(available.width(), widest);
                if self.zoom != old_zoom {
                    self.navigation.restore();
                }
            }
            let pointer = ui.ctx().pointer_latest_pos();
            let viewer_input = self.hover.captures_input(pointer);
            let pinch = if viewer_input {
                1.
            } else {
                ui.ctx().input(|i| i.zoom_delta())
            };
            let scroll_id = pdfium_scroll_id(ui);
            if self.scroll_owner != Some(scroll_id) {
                self.scroll_owner = Some(scroll_id);
                self.zoom_origin = Default::default();
                self.navigation.restore();
            }
            if pointer.is_some_and(|p| available.contains(p)) && (pinch - 1.0).abs() > 0.001 {
                self.fit = false;
                self.zoom = (self.zoom * pinch).clamp(0.15, 8.0);
                let mut state =
                    egui::scroll_area::State::load(ui.ctx(), scroll_id).unwrap_or_default();
                if self.layout_zoom != self.zoom {
                    zoomed_tops = Some(page_tops(&catalog.sizes, self.zoom));
                }
                // ScrollArea rounds the outer origin before its content Frame
                // adds the inherited margin; page coordinates start after it.
                let margin = ui.spacing().scroll.content_margin;
                let content_origin = available.min + egui::vec2(margin.leftf(), margin.topf());
                let origin = crate::preview::ZoomOriginState {
                    document: self.revision,
                    viewport: available,
                    pointer: pointer.unwrap() - content_origin,
                    pixels_per_point: ui.ctx().pixels_per_point(),
                    zoom: old_zoom,
                    offset: state.offset,
                };
                if !self.zoom_origin.continues(&origin) || self.pinch_anchor.is_none() {
                    self.pinch_anchor = PageZoomAnchor::capture(
                        &catalog.sizes,
                        &self.tops,
                        (widest * old_zoom).max(available.width()),
                        self.zoom_origin.basis(&origin),
                        origin.pointer,
                        old_zoom,
                    );
                }
                let mut requested_offset = state.offset;
                if let Some(anchor) = self.pinch_anchor
                    && let Some(offset) = anchor.offset(
                        &catalog.sizes,
                        zoomed_tops.as_deref().unwrap_or(&self.tops),
                        (widest * self.zoom).max(available.width()),
                        origin.pointer,
                        self.zoom,
                    )
                {
                    requested_offset = offset;
                    state.offset = offset.max(Vec2::ZERO);
                }
                self.zoom_origin.record(crate::preview::ZoomOriginState {
                    zoom: self.zoom,
                    // Preserve the request so any document-edge clamp forces
                    // the next event to re-anchor from what was actually painted.
                    offset: requested_offset,
                    ..origin
                });
                state.store(ui.ctx(), scroll_id);
                // Pointer anchoring already supplies the new offset; a page
                // anchor from a prior layout must not overwrite that gesture.
                self.navigation.cancel_restore();
            }
            if self.layout_zoom != self.zoom {
                self.tops = zoomed_tops.unwrap_or_else(|| page_tops(&catalog.sizes, self.zoom));
                self.height = self.tops.last().copied().unwrap_or(0.0)
                    + catalog.sizes.last().unwrap()[1] * self.zoom
                    + PDF_PAGE_GAP;
                self.layout_zoom = self.zoom;
            }
            let width = (widest * self.zoom).max(available.width());
            let mut scroll = egui::ScrollArea::both()
                .id_salt("pdfium-scroll")
                .auto_shrink([false, false]);
            if viewer_input {
                scroll = scroll.scroll_source(egui::scroll_area::ScrollSource::NONE);
            }
            match self.navigation.take_scroll() {
                Scroll::Page(page) => {
                    scroll =
                        scroll.vertical_scroll_offset(self.tops[page.min(self.tops.len() - 1)]);
                }
                Scroll::Anchor(point) => {
                    let (page, fraction) = self.anchor;
                    let page = page.min(catalog.sizes.len() - 1);
                    let target_y = self.tops[page] + fraction * catalog.sizes[page][1] * self.zoom;
                    let offset = if let Some(point) = point {
                        let page_width = catalog.sizes[page][0] * self.zoom;
                        let target =
                            Pos2::new((width - page_width) / 2.0 + point.x * self.zoom, target_y);
                        let offset = reveal_scroll_offset(target, available.size());
                        scroll = scroll.horizontal_scroll_offset(offset.x);
                        offset.y
                    } else {
                        target_y
                    };
                    scroll = scroll.vertical_scroll_offset(offset);
                }
                Scroll::Idle => {}
            }
            let interaction_bounds =
                super::panel_handles::preview_interaction_bounds(ui, available);
            scroll.show_viewport(ui, |ui, viewport| {
                ui.set_min_size(egui::vec2(width, self.height));
                let range = visible_pages(
                    &self.tops,
                    &catalog.sizes,
                    self.zoom,
                    viewport.top(),
                    viewport.bottom(),
                );
                demand = range.clone().collect();
                // The first intersecting page can be only a sliver, especially
                // when the last page cannot scroll all the way to the top.
                // Keep the scroll anchor separate from the displayed page.
                self.page = most_visible_page(
                    range.clone(),
                    &self.tops,
                    &catalog.sizes,
                    self.zoom,
                    viewport.top(),
                    viewport.bottom(),
                );
                self.anchor = (
                    range.start,
                    (viewport.top() - self.tops[range.start])
                        / (catalog.sizes[range.start][1] * self.zoom),
                );
                for index in range {
                    let size =
                        egui::vec2(catalog.sizes[index][0], catalog.sizes[index][1]) * self.zoom;
                    let rect = Rect::from_min_size(
                        ui.min_rect().min + egui::vec2((width - size.x) / 2.0, self.tops[index]),
                        size,
                    );
                    ui.painter().rect_filled(rect, 0.0, palette.0);
                    let Some(resident) = self.residents.get_mut(&index) else {
                        continue;
                    };
                    ui.painter().image(
                        resident.texture.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    let clip = ui.clip_rect();
                    ui.set_clip_rect(clip.intersect(interaction_bounds));
                    let response = ui.interact(
                        rect,
                        ui.id().with(("pdfium-page", index)),
                        Sense::click_and_drag(),
                    );
                    ui.set_clip_rect(clip);
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    if index == self.page {
                        crate::desktop_test::observe("preview.page", &response);
                        self.page_geometry = Some((index, rect, response.interact_rect, self.zoom, ui.ctx().cumulative_frame_nr()));
                    }
                    if response.has_focus() || response.clicked() || response.drag_started() {
                        self.page_focus = Some(response.id);
                    }
                    let map = |normalized: Rect| {
                        Rect::from_min_max(
                            rect.min + normalized.min.to_vec2() * rect.size(),
                            rect.min + normalized.max.to_vec2() * rect.size(),
                        )
                    };
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    if can_reveal_source && index == self.page {
                        let visible = clip.intersect(interaction_bounds);
                        if let Some(bounds) = resident
                            .characters
                            .iter()
                            .filter(|character| {
                                !character.value.is_whitespace() && character.rect.is_finite()
                            })
                            .map(|character| map(character.rect))
                            .find(|bounds| {
                                bounds.is_positive() && visible.contains(bounds.center())
                            })
                        {
                            let mut ink = response.clone();
                            ink.interact_rect = bounds.intersect(visible);
                            crate::desktop_test::observe("preview.source_ink", &ink);
                        }
                    }
                    #[cfg(all(feature="desktop-ui-tests", target_os="macos"))]
                    for (bounds,target) in &resident.links {
                        if let LinkTarget::Page {name:Some(name),..}=target && name.starts_with("cite.") {
                            let mut citation=response.clone();
                            citation.interact_rect=map(*bounds).intersect(clip);
                            if citation.interact_rect.is_positive() { crate::desktop_test::observe("preview.link.citation",&citation); }
                        }
                    }
                    if !viewer_input && let Some(pointer)=response.hover_pos()
                        && response.hovered() && !response.dragged()
                        && let Some((i,(bounds,_)))=resident.links.iter().enumerate().find(|(_, (bounds,_))|map(*bounds).contains(pointer)) {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        self.hit=Some(links::Hit{revision:self.active_revision,page:index,link:i,rect:map(*bounds)});
                    }
                    if !viewer_input && let Some(pointer) = response.interact_pointer_pos() {
                        if can_reveal_source
                            && source_preview_jump_gesture(
                                self.trigger, response.clicked(), response.double_clicked(),
                                ui.input(|i| i.modifiers.command),
                                resident.links.iter().any(|(bounds,_)| map(*bounds).contains(pointer)),
                            )
                        {
                            let point = (pointer - rect.min) / self.zoom;
                            let id = viewport_scoped_id(ui.ctx(), "pdf-synctex");
                            ui.ctx()
                                .data_mut(|data| data.insert_temp(id, (index, point.x, point.y)));
                        }
                        if response.drag_started()
                            && let Some(char_index) = nearest_character(
                                &resident.characters,
                                (pointer - rect.min) / rect.size(),
                            )
                        {
                            self.selection = Some((index, char_index, char_index));
                            response.request_focus();
                        }
                        if response.dragged()
                            && let Some((page, _, end)) = &mut self.selection
                            && *page == index
                            && let Some(char_index) = nearest_character(
                                &resident.characters,
                                (pointer - rect.min) / rect.size(),
                            )
                        {
                            *end = char_index;
                        }
                        if response.clicked() {
                            response.request_focus();
                            self.selection = None;
                            for (bounds, target) in &resident.links {
                                if map(*bounds).contains(pointer) {
                                    match target {
                                        LinkTarget::Page{page,..} => {
                                            self.reveal = None;
                                            self.navigation.clear_position();
                                            push_history(&mut self.back, self.anchor);
                                            self.forward.clear();
                                            self.navigation.go_to_page(*page);
                                        }
                                        LinkTarget::Url(url) => link = Some(url.clone()),
                                        // Only the vetted in-workspace destination on the card is actionable.
                                        LinkTarget::Local(_) => {},
                                    }
                                }
                            }
                        }
                    }
                    for range in resident.search_matches.for_query(&resident.characters, self.search.query()) {
                        for character in &resident.characters[range.clone()] {
                            if character.rect.is_finite() {
                                ui.painter().rect_filled(
                                    map(character.rect),
                                    0.0,
                                    Color32::from_rgba_unmultiplied(240, 190, 30, 85),
                                );
                            }
                        }
                    }
                    let selected = self
                        .selection
                        .filter(|(page, _, _)| *page == index)
                        .map(|(_, a, b)| a.min(b)..=a.max(b));
                    if let Some(selected) = selected.clone() {
                        for character in &resident.characters[selected] {
                            if character.rect.is_finite() {
                                ui.painter().rect_filled(
                                    map(character.rect),
                                    0.0,
                                    Color32::from_rgba_unmultiplied(60, 130, 230, 75),
                                );
                            }
                        }
                    }
                    if self.active_revision == self.revision
                        && let Some(reveal) = self.reveal.as_mut().filter(|r| r.page == index
                            && r.expected_pdf.as_ref().is_none_or(|expected| self.bytes.as_ref()
                                .is_some_and(|bytes| Arc::ptr_eq(expected, bytes) || **expected == **bytes)))
                    {
                        let point = rect.min + reveal.point * self.zoom;
                        let target = Rect::from_center_size(point, egui::vec2(2.0, 18.0));
                        let visible = clip.intersect(interaction_bounds);
                        let active = reveal.attention.paint(ui, visible, target, animation);
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        if active && visible.contains(point)
                            && let Some(elapsed) = reveal.attention.fixed_elapsed.or_else(||
                                reveal.attention.started.map(|start| start.elapsed()))
                        {
                            self.reveal_observation = Some(serde_json::json!({
                                "active": true, "pending": false, "page": index,
                                "center": [point.x,point.y],
                                "target": [target.left(),target.top(),target.right(),target.bottom()],
                                "viewport": [visible.left(),visible.top(),visible.right(),visible.bottom()],
                                "elapsed_ms": elapsed.as_millis() as u64,
                            }));
                        }
                        if !active { self.reveal = None; }
                    }
                    if response.secondary_clicked() {
                        self.context_location = can_reveal_source
                            .then(|| {
                                PageContextLocation::capture(
                                    &response,
                                    self.revision,
                                    index,
                                    rect,
                                    self.zoom,
                                )
                            })
                            .flatten();
                    }
                    page_context_menu(
                        &response,
                        self.context_location
                            .and_then(|location| location.current(self.revision, index)),
                        &resident.characters,
                    );
                    if response.has_focus()
                        && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, egui::Key::C))
                        && let Some(selected) = selected
                    {
                        ui.ctx().copy_text(
                            resident
                                .characters
                                .iter()
                                .enumerate()
                                .filter(|(i, _)| selected.contains(i))
                                .map(|(_, c)| c.value)
                                .collect(),
                        );
                    }
                }
            });
        } else {
            show_centered_preview_message(ui, "Preparing PDF preview…", self.error.is_none());
        }

        if let Some(reveal) = &self.reveal
            && reveal.attention.fixed_elapsed.is_none()
        {
            let remaining = reveal.attention.started.map_or_else(
                || Duration::from_secs(2).saturating_sub(reveal.attention.armed_at.elapsed()),
                |started| {
                    Duration::from_millis(u64::from(animation.normalized().duration_ms))
                        .saturating_sub(started.elapsed())
                },
            );
            ui.ctx().request_repaint_after(remaining);
        }
        let key = RequestKey {
            revision: self.revision,
            pages: demand,
            scale: (self.zoom * ui.ctx().pixels_per_point() * 100.0)
                .round()
                .max(1.0) as u32,
            palette,
        };
        self.finish_frame(
            ui,
            key,
            available,
            super::panel_handles::main_panel_resizing(ui.ctx()),
        );
        link
    }

    fn finish_frame(&mut self, ui: &egui::Ui, key: RequestKey, available: Rect, resizing: bool) {
        let now = ui.input(|input| input.time);
        let physical = available.size() * ui.ctx().pixels_per_point();
        self.settle.observe(
            Geometry {
                size: [
                    physical.x.round().max(0.0) as u32,
                    physical.y.round().max(0.0) as u32,
                ],
                scale: key.scale,
            },
            resizing,
            now,
        );
        // New documents, palette changes and newly visible missing pages cannot
        // wait behind a gesture. Otherwise keep the exact same GPU textures.
        let deferred = self.reusable(&key) && self.settle.deferred(now);
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        {
            self.settling = deferred;
        }
        if deferred {
            if let Some(delay) = self.settle.wake_after(now) {
                ui.ctx().request_repaint_after(delay);
            }
        } else if self.rendering.requested() != Some(&key)
            && self.active_scale == key.scale
            && self.reusable(&key)
        {
            if self.rendering.settle_from_residents(&key) {
                self.worker.as_ref().unwrap().cancel_render();
            }
            self.retain_demand(&key, self.catalog.as_ref().unwrap().sizes.len() - 1);
            self.error = None;
        } else if let Some(reply) = self.rendering.take_reply()
            && reply.key == key
        {
            match reply.result {
                Ok(batch) => {
                    self.accept(batch, &reply.key, ui);
                    self.apply_pending_position();
                    // This frame painted the retained image. Present its sharp
                    // replacement on the next ordinary frame.
                    ui.ctx().request_repaint();
                }
                Err(error) => self.error = Some(error),
            }
        }
        if !deferred && self.rendering.request(&key) {
            self.worker
                .as_ref()
                .unwrap()
                .request(self.missing_page_request(&key));
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            {
                self.render_requests += 1;
            }
        }
        self.rendering.set_target(key);
        if let Some(search) = self.search.request(self.revision) {
            self.worker.as_ref().unwrap().search(search);
        }
    }

    fn accept_search(&mut self, key: SearchKey, pages: Vec<usize>) {
        if self.search.accept(key, self.revision, Ok(pages)) == Some(true) {
            self.find_next();
        }
    }

    fn find_next(&mut self) {
        if let Some(target) = self
            .search
            .pages()
            .iter()
            .copied()
            .find(|p| *p > self.page)
            .or_else(|| self.search.pages().first().copied())
        {
            self.navigate(target);
        }
    }

    fn navigate(&mut self, page: usize) {
        self.clear_reveal();
        push_history(&mut self.back, self.anchor);
        self.forward.clear();
        self.navigation.go_to_page(page);
    }

    pub(super) fn controls_snapshot(&self) -> super::preview_controls::Snapshot {
        super::preview_controls::Snapshot {
            focused: false,
            page: self.page,
            count: self.catalog.as_ref().map_or(0, |c| c.sizes.len()),
            zoom: self.zoom,
            back: !self.back.is_empty(),
            forward: !self.forward.is_empty(),
            outline: self
                .catalog
                .as_ref()
                .map_or_else(Vec::new, |c| c.outline.clone()),
        }
    }
    pub(super) fn controls_action(&mut self, action: super::preview_controls::Action) {
        use super::preview_controls::Action;
        match action {
            Action::Back => {
                self.clear_reveal();
                if let Some(target) = self.back.pop() {
                    push_history(&mut self.forward, self.anchor);
                    self.anchor = target;
                    self.navigation.restore();
                }
            }
            Action::Forward => {
                self.clear_reveal();
                if let Some(target) = self.forward.pop() {
                    push_history(&mut self.back, self.anchor);
                    self.anchor = target;
                    self.navigation.restore();
                }
            }
            Action::Page(page) => self.navigate(page),
            Action::ZoomIn => self.zoom(PreviewZoomAction::In),
            Action::ZoomOut => self.zoom(PreviewZoomAction::Out),
            Action::Fit => self.zoom(PreviewZoomAction::Reset),
            Action::Outline(index) => {
                if let Some((_, page)) = self.catalog.as_ref().and_then(|c| c.outline.get(index)) {
                    self.navigate(*page);
                }
            }
            Action::Find(query) => {
                if self.search.find(query) {
                    self.find_next();
                }
            }
            Action::Location(location) => {
                self.reveal_position(location.page, location.x, location.y, true)
            }
            Action::PopOut => {}
        }
    }
}

fn fit_width_zoom(available_width: f32, page_width: f32) -> f32 {
    (available_width / page_width).clamp(0.15, 8.0)
}

fn push_history(history: &mut Vec<(usize, f32)>, position: (usize, f32)) {
    if history.len() == 256 {
        history.remove(0);
    }
    history.push(position);
}

fn pdfium_scroll_id(ui: &egui::Ui) -> egui::Id {
    // ScrollArea wraps its id_salt once before Ui::make_persistent_id hashes it.
    // Loading the raw string's ID would read and update an unused scroll state.
    ui.make_persistent_id(egui::IdSalt::new("pdfium-scroll"))
}

fn page_tops(sizes: &[[f32; 2]], zoom: f32) -> Vec<f32> {
    let mut top = PDF_PAGE_GAP;
    sizes
        .iter()
        .map(|s| {
            let result = top;
            top += s[1] * zoom + PDF_PAGE_GAP;
            result
        })
        .collect()
}

/// A source point retained across one uninterrupted pinch. Reconstructing this
/// from global f32 scroll offsets on each event loses precision on distant pages.
#[derive(Clone, Copy)]
struct PageZoomAnchor {
    page: usize,
    x: f64,
    y: PageZoomY,
}

#[derive(Clone, Copy)]
enum PageZoomY {
    Above(f64),
    Within(f64),
    After(f64),
}

impl PageZoomAnchor {
    fn capture(
        sizes: &[[f32; 2]],
        tops: &[f32],
        content_width: f32,
        offset: Vec2,
        pointer: Vec2,
        zoom: f32,
    ) -> Option<Self> {
        if sizes.is_empty() || sizes.len() != tops.len() || !zoom.is_finite() || zoom <= 0.0 {
            return None;
        }
        let point_y = f64::from(offset.y) + f64::from(pointer.y);
        let page = tops
            .partition_point(|top| f64::from(*top) <= point_y)
            .saturating_sub(1)
            .min(sizes.len() - 1);
        let local_y = point_y - f64::from(tops[page]);
        let height = f64::from(sizes[page][1] * zoom);
        let y = if point_y < f64::from(tops[0]) {
            PageZoomY::Above(point_y)
        } else if local_y <= height {
            PageZoomY::Within(local_y / f64::from(zoom))
        } else {
            PageZoomY::After(local_y - height)
        };
        let left = f64::from((content_width - sizes[page][0] * zoom) * 0.5);
        Some(Self {
            page,
            x: (f64::from(offset.x) + f64::from(pointer.x) - left) / f64::from(zoom),
            y,
        })
    }

    /// Preserve exact layout tops and fixed gutters, rounding only when the
    /// final offset is stored in egui's f32 ScrollArea state.
    fn offset(
        self,
        sizes: &[[f32; 2]],
        tops: &[f32],
        content_width: f32,
        pointer: Vec2,
        zoom: f32,
    ) -> Option<Vec2> {
        if sizes.len() != tops.len() || !zoom.is_finite() || zoom <= 0.0 {
            return None;
        }
        let size = sizes.get(self.page)?;
        let top = f64::from(tops[self.page]);
        let y = match self.y {
            PageZoomY::Above(point) => point,
            PageZoomY::Within(point) => top + point * f64::from(zoom),
            PageZoomY::After(distance) => top + f64::from(size[1] * zoom) + distance,
        };
        let left = f64::from((content_width - size[0] * zoom) * 0.5);
        Some(egui::vec2(
            (left + self.x * f64::from(zoom) - f64::from(pointer.x)) as f32,
            (y - f64::from(pointer.y)) as f32,
        ))
    }
}

fn visible_pages(
    tops: &[f32],
    sizes: &[[f32; 2]],
    zoom: f32,
    top: f32,
    bottom: f32,
) -> std::ops::Range<usize> {
    let first = tops
        .partition_point(|p| *p < top)
        .saturating_sub(1)
        .min(tops.len() - 1);
    let first = if tops[first] + sizes[first][1] * zoom < top {
        (first + 1).min(tops.len() - 1)
    } else {
        first
    };
    first
        ..tops
            .partition_point(|p| *p <= bottom)
            .max(first + 1)
            .min(tops.len())
}

fn most_visible_page(
    range: std::ops::Range<usize>,
    tops: &[f32],
    sizes: &[[f32; 2]],
    zoom: f32,
    top: f32,
    bottom: f32,
) -> usize {
    let mut page = range.start;
    let mut largest = 0.0;
    for index in range {
        let visible =
            (bottom.min(tops[index] + sizes[index][1] * zoom) - top.max(tops[index])).max(0.0);
        if visible > largest {
            page = index;
            largest = visible;
        }
    }
    page
}

fn nearest_character(chars: &[Character], point: Vec2) -> Option<usize> {
    chars
        .iter()
        .enumerate()
        .filter(|(_, c)| c.rect.is_finite())
        .min_by(|(_, a), (_, b)| {
            a.rect
                .distance_to_pos(point.to_pos2())
                .total_cmp(&b.rect.distance_to_pos(point.to_pos2()))
        })
        .map(|(index, _)| index)
}

fn matching_characters(chars: &[Character], query: &str) -> Vec<std::ops::Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    let mut text = String::new();
    let mut indices = Vec::new();
    for (index, c) in chars.iter().enumerate() {
        for lower in c.value.to_lowercase() {
            text.push(lower);
            indices.extend(std::iter::repeat_n(index, lower.len_utf8()));
        }
    }
    text.match_indices(&query.to_lowercase())
        .map(|(offset, matched)| indices[offset]..indices[offset + matched.len() - 1] + 1)
        .collect()
}

impl EditorApp {
    pub(super) fn clear_pdf_views(&mut self) {
        self.pdfium_preview = Default::default();
        self.pdfium_asset = Default::default();
    }

    pub(super) fn release_hidden_pdfium_rasters(&mut self) {
        use workspace_view::ContentView;

        let content = (!self.bottom_panel.is_maximized()).then(|| {
            workspace_view::content_view(
                self.tabs.is_empty(),
                self.document().kind(),
                self.source_preview_available(),
                self.view_mode,
                self.preview_source_popped_out(),
            )
        });
        let source_visible = self.preview_source_popped_out()
            || matches!(
                content,
                Some(ContentView::SplitSource | ContentView::SplitAsset | ContentView::Preview)
            );
        let asset_visible = self.preview_asset_popped_out()
            || matches!(content, Some(ContentView::Asset | ContentView::SplitAsset));

        if !source_visible || !self.pdfium_preview_requested() {
            self.pdfium_preview.release_raster();
        }
        if !asset_visible || !self.pdfium_asset_requested() {
            self.pdfium_asset.release_raster();
        }
    }

    pub(super) fn pdfium_preview_requested(&self) -> bool {
        self.version_history
            .as_ref()
            .is_some_and(|history| history.preview_pdf().is_some())
            || self.preview_status_snapshot().effective_backend
                == crate::preview::PreviewBackend::Pdfium
    }
    pub(super) fn pdfium_asset_requested(&self) -> bool {
        self.document().kind() == DocumentKind::Pdf
    }
    pub(super) fn pdfium_source_jump_available(
        &self,
        asset: bool,
        path: &Path,
        bytes: &Arc<[u8]>,
    ) -> bool {
        !asset
            && !self
                .version_history
                .as_ref()
                .is_some_and(|history| history.preview_pdf().is_some())
            && self.preview_document_kind() == DocumentKind::Tex
            && self.tex_tools.synctex.is_some()
            && self.synctex.artifact.as_ref().is_some_and(|artifact| {
                artifact.path == path
                    && Some(artifact.key) == self.preview.content.artifact_key()
                    && (Arc::ptr_eq(&artifact.pdf, bytes)
                        || artifact.pdf.as_ref() == bytes.as_ref())
            })
    }

    pub(super) fn show_pdfium_view(&mut self, ui: &mut egui::Ui, asset: bool) {
        // History owns these bytes separately from the live preview. Closing
        // the comparison restores its previous artifact and backend untouched.
        let historical = if asset {
            None
        } else {
            self.version_history
                .as_ref()
                .and_then(|history| history.preview_pdf())
                .map(|(path, bytes)| (path.to_owned(), bytes.clone()))
        };
        let viewport = ui.available_rect_before_wrap();
        let target = if asset {
            let key = self.document().key();
            self.preview_controls.asset_available = Some((key, viewport));
            preview_controls::Target::Asset(key)
        } else {
            self.preview_controls.available = Some(viewport);
            preview_controls::Target::Source
        };
        let path = if asset {
            self.document().path().clone().unwrap_or_default()
        } else if let Some((path, _)) = &historical {
            path.clone()
        } else {
            self.preview_document_path()
        };
        let preview = if asset {
            &self.asset_preview
        } else {
            &self.preview
        };
        let Some(bytes) = historical
            .as_ref()
            .map(|(_, bytes)| bytes.clone())
            .or_else(|| preview.content.pdf().cloned())
        else {
            show_centered_preview_message(
                ui,
                if self.compilation_paused {
                    "Preview paused"
                } else {
                    "Waiting for a PDF…"
                },
                !self.compilation_paused
                    && preview.status != PreviewStatus::Error
                    && self.compile_indicator_spinning(),
            );
            return;
        };
        let palette = self.preview_palette(ui.ctx(), preview.render_dark());
        let can_reveal_source = self.pdfium_source_jump_available(asset, &path, &bytes);
        let source_popped_out = self.preview_source_popped_out();
        let animation = self.settings.preview_reveal_animation;
        let view = if asset {
            &mut self.pdfium_asset
        } else {
            &mut self.pdfium_preview
        };
        view.trigger = self.settings.preview_source_trigger;
        if std::mem::take(&mut view.controls_open) {
            self.preview_controls.select(target);
            self.preview_controls.open = true;
            self.preview_controls.focus_find = true;
        }
        if let Some(link) = ui
            .push_id(
                if asset {
                    "pdfium-asset"
                } else {
                    "pdfium-preview"
                },
                |ui| view.show(ui, path, bytes, palette, can_reveal_source, animation),
            )
            .inner
            && crate::pdfium::safe_url(&link)
            && self.web_link_sender.send(link).is_ok()
        {
            self.browser_repaint.request_repaint();
        }
        if view.has_focus(ui.ctx()) {
            self.explorer.set_focused_section(None);
        }
        if let Some(stroke) = theme::panel_interaction_stroke(
            ui.visuals(),
            ui.rect_contains_pointer(viewport),
            view.has_focus(ui.ctx()),
        ) {
            ui.painter()
                .rect_stroke(viewport, 0.0, stroke, egui::StrokeKind::Inside);
        }
        if matches!(view.hover, links::Hover::Open(..))
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, egui::Key::Escape))
        {
            view.hover = links::Hover::Idle;
            view.hit = None;
        }
        // egui clears widget focus at the beginning of an Escape frame.
        // Consult the previous owner as well, before routing Escape to source.
        if !asset
            && ui.input(|i| i.focused)
            && view
                .page_focus
                .is_some_and(|id| ui.memory(|m| m.has_focus(id) || m.had_focus_last_frame(id)))
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, egui::Key::Escape))
        {
            // Resolve the source editor in its document callback, including
            // when this viewer is hosted in the detached preview window.
            self.preview_controls.return_to_editor = true;
            let owner = if source_popped_out {
                ui.ctx().parent_viewport_id()
            } else {
                ui.ctx().viewport_id()
            };
            ui.ctx().request_repaint_of(owner);
        }
        let id = viewport_scoped_id(ui.ctx(), "pdf-synctex");
        let location = ui
            .ctx()
            .data_mut(|data| data.remove_temp::<(usize, f32, f32)>(id));
        self.show_pdf_link_preview(ui, asset, viewport, can_reveal_source, historical.is_none());
        if can_reveal_source && let Some((page, x, y)) = location {
            self.request_synctex(crate::synctex::Query::Page { page, x, y }, false);
        }
    }
}

#[cfg(test)]
#[path = "pdfium_view_perf.rs"]
mod perf;

#[cfg(test)]
#[path = "pdfium_resize_tests.rs"]
mod resize_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_jump_requires_the_matching_compiled_tex_map_and_binary() {
        let context = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("source.tex");
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        app.document_mut().replace_loaded_unprojected(
            "Text".into(),
            path.clone(),
            DocumentKind::Tex,
            None,
        );
        let bytes: Arc<[u8]> = Arc::from(&b"compiled PDF"[..]);
        let key = ArtifactKey {
            revision: 3,
            generation: 5,
        };
        app.preview.accept_artifact(key, bytes.clone());
        app.tex_tools.synctex = Some(directory.path().join("synctex"));
        assert!(!app.pdfium_source_jump_available(false, &path, &bytes));
        app.synctex.artifact = Some(super::super::synctex::VersionedMap {
            path: path.clone(),
            key,
            map: Arc::new(crate::synctex::Artifact {
                data: Arc::from(&b"source map"[..]),
                compressed: false,
                root: directory.path().into(),
                mirror: directory.path().join("mirror"),
            }),
            pdf: bytes.clone(),
        });
        assert!(app.pdfium_source_jump_available(false, &path, &bytes));
        assert!(app.pdfium_source_jump_available(false, &path, &Arc::from(bytes.as_ref())));
        assert!(!app.pdfium_source_jump_available(true, &path, &bytes));
        assert!(!app.pdfium_source_jump_available(false, &path.with_extension("pdf"), &bytes));
        assert!(!app.pdfium_source_jump_available(false, &path, &Arc::from(&b"old PDF"[..])));
        app.tex_tools.synctex = None;
        assert!(!app.pdfium_source_jump_available(false, &path, &bytes));
        app.tex_tools.synctex = Some(directory.path().join("synctex"));
        app.preview.accept_artifact(
            ArtifactKey {
                generation: 6,
                ..key
            },
            bytes.clone(),
        );
        assert!(!app.pdfium_source_jump_available(false, &path, &bytes));
        app.preview.accept_artifact(key, bytes.clone());
        app.document_mut().replace_loaded_unprojected(
            "Text".into(),
            path.with_extension("typ"),
            DocumentKind::Typst,
            None,
        );
        assert!(!app.pdfium_source_jump_available(false, &path, &bytes));
    }

    #[test]
    fn page_context_locations_reject_other_pages_and_replaced_pdfs() {
        let location = PageContextLocation {
            revision: 7,
            page: 2,
            point: egui::vec2(20.0, 30.0),
        };
        assert_eq!(location.current(7, 2), Some(location));
        assert_eq!(location.current(8, 2), None);
        assert_eq!(location.current(7, 3), None);
    }

    #[test]
    fn pending_pdf_or_lost_source_capability_flushes_the_context_location() {
        let context = egui::Context::default();
        for (active_revision, allowed) in [(1, true), (2, false)] {
            let bytes: Arc<[u8]> = Arc::from(&b"prepared PDF"[..]);
            let path = PathBuf::from("source.tex");
            let mut view = PdfiumView {
                worker: Some(Worker::idle_for_tests()),
                path: path.clone(),
                bytes: Some(bytes.clone()),
                revision: 2,
                active_revision,
                context_location: Some(PageContextLocation {
                    revision: active_revision,
                    page: 0,
                    point: egui::vec2(20.0, 30.0),
                }),
                ..Default::default()
            };
            context
                .run_ui(Default::default(), |ui| {
                    view.show(
                        ui,
                        path.clone(),
                        bytes.clone(),
                        (Color32::WHITE, Color32::BLACK),
                        allowed,
                        crate::settings::RevealAnimation::default(),
                    );
                })
                .drop_without_applying_deltas();
            assert!(view.context_location.is_none());
        }
    }

    #[test]
    fn reveal_in_source_uses_the_original_right_click_after_the_pointer_moves() {
        use egui_kittest::{Harness, kittest::Queryable as _};
        struct Menu {
            location: Option<PageContextLocation>,
            page: Rect,
        }
        let mut harness = Harness::builder()
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(30)
            .with_size(egui::vec2(600.0, 500.0))
            .build_ui_state(
                |ui, state: &mut Menu| {
                    let response =
                        ui.allocate_response(egui::vec2(400.0, 360.0), Sense::click_and_drag());
                    state.page = response.rect;
                    if response.secondary_clicked() {
                        state.location =
                            PageContextLocation::capture(&response, 7, 2, response.rect, 2.0);
                    }
                    page_context_menu(
                        &response,
                        state.location.and_then(|location| location.current(7, 2)),
                        &[],
                    );
                },
                Menu {
                    location: None,
                    page: Rect::NOTHING,
                },
            );
        harness.run();
        let point = harness.state().page.min + egui::vec2(80.0, 120.0);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerMoved(point));
            harness.event(egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            harness.run();
        }
        assert_eq!(
            harness.state().location.unwrap().point,
            egui::vec2(40.0, 60.0)
        );
        let _ = harness.get_by_label("Copy page text");
        let row = harness.get_by_label("Reveal in Source").rect().center();
        assert_ne!(row, point);
        harness.event(egui::Event::PointerMoved(row));
        harness.run();
        harness.get_by_label("Reveal in Source").click();
        harness.run();
        let id = viewport_scoped_id(&harness.ctx, "pdf-synctex");
        assert_eq!(
            harness
                .ctx
                .data_mut(|data| data.remove_temp::<(usize, f32, f32)>(id)),
            Some((2, 40.0, 60.0)),
        );
    }

    #[test]
    fn page_context_menu_without_a_source_map_still_allows_copy() {
        use egui_kittest::{Harness, kittest::Queryable as _};
        let mut harness = Harness::builder()
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(30)
            .with_size(egui::vec2(600.0, 500.0))
            .build_ui(|ui| {
                let response =
                    ui.allocate_response(egui::vec2(400.0, 360.0), Sense::click_and_drag());
                page_context_menu(&response, None, &[]);
            });
        harness.run();
        let point = egui::pos2(80.0, 120.0);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerMoved(point));
            harness.event(egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            harness.run();
        }
        let _ = harness.get_by_label("Copy page text");
        assert!(harness.query_by_label("Reveal in Source").is_none());
    }

    #[test]
    fn source_position_waits_for_the_new_pdfs_dimensions() {
        let mut view = PdfiumView {
            revision: 2,
            active_revision: 1,
            catalog: Some(Arc::new(Catalog {
                sizes: vec![[400.0, 100.0]],
                outline: vec![],
            })),
            ..Default::default()
        };
        view.reveal_position_for_pdf(0, 0.0, 50.0, true, None);
        view.apply_pending_position();
        assert!(view.navigation.pending_position().is_some());
        assert_eq!(view.anchor, (0, 0.0));
        view.active_revision = 2;
        view.catalog = Some(Arc::new(Catalog {
            sizes: vec![[400.0, 200.0]],
            outline: vec![],
        }));
        view.apply_pending_position();
        assert!(view.navigation.pending_position().is_none());
        assert_eq!(view.anchor, (0, 0.25));
        assert!(view.navigation.restoring());
    }

    #[test]
    fn automatic_source_follow_keeps_text_above_its_baseline_inside_the_viewport() {
        let context = egui::Context::default();
        let mut view = PdfiumView {
            path: PathBuf::from("main.tex"),
            worker: Some(Worker::idle_for_tests()),
            catalog: Some(Arc::new(Catalog {
                sizes: vec![[400.0, 1000.0]; 3],
                outline: vec![],
            })),
            fit: false,
            ..Default::default()
        };
        // Repeated accepted PDFs, different pages and scales: automatic
        // navigation must leave context above the SyncTeX text baseline.
        for (revision, page, zoom) in [(1, 1, 1.0), (2, 2, 1.5), (3, 0, 0.75)] {
            let bytes: Arc<[u8]> = Arc::from([revision as u8]);
            view.bytes = Some(bytes.clone());
            view.revision = revision;
            view.active_revision = revision;
            view.zoom = zoom;
            view.reveal_position_for_pdf(page, 180.0, 400.0, false, Some(bytes.clone()));
            context
                .run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 300.0))),
                        ..Default::default()
                    },
                    |ui| {
                        view.show(
                            ui,
                            PathBuf::from("main.tex"),
                            bytes.clone(),
                            (Color32::WHITE, Color32::BLACK),
                            true,
                            Default::default(),
                        );
                    },
                )
                .drop_without_applying_deltas();
            let offset = egui::scroll_area::State::load(&context, view.scroll_owner.unwrap())
                .unwrap()
                .offset;
            let baseline_y = view.tops[page] + 400.0 * zoom - offset.y;
            assert!(
                (24.0..270.0).contains(&baseline_y),
                "automatic follow clipped its text: baseline={baseline_y}, scroll={offset:?}"
            );
            assert!(
                view.reveal.is_none(),
                "automatic following must stay silent"
            );
            assert!(view.navigation.pending_position().is_none());
        }
    }

    #[test]
    fn explicit_pdf_reveal_keeps_both_coordinates_and_automatic_follow_is_silent() {
        let mut view = PdfiumView::default();
        view.reveal_position(2, 125.0, 360.0, true);
        let reveal = view.reveal.as_ref().unwrap();
        assert_eq!(reveal.page, 2);
        assert_eq!(reveal.point, egui::vec2(125.0, 360.0));
        assert_eq!(view.navigation.point(), Some(reveal.point));
        assert!(reveal.attention.started.is_none());
        view.reveal_position(2, 200.0, 400.0, false);
        assert!(view.reveal.is_none());
        assert_eq!(view.navigation.point(), Some(egui::vec2(200.0, 400.0)));
        assert_eq!(view.navigation.pending_position(), Some((2, 400.0)));
        view.reveal_position(0, f32::NAN, 10.0, true);
        assert!(view.reveal.is_none());
    }

    #[test]
    fn disabling_follow_cancels_only_automatic_positions_waiting_for_pdf_dimensions() {
        for explicit in [true, false] {
            let mut view = PdfiumView::default();
            let next: Arc<[u8]> = Arc::from([2u8]);
            view.reveal_position_for_pdf(1, 80.0, 400.0, explicit, Some(next));
            view.cancel_automatic_follow();
            assert_eq!(view.navigation.pending_position().is_some(), explicit);
            assert_eq!(view.navigation.point().is_some(), explicit);
            assert_eq!(view.navigation.expected_pdf().is_some(), explicit);
            assert_eq!(view.reveal.is_some(), explicit);
        }
    }

    #[test]
    fn pending_synctex_position_waits_for_its_exact_pdf_before_using_dimensions() {
        let expected: Arc<[u8]> = Arc::from([2u8]);
        let mut view = PdfiumView {
            bytes: Some(Arc::from([1u8])),
            revision: 1,
            active_revision: 1,
            catalog: Some(Arc::new(Catalog {
                sizes: vec![[400.0, 100.0]],
                outline: vec![],
            })),
            ..Default::default()
        };
        for explicit in [true, false] {
            view.reveal_position_for_pdf(0, 80.0, 50.0, explicit, Some(expected.clone()));
            view.apply_pending_position();
            assert_eq!(view.navigation.pending_position(), Some((0, 50.0)));
            assert_eq!(view.anchor, (0, 0.0));
        }
        view.bytes = Some(expected);
        view.catalog = Some(Arc::new(Catalog {
            sizes: vec![[400.0, 200.0]],
            outline: vec![],
        }));
        view.apply_pending_position();
        assert_eq!(view.anchor, (0, 0.25));
        assert!(view.navigation.expected_pdf().is_none());
    }

    #[test]
    fn pdf_beacons_expire_without_their_page_being_painted_and_frozen_targets_cannot_cross_pdfs() {
        let bytes: Arc<[u8]> = Arc::from([1u8]);
        let other: Arc<[u8]> = Arc::from([2u8]);
        let now = Instant::now();
        let mut reveal = PdfReveal {
            page: 0,
            point: Vec2::ZERO,
            expected_pdf: Some(bytes.clone()),
            attention: EditorAttention::arm(0),
        };
        assert!(
            !reveal.obsolete(&other, now, crate::settings::RevealAnimation::default()),
            "wait for the intended PDF to arrive"
        );
        reveal.attention.started = Some(now);
        assert!(!reveal.obsolete(
            &bytes,
            now + Duration::from_millis(899),
            crate::settings::RevealAnimation::default()
        ));
        assert!(reveal.obsolete(
            &bytes,
            now + super::super::reveal::DURATION,
            crate::settings::RevealAnimation::default()
        ));
        assert!(reveal.obsolete(&other, now, crate::settings::RevealAnimation::default()));
        reveal.attention = EditorAttention::snapshot(0, Duration::from_millis(300));
        assert!(!reveal.obsolete(
            &bytes,
            now + Duration::from_secs(10),
            crate::settings::RevealAnimation::default()
        ));
        assert!(reveal.obsolete(&other, now, crate::settings::RevealAnimation::default()));
    }

    #[test]
    fn reveal_scroll_offsets_keep_the_destination_visible_at_page_edges() {
        let viewport = Vec2::new(400.0, 300.0);
        assert_eq!(
            reveal_scroll_offset(Pos2::new(10.0, 20.0), viewport),
            Vec2::ZERO
        );
        let offset = reveal_scroll_offset(Pos2::new(640.0, 750.0), viewport);
        assert_eq!(offset.x, 440.0);
        assert!((offset.y - 635.4).abs() < 0.001);
    }

    #[test]
    fn disabled_or_changed_pdf_feedback_keeps_the_pending_navigation() {
        let bytes: Arc<[u8]> = Arc::from([1u8]);
        for animation in [
            crate::settings::RevealAnimation {
                enabled: false,
                ..Default::default()
            },
            crate::settings::RevealAnimation {
                style: crate::settings::RevealStyle::Pulse,
                ..Default::default()
            },
        ] {
            let mut view = PdfiumView {
                bytes: Some(bytes.clone()),
                ..Default::default()
            };
            view.reveal_position(2, 640.0, 750.0, true);
            let point = view.navigation.point().unwrap();
            let viewport = Vec2::new(400.0, 300.0);
            let expected_offset =
                reveal_scroll_offset(Pos2::new(point.x, 2000.0 + point.y), viewport);
            view.reveal.as_mut().unwrap().attention.animation = Some(Default::default());
            view.update_reveal_options(&bytes, Instant::now(), animation);
            assert!(view.reveal.is_none());
            assert_eq!(view.navigation.pending_position(), Some((2, 750.0)));
            assert!(view.navigation.expected_pdf().is_some());
            assert_eq!(view.navigation.point(), Some(point));
            view.catalog = Some(Arc::new(Catalog {
                sizes: vec![[800.0, 1000.0]; 3],
                outline: vec![],
            }));
            view.apply_pending_position();
            assert_eq!(view.anchor, (2, 0.75));
            let retained = view.navigation.point().unwrap();
            let actual_offset = reveal_scroll_offset(
                Pos2::new(retained.x, 2000.0 + view.anchor.1 * 1000.0),
                viewport,
            );
            assert_eq!(actual_offset, expected_offset);
            assert_eq!(actual_offset, egui::vec2(440.0, 2635.4));
        }
    }

    #[test]
    fn configured_pdf_duration_expires_offscreen_and_cancels_stale_navigation() {
        let bytes: Arc<[u8]> = Arc::from([1u8]);
        let mut view = PdfiumView {
            bytes: Some(bytes.clone()),
            ..Default::default()
        };
        view.reveal_position(2, 40.0, 50.0, true);
        let now = Instant::now();
        view.reveal.as_mut().unwrap().attention.started = Some(now);
        let animation = crate::settings::RevealAnimation {
            duration_ms: 1500,
            ..Default::default()
        };
        view.update_reveal_options(&bytes, now + Duration::from_millis(1499), animation);
        assert!(view.reveal.is_some());
        view.update_reveal_options(&bytes, now + Duration::from_millis(1500), animation);
        assert!(view.reveal.is_none());
        assert!(view.navigation.pending_position().is_none());
    }

    #[test]
    fn latest_navigation_cancels_pending_reveal_coordinates_and_animation() {
        let mut view = PdfiumView::default();
        for history in [true, false] {
            view.reveal_position(2, 30.0, 40.0, true);
            if history {
                view.navigate(5);
            } else {
                view.go_to_page(5);
            }
            assert!(view.reveal.is_none());
            assert!(view.navigation.pending_position().is_none());
            assert!(view.navigation.point().is_none());
            view.apply_pending_position();
            assert_eq!(view.navigation.page(), Some(5));
        }
        view.reveal_position(2, 30.0, 40.0, true);
        view.clear_reveal();
        assert!(view.navigation.pending_position().is_none());
    }

    #[test]
    fn first_frame_of_a_new_pdf_preserves_only_a_jump_bound_to_that_pdf() {
        for matching in [true, false] {
            let next: Arc<[u8]> = Arc::from([2u8]);
            let mut view = PdfiumView {
                path: PathBuf::from("a.pdf"),
                bytes: Some(Arc::from([1u8])),
                ..Default::default()
            };
            view.reveal_position_for_pdf(
                2,
                40.0,
                50.0,
                true,
                Some(if matching {
                    next.clone()
                } else {
                    Arc::from([3u8])
                }),
            );
            view.prepare_path(PathBuf::from("b.pdf"), &next);
            assert_eq!(view.reveal.is_some(), matching);
            assert_eq!(view.navigation.pending_position().is_some(), matching);
            assert_eq!(
                view.navigation.point(),
                matching.then_some(egui::vec2(40.0, 50.0))
            );
            assert!(view.bytes.is_none());
        }
    }

    #[test]
    fn fit_width_uses_the_whole_preview_width() {
        assert_eq!(fit_width_zoom(600.0, 400.0) * 400.0, 600.0);
    }

    #[test]
    fn page_navigation_retains_a_back_stack() {
        let mut view = PdfiumView {
            anchor: (2, 0.4),
            ..Default::default()
        };
        view.navigate(6);
        assert_eq!(view.back, vec![(2, 0.4)]);
        assert_eq!(view.navigation.page(), Some(6));
        assert!(view.forward.is_empty());
    }

    #[test]
    fn navigation_history_is_bounded() {
        let mut history = Vec::new();
        for page in 0..300 {
            push_history(&mut history, (page, 0.0));
        }
        assert_eq!(history.len(), 256);
        assert_eq!(history.first().unwrap().0, 44);
        assert_eq!(history.last().unwrap().0, 299);
    }
    #[test]
    fn demand_only_intersects_visible_region_and_clamps_after_shrink() {
        let sizes = vec![[420.0, 550.0]; 240];
        let tops = page_tops(&sizes, 1.0);
        assert_eq!(
            visible_pages(&tops, &sizes, 1.0, tops[120] + 10.0, tops[120] + 700.0),
            120..122
        );
        assert_eq!(
            visible_pages(&tops[..1], &sizes[..1], 1.0, 90000.0, 90700.0),
            0..1
        );
    }
    #[test]
    fn current_page_ignores_a_previous_page_sliver_at_the_document_end() {
        let sizes = vec![[200.0, 200.0]; 3];
        let tops = page_tops(&sizes, 1.0);
        assert_eq!(most_visible_page(1..3, &tops, &sizes, 1.0, 400.0, 648.0), 2);
        assert_eq!(most_visible_page(0..2, &tops, &sizes, 1.0, 12.0, 250.0), 0);
        // Ties choose the earlier page and page sizing need not be uniform.
        assert_eq!(most_visible_page(0..2, &tops, &sizes, 1.0, 12.0, 424.0), 0);
        let mixed = [[200.0, 100.0], [200.0, 300.0]];
        let tops = page_tops(&mixed, 2.0);
        assert_eq!(most_visible_page(0..2, &tops, &mixed, 2.0, 180.0, 600.0), 1);
    }

    #[test]
    fn text_hit_testing_ignores_missing_bounds() {
        let chars = vec![
            Character {
                value: '\n',
                rect: Rect::NOTHING,
            },
            Character {
                value: 'x',
                rect: Rect::from_min_max(Pos2::ZERO, egui::pos2(0.1, 0.1)),
            },
        ];
        assert_eq!(nearest_character(&chars, Vec2::ZERO), Some(1));
    }
    #[test]
    fn unchanged_pdf_search_repaints_reuse_match_ranges() {
        let characters = "É İ xyz É"
            .chars()
            .map(|value| Character {
                value,
                rect: Rect::NOTHING,
            })
            .collect::<Vec<_>>();
        let mut matches = SearchMatches::default();
        assert!(matches.for_query(&characters, &Arc::from("")).is_empty());
        assert_eq!(matches.rebuilds, 0, "closed Find needs no page scan");
        for _ in 0..1000 {
            assert_eq!(
                matches.for_query(&characters, &Arc::from("é")),
                &[0..1, 8..9]
            );
        }
        assert_eq!(
            matches.rebuilds, 1,
            "animation and scroll frames must reuse unchanged page matches"
        );
        let shared_query: Arc<str> = Arc::from("é");
        assert_eq!(matches.for_query(&characters, &shared_query), &[0..1, 8..9]);
        assert!(
            Arc::ptr_eq(&matches.query, &shared_query),
            "resident pages must share query storage"
        );
        assert_eq!(
            matches.for_query(&characters, &Arc::from("i")),
            std::slice::from_ref(&(2..3))
        );
        assert_eq!(matches.rebuilds, 2);
        assert!(matches.for_query(&characters, &Arc::from("")).is_empty());
        assert_eq!(matches.rebuilds, 3);
        let mut replacement = SearchMatches::default();
        assert!(
            replacement.for_query(&[], &Arc::from("i")).is_empty(),
            "new resident pages must not inherit the former text's matches"
        );
    }

    #[test]
    fn search_handles_unicode_case_expansion_and_byte_indices() {
        let chars = "É İ xyz É"
            .chars()
            .map(|value| Character {
                value,
                rect: Rect::NOTHING,
            })
            .collect::<Vec<_>>();
        assert_eq!(matching_characters(&chars, "é"), vec![0..1, 8..9]);
        assert_eq!(matching_characters(&chars, "i"), vec![2..3]);
        assert!(matching_characters(&chars, "").is_empty());
    }

    #[test]
    #[ignore = "requires the bundled PDFium library"]
    fn native_view_retains_pixels_during_updates_and_errors() {
        let context = egui::Context::default();
        let mut view = PdfiumView::default();
        let red: Arc<[u8]> = crate::pdf::test_pdf().into();
        let green: Arc<[u8]> = String::from_utf8(red.to_vec())
            .unwrap()
            .replace("1 0 0 rg", "0 1 0 rg")
            .into_bytes()
            .into();
        let draw = |view: &mut PdfiumView, bytes: Arc<[u8]>| {
            context
                .run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            egui::vec2(900.0, 700.0),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        view.show(
                            ui,
                            PathBuf::from("fixture.pdf"),
                            bytes.clone(),
                            (Color32::WHITE, Color32::BLACK),
                            false,
                            crate::settings::RevealAnimation::default(),
                        );
                    },
                )
                .drop_without_applying_deltas();
        };
        draw(&mut view, red);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !view.ready() || view.active_scale != view.rendering.requested().unwrap().scale {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
            let bytes = view.bytes.clone().unwrap();
            draw(&mut view, bytes);
        }
        let old_id = view.residents[&0].texture.id();
        assert!(view.ready_for(view.bytes.as_ref()));
        assert!(
            !view.ready_for(Some(&green)),
            "new artifacts must wait before capture"
        );
        draw(&mut view, green.clone());
        assert_eq!(view.residents[&0].texture.id(), old_id);
        while !view.ready() {
            assert!(Instant::now() < deadline);
            assert!(!view.residents.is_empty());
            std::thread::sleep(Duration::from_millis(2));
            draw(&mut view, green.clone());
        }
        assert!(view.ready_for(Some(&green)));
        let good_id = view.residents[&0].texture.id();
        assert_ne!(good_id, old_id);
        let bad: Arc<[u8]> = Arc::from(&b"not a PDF"[..]);
        draw(&mut view, bad.clone());
        while view.error.is_none() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
            draw(&mut view, bad.clone());
        }
        assert_eq!(view.residents[&0].texture.id(), good_id);
    }
}
