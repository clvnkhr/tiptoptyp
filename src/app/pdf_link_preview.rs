//! Only an explicit heading click navigates. The URL variant cannot own a job.
use super::*;
#[path = "pdf_link_viewer.rs"]
mod viewer;
use crate::worker::{LatestJob, LatestJobPoll};
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hit {
    pub revision: u64,
    pub page: usize,
    pub link: usize,
    pub rect: Rect,
}
#[derive(Default)]
pub(super) enum Hover {
    #[default]
    Idle,
    Waiting(Hit, f64),
    Open(Hit, Box<Card>),
}
impl Hover {
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn inspected_window(&self) -> Option<[f32; 4]> {
        if let Self::Open(_, card) = self
            && let Body::Page(viewer) = &card.body
        {
            Some(viewer.inspected_window())
        } else {
            None
        }
    }

    pub(super) fn captures_input(&self, pos: Option<Pos2>) -> bool {
        matches!(self, Self::Open(_,card) if matches!(&card.body, Body::Page(page)
            if page.dragging || pos.is_some_and(|p|card.rect.contains(p))))
    }
}

pub(super) struct Card {
    rect: Rect,
    heading: Heading,
    body: Body,
}
enum Heading {
    Fixed(String, Option<Jump>),
    Citation { key: String, page: usize },
}
#[derive(Clone)]
enum Jump {
    File(PathBuf, Option<(usize, usize)>),
    Inverse(usize, Pos2),
}
enum Body {
    Url,
    Page(viewer::Viewer),
    Loading(LatestJob<Contents>),
    Text(String),
    Image(egui::TextureHandle, Rect),
    Unavailable,
}
type Location = (PathBuf, Option<(usize, usize)>);
struct Contents {
    local: Option<Location>,
    content: Content,
}
enum Content {
    Image(crate::pdf::PreviewPage, Rect),
    Text(String),
}
fn destination_crop(size: [f32; 2], point: Option<Pos2>) -> Rect {
    let [w, h] = size;
    let height = (w * 0.4).min(h);
    let top = point.map_or(0., |p| (p.y - height * 0.2).clamp(0., h - height));
    Rect::from_min_max(egui::pos2(0., top / h), egui::pos2(1., (top + height) / h))
}
fn local_contents(root: &Path, source: &Path, uri: &str) -> Result<Contents, String> {
    use std::io::Read;
    let url = url::Url::from_file_path(source)
        .map_err(|_| "base")?
        .join(uri)
        .map_err(|_| "path")?;
    if url.scheme() != "file" || url.host_str().is_some() {
        return Err("external".into());
    }
    let path = url.to_file_path().map_err(|_| "path")?;
    let rel = path.strip_prefix(root).map_err(|_| "outside project")?;
    // Do not follow links, hidden directories, special files or volume aliases.
    let mut checked = root.to_owned();
    for c in rel.components() {
        let std::path::Component::Normal(c) = c else {
            return Err("invalid path".into());
        };
        if c.to_string_lossy().starts_with('.') {
            return Err("private".into());
        }
        checked.push(c);
        if checked.symlink_metadata().map_or(true, |m| m.is_symlink()) {
            return Err("unavailable".into());
        }
    }
    let meta = checked.metadata().map_err(|_| "unavailable")?;
    if !meta.is_file()
        || meta.len() > 8 * 1024 * 1024
        || !checked
            .canonicalize()
            .map_err(|_| "path")?
            .starts_with(root.canonicalize().map_err(|_| "path")?)
    {
        return Err("unsupported".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .map_err(|_| "open")?
        .take(8 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|_| "read")?;
    let line = source_position_from_url(&url);
    let content = match crate::document::detect_document(&path, &bytes)? {
        DocumentKind::Image => {
            let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                .with_guessed_format()
                .map_err(|_| "image")?;
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(8192);
            limits.max_image_height = Some(8192);
            limits.max_alloc = Some(64 * 1024 * 1024);
            reader.limits(limits);
            let image = reader
                .decode()
                .map_err(|_| "image")?
                .thumbnail(760, 430)
                .into_rgba8();
            Content::Image(
                crate::pdf::PreviewPage {
                    size: [image.width() as usize, image.height() as usize],
                    rgba: image.into_raw(),
                },
                Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
            )
        }
        DocumentKind::Pdf => Content::Image(
            crate::pdfium::thumbnail_at(&bytes, pdf_page_from_url(&url).unwrap_or(0), 760, || {
                false
            })?,
            Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
        ),
        _ => {
            let text = std::str::from_utf8(&bytes).map_err(|_| "text")?;
            if text.contains('\0') {
                return Err("binary".into());
            }
            let slice = text
                .lines()
                .skip(line.unwrap_or((1, 1)).0.saturating_sub(1))
                .take(8)
                .map(|s| s.chars().take(78).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            Content::Text(slice)
        }
    };
    Ok(Contents {
        local: Some((path, line)),
        content,
    })
}
// hyperref uses cite.<key> for BibTeX and cite.<refsection>@<key> for
// biblatex. In particular a printed "4" carries no source identity.
fn citation_key(anchor: &str) -> Option<&str> {
    let name = anchor.strip_prefix("cite.")?;
    let key = match name.split_once('@') {
        Some((section, key))
            if !section.is_empty() && section.bytes().all(|b| b.is_ascii_digit()) =>
        {
            key
        }
        _ => name,
    };
    (!key.is_empty()).then_some(key)
}

impl Heading {
    // A citation key belongs to the PDF. Its file and line belong to the
    // current index, which can be replaced while the viewer remains open.
    fn resolve(&self, index: Option<&ProjectIndex>) -> (String, Option<Jump>) {
        match self {
            Self::Fixed(title, jump) => (title.clone(), jump.clone()),
            Self::Citation { key, page } => {
                let entry = index.and_then(|i| i.tex_citations.get(key));
                let file = entry
                    .and_then(|e| e.path.file_name())
                    .and_then(|s| s.to_str())
                    .unwrap_or("Bibliography");
                (
                    format!("{key} · {file} · p. {}", page + 1),
                    entry.map(|e| Jump::File(e.path.to_path_buf(), Some((e.line, 1)))),
                )
            }
        }
    }
}

fn destination_heading(
    index: Option<&ProjectIndex>,
    labels: Option<&crate::tex::labels::CompiledLabels>,
    anchor: &str,
    page: usize,
) -> Option<Heading> {
    if let Some(key) = citation_key(anchor) {
        return Some(Heading::Citation {
            key: key.to_owned(),
            page,
        });
    }
    let index = index?;
    let labels = labels?;
    let mut found = index.tags.iter().filter(|tag| {
        labels
            .get(&tag.label)
            .and_then(|label| label.anchor.as_deref())
            == Some(anchor)
    });
    let tag = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let n = index.reference_indexes_for_label(&tag.label).len();
    let title = format!(
        "{} · {} ref{} · p. {}",
        tag.label,
        n,
        if n == 1 { "" } else { "s" },
        page + 1
    );
    Some(Heading::Fixed(
        title,
        Some(Jump::File(tag.path.clone(), Some((tag.line, 1)))),
    ))
}
impl EditorApp {
    fn pdf_card(
        &self,
        ctx: &egui::Context,
        view: &PdfiumView,
        hit: Hit,
        can_seek: bool,
        use_index: bool,
    ) -> Option<Card> {
        let resident = view.residents.get(&hit.page)?;
        let (_, target) = resident.links.get(hit.link)?;
        let heading;
        let body = match target {
            LinkTarget::Url(url) => {
                heading = Heading::Fixed(url.clone(), None);
                Body::Url
            }
            LinkTarget::Local(uri) => {
                heading = Heading::Fixed(uri.clone(), None);
                let mut job = LatestJob::default();
                let root = self.workspace_root.clone();
                let path = view.path.clone();
                let uri = uri.clone();
                job.start_and_repaint("pdf-local-preview", ctx, move || {
                    local_contents(&root, &path, &uri)
                })
                .ok()?;
                Body::Loading(job)
            }
            LinkTarget::Page { page, point, name } => {
                let page = *page;
                let size = *view.catalog.as_ref()?.sizes.get(page)?;
                heading = name
                    .as_deref()
                    .and_then(|name| {
                        destination_heading(
                            (use_index && self.tex_reference_index_is_current())
                                .then_some(&self.project_index),
                            self.preview.compiled_tex_labels(),
                            name,
                            page,
                        )
                    })
                    .unwrap_or_else(|| {
                        Heading::Fixed(
                            format!("Page {}", page + 1),
                            can_seek.then(|| {
                                Jump::Inverse(page, point.unwrap_or(egui::pos2(size[0] / 2., 36.)))
                            }),
                        )
                    });
                Body::Page(viewer::Viewer::new(view, page, size, *point)?)
            }
        };
        Some(Card {
            rect: Rect::NOTHING,
            heading,
            body,
        })
    }
    pub(super) fn show_pdf_link_preview(
        &mut self,
        ui: &mut egui::Ui,
        asset: bool,
        viewport: Rect,
        can_seek: bool,
        live: bool,
    ) {
        let view = if asset {
            &mut self.pdfium_asset
        } else {
            &mut self.pdfium_preview
        };
        let hover = std::mem::take(&mut view.hover);
        let hit = view.hit.take();
        let Some(pos) = ui.input(|i| {
            (i.focused && !i.key_pressed(egui::Key::Escape))
                .then(|| i.pointer.hover_pos())
                .flatten()
        }) else {
            return;
        };
        let on_card = matches!(&hover, Hover::Open(_, card) if card.rect.contains(pos));
        let viewer_owns_input = hover.captures_input(Some(pos));
        if view.active_revision != view.revision
            || (!viewer_owns_input
                && (!viewport.contains(pos)
                    || ui.input(|i| {
                        (!on_card && i.pointer.any_click())
                            || i.smooth_scroll_delta != Vec2::ZERO
                            || i.zoom_delta() != 1.
                    })))
        {
            return;
        }
        let now = ui.input(|i| i.time);
        let delay = self.settings.hover_delay_ms as f64 / 1000.;
        let (hit, mut card) = match hover {
            Hover::Open(h, card)
                if h.revision == view.active_revision
                    && (viewer_owns_input
                        || hit == Some(h)
                        || card.rect.expand(4.).contains(pos)
                        || h.rect.expand(4.).contains(pos)) =>
            {
                (h, card)
            }
            other => {
                let Some(h) = hit else { return };
                let at = match other {
                    Hover::Waiting(prev, at) if prev == h => at,
                    _ => now + delay,
                };
                if at > now {
                    view.hover = Hover::Waiting(h, at);
                    ui.ctx()
                        .request_repaint_after(Duration::from_secs_f64(at - now));
                    return;
                }
                let view = if asset {
                    &self.pdfium_asset
                } else {
                    &self.pdfium_preview
                };
                let Some(card) = self.pdf_card(ui.ctx(), view, h, can_seek, !asset && live) else {
                    return;
                };
                (h, Box::new(card))
            }
        };
        let index = (matches!(card.heading, Heading::Citation { .. })
            && !asset
            && live
            && self.tex_reference_index_is_current())
        .then_some(&self.project_index);
        if let Some(jump) = card.paint(ui, viewport, hit.rect, asset, index) {
            self.jump_from_card(jump);
            return;
        }
        let view = if asset {
            &mut self.pdfium_asset
        } else {
            &mut self.pdfium_preview
        };
        view.hover = Hover::Open(hit, card);
    }
    fn jump_from_card(&mut self, jump: Jump) {
        match jump {
            Jump::File(path, line) => {
                self.navigate_file_location(path, None, line, "following a preview link")
            }
            Jump::Inverse(page, p) => self.request_synctex(
                crate::synctex::Query::Page {
                    page,
                    x: p.x,
                    y: p.y,
                },
                false,
            ),
        }
    }
}
impl Card {
    fn paint(
        &mut self,
        ui: &egui::Ui,
        viewport: Rect,
        anchor: Rect,
        asset: bool,
        index: Option<&ProjectIndex>,
    ) -> Option<Jump> {
        let mut clicked = false;
        if let Body::Loading(job) = &mut self.body {
            match job.poll() {
                LatestJobPoll::Ready(data) => {
                    if let Some((path, line)) = data.local {
                        let title = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        self.heading = Heading::Fixed(title, Some(Jump::File(path, line)));
                    }
                    self.body = match data.content {
                        Content::Text(s) => Body::Text(s),
                        Content::Image(image, uv) => Body::Image(
                            ui.ctx().load_texture(
                                "pdf-hover",
                                egui::ColorImage::from_rgba_unmultiplied(image.size, &image.rgba),
                                Default::default(),
                            ),
                            uv,
                        ),
                    };
                }
                LatestJobPoll::Failed(_) => self.body = Body::Unavailable,
                _ => {}
            }
        }
        let (title, jump) = self.heading.resolve(index);
        let top_space = anchor.top() - viewport.top();
        let bottom_space = viewport.bottom() - anchor.bottom();
        let viewer = matches!(self.body, Body::Page(_));
        let (width, below) = if viewer {
            let width = (viewport.width() - 24.)
                .min(620.)
                .min((top_space.max(bottom_space) - 52.) / 0.4)
                .max(42.);
            (
                width,
                bottom_space >= width * 0.4 + 52. || bottom_space >= top_space,
            )
        } else {
            (
                (viewport.width() - 20.).clamp(42., 385.),
                bottom_space >= 230. || bottom_space >= top_space,
            )
        };
        let (pivot, origin) = if below {
            (egui::Align2::LEFT_TOP, anchor.left_bottom())
        } else {
            (egui::Align2::LEFT_BOTTOM, anchor.left_top())
        };
        let area = egui::Area::new(viewport_scoped_id(ui.ctx(), "pdf-hover").with(asset))
            .order(egui::Order::Foreground)
            .movable(false)
            .interactable(viewer || jump.is_some())
            .constrain_to(viewport)
            .pivot(pivot)
            .fixed_pos(origin)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(width);
                    if jump.is_some() {
                        let heading = ui.link(egui::RichText::new(title).small());
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        if matches!(self.heading, Heading::Citation { .. }) {
                            crate::desktop_test::observe("preview.link.bibliography", &heading);
                        }
                        clicked = heading.clicked();
                    } else {
                        ui.add(egui::Label::new(title).wrap());
                    }
                    match &mut self.body {
                        Body::Page(page) => page.paint(ui, width),
                        Body::Text(text) => {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(text.as_str()).monospace().small(),
                                )
                                .wrap(),
                            );
                        }
                        Body::Image(texture, uv) => {
                            let size = texture.size_vec2() * uv.size();
                            let size = size * (width / size.x).min(215. / size.y);
                            ui.add(egui::Image::new((texture.id(), size)).uv(*uv));
                        }
                        _ => {}
                    }
                })
            });
        self.rect = area.response.rect;
        if clicked { jump } else { None }
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[derive(Default)]
pub(in crate::app) enum WebHover {
    #[default]
    Idle,
    Loading(u64, DocumentKey, LatestJob<(Location, String)>),
    Ready(u64, DocumentKey, Location),
}
#[cfg(any(target_os = "macos", target_os = "windows"))]
impl EditorApp {
    fn send_link_info(&self, token: u64, title: &str, body: &str) {
        if let Some(view) = self.webview.as_ref() {
            let title = serde_json::json!(title);
            let _ = view.evaluate_script(&format!(
                "window.tiptoptypLinkInfo?.({token},{title},{body})"
            ));
        }
    }
    pub(in crate::app) fn web_link_hover(
        &mut self,
        context: &egui::Context,
        value: &serde_json::Value,
    ) {
        let Some(token) = value["token"].as_u64() else {
            return;
        };
        let key = self.document().key();
        match value["type"].as_str() {
            Some("preview-link-heading") => {
                let Some(title) = value["text"].as_str() else {
                    return;
                };
                if let Some(label) = heading_info(&self.project_index, title) {
                    self.send_link_info(token, &label, "null");
                }
            }
            Some("preview-link-dismiss") => {
                if matches!(self.web_hover, WebHover::Loading(id,..)|WebHover::Ready(id,..) if id==token)
                {
                    self.web_hover = WebHover::Idle;
                }
            }
            Some("preview-link-local") => {
                let Some(uri) = value["href"].as_str() else {
                    return;
                };
                // The child document cannot probe arbitrary workspace files.
                // Only a literal file link authored in this preview is eligible.
                if uri.is_empty()
                    || uri.len() > 4096
                    || !self
                        .tabs
                        .pdf_record(self.tabs.preview_id())
                        .document
                        .source()
                        .contains(&format!("\"{uri}\""))
                {
                    return;
                }
                let uri = uri.to_owned();
                let path = self.preview_document_path();
                let root = self.workspace_root.clone();
                let mut job = LatestJob::default();
                if job
                    .start_and_repaint("preview-local", context, move || {
                        let contents = local_contents(&root, &path, &uri)?;
                        let body = match contents.content {
                            Content::Text(s) => serde_json::json!({"text":s}).to_string(),
                            Content::Image(image, _) => {
                                #[derive(serde::Serialize)]
                                struct Payload {
                                    size: [usize; 2],
                                    rgba: Vec<u8>,
                                }
                                serde_json::to_string(&Payload {
                                    size: image.size,
                                    rgba: image.rgba,
                                })
                                .map_err(|e| e.to_string())?
                            }
                        };
                        Ok((contents.local.ok_or("missing file")?, body))
                    })
                    .is_ok()
                {
                    self.web_hover = WebHover::Loading(token, key, job)
                }
            }
            Some("preview-link-open") => {
                if let WebHover::Ready(id, owner, (path, line)) =
                    std::mem::take(&mut self.web_hover)
                    && id == token
                    && owner == key
                {
                    self.navigate_file_location(path, None, line, "following a preview link");
                }
            }
            _ => {}
        }
    }
    pub(in crate::app) fn poll_web_link_hover(&mut self) {
        let current = self.document().key();
        if let WebHover::Loading(token, owner, job) = &mut self.web_hover {
            let token = *token;
            if current != *owner {
                self.web_hover = WebHover::Idle;
                return;
            }
            match job.poll() {
                LatestJobPoll::Ready((location, body)) => {
                    self.send_link_info(
                        token,
                        &location.0.file_name().unwrap_or_default().to_string_lossy(),
                        &body,
                    );
                    self.web_hover = WebHover::Ready(token, current, location);
                }
                LatestJobPoll::Failed(_) => self.web_hover = WebHover::Idle,
                _ => {}
            }
        }
    }
}
#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn heading_info(index: &crate::project_index::ProjectIndex, title: &str) -> Option<String> {
    let mut headings = index.outline.iter().filter(|h| h.title.trim() == title);
    let h = headings.next()?;
    if headings.next().is_some() {
        return None;
    }
    let mut tags = index
        .tags
        .iter()
        .filter(|t| t.line == h.line && t.path == h.path);
    let tag = tags.next()?;
    if tags.next().is_some() {
        return None;
    }
    let n = index.reference_indexes_for_tag(&tag.label).len();
    Some(format!(
        "{} · {n} ref{} · {title}",
        tag.label,
        if n == 1 { "" } else { "s" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tag_titles_require_one_unambiguous_target() {
        use crate::{
            project_index::{OutlineEntry, ProjectIndex, ReferenceEntry},
            tex::labels::{AuxRecord, CompiledLabels, aux_record},
        };
        let mut index = ProjectIndex::default();
        let tag = ReferenceEntry {
            path: "main.tex".into(),
            line: 8,
            label: "balance".into(),
            tex_kind: None,
        };
        index.tags.push(tag.clone());
        index.outline.push(OutlineEntry {
            title: "Balance".into(),
            line: 8,
            path: tag.path.clone(),
            level: 1,
        });
        assert_eq!(
            heading_info(&index, "Balance").as_deref(),
            Some("balance · 0 refs · Balance")
        );
        let mut labels = CompiledLabels::default();
        for line in [
            r"\newlabel{balance}{{4}{1}{}{section.4}{}}",
            r"\newlabel{section}{{4}{1}{}{section.4}{}}",
        ] {
            let Some(AuxRecord::Label(key, label)) = aux_record(line) else {
                panic!("fixture")
            };
            labels.record(key, label);
        }
        let title = |i: &ProjectIndex, anchor: &str| {
            destination_heading(Some(i), Some(&labels), anchor, 0).map(|h| h.resolve(Some(i)))
        };
        assert_eq!(
            title(&index, "section.4").unwrap().0,
            "balance · 0 refs · p. 1"
        );
        assert!(title(&index, "4").is_none());
        assert!(title(&index, "[4]").is_none());
        let (key, jump) = title(&index, "cite.0@Li:Energy").unwrap();
        assert_eq!(key, "Li:Energy · Bibliography · p. 1");
        assert!(jump.is_none());
        Arc::make_mut(&mut index.tex_citations).insert(
            "Li:Energy".into(),
            crate::project_index::Citation {
                path: Path::new("papers.bib").into(),
                line: 5,
                summary: None,
            },
        );
        for name in ["cite.0@Li:Energy", "cite.123@Li:Energy", "cite.Li:Energy"] {
            let heading = destination_heading(None, None, name, 14).unwrap();
            let (key, jump) = heading.resolve(None);
            assert_eq!(key, "Li:Energy · Bibliography · p. 15");
            assert!(jump.is_none());
            let (key, jump) = heading.resolve(Some(&index));
            assert_eq!(key, "Li:Energy · papers.bib · p. 15");
            assert!(
                matches!(jump,Some(Jump::File(path, Some((5, 1)))) if path == Path::new("papers.bib"))
            );
            assert!(heading.resolve(None).1.is_none());
        }
        index.tags.push(ReferenceEntry {
            label: "section".into(),
            ..tag
        });
        assert!(title(&index, "section.4").is_none());
        assert!(heading_info(&index, "Balance").is_none());
    }

    #[test]
    fn local_cards_only_read_ordinary_project_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("paper");
        std::fs::create_dir(&root).unwrap();
        let source = root.join("doc.pdf");
        std::fs::write(root.join("args.tex"), "\\section{Example}").unwrap();
        std::fs::write(dir.path().join("outside.tex"), "outside").unwrap();
        std::fs::write(root.join(".token"), "private").unwrap();
        let item = local_contents(&root, &source, "args.tex").unwrap();
        assert!(matches!(item.content,Content::Text(text) if text=="\\section{Example}"));
        for link in [
            "https://example.test/",
            "file://remote/args.tex",
            "../outside.tex",
            "%2e%2e/outside.tex",
            ".token",
        ] {
            assert!(local_contents(&root, &source, link).is_err());
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.path().join("outside.tex"), root.join("escape.tex"))
                .unwrap();
            assert!(local_contents(&root, &source, "escape.tex").is_err());
        }
    }
    #[test]
    fn initial_view_preserves_both_page_edges() {
        let crop = destination_crop([612., 792.], Some(egui::pos2(50., 121.)));
        assert!(
            crop.contains(egui::pos2(0.03, 0.16)) && crop.contains(egui::pos2(0.97, 0.16)),
            "{crop:?}"
        );
    }
    #[test]
    fn crop_follows_actual_target_without_spilling_beyond_page() {
        for y in [0., 320., 729., 800.] {
            let rect = destination_crop([600., 800.], Some(egui::pos2(250., y)));
            assert!(
                rect.top() >= 0. && rect.bottom() <= 1. && rect.contains(egui::pos2(0.5, y / 800.))
            );
        }
    }
}
