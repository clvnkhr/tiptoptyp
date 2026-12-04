use super::{
    Citation, Identifier, aps, bibtex, check_cancel,
    identifier::{arxiv, arxiv_identity, doi, percent_decode, public_web_url},
    network::{LookupHttp, citation, doi_url},
    publisher_identity,
};
use std::sync::atomic::AtomicBool;
use url::Url;

pub(super) mod metadata;

const ARTICLE_ACCEPT: &str = "text/html,application/xhtml+xml,application/x-bibtex;q=0.8,application/x-research-info-systems;q=0.7,text/plain;q=0.5";
const EXPORT_LIMIT: usize = 512 * 1024;
const PAGE_LIMIT: usize = 2 * 1024 * 1024;
const MAX_EXPORTS: usize = 4;

#[derive(Debug)]
pub(super) struct LookupFailure {
    pub(super) message: String,
    pub(super) doi: Option<String>,
}

impl From<String> for LookupFailure {
    fn from(message: String) -> Self {
        Self { message, doi: None }
    }
}

impl From<&str> for LookupFailure {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

pub(super) fn registry_doi(url: &Url, cancel: &AtomicBool) -> Result<Option<String>, String> {
    check_cancel(cancel)?;
    if let Some(doi) = doi_in_article_path(url) {
        return Ok(Some(doi));
    }
    publisher_identity::lookup_doi(url, cancel)
}

pub(super) fn lookup_doi(identifier: &Identifier, cancel: &AtomicBool) -> Result<String, String> {
    check_cancel(cancel)?;
    let Identifier::PublicationUrl(value) = identifier else {
        return Err("A publisher DOI lookup requires a publication URL.".into());
    };
    let url = Url::parse(value).map_err(|_| "The publication URL is invalid.")?;
    if let Some(doi) = doi_in_article_path(&url) {
        return Ok(doi);
    }
    let page =
        LookupHttp::new(cancel).fetch(url.clone(), ARTICLE_ACCEPT, public_web_url, PAGE_LIMIT);
    check_cancel(cancel)?;
    let error = match page {
        Ok(page) => {
            if let Some(doi) = doi_in_article_path(&page.url) {
                return Ok(doi);
            }
            if page.status == 200 {
                if let Ok((found, _)) = export_citation(identifier, &page.url, None, &page.body)
                    && let Identifier::Doi(doi) = found.identifier
                {
                    return Ok(doi);
                }
                if let Some(doi) = metadata::ArticlePage::parse(&page.body, &page.links).doi()? {
                    return Ok(doi);
                }
                "The publication page did not provide a DOI for zbMATH lookup.".into()
            } else {
                page.into_body().unwrap_err()
            }
        }
        Err(error) => error,
    };
    match publisher_identity::lookup_doi(&url, cancel) {
        Ok(Some(doi)) => Ok(doi),
        Ok(None) => Err(error),
        Err(registry_error) => Err(format!("{error}\n{registry_error}")),
    }
}

pub(super) fn lookup(
    identifier: &Identifier,
    cancel: &AtomicBool,
) -> Result<(Citation, &'static str), LookupFailure> {
    check_cancel(cancel)?;
    let http = LookupHttp::new(cancel);
    let (url, expected_doi) = match identifier {
        Identifier::Arxiv(id) => return arxiv_lookup(&http, id).map_err(Into::into),
        Identifier::Doi(doi) => {
            if let Some(id) = doi.strip_prefix("10.48550/arxiv.") {
                return arxiv_lookup(&http, &arxiv(id)?).map_err(Into::into);
            }
            (doi_url(doi), Some(doi.clone()))
        }
        Identifier::PublicationUrl(url) => {
            let url = Url::parse(url).map_err(|_| "The publication URL is invalid.")?;
            if url.host_str() == Some("hexagonmath.org") {
                return hexagon_lookup(&http, url.path().trim_start_matches('/'))
                    .map_err(Into::into);
            }
            let expected = doi_in_article_path(&url);
            (url, expected)
        }
        Identifier::ZbMath(_) => {
            return Err(
                "A publisher lookup needs the DOI or publisher URL from the zbMATH record.".into(),
            );
        }
    };

    let landing = http.fetch(url.clone(), ARTICLE_ACCEPT, public_web_url, PAGE_LIMIT);
    check_cancel(cancel)?;
    let (page, parsed) = match &landing {
        Ok(page) if page.status == 200 => {
            if let Ok(found) =
                export_citation(identifier, &page.url, expected_doi.as_deref(), &page.body)
            {
                return Ok(found);
            }
            (
                &page.url,
                metadata::ArticlePage::parse(&page.body, &page.links),
            )
        }
        Ok(page) => (&page.url, metadata::ArticlePage::default()),
        Err(_) => (&url, metadata::ArticlePage::default()),
    };

    let page_doi = parsed.doi()?;
    let expected_doi = expected_doi.or_else(|| doi_in_article_path(page));
    if let (Some(expected), Some(actual)) = (&expected_doi, &page_doi)
        && expected != actual
    {
        return Err("The publisher page advertises a different DOI.".into());
    }
    let expected_doi = expected_doi.or(page_doi);

    let mut exports = parsed.exports(page);
    exports.extend(publisher_exports(page, expected_doi.as_deref()));
    let mut seen = std::collections::HashSet::new();
    exports.retain(|export| same_publisher(page, &export.url) && seen.insert(export.url.clone()));
    exports.sort_by_key(|export| export.format);
    for export in exports.into_iter().take(MAX_EXPORTS) {
        check_cancel(cancel)?;
        let result = http
            .fetch(
                export.url,
                export.format.accept(),
                |candidate| same_publisher(page, candidate),
                EXPORT_LIMIT,
            )
            .and_then(|response| response.into_body());
        if let Ok(body) = result
            && let Ok(found) = export_citation(identifier, page, expected_doi.as_deref(), &body)
        {
            return Ok(found);
        }
    }
    check_cancel(cancel)?;
    if let Ok(record) = parsed.into_record(page, expected_doi.as_deref()) {
        let imported = record.into_bibtex()?;
        let source = expected_doi.map_or_else(|| identifier.clone(), Identifier::Doi);
        return Ok((citation(source, &imported)?, "Publisher page metadata"));
    }

    let mut message = match landing {
        Ok(landing) if landing.status == 200 => {
            "The publication page did not expose a matching citation export or article metadata."
                .to_owned()
        }
        Ok(landing) => landing.into_body().unwrap_err(),
        Err(error) => error,
    };
    if let Some(doi) = expected_doi
        .as_deref()
        .filter(|doi| doi.starts_with("10.1103/"))
    {
        match aps::lookup(&http, doi, cancel) {
            Ok(citation) => return Ok((citation, "APS article metadata")),
            Err(error) => {
                check_cancel(cancel)?;
                message.push_str(&format!("\n{error}"));
            }
        }
    }
    Err(LookupFailure {
        message,
        doi: expected_doi,
    })
}

fn arxiv_lookup(http: &LookupHttp<'_>, id: &str) -> Result<(Citation, &'static str), String> {
    let mut url = Url::parse("https://arxiv.org/bibtex/").unwrap();
    url.path_segments_mut()
        .unwrap()
        .pop_if_empty()
        .extend(id.split('/'));
    let body = http
        .fetch(
            url,
            Format::Bibtex.accept(),
            |url| matches!(url.host_str(), Some("arxiv.org" | "www.arxiv.org")),
            EXPORT_LIMIT,
        )?
        .into_body()?;
    let found = bibtex::parse_entry(body.trim())?;
    if found.arxiv() != arxiv_identity(id) {
        return Err("The arXiv export returned a different article.".into());
    }
    let found = citation(Identifier::Arxiv(id.to_owned()), &found.bibtex)?;
    Ok((found, "arXiv BibTeX export"))
}

fn hexagon_lookup(http: &LookupHttp<'_>, id: &str) -> Result<(Citation, &'static str), String> {
    let url = Url::parse(&format!("https://hexagonmath.org/api/bibtex/{id}"))
        .map_err(|_| "The Hexagon identifier is invalid.")?;
    let body = http
        .fetch(
            url,
            Format::Bibtex.accept(),
            |url| url.host_str() == Some("hexagonmath.org"),
            EXPORT_LIMIT,
        )?
        .into_body()?;
    let entry = bibtex::parse_entry(body.trim())?;
    let actual = entry
        .fields
        .get("url")
        .and_then(|url| url.as_deref())
        .and_then(|url| Identifier::parse(url).ok());
    let matches = match &actual {
        Some(Identifier::PublicationUrl(url)) => {
            let prefix = format!("https://hexagonmath.org/{id}");
            url == &prefix
                || !id.contains('v')
                    && url
                        .strip_prefix(&prefix)
                        .is_some_and(|v| v.starts_with('v'))
        }
        _ => false,
    };
    if !matches {
        return Err("The Hexagon export returned a different work.".into());
    }
    let found = citation(actual.unwrap(), &entry.bibtex)?;
    Ok((found, "Hexagon BibTeX export"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Format {
    Bibtex,
    Ris,
}

impl Format {
    fn accept(self) -> &'static str {
        match self {
            Self::Bibtex => "application/x-bibtex,application/x-bibtex-text,text/plain;q=0.9",
            Self::Ris => {
                "application/x-research-info-systems,application/x-endnote-refer,text/plain;q=0.9"
            }
        }
    }

    fn detect(url: &Url, mime: &str) -> Option<Self> {
        let path = url.path().to_ascii_lowercase();
        let mime = mime.to_ascii_lowercase();
        if path.ends_with(".bib") || path.ends_with(".bibtex") || mime.contains("bibtex") {
            Some(Self::Bibtex)
        } else if path.ends_with(".ris")
            || mime.contains("research-info-systems")
            || mime == "application/x-ris"
        {
            Some(Self::Ris)
        } else {
            None
        }
    }
}

#[derive(Debug)]
struct Export {
    url: Url,
    format: Format,
}

fn export_citation(
    identifier: &Identifier,
    page: &Url,
    expected_doi: Option<&str>,
    body: &str,
) -> Result<(Citation, &'static str), String> {
    let body = body.trim().trim_start_matches('\u{feff}');
    if body.starts_with("TY  -") {
        let record = metadata::Record::from_ris(body, Some(page), expected_doi)?;
        let found = citation(
            record
                .doi
                .clone()
                .map_or_else(|| identifier.clone(), Identifier::Doi),
            &record.into_bibtex()?,
        )?;
        return Ok((found, "Publisher RIS export"));
    }

    let entry = bibtex::parse_export_entry(body)?;
    if !entry
        .fields
        .get("title")
        .and_then(|value| value.as_deref())
        .is_some_and(|title| !title.trim().is_empty())
    {
        return Err("The publisher export did not include a citation title.".into());
    }
    let actual_doi = entry.doi();
    if expected_doi.is_some() && actual_doi.as_deref() != expected_doi {
        return Err("The publisher export returned a different or missing DOI.".into());
    }
    let found = citation(
        actual_doi.map_or_else(|| identifier.clone(), Identifier::Doi),
        &entry.bibtex,
    )?;
    Ok((found, "Publisher BibTeX export"))
}

fn same_publisher(page: &Url, other: &Url) -> bool {
    if !public_web_url(other) {
        return false;
    }
    let page = page.host_str().unwrap_or("").trim_start_matches("www.");
    let other = other.host_str().unwrap_or("").trim_start_matches("www.");
    page == other
        || matches!(
            (page, other),
            (
                "link.springer.com" | "nature.com",
                "citation-needed.springer.com"
            ) | ("sciencedirect.com", "linkinghub.elsevier.com")
        )
}

fn doi_in_article_path(url: &Url) -> Option<String> {
    let path = percent_decode(url.path()).ok()?;
    let host = url.host_str()?.trim_start_matches("www.");
    let is_article_path = match host {
        "link.springer.com" => [
            "/article/",
            "/chapter/",
            "/referenceworkentry/",
            "/content/pdf/",
        ]
        .iter()
        .any(|prefix| path.starts_with(prefix)),
        "journals.aps.org" => ["/abstract/", "/fulltext/", "/pdf/"]
            .iter()
            .any(|segment| path.contains(segment)),
        "link.aps.org" => path.starts_with("/doi/10.1103/"),
        "dl.acm.org"
        | "pubs.acs.org"
        | "onlinelibrary.wiley.com"
        | "tandfonline.com"
        | "royalsocietypublishing.org" => path.starts_with("/doi/"),
        host if host.ends_with(".onlinelibrary.wiley.com") => path.starts_with("/doi/"),
        _ => false,
    };
    if !is_article_path {
        return None;
    }
    let (_, tail) = path.split_once("/10.")?;
    let tail = if path.starts_with("/content/pdf/") {
        tail.strip_suffix(".pdf").unwrap_or(tail)
    } else {
        tail
    };
    doi(&format!("10.{tail}")).ok()
}

fn publisher_exports(page: &Url, expected_doi: Option<&str>) -> Vec<Export> {
    let host = page.host_str().unwrap_or("").trim_start_matches("www.");
    let path = page.path();
    let mut exports = Vec::new();
    let mut add = |url: Url, format| exports.push(Export { url, format });
    match host {
        "link.springer.com" | "nature.com" => {
            if let Some(doi) = expected_doi {
                for (format, label) in [(Format::Bibtex, "bibtex"), (Format::Ris, "refman")] {
                    let mut url =
                        Url::parse("https://citation-needed.springer.com/v2/references/").unwrap();
                    url.path_segments_mut()
                        .unwrap()
                        .pop_if_empty()
                        .extend(doi.split('/'));
                    url.query_pairs_mut()
                        .append_pair("format", label)
                        .append_pair("flavour", "citation");
                    add(url, format);
                }
            }
        }
        "journals.aps.org" => {
            if let Some(doi) = expected_doi
                && let Some(journal) = path.split('/').nth(1).filter(|part| !part.is_empty())
            {
                for (format, label) in [(Format::Bibtex, "bibtex"), (Format::Ris, "endnote")] {
                    let mut url = Url::parse("https://journals.aps.org/").unwrap();
                    url.path_segments_mut()
                        .unwrap()
                        .extend([journal, "export"])
                        .extend(doi.split('/'));
                    url.query_pairs_mut()
                        .append_pair("download", "true")
                        .append_pair("type", label);
                    add(url, format);
                }
            }
        }
        "sciencedirect.com" => {
            if let Some(pii) = path
                .split_once("/pii/")
                .map(|(_, tail)| tail)
                .filter(|pii| {
                    !pii.is_empty() && pii.bytes().all(|byte| byte.is_ascii_alphanumeric())
                })
            {
                for (format, mime) in [
                    (Format::Bibtex, "application/x-bibtex"),
                    (Format::Ris, "application/x-research-info-systems"),
                ] {
                    let mut url = page.join("/sdfe/arp/cite").unwrap();
                    url.query_pairs_mut()
                        .append_pair("pii", pii)
                        .append_pair("format", mime)
                        .append_pair("withabstract", "false");
                    add(url, format);
                }
            }
        }
        host if host.ends_with(".onlinelibrary.wiley.com")
            || host == "onlinelibrary.wiley.com"
            || host == "tandfonline.com" =>
        {
            if let Some(doi) = expected_doi {
                for (format, label) in [(Format::Bibtex, "bibtex"), (Format::Ris, "ris")] {
                    let mut url = page.join("/action/downloadCitation").unwrap();
                    url.query_pairs_mut()
                        .append_pair("doi", doi)
                        .append_pair("format", label)
                        .append_pair("include", "cite");
                    add(url, format);
                }
            }
        }
        _ => {}
    }
    exports
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn article_doi_paths_are_specific_to_publishers_and_exports_encode_identifiers() {
        let url =
            Url::parse("https://link.springer.com/article/10.1007%2Fs10958-016-2844-8").unwrap();
        let doi = doi_in_article_path(&url).unwrap();
        assert_eq!(doi, "10.1007/s10958-016-2844-8");
        let exports = publisher_exports(&url, Some(&doi));
        assert_eq!(
            exports[0].url.as_str(),
            "https://citation-needed.springer.com/v2/references/10.1007/s10958-016-2844-8?format=bibtex&flavour=citation"
        );
        assert_eq!(exports[1].format, Format::Ris);
        for unrelated in [
            "https://paper.example/10.1000/article",
            "https://link.springer.com.evil/10.1000/article",
            "https://link.springer.com/search/10.1000/article",
        ] {
            assert_eq!(doi_in_article_path(&Url::parse(unrelated).unwrap()), None);
        }
        assert!(same_publisher(&url, &exports[0].url));
        assert!(!same_publisher(
            &url,
            &Url::parse("https://citation-needed.springer.com.example/export").unwrap()
        ));
    }

    #[test]
    fn registry_fallback_can_get_exact_dois_from_common_blocked_article_links() {
        let cancel = AtomicBool::new(false);
        for (url, doi) in [
            (
                "https://journals.aps.org/prx/abstract/10.1103/PhysRevX.5.021001",
                "10.1103/physrevx.5.021001",
            ),
            (
                "https://link.aps.org/doi/10.1103/PhysRevX.5.021001",
                "10.1103/physrevx.5.021001",
            ),
            (
                "https://onlinelibrary.wiley.com/doi/abs/10.1002/cpa.21981",
                "10.1002/cpa.21981",
            ),
            (
                "https://pubs.acs.org/doi/10.1021/acscentsci.6c00933",
                "10.1021/acscentsci.6c00933",
            ),
        ] {
            assert_eq!(
                registry_doi(&Url::parse(url).unwrap(), &cancel)
                    .unwrap()
                    .as_deref(),
                Some(doi)
            );
        }
        let unrelated =
            Url::parse("https://onlinelibrary.wiley.com.example/doi/10.1002/cpa.21981").unwrap();
        assert_eq!(registry_doi(&unrelated, &cancel).unwrap(), None);
    }

    #[test]
    fn publisher_entry_requires_matching_doi_and_keeps_original_bibtex() {
        let url = Url::parse("https://paper.example/abs/9123").unwrap();
        let id = Identifier::PublicationUrl(url.to_string());
        let entry = r#"@article{bibkey,title={An {Exact} Citation},doi={10.1000/Example}}"#;
        let (found, provider) = export_citation(&id, &url, Some("10.1000/example"), entry).unwrap();
        assert_eq!(found.bibtex, entry);
        assert_eq!(found.identifier, Identifier::Doi("10.1000/example".into()));
        assert_eq!(provider, "Publisher BibTeX export");
        assert!(export_citation(&id, &url, Some("10.1000/other"), entry).is_err());
        assert!(
            export_citation(
                &id,
                &url,
                Some("10.1000/example"),
                "@misc{x,title={Missing ID}}"
            )
            .is_err()
        );
    }

    #[test]
    fn ris_converts_exactly_one_record_and_preserves_bibliographic_fields() {
        let url = Url::parse("https://paper.example/abs/9123").unwrap();
        let identifier = Identifier::PublicationUrl(url.to_string());
        let ris = "\u{feff}TY  - JOUR\r\nAU  - Smith, Alice\r\nAU  - Jones, Bob\r\nTI  - A result in 100%\r\n      and a second line\r\nT2  - Journal of Tests\r\nPY  - 2026/03/21\r\nVL  - 7\r\nIS  - 2\r\nSP  - 19\r\nEP  - 37\r\nDO  - 10.1000/Example\r\nER  -\r\n";
        let (found, provider) =
            export_citation(&identifier, &url, Some("10.1000/example"), ris).unwrap();
        assert_eq!(provider, "Publisher RIS export");
        let entry = bibtex::parse_entry(&found.bibtex).unwrap();
        for (field, expected) in [
            ("title", r"A result in 100\% and a second line"),
            ("author", "Smith, Alice and Jones, Bob"),
            ("year", "2026"),
            ("journal", "Journal of Tests"),
            ("volume", "7"),
            ("number", "2"),
            ("pages", "19--37"),
            ("doi", "10.1000/example"),
        ] {
            assert_eq!(entry.fields[field].as_deref(), Some(expected), "{field}");
        }
        for invalid in [
            ris.replace("10.1000/Example", "10.1000/other"),
            ris.replace("ER  -", ""),
            format!("{ris}TY  - JOUR\nTI  - Wrong paper\nER  -\n"),
        ] {
            assert!(export_citation(&identifier, &url, Some("10.1000/example"), &invalid).is_err());
        }
    }
}
