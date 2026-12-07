//! Native-pixel snapshots of an inactive source pane. The document, preview,
//! and viewport retain separate lifetimes from this lossless, in-memory presentation cache.
#![allow(unsafe_code)]

use eframe::{
    egui::{self, PaintCallbackInfo, Rect, ViewportId, epaint::ViewportInPixels},
    egui_glow::{CallbackFn, Painter},
    glow::{self, HasContext as _},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use tiptoptyp_core::document::DocumentKey;

const MAX_RAW_PANE_BYTES: usize = 32 * 1024 * 1024;
const MAX_STORED_PANE_BYTES: usize = 2 * 1024 * 1024;
const MAX_TOTAL_STORED_BYTES: usize = 8 * 1024 * 1024;
const COMPRESSION_LEVEL: i32 = 1;
static RESERVED_BYTES: AtomicUsize = AtomicUsize::new(0);

struct Reservation(usize);

impl Reservation {
    fn new(bytes: usize) -> Option<Self> {
        if bytes == 0 || bytes > MAX_STORED_PANE_BYTES {
            return None;
        }
        RESERVED_BYTES
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |used| {
                let next = used.checked_add(bytes)?;
                (next <= MAX_TOTAL_STORED_BYTES).then_some(next)
            })
            .ok()?;
        Some(Self(bytes))
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        RESERVED_BYTES.fetch_sub(self.0, Ordering::AcqRel);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PixelRect {
    left: i32,
    bottom: i32,
    width: i32,
    height: i32,
}

impl From<ViewportInPixels> for PixelRect {
    fn from(rect: ViewportInPixels) -> Self {
        Self {
            left: rect.left_px,
            bottom: rect.from_bottom_px,
            width: rect.width_px,
            height: rect.height_px,
        }
    }
}

impl PixelRect {
    fn bytes(self) -> Option<usize> {
        (self.width as usize)
            .checked_mul(self.height as usize)?
            .checked_mul(4)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Key {
    document: DocumentKey,
    presentation: u64,
    viewport: ViewportId,
    incarnation: Option<u64>,
    scale: u32,
    screen: [u32; 2],
    pixels: PixelRect,
}

impl Key {
    pub(super) fn new(ui: &egui::Ui, document: DocumentKey, presentation: u64) -> Option<Self> {
        let context = ui.ctx();
        let viewport = context.viewport_id();
        let scale = context.pixels_per_point();
        let screen_rect = ui.input(|input| input.viewport_rect());
        let screen = [
            (screen_rect.width() * scale).round() as u32,
            (screen_rect.height() * scale).round() as u32,
        ];
        if !scale.is_finite()
            || scale <= 0.0
            || screen
                .iter()
                .any(|&dimension| dimension == 0 || dimension > i32::MAX as u32)
        {
            return None;
        }
        let pane = ui
            .max_rect()
            .intersect(ui.clip_rect())
            .intersect(screen_rect);
        if !pane.is_finite() || !pane.is_positive() {
            return None;
        }
        let pixels = PixelRect::from(ViewportInPixels::from_points(&pane, scale, screen));
        if !pixels
            .bytes()
            .is_some_and(|bytes| bytes > 0 && bytes <= MAX_RAW_PANE_BYTES)
        {
            return None;
        }
        Some(Self {
            document,
            presentation,
            viewport,
            incarnation: eframe::window_host::identity(context, viewport),
            scale: scale.to_bits(),
            screen,
            pixels,
        })
    }

    fn points(self) -> Rect {
        let scale = f32::from_bits(self.scale);
        let top = self.screen[1] as i32 - self.pixels.bottom - self.pixels.height;
        Rect::from_min_size(
            egui::pos2(self.pixels.left as f32 / scale, top as f32 / scale),
            egui::vec2(
                self.pixels.width as f32 / scale,
                self.pixels.height as f32 / scale,
            ),
        )
    }

    fn matches(self, info: &PaintCallbackInfo) -> bool {
        self.screen == info.screen_size_px
            && self.scale == info.pixels_per_point.to_bits()
            && self.pixels == PixelRect::from(info.viewport_in_pixels())
            && self.pixels == PixelRect::from(info.clip_rect_in_pixels())
    }
}

/// Exact bottom-up premultiplied RGBA, stored only in compressed form.
/// Allocation and accounting follow the compressed bytes, not pane pixels.
struct Snapshot {
    compressed: Box<[u8]>,
    _budget: Reservation,
}

impl Snapshot {
    fn compress(pixels: &[u8]) -> Option<Self> {
        let limit = pixels.len().checked_sub(1)?.min(MAX_STORED_PANE_BYTES);
        let mut compressed = Vec::with_capacity(limit);
        let bytes = zstd::bulk::Compressor::new(COMPRESSION_LEVEL)
            .ok()?
            .compress_to_buffer(pixels, &mut compressed)
            .ok()?;
        let budget = Reservation::new(bytes)?;
        Some(Self {
            compressed: compressed.into_boxed_slice(),
            _budget: budget,
        })
    }

    fn decode(&self, bytes: usize) -> Option<Vec<u8>> {
        if bytes == 0 || bytes > MAX_RAW_PANE_BYTES {
            return None;
        }
        let mut pixels = Vec::with_capacity(bytes);
        let count = zstd::bulk::Decompressor::new()
            .ok()?
            .decompress_to_buffer(&self.compressed, &mut pixels)
            .ok()?;
        (count == bytes).then_some(pixels)
    }
}

enum Receipt {
    Pending,
    Ready {
        image: Arc<Snapshot>,
        layout_size: egui::Vec2,
    },
    Failed,
    Cancelled,
}

struct Bitmap {
    key: Key,
    receipt: Mutex<Receipt>,
}

impl Bitmap {
    fn pending(&self) -> bool {
        matches!(*self.receipt.lock().unwrap(), Receipt::Pending)
    }

    fn ready(&self) -> bool {
        matches!(*self.receipt.lock().unwrap(), Receipt::Ready { .. })
    }

    fn failed(&self) -> bool {
        matches!(*self.receipt.lock().unwrap(), Receipt::Failed)
    }

    fn snapshot(&self) -> Option<(Arc<Snapshot>, egui::Vec2)> {
        match &*self.receipt.lock().unwrap() {
            Receipt::Ready { image, layout_size } => Some((Arc::clone(image), *layout_size)),
            _ => None,
        }
    }

    fn complete(&self, snapshot: Option<Snapshot>, layout_size: egui::Vec2) -> bool {
        let mut receipt = self.receipt.lock().unwrap();
        if !matches!(*receipt, Receipt::Pending) {
            return false;
        }
        *receipt = snapshot.map_or(Receipt::Failed, |image| Receipt::Ready {
            image: Arc::new(image),
            layout_size,
        });
        true
    }

    fn fail_replay(&self) -> bool {
        let mut receipt = self.receipt.lock().unwrap();
        if !matches!(*receipt, Receipt::Ready { .. }) {
            return false;
        }
        *receipt = Receipt::Failed;
        true
    }

    fn cancel(&self) {
        *self.receipt.lock().unwrap() = Receipt::Cancelled;
    }
}

#[derive(Default)]
enum Phase {
    #[default]
    Live,
    Pending(Arc<Bitmap>),
    Frozen(Arc<Bitmap>),
    Rejected(Key),
}

#[derive(Default)]
pub(super) struct State {
    phase: Phase,
    admitted: bool,
}

impl State {
    pub(super) fn reset(&mut self) {
        if let Phase::Pending(bitmap) | Phase::Frozen(bitmap) = &self.phase {
            bitmap.cancel();
        }
        self.phase = Phase::Live;
        self.admitted = false;
    }

    #[cfg(any(test, all(feature = "desktop-ui-tests", target_os = "macos")))]
    pub(super) fn is_frozen(&self) -> bool {
        matches!(&self.phase, Phase::Frozen(bitmap) if bitmap.ready())
    }

    pub(super) fn take_admitted(&mut self) -> bool {
        std::mem::take(&mut self.admitted)
    }

    fn advance(&mut self, key: Key) {
        match &self.phase {
            Phase::Pending(bitmap) | Phase::Frozen(bitmap) if bitmap.key != key => self.reset(),
            Phase::Rejected(previous) if *previous != key => self.reset(),
            Phase::Pending(bitmap) if bitmap.ready() => {
                self.admitted = true;
                self.phase = Phase::Frozen(Arc::clone(bitmap));
            }
            Phase::Pending(bitmap) | Phase::Frozen(bitmap) if bitmap.failed() => {
                self.admitted = false;
                self.phase = Phase::Rejected(key);
            }
            _ => {}
        }
    }

    pub(super) fn paint(&mut self, ui: &mut egui::Ui, key: Key) -> bool {
        self.advance(key);
        let Phase::Frozen(bitmap) = &self.phase else {
            return false;
        };
        let Some((snapshot, live_size)) = bitmap.snapshot() else {
            return false;
        };
        let bitmap = Arc::clone(bitmap);
        let context = ui.ctx().clone();
        // The image crop is rounded to physical pixels. The live widget's
        // unrounded size keeps adjacent panes at their exact original bounds.
        ui.set_min_size(live_size);
        add_callback(ui, key.points(), move |info, painter| {
            if bitmap.ready()
                && !replay(bitmap.key, &snapshot, &info, painter.gl())
                && bitmap.fail_replay()
            {
                context.request_repaint_of(bitmap.key.viewport);
            }
        });
        true
    }

    pub(super) fn capture(&mut self, ui: &egui::Ui, key: Key) {
        self.advance(key);
        let context = ui.ctx().clone();
        let bitmap = match &self.phase {
            // An egui pass can be discarded after running its widgets. Each
            // pass reattaches the same pending capture to the final paint list.
            Phase::Pending(bitmap) => Arc::clone(bitmap),
            Phase::Live => {
                let bitmap = Arc::new(Bitmap {
                    key,
                    receipt: Mutex::new(Receipt::Pending),
                });
                self.phase = Phase::Pending(Arc::clone(&bitmap));
                bitmap
            }
            _ => return,
        };
        let layout_size = ui.min_size();
        add_callback(ui, key.points(), move |info, painter| {
            if bitmap.pending() {
                let snapshot = capture(key, &info, painter.gl());
                if bitmap.complete(snapshot, layout_size) {
                    context.request_repaint_of(key.viewport);
                }
            }
        });
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.reset();
    }
}

fn add_callback(
    ui: &egui::Ui,
    rect: Rect,
    paint: impl Fn(PaintCallbackInfo, &Painter) + Send + Sync + 'static,
) {
    ui.painter().with_clip_rect(rect).add(egui::PaintCallback {
        rect,
        callback: Arc::new(CallbackFn::new(paint)),
    });
}

const PACK: [u32; 4] = [
    glow::PACK_ALIGNMENT,
    glow::PACK_ROW_LENGTH,
    glow::PACK_SKIP_ROWS,
    glow::PACK_SKIP_PIXELS,
];
const UNPACK: [u32; 4] = [
    glow::UNPACK_ALIGNMENT,
    glow::UNPACK_ROW_LENGTH,
    glow::UNPACK_SKIP_ROWS,
    glow::UNPACK_SKIP_PIXELS,
];

/// Save pixel-store state including the transfer buffer, so a host upload or
/// another paint callback cannot change the meaning of a Rust byte slice.
fn tight_pixels<T>(
    gl: &glow::Context,
    target: u32,
    binding: u32,
    fields: [u32; 4],
    transfer: impl FnOnce() -> T,
) -> T {
    // SAFETY: only called during a native Glow paint callback. Every binding
    // and layout value changed by this operation is restored before returning.
    unsafe {
        let buffer = gl.get_parameter_buffer(binding);
        let saved = fields.map(|field| gl.get_parameter_i32(field));
        gl.bind_buffer(target, None);
        for (field, value) in fields.into_iter().zip([4, 0, 0, 0]) {
            gl.pixel_store_i32(field, value);
        }
        let result = transfer();
        for (field, value) in fields.into_iter().zip(saved) {
            gl.pixel_store_i32(field, value);
        }
        gl.bind_buffer(target, buffer);
        result
    }
}

fn capture(key: Key, info: &PaintCallbackInfo, gl: &glow::Context) -> Option<Snapshot> {
    if !key.matches(info) || gl.version().major < 3 {
        return None;
    }
    let PixelRect {
        left,
        bottom,
        width,
        height,
    } = key.pixels;
    let bytes = key
        .pixels
        .bytes()
        .filter(|&bytes| bytes <= MAX_RAW_PANE_BYTES)?;
    let mut pixels = vec![0; bytes];
    // SAFETY: the owning Glow context is current, the crop matches its
    // framebuffer dimensions, and the tight buffer covers all RGBA rows.
    let captured = unsafe {
        if gl.get_parameter_i32(glow::SAMPLES) > 1 {
            return None;
        }
        let previous_read = gl.get_parameter_framebuffer(glow::READ_FRAMEBUFFER_BINDING);
        let draw = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
        let draw_buffer = gl.get_parameter_i32(glow::DRAW_BUFFER0) as u32;
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, draw);
        let previous_buffer = gl.get_parameter_i32(glow::READ_BUFFER) as u32;
        gl.read_buffer(draw_buffer);
        tight_pixels(
            gl,
            glow::PIXEL_PACK_BUFFER,
            glow::PIXEL_PACK_BUFFER_BINDING,
            PACK,
            || {
                gl.read_pixels(
                    left,
                    bottom,
                    width,
                    height,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelPackData::Slice(Some(&mut pixels)),
                );
            },
        );
        gl.read_buffer(previous_buffer);
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, previous_read);
        gl.get_error() == glow::NO_ERROR
    };
    if captured {
        Snapshot::compress(&pixels)
    } else {
        None
    }
}

fn replay(key: Key, snapshot: &Snapshot, info: &PaintCallbackInfo, gl: &glow::Context) -> bool {
    if !key.matches(info) || gl.version().major < 3 {
        return false;
    }
    let PixelRect {
        left,
        bottom,
        width,
        height,
    } = key.pixels;
    let Some(pixels) = key.pixels.bytes().and_then(|bytes| snapshot.decode(bytes)) else {
        return false;
    };
    // SAFETY: egui Glow invokes this callback on the owning viewport with GL
    // current. The validated byte length exactly covers the texture upload.
    // The temporary texture/FBO are deleted and host state is restored.
    unsafe {
        let max = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE);
        if width > max || height > max || gl.get_parameter_i32(glow::SAMPLES) > 1 {
            return false;
        }
        let Ok(texture) = gl.create_texture() else {
            return false;
        };
        let Ok(framebuffer) = gl.create_framebuffer() else {
            gl.delete_texture(texture);
            return false;
        };
        let previous_texture = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        tight_pixels(
            gl,
            glow::PIXEL_UNPACK_BUFFER,
            glow::PIXEL_UNPACK_BUFFER_BINDING,
            UNPACK,
            || {
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    width,
                    height,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(&pixels)),
                );
            },
        );
        drop(pixels);
        gl.bind_texture(glow::TEXTURE_2D, previous_texture);
        let previous_read = gl.get_parameter_framebuffer(glow::READ_FRAMEBUFFER_BINDING);
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(framebuffer));
        gl.framebuffer_texture_2d(
            glow::READ_FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(texture),
            0,
        );
        let complete =
            gl.check_framebuffer_status(glow::READ_FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
        if complete {
            let scissor = gl.is_enabled(glow::SCISSOR_TEST);
            let srgb = !gl.version().is_embedded && gl.is_enabled(glow::FRAMEBUFFER_SRGB);
            if scissor {
                gl.disable(glow::SCISSOR_TEST);
            }
            if srgb {
                gl.disable(glow::FRAMEBUFFER_SRGB);
            }
            // Replace the pane's pixels, so an already painted window tint
            // cannot alter its captured alpha or color a second time.
            gl.blit_framebuffer(
                0,
                0,
                width,
                height,
                left,
                bottom,
                left + width,
                bottom + height,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            if srgb {
                gl.enable(glow::FRAMEBUFFER_SRGB);
            }
            if scissor {
                gl.enable(glow::SCISSOR_TEST);
            }
        }
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, previous_read);
        gl.delete_framebuffer(framebuffer);
        gl.delete_texture(texture);
        complete && gl.get_error() == glow::NO_ERROR
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiptoptyp_core::document::WindowSessionId;

    const DOCUMENT: DocumentKey = DocumentKey::new(WindowSessionId::new(1), 0, 0);

    fn input() -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(96.0, 72.0),
            )),
            ..Default::default()
        }
    }

    #[test]
    fn parked_capture_rejects_stale_receipts_and_stops_retrying_failed_captures() {
        let context = egui::Context::default();
        let mut state = State::default();
        let output = context.run_ui(input(), |ui| {
            let first = Key::new(ui, DOCUMENT, 0).unwrap();
            state.capture(ui, first);
            let Phase::Pending(bitmap) = &state.phase else {
                panic!("capture should be pending");
            };
            let stale = Arc::clone(bitmap);

            let newer = Key::new(ui, DOCUMENT.after_edit(), 0).unwrap();
            assert!(!state.paint(ui, newer));
            assert!(!stale.complete(None, egui::Vec2::ZERO));
            state.capture(ui, newer);
            let Phase::Pending(bitmap) = &state.phase else {
                panic!("replacement capture should be pending");
            };
            assert!(bitmap.complete(None, egui::Vec2::ZERO));
            assert!(!state.paint(ui, newer));
            state.capture(ui, newer);
            assert!(matches!(state.phase, Phase::Rejected(rejected) if rejected == newer));

            let restyled = Key::new(ui, newer.document, 1).unwrap();
            assert!(!state.paint(ui, restyled));
            state.capture(ui, restyled);
            let Phase::Pending(bitmap) = &state.phase else {
                panic!("a new key should be eligible for capture");
            };
            assert!(bitmap.complete(
                Snapshot::compress(&vec![0; restyled.pixels.bytes().unwrap()]),
                ui.min_size(),
            ));
            assert!(state.paint(ui, restyled));
            assert!(state.is_frozen());
            assert!(state.take_admitted());
            assert!(!state.take_admitted());
        });
        output.drop_without_applying_deltas();
    }

    #[test]
    fn replay_preserves_the_live_layout_without_rounding_to_pixels() {
        let context = egui::Context::default();
        let mut state = State::default();
        let live_size = egui::vec2(39.25, 31.125);
        context
            .run_ui(input(), |ui| {
                let key = Key::new(ui, DOCUMENT, 0).unwrap();
                ui.set_min_size(live_size);
                state.capture(ui, key);
                let Phase::Pending(bitmap) = &state.phase else {
                    panic!("capture should be pending");
                };
                assert!(bitmap.complete(
                    Snapshot::compress(&vec![0; key.pixels.bytes().unwrap()]),
                    ui.min_size(),
                ));
            })
            .drop_without_applying_deltas();
        context
            .run_ui(input(), |ui| {
                let key = Key::new(ui, DOCUMENT, 0).unwrap();
                assert!(state.paint(ui, key));
                assert_eq!(ui.min_size(), live_size);
            })
            .drop_without_applying_deltas();
    }

    #[test]
    fn parked_snapshot_storage_accounts_for_lossless_compressed_bytes() {
        let mut pixels = vec![0; 2048 * 1024 * 4];
        for (row, strip) in pixels
            .as_chunks_mut::<{ 2048 * 4 }>()
            .0
            .iter_mut()
            .enumerate()
        {
            for (column, color) in strip.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let text = row % 23 < 13 && column % 16 < 9 && column < 820 + row % 500;
                color.copy_from_slice(if text {
                    &[131, 148, 120, 255]
                } else {
                    &[24, 29, 39, 199]
                });
            }
        }
        let snapshot = Snapshot::compress(&pixels).unwrap();
        assert!(snapshot.compressed.len() < pixels.len() / 16);
        assert_eq!(snapshot._budget.0, snapshot.compressed.len());
        assert_eq!(snapshot.decode(pixels.len()).unwrap(), pixels);
        assert!(snapshot.decode(pixels.len() - 1).is_none());
        assert!(Reservation::new(MAX_STORED_PANE_BYTES + 1).is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn parked_framebuffer_copy_preserves_exact_pixels_and_alpha_inside_its_clip() {
        let context = egui::Context::default();
        let mut framebuffer = crate::test_framebuffer::Framebuffer::new([96, 72]);
        let mut state = State::default();
        let draw = |ui: &mut egui::Ui, state: &mut State, parked: bool| {
            // A final replay must overwrite these pixels, including their
            // alpha, while the rest of the host keeps painting new content.
            add_callback(ui, ui.max_rect(), move |_, painter| unsafe {
                let gl = painter.gl();
                if parked {
                    gl.clear_color(0.0, 0.4, 0.0, 0.9);
                } else {
                    gl.clear_color(0.25, 0.0, 0.0, 0.5);
                }
                gl.clear(glow::COLOR_BUFFER_BIT);
            });
            let pane = Rect::from_min_max(egui::pos2(11.0, 9.0), egui::pos2(53.0, 51.0));
            let mut source = ui.new_child(egui::UiBuilder::new().max_rect(pane));
            source.set_clip_rect(pane);
            let key = Key::new(&source, DOCUMENT, 0).unwrap();
            if parked {
                assert!(state.paint(&mut source, key));
            } else {
                source.painter().rect_filled(
                    Rect::from_min_max(egui::pos2(15.0, 14.0), egui::pos2(22.0, 21.0)),
                    0.0,
                    egui::Color32::BLUE,
                );
                state.capture(&source, key);
            }
        };

        let mut passes = 0;
        let live = context.run_ui(input(), |ui| {
            draw(ui, &mut state, false);
            if passes == 0 {
                ui.ctx()
                    .request_discard("exercise capture after a discarded layout pass");
            }
            passes += 1;
        });
        assert!(passes > 1);
        framebuffer.render(&context, live, None);
        let before = framebuffer.read_rgba();
        let frozen = context.run_ui(input(), |ui| draw(ui, &mut state, true));
        framebuffer.render(&context, frozen, None);
        let after = framebuffer.read_rgba();

        for y in 9..51 {
            for x in 11..53 {
                let index = y * 96 + x;
                assert_eq!(
                    before.pixels[index], after.pixels[index],
                    "pixel ({x}, {y})"
                );
            }
        }
        assert_ne!(before.pixels[0], after.pixels[0]);
        assert_ne!(before.pixels[14 * 96 + 15], before.pixels[30 * 96 + 30]);
        assert!(before.pixels[30 * 96 + 30].a() < 255);
    }
}
