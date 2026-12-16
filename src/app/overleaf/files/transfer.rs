//! Limit each WebKit message to a single acknowledged chunk. At most one
//! local upload and the bridge's two concurrent downloads are active.
use super::*;
use crate::overleaf::MAX_FILE_BYTES;
use base64::{Engine, engine::general_purpose::STANDARD};
const CHUNK: usize = 768 * 1024;
#[derive(Default)]
pub(super) struct Transfers {
    loading: LatestJob<(u64, PathBuf, String, Vec<u8>)>,
    upload: Option<Upload>,
    downloads: BTreeMap<String, Download>,
}
struct Upload {
    epoch: u64,
    request: u64,
    path: String,
    bytes: Vec<u8>,
    next: usize,
}
struct Download {
    epoch: u64,
    path: String,
    length: usize,
    text: String,
}
impl Upload {
    fn part(&mut self) -> BrowserCommand {
        let offset = self.next;
        let length = self.bytes.len();
        self.next = length.min(offset + CHUNK);
        let (parent, name) = self.path.rsplit_once('/').unwrap_or(("", &self.path));
        BrowserCommand::UploadPart {
            epoch: self.epoch,
            request: self.request,
            parent: parent.into(),
            name: name.into(),
            offset,
            length,
            base64: STANDARD.encode(&self.bytes[offset..self.next]),
        }
    }
}
impl Transfers {
    pub(super) fn prepare(
        &mut self,
        epoch: u64,
        root: &Path,
        path: &str,
        request: u64,
        ctx: &egui::Context,
    ) -> Result<Option<BrowserCommand>, String> {
        match self.loading.poll() {
            LatestJobPoll::Pending => return Ok(None),
            LatestJobPoll::Failed(e) => return Err(e),
            LatestJobPoll::Ready((owner, dir, relative, bytes))
                if owner == epoch && root == dir && relative == path =>
            {
                let mut upload = Upload {
                    epoch,
                    request,
                    path: relative,
                    bytes,
                    next: 0,
                };
                let part = upload.part();
                self.upload = (upload.next < upload.bytes.len()).then_some(upload);
                return Ok(Some(part));
            }
            _ => {}
        }
        let dir = root.to_owned();
        let path = path.to_owned();
        self.loading
            .start_and_repaint("Read Overleaf upload", ctx, move || {
                let bytes = crate::overleaf::disk::read(&dir, &path)?;
                Ok((epoch, dir, path, bytes))
            })?;
        Ok(None)
    }
    pub(super) fn finish(&mut self) {
        self.upload = None;
    }
}
impl super::super::State {
    pub(in crate::app::overleaf) fn transfer_event(
        &mut self,
        event: BrowserEvent,
    ) -> Result<Option<BrowserEvent>, String> {
        let transfer = &mut self.files.transfer;
        match event {
            BrowserEvent::UploadNext {
                epoch,
                request,
                offset,
            } => {
                let Some(upload) = transfer
                    .upload
                    .as_mut()
                    .filter(|u| u.epoch == epoch && u.request == request && u.next == offset)
                else {
                    return Ok(None);
                };
                if !matches!(&self.files.delivery,outbox::Delivery::Waiting{epoch:e, request:r,path,..} if *e==epoch&&*r==request&&*path==upload.path)
                    || self
                        .connection
                        .as_ref()
                        .and_then(|c| c.model.tree())
                        .and_then(|t| t.entry(t.id_for_path(&upload.path)?))
                        .is_none_or(|e| !e.awaiting_creation())
                {
                    transfer.finish();
                    return Ok(None);
                }
                let part = upload.part();
                if upload.next == upload.bytes.len() {
                    transfer.finish();
                }
                self.send(part)?;
                Ok(None)
            }
            BrowserEvent::FilePart {
                epoch,
                id,
                path,
                offset,
                length,
                base64,
            } => {
                let invalid = "Invalid Overleaf download chunk.";
                if self
                    .connection
                    .as_ref()
                    .and_then(|c| c.model.tree())
                    .and_then(|t| t.entry(&id))
                    .is_none_or(|e| e.kind != EntryKind::File || e.path != path)
                {
                    transfer.downloads.remove(&id);
                    return Ok(None);
                }
                if length > MAX_FILE_BYTES
                    || length == 0
                    || offset >= length
                    || !offset.is_multiple_of(CHUNK)
                    || base64.len() != (length - offset).min(CHUNK).div_ceil(3) * 4
                    || !base64.is_ascii()
                {
                    return Err(invalid.into());
                }
                if offset == 0 {
                    transfer.downloads.retain(|_, d| d.epoch == epoch);
                    transfer.downloads.remove(&id);
                    if transfer.downloads.len() >= 2 {
                        return Err(invalid.into());
                    }
                    transfer.downloads.insert(
                        id.clone(),
                        Download {
                            epoch,
                            path: path.clone(),
                            length,
                            text: String::new(),
                        },
                    );
                }
                let current = transfer.downloads.get_mut(&id).ok_or(invalid)?;
                if current.epoch != epoch
                    || current.length != length
                    || current.path != path
                    || current.text.len() != offset / 3 * 4
                {
                    return Err(invalid.into());
                }
                current.text.push_str(&base64);
                if offset + CHUNK >= length {
                    let data = transfer.downloads.remove(&id).unwrap();
                    return Ok(Some(BrowserEvent::File {
                        epoch,
                        id,
                        path,
                        base64: data.text,
                    }));
                }
                self.send(BrowserCommand::FileNext {
                    epoch,
                    id,
                    offset: offset + CHUNK,
                })?;
                Ok(None)
            }
            other => Ok(Some(other)),
        }
    }
}
