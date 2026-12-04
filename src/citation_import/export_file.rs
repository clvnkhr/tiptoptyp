use super::{LookupResult, MAX_ENTRY_BYTES, bibtex, check_cancel, publisher::metadata::Record};
use std::{fs::OpenOptions, io::Read, path::Path, sync::atomic::AtomicBool};

pub(crate) fn read_export(path: &Path, cancel: &AtomicBool) -> Result<LookupResult, String> {
    check_cancel(cancel)?;
    let extension = path.extension().and_then(|extension| extension.to_str());
    let extension = extension.map(str::to_ascii_lowercase);
    let provider = match extension.as_deref() {
        Some("bib" | "bibtex") => "BibTeX file",
        Some("ris") => "RIS file",
        _ => return Err("Choose a .bib, .bibtex, or .ris citation file.".into()),
    };
    if !path.metadata().is_ok_and(|metadata| metadata.is_file()) {
        return Err("Choose a regular citation file.".into());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(nix::libc::O_NONBLOCK);
    }
    let file = options
        .open(path)
        .map_err(|_| "The citation file could not be opened.")?;
    if !file.metadata().is_ok_and(|metadata| metadata.is_file()) {
        return Err("Choose a regular citation file.".into());
    }
    let mut bytes = Vec::new();
    file.take((MAX_ENTRY_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "The citation file could not be read.")?;
    check_cancel(cancel)?;
    if bytes.len() > MAX_ENTRY_BYTES {
        return Err("The citation file exceeds the 256 KiB limit.".into());
    }
    let source = decode_export(bytes)?;
    let source = source.trim_start_matches('\u{feff}').trim();
    let entry = if extension.as_deref() == Some("ris") {
        let record = Record::from_ris(source, None, None)?;
        bibtex::parse_entry(&record.into_bibtex()?)?
    } else {
        bibtex::parse_export_entry(source)?
    };
    check_cancel(cancel)?;
    Ok(LookupResult {
        key: entry.key,
        bibtex: entry.bibtex,
        provider,
    })
}

fn decode_export(bytes: Vec<u8>) -> Result<String, String> {
    const INVALID: &str = "The citation file must contain UTF-8 or UTF-16 text.";
    let (data, decode): (_, fn([u8; 2]) -> u16) = match bytes.as_slice() {
        [0xff, 0xfe, data @ ..] => (data, u16::from_le_bytes),
        [0xfe, 0xff, data @ ..] => (data, u16::from_be_bytes),
        _ => return String::from_utf8(bytes).map_err(|_| INVALID.into()),
    };
    let (units, remainder) = data.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(INVALID.into());
    }
    char::decode_utf16(units.iter().copied().map(decode))
        .collect::<Result<String, _>>()
        .map_err(|_| INVALID.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_downloaded_ris_without_a_doi_can_be_reviewed_without_a_local_url() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("Export.RIS");
        let text = "TY  - JOUR\r\nAU  - García, Ada\r\nTI  - One paper\r\nPY  - 2025\r\nER  -\r\n";
        let encoded: Vec<u8> = [0xff, 0xfe]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        fs::write(&path, encoded).unwrap();
        let cancel = AtomicBool::new(false);
        let loaded = read_export(&path, &cancel).unwrap();
        assert_eq!(loaded.provider, "RIS file");
        assert_eq!(loaded.key, read_export(&path, &cancel).unwrap().key);
        assert!(loaded.bibtex.contains("García, Ada"));
        assert!(!loaded.bibtex.contains("url ="));
        fs::write(&path, text.replace("One paper", "Another paper")).unwrap();
        assert_ne!(loaded.key, read_export(&path, &cancel).unwrap().key);
    }

    #[test]
    fn downloaded_bibtex_keeps_its_entry_and_rejects_multiple_or_oversized_entries() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("export.bibtex");
        let cancel = AtomicBool::new(false);
        let entry = "@article{Ada2025, title={An {exact} match}, year={2025}}";
        fs::write(&path, entry).unwrap();
        let loaded = read_export(&path, &cancel).unwrap();
        assert_eq!(loaded.provider, "BibTeX file");
        assert_eq!(loaded.bibtex, entry);
        assert!(read_export(&path, &AtomicBool::new(true)).is_err());
        fs::write(&path, format!("{entry}\n@article{{second,title={{Two}}}}")).unwrap();
        assert!(read_export(&path, &cancel).is_err());
        fs::write(&path, vec![b'x'; MAX_ENTRY_BYTES + 1]).unwrap();
        assert!(read_export(&path, &cancel).unwrap_err().contains("256 KiB"));
    }
}
