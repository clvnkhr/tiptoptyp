//! Citation lookup and reviewed BibTeX imports. All network/filesystem
//! entry points belong on workers; parsing/rekeying is bounded and deterministic.
mod aps;
pub(crate) mod bibtex;
mod export_file;
mod identifier;
mod network;
mod publisher;
mod publisher_identity;
mod search;
mod storage;
mod zbmath;

#[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
pub(crate) use bibtex::parse_entry;
pub(crate) use bibtex::{rekey, validate_key};
pub(crate) use export_file::read_export;
pub(crate) use identifier::Identifier;
pub(crate) use search::{SearchHit, search};
pub(crate) use storage::BibliographySnapshot;

use std::sync::atomic::{AtomicBool, Ordering};
const MAX_ENTRY_BYTES: usize = 256 * 1024;
const MAX_BIB_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Citation {
    pub(crate) identifier: Identifier,
    pub(crate) key: String,
    pub(crate) bibtex: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Source {
    #[default]
    Automatic,
    Publisher,
    ZbMath,
}

impl Source {
    pub(crate) const ALL: [Self; 3] = [Self::Automatic, Self::Publisher, Self::ZbMath];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Publisher => "Publisher",
            Self::ZbMath => "zbMATH",
        }
    }
}

#[derive(Debug)]
pub(crate) struct LookupResult {
    pub(crate) key: String,
    pub(crate) bibtex: String,
    pub(crate) provider: &'static str,
}

impl LookupResult {
    fn from_citation(citation: Citation, provider: &'static str) -> Self {
        Self {
            key: citation.key,
            bibtex: citation.bibtex,
            provider,
        }
    }
}

pub(crate) fn lookup(
    identifier: &Identifier,
    source: Source,
    cancel: &AtomicBool,
) -> Result<LookupResult, String> {
    check_cancel(cancel)?;
    match (source, identifier) {
        (Source::Automatic | Source::ZbMath, Identifier::ZbMath(_)) => {
            lookup_zbmath(identifier, cancel)
        }
        (Source::ZbMath, Identifier::PublicationUrl(_)) => {
            let doi = publisher::lookup_doi(identifier, cancel)?;
            lookup_zbmath(&Identifier::Doi(doi), cancel)
        }
        (Source::ZbMath, _) => lookup_zbmath(identifier, cancel),
        (Source::Publisher, Identifier::ZbMath(_)) => {
            let record = zbmath::record(identifier, cancel)?;
            let doi = record
                .doi()
                .ok_or("This zbMATH record has no DOI for publisher lookup.")?;
            lookup_publisher(&Identifier::Doi(doi), cancel)
        }
        (Source::Publisher, _) => lookup_publisher(identifier, cancel),
        (Source::Automatic, _) => lookup_automatic(identifier, cancel),
    }
}

pub(crate) fn record_link(identifier: &Identifier) -> (&'static str, String) {
    match identifier {
        Identifier::Doi(doi) => ("Open DOI", network::doi_url(doi).into()),
        Identifier::Arxiv(id) => ("Open arXiv", format!("https://arxiv.org/abs/{id}")),
        Identifier::ZbMath(id) if id.bytes().all(|byte| byte.is_ascii_digit()) => {
            ("Open zbMATH", format!("https://zbmath.org/{id}"))
        }
        Identifier::ZbMath(id) => {
            let mut link = url::Url::parse("https://zbmath.org/").unwrap();
            link.query_pairs_mut().append_pair("q", &format!("an:{id}"));
            ("Open zbMATH", link.into())
        }
        Identifier::PublicationUrl(url) => ("Open paper", url.clone()),
    }
}

fn lookup_publisher(identifier: &Identifier, cancel: &AtomicBool) -> Result<LookupResult, String> {
    let (citation, provider) =
        publisher::lookup(identifier, cancel).map_err(|error| error.message)?;
    Ok(LookupResult::from_citation(citation, provider))
}

fn lookup_automatic(identifier: &Identifier, cancel: &AtomicBool) -> Result<LookupResult, String> {
    let failure = match publisher::lookup(identifier, cancel) {
        Ok((citation, provider)) => return Ok(LookupResult::from_citation(citation, provider)),
        Err(error) => error,
    };
    check_cancel(cancel)?;
    let with_publisher_error = |error| format!("{}\n{error}", failure.message);
    let identifier = if let Identifier::PublicationUrl(url) = identifier {
        let doi = if let Some(doi) = failure.doi {
            doi
        } else {
            let url = url::Url::parse(url).map_err(|_| failure.message.clone())?;
            publisher::registry_doi(&url, cancel)
                .map_err(with_publisher_error)?
                .ok_or_else(|| {
                    format!(
                        "{}\nSearch by title, paste the DOI, or open a citation file.",
                        failure.message
                    )
                })?
        };
        Identifier::Doi(doi)
    } else {
        identifier.clone()
    };
    let (citation, provider) =
        network::lookup_registry(&identifier, cancel).map_err(with_publisher_error)?;
    Ok(LookupResult::from_citation(citation, provider))
}

fn lookup_zbmath(identifier: &Identifier, cancel: &AtomicBool) -> Result<LookupResult, String> {
    Ok(LookupResult::from_citation(
        zbmath::lookup(identifier, cancel)?,
        "zbMATH BibTeX",
    ))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ImportResult {
    pub(crate) key: String,
    pub(crate) bibtex: String,
    pub(crate) added: bool,
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) {
        Err("Citation import cancelled.".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
