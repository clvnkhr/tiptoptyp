//! PDFium owns no UI state. One latest-wins worker per surface keeps the parsed
//! document warm between nearby requests; the binding serializes native calls.
mod named_destinations;
use eframe::egui;
use named_destinations::ParsedDocument;
use pdfium_render::prelude::*;
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    fs::File,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

pub(crate) const MAX_PAGES: usize = 10_000;
const MAX_BYTES: usize = 256 * 1024 * 1024;
const MAX_PIXELS: usize = 24 * 1024 * 1024;
const PARSED_DOCUMENT_IDLE: Duration = Duration::from_secs(10);

pub(crate) fn read_preview_file(path: &Path) -> Result<Vec<u8>, String> {
    let read_error = |error| format!("Could not read PDF {}: {error}", path.display());
    let too_large = || "PDF exceeds the 256 MiB preview limit".to_owned();
    let mut file = File::open(path).map_err(read_error)?;
    let len = file.metadata().map_err(read_error)?.len();
    if len > MAX_BYTES as u64 {
        return Err(too_large());
    }
    let len = len as usize;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|error| format!("Could not allocate PDF preview input: {error}"))?;
    // A file being rewritten can grow after the size check. Read only the
    // declared size, then probe for growth without reallocating the buffer.
    bytes.resize(len, 0);
    file.read_exact(&mut bytes).map_err(read_error)?;
    if file.read(&mut [0]).map_err(read_error)? != 0 {
        return Err(if len == MAX_BYTES {
            too_large()
        } else {
            format!("PDF changed while reading {}", path.display())
        });
    }
    Ok(bytes)
}

#[derive(Debug, PartialEq, Eq)]
enum LibrarySource {
    Packaged(PathBuf),
    Development(PathBuf),
}

pub(crate) fn library_path() -> Result<PathBuf, String> {
    match library_source()? {
        LibrarySource::Packaged(archive) => crate::bundled_payload::prepare_packaged(&archive)
            .map_err(|error| format!("Could not prepare bundled PDFium: {error}")),
        LibrarySource::Development(path) => Ok(path),
    }
}

/// Normal startup checks the small manifest and resource metadata only. The
/// existing raster/thumbnail worker prepares and binds PDFium on first use.
pub(crate) fn validate_presence() -> Result<(), String> {
    library_source().map(|_| ())
}

fn library_source() -> Result<LibrarySource, String> {
    let name = Pdfium::pdfium_platform_library_name();
    let candidates = if cfg!(feature = "production") {
        Vec::new()
    } else {
        development_library_candidates(
            std::env::current_exe().ok().as_deref(),
            Path::new(env!("CARGO_MANIFEST_DIR")),
            crate::toolchain::target_triple(),
            &name,
        )
    };
    locate_library(
        crate::bundled_payload::packaged_candidates(&name.to_string_lossy()),
        candidates,
    )
}

fn locate_library(
    archives: Vec<PathBuf>,
    development: Vec<PathBuf>,
) -> Result<LibrarySource, String> {
    for archive in archives {
        if archive.exists() {
            crate::bundled_payload::validate_packaged(&archive)
                .map_err(|error| format!("Could not read bundled PDFium: {error}"))?;
            return Ok(LibrarySource::Packaged(archive));
        }
    }
    development.into_iter().find(|p| p.is_file()).map(LibrarySource::Development).ok_or_else(||
        "Bundled PDFium is missing. Source builds: run cargo run --manifest-path xtask/Cargo.toml -- fetch-pdfium. Packaged builds: reinstall the complete app.".into())
}

fn development_library_candidates(
    executable: Option<&Path>,
    repository: &Path,
    target: &str,
    name: &OsStr,
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(directory) = executable.and_then(Path::parent) {
        candidates.push(directory.join("../Resources/pdfium").join(name));
        candidates.push(directory.join("pdfium").join(name));
        candidates.push(directory.join("../lib/tiptoptyp/pdfium").join(name));
    }
    candidates.push(
        repository
            .join("toolchain/pdfium-targets")
            .join(target)
            .join(name),
    );
    candidates
}

pub(crate) fn validate() -> Result<(), String> {
    engine().map(|_| ())
}

fn engine() -> Result<&'static Pdfium, String> {
    static ENGINE: OnceLock<Result<Pdfium, String>> = OnceLock::new();
    ENGINE
        .get_or_init(|| {
            let bindings = Pdfium::bind_to_library(library_path()?).map_err(|e| e.to_string())?;
            Ok(Pdfium::new(bindings))
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn load_shared_document(bytes: Arc<[u8]>) -> Result<PdfDocument<'static>, String> {
    // Pdfium owns this reader until it closes the document. The app and the
    // renderer therefore share the existing immutable file allocation.
    engine()?
        .load_pdf_from_reader(Cursor::new(bytes), None)
        .map_err(|error| error.to_string())
}

/// Runs on the existing asset worker. Uses the same process-wide PDFium engine
/// as document viewing; no subprocess, filesystem workspace, or extra worker.
pub(crate) fn thumbnail(
    bytes: &[u8],
    max_dimension: u32,
    cancelled: impl FnMut() -> bool,
) -> Result<crate::pdf::PreviewPage, String> {
    thumbnail_at(bytes, 0, max_dimension, cancelled)
}

pub(crate) fn thumbnail_at(
    bytes: &[u8],
    index: usize,
    max_dimension: u32,
    mut cancelled: impl FnMut() -> bool,
) -> Result<crate::pdf::PreviewPage, String> {
    let mut check = || {
        if cancelled() {
            Err("PDF thumbnail was superseded".to_owned())
        } else {
            Ok(())
        }
    };
    check()?;
    if bytes.len() > MAX_BYTES {
        return Err("PDF exceeds the 256 MiB preview limit".into());
    }
    // Reject invalid caps before loading the engine or parsing the document.
    if max_dimension == 0 || max_dimension > 65535 {
        return Err("PDF thumbnail dimensions are outside the supported range".into());
    }
    let document = engine()?
        .load_pdf_from_byte_slice(bytes, None)
        .map_err(|e| e.to_string())?;
    check()?;
    let count = document.pages().len() as usize;
    if count == 0 || count > MAX_PAGES {
        return Err("PDF must have 1–10,000 pages".into());
    }
    if index >= count {
        return Err("Invalid PDF destination page".into());
    }
    let page = document
        .pages()
        .get(index as PdfPageIndex)
        .map_err(|e| e.to_string())?;
    let size =
        crate::pdf::thumbnail_size([page.width().value, page.height().value], max_dimension)?;
    let config = PdfRenderConfig::new()
        .set_target_size(size[0] as i32, size[1] as i32)
        .set_clear_color(PdfColor::WHITE);
    check()?;
    let result = render_pixels(&page, &config)?;
    check()?;
    Ok(result)
}

/// Rasterize an offscreen or enlarged destination with the exact same
/// transfer as a resident page. Never copy the document into the UI thread.
pub(crate) fn destination_image(
    bytes: Arc<[u8]>,
    index: usize,
    max_edge: u32,
    palette: (egui::Color32, egui::Color32),
) -> Result<egui::ColorImage, String> {
    let doc = load_shared_document(bytes)?;
    let page = doc
        .pages()
        .get(index as PdfPageIndex)
        .map_err(|e| e.to_string())?;
    let size = crate::pdf::thumbnail_size([page.width().value, page.height().value], max_edge)?;
    let mut image = render_display_pixels(&page, size, &display_config(size))?;
    DisplayPalette::new(palette).apply(&mut image);
    Ok(image)
}

fn render_pixels(
    page: &PdfPage<'_>,
    config: &PdfRenderConfig,
) -> Result<crate::pdf::PreviewPage, String> {
    let bitmap = page.render_with_config(config).map_err(|e| e.to_string())?;
    Ok(crate::pdf::PreviewPage {
        size: [bitmap.width() as usize, bitmap.height() as usize],
        rgba: bitmap.as_rgba_bytes(),
    })
}

fn display_config(size: [usize; 2]) -> PdfRenderConfig {
    // raster_size already chose exact device dimensions. The destination
    // starts white, matching PDFium's default clear, without a second fill.
    PdfRenderConfig::new()
        .set_fixed_size(size[0] as i32, size[1] as i32)
        .set_format(PdfBitmapFormat::BGRA)
        .set_reverse_byte_order(true)
        .clear_before_rendering(false)
}

fn render_display_pixels(
    page: &PdfPage<'_>,
    size: [usize; 2],
    config: &PdfRenderConfig,
) -> Result<egui::ColorImage, String> {
    let mut image = egui::ColorImage::filled(size, egui::Color32::WHITE);
    {
        // The four-channel PDFium stride is exactly the egui row stride.
        // The checked wrapper borrows the pixels until rendering finishes.
        let mut bitmap = PdfBitmap::from_bytes(
            size[0] as i32,
            size[1] as i32,
            PdfBitmapFormat::BGRA,
            image.as_raw_mut(),
        )
        .map_err(|error| error.to_string())?;
        page.render_into_bitmap_with_config(&mut bitmap, config)
            .map_err(|error| error.to_string())?;
    }
    Ok(image)
}

fn display_rect(
    page: &PdfPage<'_>,
    config: &PdfRenderConfig,
    size: [usize; 2],
    rect: PdfRect,
) -> Option<egui::Rect> {
    // PageToDevice applies axis scaling and quarter-turn rotations. Two
    // opposing corners give the same bounds, with PDFium's exact rounding.
    let convert = |x, y| {
        let (x, y) = page.points_to_pixels(x, y, config).ok()?;
        Some(egui::pos2(
            x as f32 / size[0] as f32,
            y as f32 / size[1] as f32,
        ))
    };
    Some(egui::Rect::from_two_pos(
        convert(rect.left(), rect.top())?,
        convert(rect.right(), rect.bottom())?,
    ))
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RequestKey {
    pub revision: u64,
    pub pages: Vec<usize>,
    pub scale: u32, // physical pixels per PDF point, hundredths
    pub palette: (egui::Color32, egui::Color32),
}

/// Search identity is independent of viewport pixels. A changing query must
/// not cancel a render, and scrolling must not restart a document search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SearchKey {
    pub revision: u64,
    pub query: Arc<str>,
}

struct SearchRequest {
    id: u64,
    key: SearchKey,
    next_page: usize,
    hits: Vec<usize>,
}

#[derive(Debug, PartialEq, Eq)]
enum SearchProgress {
    Complete,
    Paused,
    Cancelled,
}

impl SearchRequest {
    fn advance(
        &mut self,
        pages: usize,
        mut current: impl FnMut() -> bool,
        mut raster_pending: impl FnMut() -> bool,
        mut matches: impl FnMut(usize) -> bool,
    ) -> SearchProgress {
        while self.next_page < pages {
            if !current() {
                return SearchProgress::Cancelled;
            }
            if raster_pending() {
                return SearchProgress::Paused;
            }
            if matches(self.next_page) {
                self.hits.push(self.next_page);
            }
            self.next_page += 1;
        }
        SearchProgress::Complete
    }
}

pub(crate) struct Request {
    pub key: RequestKey,
    pub bytes: Arc<[u8]>,
    // Exact revision, scale and palette matches owned by the receiving view.
    pub resident_pages: Vec<usize>,
}

#[derive(Debug)]
pub(crate) struct Catalog {
    pub sizes: Vec<[f32; 2]>,
    pub outline: Vec<(String, usize)>,
}

#[derive(Debug)]
pub(crate) struct Character {
    pub value: char,
    pub rect: egui::Rect, // normalized display coordinates, including page rotation
}

struct DisplayPalette(Option<[[u8; 256]; 3]>);

impl DisplayPalette {
    fn new(palette: (egui::Color32, egui::Color32)) -> Self {
        if palette == (egui::Color32::WHITE, egui::Color32::BLACK) {
            return Self(None);
        }
        let (background, foreground) = palette;
        Self(Some(std::array::from_fn(|channel| {
            std::array::from_fn(|value| {
                let value = value as u32;
                ((u32::from(foreground[channel]) * (255 - value)
                    + u32::from(background[channel]) * value
                    + 127)
                    / 255) as u8
            })
        })))
    }

    fn apply(&self, image: &mut egui::ColorImage) {
        if let Some(channels) = &self.0 {
            for pixel in &mut image.pixels {
                let [r, g, b, a] = pixel.to_array();
                *pixel = egui::Color32::from_rgba_unmultiplied(
                    channels[0][usize::from(r)],
                    channels[1][usize::from(g)],
                    channels[2][usize::from(b)],
                    a,
                );
            }
        } else {
            // Typical white-backed PDF pixels are already opaque. Preserve
            // the exact former premultiplication for any other alpha value.
            for pixel in &mut image.pixels {
                let [r, g, b, a] = pixel.to_array();
                if a != 255 {
                    *pixel = egui::Color32::from_rgba_unmultiplied(r, g, b, a);
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn prepared_image(
    size: [usize; 2],
    rgba: Vec<u8>,
    palette: (egui::Color32, egui::Color32),
) -> Arc<egui::ColorImage> {
    let mut image = egui::ColorImage::filled(size, egui::Color32::WHITE);
    image.as_raw_mut().copy_from_slice(&rgba);
    DisplayPalette::new(palette).apply(&mut image);
    Arc::new(image)
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LinkTarget {
    Page {
        page: usize,
        point: Option<egui::Pos2>,
        name: Option<Arc<str>>,
    },
    Url(String),
    Local(String),
}

// Retain coordinates in display points for both the crop and SyncTeX.
fn destination_point(
    settings: PdfDestinationViewSettings,
    [width, height]: [f32; 2],
) -> Option<egui::Pos2> {
    use PdfDestinationViewSettings::*;
    let (x, y) = match settings {
        SpecificCoordinatesAndZoom(x, Some(y), _) => (x.map(|x| x.value), y.value),
        FitPageHorizontallyToWindow(Some(y)) | FitBoundsHorizontallyToWindow(Some(y)) => {
            (None, y.value)
        }
        _ => return None,
    };
    let pos = egui::pos2(x.unwrap_or(width * 0.5), height - y);
    pos.is_finite()
        .then(|| egui::pos2(pos.x.clamp(0., width), pos.y.clamp(0., height)))
}

fn uri_target(uri: String) -> Option<LinkTarget> {
    if uri.is_empty() || uri.len() > 16384 || uri.chars().any(char::is_control) {
        return None;
    }
    if safe_url(&uri) {
        return Some(LinkTarget::Url(uri));
    }
    let file = url::Url::parse("file:///").ok()?.join(&uri).ok()?;
    (file.scheme() == "file"
        && file.host_str().is_none()
        && !uri.starts_with(['#', '?'])
        && !uri.starts_with("//")
        && !uri.contains('\\'))
    .then_some(LinkTarget::Local(uri))
}

pub(crate) struct Page {
    pub index: usize,
    pub image: Arc<egui::ColorImage>,
    pub characters: Vec<Character>,
    pub links: Vec<(egui::Rect, LinkTarget)>,
}

pub(crate) struct Batch {
    pub catalog: Arc<Catalog>,
    pub pages: Vec<Page>,
    #[cfg(test)]
    pub parsed_new_document: bool,
}

pub(crate) struct Reply {
    pub key: RequestKey,
    pub result: Result<Batch, String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SearchReply {
    pub key: SearchKey,
    pub result: Result<Vec<usize>, String>,
}

#[derive(Default)]
struct Mailbox {
    repaint_viewport: egui::ViewportId,
    request: Option<(u64, Request)>,
    reply: Option<Reply>,
    search_request: Option<SearchRequest>,
    search: Option<SearchReply>,
    stop: bool,
}

impl Mailbox {
    fn waiting(&self) -> bool {
        !self.stop && self.request.is_none() && self.search_request.is_none()
    }
}

struct CachedDocument {
    bytes: Arc<[u8]>,
    catalog: Arc<Catalog>,
    parsed: Option<ParsedDocument>,
}

impl CachedDocument {
    fn open(&mut self) -> Result<(&ParsedDocument, &Arc<Catalog>), String> {
        let parsed = match &mut self.parsed {
            Some(document) => document,
            slot => slot.insert(ParsedDocument::new(load_shared_document(
                self.bytes.clone(),
            )?)),
        };
        Ok((parsed, &self.catalog))
    }
}

pub(crate) struct Worker {
    repaint_viewport: egui::ViewportId,
    mailbox: Arc<(Mutex<Mailbox>, Condvar)>,
    serial: Arc<AtomicU64>,
    search_serial: Arc<AtomicU64>,
    document_revision: Arc<AtomicU64>,
}

impl Worker {
    #[cfg(test)]
    pub(crate) fn queued_raster_for_test(&self) -> Option<(RequestKey, Vec<usize>)> {
        let state = self.mailbox.0.lock().unwrap();
        state
            .request
            .as_ref()
            .map(|(_, request)| (request.key.clone(), request.resident_pages.clone()))
    }

    #[cfg(test)]
    pub(crate) fn search_requests_for_test(&self) -> u64 {
        self.search_serial.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub(crate) fn idle_for_tests() -> Self {
        Self {
            repaint_viewport: egui::ViewportId::ROOT,
            mailbox: Arc::new((Mutex::new(Mailbox::default()), Condvar::new())),
            serial: Arc::new(AtomicU64::new(0)),
            search_serial: Arc::new(AtomicU64::new(0)),
            document_revision: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn start(repaint: crate::worker::RepaintTarget) -> Self {
        Self::start_with_idle(repaint, PARSED_DOCUMENT_IDLE)
    }

    fn start_with_idle(repaint: crate::worker::RepaintTarget, idle_after: Duration) -> Self {
        let repaint_viewport = repaint.viewport();
        let mailbox = Arc::new((
            Mutex::new(Mailbox {
                repaint_viewport,
                ..Mailbox::default()
            }),
            Condvar::new(),
        ));
        let serial = Arc::new(AtomicU64::new(0));
        let search_serial = Arc::new(AtomicU64::new(0));
        let document_revision = Arc::new(AtomicU64::new(0));
        let worker = Self {
            repaint_viewport,
            mailbox: mailbox.clone(),
            serial: serial.clone(),
            search_serial: search_serial.clone(),
            document_revision: document_revision.clone(),
        };
        std::thread::spawn(move || {
            let mut retained: Option<CachedDocument> = None;
            let mut retained_revision = 0;
            let mut search_cache: Option<(SearchKey, Vec<usize>)> = None;
            loop {
                enum Work {
                    Render(u64, Request),
                    Search(SearchRequest, u64),
                    RetireIdleDocument,
                }
                let work = {
                    let (lock, wake) = &*mailbox;
                    let state = lock.lock().unwrap();
                    let (mut state, idle) = if retained.as_ref().is_some_and(|d| d.parsed.is_some())
                    {
                        let (state, timeout) = wake
                            .wait_timeout_while(state, idle_after, |state| state.waiting())
                            .unwrap();
                        (state, timeout.timed_out())
                    } else {
                        (
                            wake.wait_while(state, |state| state.waiting()).unwrap(),
                            false,
                        )
                    };
                    if state.stop {
                        break;
                    }
                    // Pixels always publish before a potentially long document
                    // search; each queue retains only its latest request.
                    if let Some((id, request)) = state.request.take() {
                        Work::Render(id, request)
                    } else if let Some(request) = state.search_request.take() {
                        Work::Search(request, serial.load(Ordering::Acquire))
                    } else {
                        debug_assert!(idle);
                        Work::RetireIdleDocument
                    }
                };
                let (id, request) = match work {
                    Work::Render(id, request) => (id, request),
                    Work::RetireIdleDocument => {
                        // Release native caches outside the mailbox lock. The
                        // view keeps the already rendered textures and geometry.
                        if let Some(document) = &mut retained {
                            document.parsed = None;
                        }
                        search_cache = None;
                        continue;
                    }
                    Work::Search(mut request, raster_serial) => {
                        let id = request.id;
                        let revision = request.key.revision;
                        let current = || {
                            search_serial.load(Ordering::Acquire) == id
                                && document_revision.load(Ordering::Acquire) == revision
                        };
                        if !current() {
                            continue;
                        }
                        let key = request.key.clone();
                        let publish = |result| {
                            let mut state = mailbox.0.lock().unwrap();
                            if state.stop || !current() {
                                return false;
                            }
                            state.search = Some(SearchReply { key, result });
                            let viewport = state.repaint_viewport;
                            drop(state);
                            repaint.request_repaint_of(viewport);
                            true
                        };
                        let hits = if request.key.query.is_empty() {
                            Vec::new()
                        } else if let Some((cached, hits)) = &search_cache
                            && *cached == request.key
                        {
                            hits.clone()
                        } else {
                            let document = retained
                                .as_mut()
                                .filter(|_| retained_revision == revision)
                                .ok_or_else(|| "PDF document is unavailable".to_owned())
                                .and_then(CachedDocument::open);
                            let (parsed, catalog) = match document {
                                Ok(document) => document,
                                Err(error) => {
                                    publish(Err(error));
                                    continue;
                                }
                            };
                            let query = request.key.query.to_lowercase();
                            match request.advance(
                                catalog.sizes.len(),
                                current,
                                || serial.load(Ordering::Acquire) != raster_serial,
                                |index| {
                                    parsed.doc.pages().get(index as i32).is_ok_and(|page| {
                                        page.text().is_ok_and(|text| {
                                            text.all().to_lowercase().contains(&query)
                                        })
                                    })
                                },
                            ) {
                                SearchProgress::Cancelled => continue,
                                SearchProgress::Paused => {
                                    // Retain progress in the same bounded slot;
                                    // a newer query always owns that slot first.
                                    let mut state = mailbox.0.lock().unwrap();
                                    if state.search_request.is_none() && !state.stop && current() {
                                        state.search_request = Some(request);
                                    }
                                    continue;
                                }
                                SearchProgress::Complete => request.hits,
                            }
                        };
                        let cached = (request.key, hits.clone());
                        if publish(Ok(hits)) {
                            search_cache = Some(cached);
                        }
                        continue;
                    }
                };
                let current = || serial.load(Ordering::Acquire) == id;
                let result = (|| {
                    if request.bytes.len() > MAX_BYTES {
                        return Err("PDF exceeds the 256 MiB preview limit".into());
                    }
                    let changed = retained.as_ref().is_none_or(|document| {
                        // The owning view assigns a new revision only when its
                        // PDF bytes change. Reusing the revision also covers a
                        // byte-identical rebuild with a different allocation.
                        retained_revision != request.key.revision
                            && !Arc::ptr_eq(&document.bytes, &request.bytes)
                            && *document.bytes != *request.bytes
                    });
                    if changed {
                        // Stale UI pixels can stay visible independently of the
                        // old native decoder. Never overlap two parsed PDFs.
                        retained = None;
                        search_cache = None;
                        let doc = load_shared_document(request.bytes.clone())?;
                        let count = doc.pages().len() as usize;
                        if count == 0 || count > MAX_PAGES {
                            return Err("PDF must have 1–10,000 pages".into());
                        }
                        let mut sizes = Vec::with_capacity(count);
                        for index in 0..count {
                            if !current() {
                                return Err("Superseded".into());
                            }
                            let size = doc
                                .pages()
                                .page_size(index as i32)
                                .map_err(|e| e.to_string())?;
                            let size = [size.width().value, size.height().value];
                            if !size
                                .iter()
                                .all(|v| v.is_finite() && *v > 0.0 && *v < 100_000.0)
                            {
                                return Err("Unsupported PDF page dimensions".into());
                            }
                            sizes.push(size);
                        }
                        let outline = doc
                            .bookmarks()
                            .iter()
                            .take(2000)
                            .filter_map(|b| {
                                Some((
                                    b.title()?,
                                    usize::try_from(b.destination()?.page_index().ok()?).ok()?,
                                ))
                            })
                            .collect();
                        retained = Some(CachedDocument {
                            bytes: request.bytes.clone(),
                            catalog: Arc::new(Catalog { sizes, outline }),
                            parsed: Some(ParsedDocument::new(doc)),
                        });
                    }
                    retained_revision = request.key.revision;
                    let document = retained.as_mut().unwrap();
                    #[cfg(test)]
                    let parsed_new_document = changed || document.parsed.is_none();
                    let (parsed, catalog) = document.open()?;
                    let doc = &parsed.doc;
                    let mut pages = Vec::new();
                    let mut pixels = 0;
                    let mut seen = BTreeSet::new();
                    let palette = DisplayPalette::new(request.key.palette);
                    for &index in &request.key.pages {
                        if !current() {
                            return Err("Superseded".into());
                        }
                        let index = index.min(catalog.sizes.len() - 1);
                        if !seen.insert(index) {
                            continue;
                        }
                        let size = raster_size(catalog.sizes[index], request.key.scale)?;
                        pixels += size[0] * size[1];
                        if pixels > MAX_PIXELS {
                            return Err("Visible PDF region exceeds the 24 megapixel budget; zoom in to view fewer pages".into());
                        }
                        if request.resident_pages.contains(&index) {
                            continue;
                        }
                        let page = doc.pages().get(index as i32).map_err(|e| e.to_string())?;
                        let config = display_config(size);
                        let mut image = render_display_pixels(&page, size, &config)?;
                        if !current() {
                            return Err("Superseded".into());
                        }
                        let transform = |rect| display_rect(&page, &config, size, rect);
                        let text = page.text().map_err(|e| e.to_string())?;
                        let mut characters = Vec::new();
                        if text.chars().len() > 100_000 {
                            return Err("PDF page exceeds the text geometry limit".into());
                        }
                        for c in text.chars().iter() {
                            if !current() {
                                return Err("Superseded".into());
                            }
                            if let Some(value) = c.unicode_char() {
                                characters.push(Character {
                                    value,
                                    rect: c
                                        .loose_bounds()
                                        .ok()
                                        .and_then(transform)
                                        .unwrap_or(egui::Rect::NOTHING),
                                });
                            }
                        }
                        let links = page
                            .links()
                            .iter()
                            .enumerate()
                            .filter_map(|(link_index, link)| {
                                let rect = transform(link.rect().ok()?)?;
                                let action = link.action();
                                let destination = link.destination().or_else(|| {
                                    action
                                        .as_ref()?
                                        .as_local_destination_action()?
                                        .destination()
                                        .ok()
                                });
                                let target = if let Some(destination) = destination {
                                    let name = parsed.link_name(&page, link_index);
                                    let page =
                                        usize::try_from(destination.page_index().ok()?).ok()?;
                                    let size = *catalog.sizes.get(page)?;
                                    let point = destination
                                        .view_settings()
                                        .ok()
                                        .and_then(|settings| destination_point(settings, size));
                                    LinkTarget::Page { page, point, name }
                                } else {
                                    let uri = action.as_ref()?.as_uri_action()?.uri().ok()?;
                                    uri_target(uri)?
                                };
                                Some((rect, target))
                            })
                            .collect();
                        if !current() {
                            return Err("Superseded".into());
                        }
                        palette.apply(&mut image);
                        if !current() {
                            return Err("Superseded".into());
                        }
                        pages.push(Page {
                            index,
                            image: Arc::new(image),
                            characters,
                            links,
                        });
                    }
                    Ok(Batch {
                        catalog: catalog.clone(),
                        pages,
                        #[cfg(test)]
                        parsed_new_document,
                    })
                })();
                let viewport = {
                    let mut state = mailbox.0.lock().unwrap();
                    if !current() {
                        continue;
                    }
                    state.reply = Some(Reply {
                        key: request.key,
                        result,
                    });
                    state.repaint_viewport
                };
                repaint.request_repaint_of(viewport);
            }
        });
        worker
    }

    /// The same PDF surface can move between its document and detached window.
    pub fn retarget(&mut self, viewport: egui::ViewportId) {
        if self.repaint_viewport != viewport {
            self.mailbox.0.lock().unwrap().repaint_viewport = viewport;
            self.repaint_viewport = viewport;
        }
    }

    pub fn request(&self, request: Request) {
        let mut state = self.mailbox.0.lock().unwrap();
        let id = self.serial.fetch_add(1, Ordering::AcqRel) + 1;
        self.document_revision
            .store(request.key.revision, Ordering::Release);
        state.request = Some((id, request));
        state.reply = None;
        self.mailbox.1.notify_one();
    }

    pub fn cancel_render(&self) {
        let mut state = self.mailbox.0.lock().unwrap();
        self.serial.fetch_add(1, Ordering::AcqRel);
        state.request = None;
        state.reply = None;
    }

    pub fn search(&self, key: SearchKey) {
        let mut state = self.mailbox.0.lock().unwrap();
        let id = self.search_serial.fetch_add(1, Ordering::AcqRel) + 1;
        state.search_request = Some(SearchRequest {
            id,
            key,
            next_page: 0,
            hits: Vec::new(),
        });
        state.search = None;
        self.mailbox.1.notify_one();
    }

    pub fn poll(&self) -> (Option<Reply>, Option<SearchReply>) {
        let mut state = self.mailbox.0.lock().unwrap();
        (state.reply.take(), state.search.take())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.serial.fetch_add(1, Ordering::AcqRel);
        self.search_serial.fetch_add(1, Ordering::AcqRel);
        let mut state = self.mailbox.0.lock().unwrap();
        state.stop = true;
        state.request = None;
        state.search_request = None;
        self.mailbox.1.notify_one();
        // Never join a native render on the UI thread. The worker drops its document.
    }
}

fn raster_size(size: [f32; 2], scale: u32) -> Result<[usize; 2], String> {
    if scale == 0 || !size.iter().all(|v| v.is_finite() && *v > 0.0) {
        return Err("Invalid PDF render scale".into());
    }
    let scale = (scale as f32 / 100.0).min((16.0 * 1024.0 * 1024.0 / (size[0] * size[1])).sqrt());
    let result = [
        (size[0] * scale).ceil() as usize,
        (size[1] * scale).ceil() as usize,
    ];
    if result.contains(&0) || result.iter().any(|v| *v > 32767) {
        return Err("PDF bitmap dimensions exceed limits".into());
    }
    Ok(result)
}

pub(crate) fn safe_url(uri: &str) -> bool {
    url::Url::parse(uri).is_ok_and(|u| matches!(u.scheme(), "http" | "https" | "mailto"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_pdfium_candidates_isolate_architectures_and_reuse_package_inputs() {
        let root = Path::new("workspace");
        let executable = root.join("target/debug/tiptoptyp");
        let name = OsStr::new("libpdfium.dylib");
        for target in ["aarch64-apple-darwin", "x86_64-apple-darwin"] {
            let candidates = development_library_candidates(Some(&executable), root, target, name);
            assert_eq!(
                candidates.last().unwrap(),
                &root
                    .join("toolchain/pdfium-targets")
                    .join(target)
                    .join(name),
                "source and package builds must select the same architecture-specific library"
            );
        }
    }

    #[test]
    fn packaged_presence_checks_do_not_decode_or_replace_the_library() {
        let directory = tempfile::tempdir().unwrap();
        let archive = directory.path().join("libpdfium.dylib.zst");
        // Presence is deliberately independent of Zstandard decoding and native
        // loading, both of which belong to the first actual PDF request.
        std::fs::write(&archive, b"not a Zstandard frame").unwrap();
        std::fs::write(
            directory.path().join("manifest.tsv"),
            format!("libpdfium.dylib\t3\t{}\n", "a".repeat(64)),
        )
        .unwrap();
        assert_eq!(
            locate_library(vec![archive.clone()], Vec::new()).unwrap(),
            LibrarySource::Packaged(archive.clone())
        );
        assert_eq!(std::fs::read(&archive).unwrap(), b"not a Zstandard frame");
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 2);

        let development = directory.path().join("raw-library");
        std::fs::write(&development, b"development library").unwrap();
        std::fs::remove_file(directory.path().join("manifest.tsv")).unwrap();
        assert!(locate_library(vec![archive.clone()], vec![development.clone()]).is_err());
        std::fs::remove_file(&archive).unwrap();
        assert_eq!(
            locate_library(vec![archive], vec![development.clone()]).unwrap(),
            LibrarySource::Development(development)
        );
        assert!(locate_library(Vec::new(), Vec::new()).is_err());
    }

    #[test]
    fn prepared_pixels_match_the_previous_palette_conversion_including_alpha() {
        let rgba: Vec<_> = [0, 1, 31, 64, 127, 128, 254, 255]
            .into_iter()
            .flat_map(|alpha| {
                (0..=255u8)
                    .flat_map(move |value| [value, 255 - value, value.wrapping_mul(7), alpha])
            })
            .collect();
        let size = [256, 8];
        for palette in [
            (egui::Color32::WHITE, egui::Color32::BLACK),
            (egui::Color32::BLACK, egui::Color32::WHITE),
            (
                egui::Color32::from_rgb(27, 38, 44),
                egui::Color32::from_rgb(224, 214, 182),
            ),
            (
                egui::Color32::from_rgba_unmultiplied(27, 38, 44, 127),
                egui::Color32::from_rgba_unmultiplied(224, 214, 182, 64),
            ),
        ] {
            // Preserve the former two-pass implementation as a test oracle.
            let mut expected = rgba.clone();
            for pixel in expected.as_chunks_mut::<4>().0 {
                for (channel, output) in pixel.iter_mut().take(3).enumerate() {
                    let value = u32::from(*output);
                    *output = ((u32::from(palette.1[channel]) * (255 - value)
                        + u32::from(palette.0[channel]) * value
                        + 127)
                        / 255) as u8;
                }
            }
            let expected = egui::ColorImage::from_rgba_unmultiplied(size, &expected);
            let actual = prepared_image(size, rgba.clone(), palette);
            assert_eq!(*actual, expected);
            assert!(
                actual
                    .pixels
                    .iter()
                    .zip(rgba.as_chunks::<4>().0.iter())
                    .all(|(prepared, original)| prepared.a() == original[3])
            );
        }
    }

    #[test]
    #[ignore = "requires cargo run --manifest-path xtask/Cargo.toml -- fetch-pdfium"]
    fn direct_display_raster_preserves_pixels_and_geometry_for_rotated_crop_boxes() {
        for rotation in [0, 90, 180, 270] {
            let bytes = crate::pdf::test_pdf_page(
                &format!("/Rotate {rotation} /CropBox [13.5 7.25 172.1 92.3]"),
                "1 0 0 rg 22.25 14.5 65.75 23.5 re f 0 0.25 1 rg 60 40 75 48 re f",
            );
            let document = engine()
                .unwrap()
                .load_pdf_from_byte_slice(&bytes, None)
                .unwrap();
            let page = document.pages().get(0).unwrap();
            let size = raster_size([page.width().value, page.height().value], 239).unwrap();
            let original_config =
                PdfRenderConfig::new().set_target_size(size[0] as i32, size[1] as i32);
            let original = render_pixels(&page, &original_config).unwrap();
            let config = display_config(size);
            let mut image = render_display_pixels(&page, size, &config).unwrap();
            assert_eq!(image.size, original.size);
            assert_eq!(image.as_raw(), original.rgba, "rotation={rotation}");
            let palette = (
                egui::Color32::from_rgb(27, 38, 44),
                egui::Color32::from_rgb(224, 214, 182),
            );
            DisplayPalette::new(palette).apply(&mut image);
            assert_eq!(image, *prepared_image(size, original.rgba, palette));

            let rect = page.links().iter().next().unwrap().rect().unwrap();
            let mut original = egui::Rect::NOTHING;
            for (x, y) in [
                (rect.left(), rect.top()),
                (rect.right(), rect.top()),
                (rect.left(), rect.bottom()),
                (rect.right(), rect.bottom()),
            ] {
                let (x, y) = page.points_to_pixels(x, y, &original_config).unwrap();
                original.extend_with(egui::pos2(
                    x as f32 / size[0] as f32,
                    y as f32 / size[1] as f32,
                ));
            }
            assert_eq!(display_rect(&page, &config, size, rect), Some(original));
        }
    }

    #[test]
    fn palette_changes_are_part_of_render_request_identity() {
        let key = RequestKey {
            revision: 1,
            pages: vec![0],
            scale: 100,
            palette: (egui::Color32::WHITE, egui::Color32::BLACK),
        };
        assert_ne!(
            key,
            RequestKey {
                palette: (egui::Color32::BLACK, egui::Color32::WHITE),
                ..key.clone()
            }
        );
    }

    #[test]
    #[ignore = "requires cargo run --manifest-path xtask/Cargo.toml -- fetch-pdfium"]
    fn native_pdfium_document_keeps_the_original_file_buffer_until_close() {
        let source: Arc<[u8]> = crate::pdf::test_pdf().into();
        let ownership = Arc::downgrade(&source);
        let document = load_shared_document(source.clone()).unwrap();
        drop(source);
        assert_eq!(ownership.strong_count(), 1);
        let page = document.pages().get(0).unwrap();
        assert_eq!(page.width().value, 200.0);
        drop(page);
        drop(document);
        assert!(ownership.upgrade().is_none());
    }

    #[test]
    fn thumbnail_preflight_rejects_cancelled_or_invalid_requests_without_pdfium() {
        assert!(
            thumbnail(b"invalid", 100, || true)
                .unwrap_err()
                .contains("superseded")
        );
        for limit in [0, u32::MAX] {
            assert!(
                thumbnail(b"invalid", limit, || false)
                    .unwrap_err()
                    .contains("dimensions")
            );
        }
    }

    #[test]
    #[ignore = "requires cargo run --manifest-path xtask/Cargo.toml -- fetch-pdfium"]
    fn native_thumbnails_preserve_pixels_rotation_white_background_and_cancellation() {
        let pdf = crate::pdf::test_pdf();
        let image = thumbnail(&pdf, 100, || false).unwrap();
        assert_eq!(image.size, [100, 50]);
        assert_eq!(image.rgba.len(), 100 * 50 * 4);
        assert!(
            image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| *pixel == [255, 0, 0, 255])
        );
        let rotated = crate::pdf::test_pdf_page("/Rotate 90", "1 0 0 rg 0 0 200 100 re f");
        assert_eq!(thumbnail(&rotated, 100, || false).unwrap().size, [50, 100]);
        let blank = crate::pdf::test_pdf_page("", "");
        assert!(
            thumbnail(&blank, 100, || false)
                .unwrap()
                .rgba
                .iter()
                .all(|byte| *byte == 255)
        );
        assert!(thumbnail(b"not a PDF", 100, || false).is_err());
        assert!(thumbnail(&pdf, 20_000, || false).is_err());
        // Check cancellation at each phase, including after a native render.
        for cancel_at in 1..=4 {
            let mut checks = 0;
            let result = thumbnail(&pdf, 100, || {
                checks += 1;
                checks == cancel_at
            });
            assert!(result.unwrap_err().contains("superseded"));
            assert_eq!(checks, cancel_at);
        }
    }

    #[test]
    fn raster_budget_and_invalid_dimensions() {
        assert!(raster_size([f32::NAN, 20.0], 100).is_err());
        assert!(raster_size([20.0, 20.0], 0).is_err());
        assert_eq!(raster_size([420.0, 550.0], 200).unwrap(), [840, 1100]);
        let size = raster_size([420.0, 550.0], 20000).unwrap();
        assert!(size[0] * size[1] <= 16 * 1024 * 1024 + 10000);
    }
    #[test]
    fn hover_targets_never_turn_external_urls_into_files_or_launch_actions() {
        assert!(matches!(
            uri_target("https://example.invalid/a".into()),
            Some(LinkTarget::Url(_))
        ));
        for file in [
            "file:///project/notes.tex",
            "notes.tex#L3",
            "figures/one.png",
        ] {
            assert!(matches!(
                uri_target(file.into()),
                Some(LinkTarget::Local(_))
            ));
        }
        for other in [
            "javascript:alert(1)",
            "//host/name",
            "file://remote/file",
            "data:text/html,x",
            "#foo",
        ] {
            assert!(uri_target(other.into()).is_none());
        }
    }

    #[test]
    fn external_links_are_allowlisted() {
        assert!(safe_url("https://example.com"));
        for uri in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "data:text/html,hello",
        ] {
            assert!(!safe_url(uri));
        }
    }

    #[test]
    #[ignore = "optimized worker probe; set TIPTOPTYP_PDFIUM_PROBE_A and _B to changed fixture PDFs"]
    fn native_fixture_probe() {
        let page_count: usize = std::env::var("TIPTOPTYP_PDFIUM_PROBE_PAGES")
            .unwrap_or_else(|_| "24".into())
            .parse()
            .unwrap();
        let page_index = page_count / 2;
        let a: Arc<[u8]> = std::fs::read(std::env::var("TIPTOPTYP_PDFIUM_PROBE_A").unwrap())
            .unwrap()
            .into();
        let b: Arc<[u8]> = std::fs::read(std::env::var("TIPTOPTYP_PDFIUM_PROBE_B").unwrap())
            .unwrap()
            .into();
        assert_ne!(*a, *b);
        for mode in [
            "fresh_worker_viewport_control",
            "retained_worker_viewport",
            "retained_worker_changed_pdf",
        ] {
            let mut worker = Worker::start(crate::worker::RepaintTarget::test());
            let mut samples = Vec::new();
            let mut opens = 0;
            let mut first = 0.0;
            for iteration in 0..35 {
                let start = std::time::Instant::now();
                if mode == "fresh_worker_viewport_control" {
                    worker = Worker::start(crate::worker::RepaintTarget::test());
                }
                let bytes = if mode == "retained_worker_changed_pdf" && iteration % 2 == 1 {
                    b.clone()
                } else {
                    a.clone()
                };
                worker.request(Request {
                    resident_pages: Vec::new(),
                    key: RequestKey {
                        revision: iteration + 1,
                        pages: vec![page_index],
                        scale: 429,
                        palette: (egui::Color32::WHITE, egui::Color32::BLACK),
                    },
                    bytes,
                });
                let reply = loop {
                    if let Some(reply) = worker.poll().0 {
                        break reply;
                    }
                    assert!(start.elapsed().as_secs() < 10);
                    std::thread::sleep(std::time::Duration::from_micros(100));
                };
                let batch = reply.result.unwrap();
                assert_eq!(batch.catalog.sizes.len(), page_count);
                assert_eq!(batch.pages.len(), 1);
                let elapsed = start.elapsed().as_secs_f64() * 1000.0;
                if iteration == 0 {
                    first = elapsed;
                }
                if iteration >= 5 {
                    samples.push(elapsed);
                    opens += usize::from(batch.parsed_new_document);
                }
            }
            let mut sorted = samples.clone();
            sorted.sort_by(f64::total_cmp);
            println!(
                "PDFIUM_PROBE {}",
                serde_json::json!({"mode": mode, "first_ms": first, "samples_ms": samples, "p50_ms": (sorted[14] + sorted[15]) / 2.0, "p95_ms": sorted[28], "document_opens": opens, "warmups": 5, "samples": 30, "profile": if cfg!(debug_assertions) { "debug" } else { "release" }, "pdfium": "chromium/7881", "scale": 4.29, "page_index": page_index, "page_count": page_count})
            );
        }
    }

    #[test]
    fn document_search_yields_to_pixels_and_resumes_without_rescanning_pages() {
        let mut request = SearchRequest {
            id: 1,
            key: SearchKey {
                revision: 1,
                query: "the".into(),
            },
            next_page: 0,
            hits: vec![],
        };
        let visited = std::cell::RefCell::new(Vec::new());
        assert_eq!(
            request.advance(
                6,
                || true,
                || visited.borrow().len() == 2,
                |index| {
                    visited.borrow_mut().push(index);
                    index % 2 == 0
                }
            ),
            SearchProgress::Paused
        );
        assert_eq!(request.next_page, 2);
        assert_eq!(request.hits, [0]);
        assert_eq!(
            request.advance(
                6,
                || true,
                || false,
                |index| {
                    visited.borrow_mut().push(index);
                    index % 2 == 0
                }
            ),
            SearchProgress::Complete
        );
        assert_eq!(*visited.borrow(), [0, 1, 2, 3, 4, 5]);
        assert_eq!(request.hits, [0, 2, 4]);
        assert_eq!(
            request.advance(
                7,
                || false,
                || false,
                |_| panic!("stale queries must not scan another page")
            ),
            SearchProgress::Cancelled
        );
    }

    #[test]
    fn search_and_raster_requests_have_independent_latest_wins_slots() {
        let worker = Worker::idle_for_tests();
        let key = RequestKey {
            revision: 1,
            pages: vec![0],
            scale: 100,
            palette: (egui::Color32::WHITE, egui::Color32::BLACK),
        };
        worker.request(Request {
            resident_pages: Vec::new(),
            key: key.clone(),
            bytes: Arc::from(&b"PDF placeholder"[..]),
        });
        worker.mailbox.0.lock().unwrap().reply = Some(Reply {
            key: key.clone(),
            result: Err("completed render marker".into()),
        });
        for query in ["the", "norm", ""] {
            worker.search(SearchKey {
                revision: 1,
                query: query.into(),
            });
            assert_eq!(
                worker.serial.load(Ordering::Acquire),
                1,
                "query edits must not cancel native rendering"
            );
            let state = worker.mailbox.0.lock().unwrap();
            assert_eq!(state.request.as_ref().unwrap().1.key, key);
            assert_eq!(state.reply.as_ref().unwrap().key, key);
            assert_eq!(
                state.search_request.as_ref().unwrap().key.query.as_ref(),
                query
            );
        }
        let search = SearchKey {
            revision: 1,
            query: "norm".into(),
        };
        worker.mailbox.0.lock().unwrap().search = Some(SearchReply {
            key: search.clone(),
            result: Ok(vec![0]),
        });
        let search_serial = worker.search_serial.load(Ordering::Acquire);
        worker.request(Request {
            resident_pages: Vec::new(),
            key: RequestKey {
                pages: vec![1],
                scale: 200,
                ..key.clone()
            },
            bytes: Arc::from(&b"PDF placeholder"[..]),
        });
        assert_eq!(worker.search_serial.load(Ordering::Acquire), search_serial);
        assert_eq!(
            worker.document_revision.load(Ordering::Acquire),
            search.revision
        );
        assert_eq!(
            worker.poll().1,
            Some(SearchReply {
                key: search,
                result: Ok(vec![0]),
            }),
            "new viewport pixels must not discard completed search hits"
        );
        worker.request(Request {
            resident_pages: Vec::new(),
            key: RequestKey { revision: 2, ..key },
            bytes: Arc::from(&b"new PDF placeholder"[..]),
        });
        assert_eq!(
            worker.document_revision.load(Ordering::Acquire),
            2,
            "a new document must cancel searches for its predecessor"
        );
    }

    fn find_fixture_pdf() -> Vec<u8> {
        const PAGES: usize = 12;
        let kids = (0..PAGES)
            .map(|page| format!("{} 0 R", 4 + 2 * page))
            .collect::<Vec<_>>()
            .join(" ");
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            format!("<< /Type /Pages /Count {PAGES} /Kids [{kids}] >>"),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        ];
        for page in 0..PAGES {
            let mut content = "BT /F1 9 Tf 24 770 Td 12 TL\n".to_owned();
            for line in 0..60 {
                content.push_str(&format!("(Mathematical preview equation and norm: the estimate remains valid. Page {page} line {line}.) Tj T*\n"));
            }
            content.push_str("ET\n");
            objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>", 5 + 2 * page));
            objects.push(format!(
                "<< /Length {} >>\nstream\n{content}endstream",
                content.len()
            ));
        }
        let mut pdf = "%PDF-1.4\n".to_owned();
        let mut offsets = vec![0];
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
        }
        let xref = pdf.len();
        pdf.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()));
        for offset in &offsets[1..] {
            pdf.push_str(&format!("{offset:010} 00000 n \n"));
        }
        pdf.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
            offsets.len()
        ));
        pdf.into_bytes()
    }

    #[test]
    #[ignore = "matched native PDF Find worker measurement; requires packaged PDFium"]
    fn native_find_work_probe() {
        use sha2::{Digest, Sha256};
        const WARMUPS: usize = 4;
        const SAMPLES: usize = 20;
        let bytes: Arc<[u8]> = find_fixture_pdf().into();
        let hash = hex::encode(Sha256::digest(&bytes));
        let worker = Worker::start(crate::worker::RepaintTarget::test());
        let initial = RequestKey {
            revision: 1,
            pages: vec![6],
            scale: 200,
            palette: (egui::Color32::WHITE, egui::Color32::BLACK),
        };
        let cold = std::time::Instant::now();
        worker.request(Request {
            resident_pages: Vec::new(),
            key: initial.clone(),
            bytes: bytes.clone(),
        });
        let first = receive(&worker).result.unwrap();
        assert_eq!(first.catalog.sizes.len(), 12);
        assert_eq!(first.pages.len(), 1);
        let cold_ms = cold.elapsed().as_secs_f64() * 1000.0;
        let mut samples = Vec::new();
        for iteration in 0..WARMUPS + SAMPLES {
            let query = ["equation", "norm", "absent-query", ""][iteration % 4];
            let key = SearchKey {
                revision: initial.revision,
                query: query.into(),
            };
            let start = std::time::Instant::now();
            worker.search(key.clone());
            let mut matches = None;
            while matches.is_none() {
                let (reply, search) = worker.poll();
                assert!(reply.is_none(), "Find must not produce replacement pixels");
                if let Some(reply) = search {
                    assert_eq!(reply.key, key);
                    matches = Some(reply.result.unwrap());
                }
                assert!(start.elapsed().as_secs() < 30, "PDF Find worker timed out");
                if matches.is_none() {
                    std::thread::sleep(std::time::Duration::from_micros(100));
                }
            }
            let expected: Vec<_> = if query == "equation" || query == "norm" {
                (0..12).collect()
            } else {
                vec![]
            };
            assert_eq!(matches.as_ref().unwrap(), &expected);
            if iteration >= WARMUPS {
                samples.push(serde_json::json!({ "query": query, "rendered_pages": 0, "rendered_pixels": 0, "render_ms": 0.0, "complete_ms": start.elapsed().as_secs_f64() * 1000.0, "match_pages": matches.unwrap() }));
            }
        }
        println!(
            "PDFIUM_FIND_PROBE {}",
            serde_json::json!({
                "mode": "independent-find", "fixture_sha256": hash, "fixture_bytes": bytes.len(),
                "fixture_pages": 12, "visible_page": 6, "scale": 2.0, "pdfium": "chromium/7881",
                "profile": if cfg!(debug_assertions) { "dev-opt1" } else { "release" },
                "cold_initial_render_ms": cold_ms, "warmup_queries": WARMUPS, "samples": samples,
                "scope": "one retained native PDFium worker, serial changed Find queries and clear; excludes UI/GPU/presentation"
            })
        );
    }

    fn receive(worker: &Worker) -> Reply {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            if let Some(reply) = worker.poll().0 {
                return reply;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "PDFium worker did not complete"
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    #[ignore = "requires cargo run --manifest-path xtask/Cargo.toml -- fetch-pdfium"]
    fn idle_worker_releases_native_pdf_and_reopens_for_find_and_render() {
        let worker = Worker::start_with_idle(crate::worker::RepaintTarget::test(), Duration::ZERO);
        let bytes: Arc<[u8]> = find_fixture_pdf().into();
        let key = RequestKey {
            revision: 1,
            pages: vec![0],
            scale: 50,
            palette: (egui::Color32::WHITE, egui::Color32::BLACK),
        };
        let render = || {
            worker.request(Request {
                key: key.clone(),
                bytes: bytes.clone(),
                resident_pages: Vec::new(),
            })
        };
        let wait_for_retirement = || {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while Arc::strong_count(&bytes) != 2 {
                assert!(
                    std::time::Instant::now() < deadline,
                    "native PDF reader did not retire"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        };

        render();
        let first = receive(&worker).result.unwrap();
        wait_for_retirement();
        let search = SearchKey {
            revision: key.revision,
            query: "equation".into(),
        };
        worker.search(search.clone());
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(reply) = worker.poll().1 {
                assert_eq!(reply.key, search);
                assert_eq!(reply.result.unwrap(), (0..12).collect::<Vec<_>>());
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "search did not reopen the native PDF"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        wait_for_retirement();

        render();
        let reopened = receive(&worker).result.unwrap();
        assert!(reopened.parsed_new_document);
        assert!(Arc::ptr_eq(&first.catalog, &reopened.catalog));
        assert_eq!(*first.pages[0].image, *reopened.pages[0].image);
    }

    #[test]
    #[ignore = "requires cargo run --manifest-path xtask/Cargo.toml -- fetch-pdfium"]
    fn link_names_distinguish_citations_from_sections_at_identical_coordinates() {
        let bytes = crate::pdf::test_pdf_objects(&[
            "<< /Type /Catalog /Pages 2 0 R /Names << /Dests << /Names [(cite.0@Li:Energy) 6 0 R (section.4) 7 0 R] >> >> >>",
            "<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R 5 0 R] >>",
            "<< /Type /Annot /Subtype /Link /Rect [10 20 30 40] /A << /S /GoTo /D (cite.0@Li:Energy) >> >>",
            "<< /Type /Annot /Subtype /Link /Rect [40 20 60 40] /Dest (section.4) >>",
            "<< /D [3 0 R /XYZ 50 671 null] >>",
            "<< /D [3 0 R /XYZ 50 671 null] >>",
        ]);
        let worker = Worker::start(crate::worker::RepaintTarget::test());
        worker.request(Request {
            resident_pages: Vec::new(),
            key: RequestKey {
                revision: 1,
                pages: vec![0],
                scale: 100,
                palette: (egui::Color32::WHITE, egui::Color32::BLACK),
            },
            bytes: bytes.into(),
        });
        let batch = receive(&worker).result.unwrap();
        let names: Vec<_> = batch.pages[0]
            .links
            .iter()
            .map(|(_, link)| match link {
                LinkTarget::Page { name, .. } => name.as_deref(),
                _ => None,
            })
            .collect();
        assert_eq!(names, [Some("cite.0@Li:Energy"), Some("section.4")]);
    }

    #[test]
    #[ignore = "requires cargo run --manifest-path xtask/Cargo.toml -- fetch-pdfium"]
    fn native_worker_reuses_documents_rejects_stale_and_survives_errors() {
        let worker = Worker::start(crate::worker::RepaintTarget::test());
        let bytes: Arc<[u8]> = crate::pdf::test_pdf().into();
        let key = RequestKey {
            revision: 1,
            pages: vec![0],
            scale: 100,
            palette: (egui::Color32::WHITE, egui::Color32::BLACK),
        };
        worker.request(Request {
            resident_pages: Vec::new(),
            key: key.clone(),
            bytes: bytes.clone(),
        });
        let first = receive(&worker).result.unwrap();
        assert!(first.parsed_new_document);
        assert_eq!(first.catalog.sizes, vec![[200.0, 100.0]]);
        assert_eq!(first.pages[0].image.size, [200, 100]);
        assert_eq!(first.pages[0].image.pixels[0], egui::Color32::RED);
        assert_eq!(first.pages[0].links.len(), 1);
        let recolored_key = RequestKey {
            palette: (
                egui::Color32::from_rgb(20, 30, 40),
                egui::Color32::from_rgb(200, 210, 220),
            ),
            ..key.clone()
        };
        worker.request(Request {
            resident_pages: Vec::new(),
            key: recolored_key.clone(),
            bytes: bytes.clone(),
        });
        let recolored = receive(&worker);
        assert_eq!(recolored.key, recolored_key);
        let recolored = recolored.result.unwrap();
        assert!(!recolored.parsed_new_document);
        let card = destination_image(bytes.clone(), 0, 200, recolored_key.palette).unwrap();
        assert_eq!(card, *recolored.pages[0].image);
        assert_eq!(
            recolored.pages[0].image.pixels[0],
            egui::Color32::from_rgb(20, 210, 220)
        );
        for scale in 110..=160 {
            worker.request(Request {
                resident_pages: Vec::new(),
                key: RequestKey {
                    scale,
                    ..key.clone()
                },
                bytes: bytes.clone(),
            });
        }
        let reply = receive(&worker);
        assert_eq!(reply.key.scale, 160);
        assert!(!reply.result.unwrap().parsed_new_document);
        worker.request(Request {
            resident_pages: Vec::new(),
            key: RequestKey {
                revision: 2,
                ..key.clone()
            },
            bytes: Arc::from(&b"not a PDF"[..]),
        });
        assert!(receive(&worker).result.is_err());
        worker.request(Request {
            resident_pages: Vec::new(),
            key: key.clone(),
            bytes: bytes.clone(),
        });
        assert!(receive(&worker).result.unwrap().parsed_new_document);
        let green: Arc<[u8]> = String::from_utf8(bytes.to_vec())
            .unwrap()
            .replace("1 0 0 rg", "0 1 0 rg")
            .into_bytes()
            .into();
        worker.request(Request {
            resident_pages: Vec::new(),
            key: RequestKey { revision: 3, ..key },
            bytes: green,
        });
        let batch = receive(&worker).result.unwrap();
        assert!(batch.parsed_new_document);
        assert_eq!(batch.pages[0].image.pixels[0], egui::Color32::GREEN);
        assert!(
            worker.poll().0.is_none(),
            "idle workers must not regenerate pages"
        );
    }
}
