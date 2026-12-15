//! A temporary camera over one destination page. Its input and pixels never
//! change the document's zoom, history, selection or visible-page demand.
use super::*;

const MAX_ZOOM: f32 = 6.;
const MAX_EDGE: u32 = 2560;

struct Camera {
    home: Rect,
    visible: Rect,
}

impl Camera {
    fn new(home: Rect) -> Self {
        Self {
            home,
            visible: home,
        }
    }

    fn move_to(&mut self, origin: Pos2, size: Vec2) {
        let max = (Vec2::splat(1.) - size).max(Vec2::ZERO);
        self.visible = Rect::from_min_size(origin.clamp(Pos2::ZERO, max.to_pos2()), size);
    }

    fn zoom(&mut self, factor: f32, anchor: Vec2) {
        if !factor.is_finite() || factor <= 0. {
            return;
        }
        let zoom = (factor / self.visible.width()).clamp(1., MAX_ZOOM);
        let size = self.home.size() / zoom;
        self.move_to(
            self.visible.min
                + (self.visible.size() - size) * anchor.clamp(Vec2::ZERO, Vec2::splat(1.)),
            size,
        );
    }

    fn pan(&mut self, movement: Vec2) {
        self.move_to(
            self.visible.min - movement * self.visible.size(),
            self.visible.size(),
        );
    }
}

struct Source {
    bytes: Arc<[u8]>,
    page: usize,
    palette: (Color32, Color32),
}

// Keep the resident texture visible while refining it. Only one bounded
// raster may be requested for a hover, even during a continuous gesture.
enum Detail {
    Available(Source),
    Rendering(LatestJob<egui::ColorImage>),
    Finished,
}

pub(super) struct Viewer {
    camera: Camera,
    aspect: f32,
    texture: Option<egui::TextureHandle>,
    detail: Detail,
    pub(super) dragging: bool,
}

impl Viewer {
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn inspected_window(&self) -> [f32; 4] {
        let rect = self.camera.visible;
        [rect.left(), rect.top(), rect.width(), rect.height()]
    }

    pub(super) fn new(
        view: &PdfiumView,
        page: usize,
        size: [f32; 2],
        point: Option<Pos2>,
    ) -> Option<Self> {
        let home = destination_crop(size, point);
        Some(Self {
            camera: Camera::new(home),
            aspect: home.height() * size[1] / size[0],
            texture: view.residents.get(&page).map(|r| r.texture.clone()),
            detail: Detail::Available(Source {
                bytes: view.bytes.clone()?,
                page,
                palette: view.palette,
            }),
            dragging: false,
        })
    }

    fn prepare(&mut self, ui: &egui::Ui, width: f32) {
        if let Detail::Available(source) = &self.detail {
            let pixels = width * ui.ctx().pixels_per_point() / self.camera.visible.width();
            let max_edge = MAX_EDGE.min(ui.input(|i| i.max_texture_side) as u32);
            if let Some(texture) = &self.texture
                && (texture.size_vec2().x * 1.1 >= pixels
                    || texture.size_vec2().max_elem() >= max_edge as f32)
            {
                return;
            }
            let bytes = source.bytes.clone();
            let page = source.page;
            let palette = source.palette;
            let mut job = LatestJob::default();
            self.detail = if job
                .start_and_repaint("pdf-destination-preview", ui.ctx(), move || {
                    crate::pdfium::destination_image(bytes, page, max_edge, palette)
                })
                .is_ok()
            {
                Detail::Rendering(job)
            } else {
                Detail::Finished
            };
        }
        if let Detail::Rendering(job) = &mut self.detail {
            match job.poll() {
                LatestJobPoll::Ready(image) => {
                    self.texture = Some(ui.ctx().load_texture(
                        "pdf-link-page",
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                    self.detail = Detail::Finished;
                }
                LatestJobPoll::Failed(_) => self.detail = Detail::Finished,
                _ => {}
            }
        }
    }

    pub(super) fn paint(&mut self, ui: &mut egui::Ui, width: f32) {
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(width, width * self.aspect),
            egui::Sense::click_and_drag(),
        );
        self.dragging = response.is_pointer_button_down_on() || response.dragged();
        if response.hovered() || self.dragging {
            ui.ctx().set_cursor_icon(if self.dragging {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
            let (wheel, pinch, position) = ui.input_mut(|i| {
                (
                    std::mem::take(&mut i.smooth_scroll_delta).y,
                    i.zoom_delta(),
                    i.pointer.hover_pos(),
                )
            });
            if response.double_clicked() {
                self.camera.visible = self.camera.home;
            } else {
                if let Some(point) = position
                    && (wheel != 0. || pinch != 1.)
                {
                    self.camera.zoom(
                        pinch * (wheel * 0.004).exp(),
                        (point - rect.min) / rect.size(),
                    );
                }
                if response.dragged() {
                    self.camera.pan(response.drag_delta() / rect.size());
                }
            }
        }
        self.prepare(ui, width);
        if let Some(texture) = &self.texture {
            ui.painter()
                .image(texture.id(), rect, self.camera.visible, Color32::WHITE);
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            {
                crate::desktop_test::observe("preview.link.viewer", &response);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mini_view_zoom_preserves_the_point_under_the_pointer_and_clamps_panning() {
        let unit = Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.));
        let mut camera = Camera::new(destination_crop([612., 792.], Some(egui::pos2(502., 399.))));
        let anchor = egui::vec2(0.73, 0.4);
        let fixed = camera.visible.min + camera.visible.size() * anchor;
        camera.zoom(2., anchor);
        assert!((camera.visible.min + camera.visible.size() * anchor - fixed).length() < 0.0001);
        assert_eq!(camera.visible.width(), 0.5);
        let initial = camera.visible;
        camera.pan(egui::vec2(-0.2, -0.3));
        assert!(camera.visible.left() > initial.left() && camera.visible.top() > initial.top());
        camera.pan(Vec2::splat(-500.));
        assert_eq!(camera.visible.max, unit.max);
        camera.pan(Vec2::splat(500.));
        assert_eq!(camera.visible.min, unit.min);
        camera.zoom(100., anchor);
        assert!((camera.visible.width() - 1. / MAX_ZOOM).abs() < 0.0001);
        camera.zoom(0.001, anchor);
        assert_eq!(camera.visible.x_range(), unit.x_range());
    }
}
