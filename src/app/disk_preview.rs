//! A same-name PDF can display immediately during startup. It has no build key.
use super::*;
use std::io::Read as _;

#[derive(Default)]
pub(super) enum State {
    #[default]
    Idle,
    Reading {
        owner: PdfSource,
        job: LatestJob<Option<Arc<[u8]>>>,
    },
    Checked(PdfSource),
}

impl EditorApp {
    pub(super) fn tick_disk_preview(&mut self, context: &egui::Context) {
        if self.snapshot_scene.is_some() || !self.source_preview_available() {
            self.disk_preview = State::Idle;
            return;
        }
        let owner = self.pdf_output_source();
        let phase = std::mem::take(&mut self.disk_preview);
        self.disk_preview = match phase {
            State::Checked(current) if current == owner => State::Checked(owner),
            State::Reading {
                owner: current,
                mut job,
            } if current == owner => match job.poll() {
                LatestJobPoll::Pending => State::Reading { owner, job },
                LatestJobPoll::Ready(Some(pdf)) => {
                    self.preview.content.offer_disk_preview(pdf);
                    State::Checked(owner)
                }
                _ => State::Checked(owner),
            },
            _ if self.preview_visible() && self.preview.content.pdf().is_none() => {
                let Some(path) = self.pdf_output_record().document.path().as_ref() else {
                    return;
                };
                let pdf = path.with_extension("pdf");
                let mut job = LatestJob::default();
                if job
                    .start_and_repaint("Read existing PDF", context, move || Ok(read_pdf(&pdf)))
                    .is_ok()
                {
                    State::Reading { owner, job }
                } else {
                    State::Checked(owner)
                }
            }
            _ => State::Idle,
        };
    }
}

fn read_pdf(path: &Path) -> Option<Arc<[u8]>> {
    const MAX_BYTES: u64 = 128 * 1024 * 1024;
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_BYTES {
        return None;
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK);
    }
    let mut file = options.open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut header = [0; 5];
    file.read_exact(&mut header).ok()?;
    if &header != b"%PDF-" {
        return None;
    }
    let mut bytes = Vec::from(header);
    file.take(MAX_BYTES + 1 - header.len() as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_BYTES).then(|| bytes.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_preview_never_claims_current_build_provenance() {
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("paper.pdf");
        fs::write(&pdf, "%PDF-1.7").unwrap();
        let mut preview = tiptoptyp_core::preview::PreviewContent::<()>::default();
        assert!(preview.offer_disk_preview(read_pdf(&pdf).unwrap()));
        assert!(preview.is_disk_preview());
        assert!(preview.artifact_key().is_none());
        let key = crate::compiler::ArtifactKey {
            revision: 2,
            generation: 3,
        };
        preview.accept_artifact(key, Arc::from(b"compiled".as_slice()));
        assert!(!preview.offer_disk_preview(read_pdf(&pdf).unwrap()));
        assert_eq!(preview.artifact_key(), Some(key));
        fs::write(pdf, "wrong file").unwrap();
        assert!(read_pdf(&dir.path().join("paper.pdf")).is_none());
    }
}
