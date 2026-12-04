//! Citation lookup and reviewed BibTeX imports. All network/filesystem
//! entry points belong on workers; parsing/rekeying is bounded and deterministic.
pub(crate) mod bibtex;
mod identifier;
mod network;
mod publisher;
mod search;
mod storage;
mod zbmath;

#[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
pub(crate) use bibtex::parse_entry;
pub(crate) use bibtex::{rekey, validate_key};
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

pub(crate) struct LookupResult {
    pub(crate) citation: Citation,
    pub(crate) provider: &'static str,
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
        (Source::Automatic, _) => match lookup_publisher(identifier, cancel) {
            Ok(result) => Ok(result),
            Err(publisher_error) => {
                check_cancel(cancel)?;
                if matches!(identifier, Identifier::PublicationUrl(_)) {
                    return Err(publisher_error);
                }
                network::lookup_registry(identifier, cancel)
                    .map(|citation| LookupResult {
                        citation,
                        provider: if matches!(identifier, Identifier::Arxiv(_)) {
                            "arXiv metadata"
                        } else {
                            "DOI registry"
                        },
                    })
                    .map_err(|registry_error| format!("{publisher_error}\n{registry_error}"))
            }
        },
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
    let (citation, provider) = publisher::lookup(identifier, cancel)?;
    Ok(LookupResult { citation, provider })
}

fn lookup_zbmath(identifier: &Identifier, cancel: &AtomicBool) -> Result<LookupResult, String> {
    Ok(LookupResult {
        citation: zbmath::lookup(identifier, cancel)?,
        provider: "zbMATH BibTeX",
    })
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
