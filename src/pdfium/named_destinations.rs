//! Exact PDF destination identity, independent of printed numbers and coordinates.
//! These handles belong to one open PDFium document. Only strings leave the worker.
use super::*;
use std::{cell::OnceCell, collections::HashMap};

pub(super) struct ParsedDocument {
    pub doc: PdfDocument<'static>,
    names: OnceCell<HashMap<usize, Option<Arc<str>>>>,
}

impl ParsedDocument {
    pub fn new(doc: PdfDocument<'static>) -> Self {
        Self {
            doc,
            names: OnceCell::new(),
        }
    }

    #[expect(
        unsafe_code,
        reason = "PDFium's safe link wrapper omits destination identity"
    )]
    pub fn link_name(&self, page: &PdfPage<'_>, index: usize) -> Option<Arc<str>> {
        let api = self.doc.bindings();
        let document = api.get_handle_from_document(&self.doc);
        let mut start = i32::try_from(index).ok()?;
        let mut link = std::ptr::null_mut();
        // SAFETY: use the same page and enumeration index as PdfPageLinks::get.
        // All handles remain borrowed from this open document on its own worker.
        let destination = unsafe {
            if api.FPDFLink_Enumerate(api.get_handle_from_page(page), &mut start, &mut link) == 0
                || link.is_null()
            {
                return None;
            }
            let direct = api.FPDFLink_GetDest(document, link);
            if direct.is_null() {
                let action = api.FPDFLink_GetAction(link);
                if action.is_null() {
                    return None;
                }
                api.FPDFAction_GetDest(document, action)
            } else {
                direct
            }
        };
        if destination.is_null() {
            return None;
        }
        self.names
            .get_or_init(|| self.names_by_destination())
            .get(&(destination as usize))?
            .clone()
    }

    #[expect(
        unsafe_code,
        reason = "PDFium exposes named destinations only through its C bindings"
    )]
    fn names_by_destination(&self) -> HashMap<usize, Option<Arc<str>>> {
        let api = self.doc.bindings();
        let document = api.get_handle_from_document(&self.doc);
        let mut names = HashMap::new();
        // Bound work and storage for untrusted PDFs. Missing or ambiguous
        // names simply leave page navigation available.
        // SAFETY: document stays open and the output buffer is aligned UTF-16.
        let count = unsafe { api.FPDF_CountNamedDests(document) };
        if count > 8192 {
            return names;
        }
        let mut buffer = [0u16; 512];
        for i in 0..count {
            let mut bytes = std::mem::size_of_val(&buffer) as std::ffi::c_long;
            // SAFETY: bytes is the capacity in bytes, reset for each call.
            let dest = unsafe {
                api.FPDF_GetNamedDest(document, i as i32, buffer.as_mut_ptr().cast(), &mut bytes)
            };
            if dest.is_null() || bytes <= 0 || bytes % 2 != 0 {
                continue;
            }
            let Some(units) = buffer.get(..bytes as usize / 2) else {
                continue;
            };
            let units = units.strip_suffix(&[0]).unwrap_or(units);
            if let Ok(name) = String::from_utf16(units)
                && !name.is_empty()
                && !name.chars().any(char::is_control)
            {
                names
                    .entry(dest as usize)
                    .and_modify(|v| *v = None)
                    .or_insert_with(|| Some(Arc::from(name)));
            }
        }
        names
    }
}
