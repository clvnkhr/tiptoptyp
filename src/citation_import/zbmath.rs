use super::{
    Citation, Identifier, LookupResult, MAX_ENTRY_BYTES, bibtex, check_cancel, identifier,
    network::{self, LookupHttp},
    publisher::metadata,
};
use serde::Deserialize;
use std::sync::atomic::AtomicBool;
use url::Url;

#[derive(Deserialize)]
struct Response<T> {
    result: T,
    status: Status,
}

#[derive(Deserialize)]
struct Status {
    nr_total_results: usize,
}

#[derive(Deserialize)]
pub(super) struct Record {
    id: u64,
    identifier: Option<String>,
    links: Option<Vec<Link>>,
    title: Option<Title>,
    contributors: Option<Contributors>,
    year: Option<String>,
    source: Option<Venue>,
    document_type: Option<DocumentType>,
}

#[derive(Deserialize)]
struct Link {
    #[serde(rename = "type")]
    kind: Option<String>,
    identifier: Option<String>,
}

#[derive(Deserialize)]
struct Title {
    title: Option<String>,
    original: Option<String>,
}

#[derive(Deserialize)]
struct Contributors {
    authors: Option<Vec<Person>>,
}

#[derive(Deserialize)]
struct Person {
    name: Option<String>,
}

#[derive(Deserialize)]
struct Venue {
    source: Option<String>,
    pages: Option<String>,
    series: Option<Vec<Series>>,
}

#[derive(Deserialize)]
struct Series {
    title: Option<String>,
    volume: Option<String>,
    issue: Option<String>,
}

#[derive(Deserialize)]
struct DocumentType {
    code: Option<String>,
}

impl Record {
    pub(super) fn identifier(&self) -> Identifier {
        Identifier::ZbMath(self.id.to_string())
    }

    pub(super) fn title_candidates(&self) -> impl Iterator<Item = &str> {
        self.title
            .iter()
            .flat_map(|title| [title.title.as_deref(), title.original.as_deref()])
            .flatten()
            .filter_map(available)
    }

    pub(super) fn authors(&self) -> impl Iterator<Item = &str> {
        self.contributors
            .iter()
            .filter_map(|contributors| contributors.authors.as_ref())
            .flatten()
            .filter_map(|author| available(author.name.as_deref()?))
    }

    pub(super) fn year(&self) -> Option<&str> {
        available(self.year.as_deref()?).filter(|year| {
            year.len() == 4 && year.bytes().all(|digit| digit.is_ascii_digit()) && *year != "0000"
        })
    }

    pub(super) fn venue(&self) -> Option<&str> {
        let source = self.source.as_ref()?;
        source.source.as_deref().and_then(available).or_else(|| {
            unique_series(source).and_then(|series| available(series.title.as_deref()?))
        })
    }

    pub(super) fn doi(&self) -> Option<String> {
        let mut dois = self.links.iter().flatten().filter_map(Link::doi);
        let doi = dois.next()?;
        dois.all(|value| value == doi).then_some(doi)
    }

    fn arxiv(&self) -> Option<String> {
        let mut ids = self.links.iter().flatten().filter_map(Link::arxiv);
        let id = ids.next()?;
        ids.all(|value| value == id).then_some(id)
    }

    fn matches(&self, query: &Identifier) -> bool {
        match query {
            Identifier::Doi(doi) => self
                .links
                .iter()
                .flatten()
                .any(|link| link.doi().as_ref() == Some(doi)),
            Identifier::Arxiv(id) => self.links.iter().flatten().any(|link| {
                link.arxiv()
                    .is_some_and(|value| identifier::arxiv_identity(id) == Some(value))
            }),
            Identifier::ZbMath(id) => {
                self.identifier
                    .as_deref()
                    .is_some_and(|value| id.eq_ignore_ascii_case(value))
                    || id.parse::<u64>() == Ok(self.id)
            }
            Identifier::PublicationUrl(_) => false,
        }
    }

    fn structured_citation(&self) -> Result<Citation, String> {
        let identifier = self.identifier();
        let (_, link) = super::record_link(&identifier);
        let url = Url::parse(&link).map_err(|_| "Invalid zbMATH record link.")?;
        let series = self.source.as_ref().and_then(unique_series);
        let journal = self
            .document_type
            .as_ref()
            .filter(|kind| kind.code.as_deref() == Some("j"))
            .and_then(|_| series?.title.as_deref())
            .and_then(available);
        // Search can display one available name from partial metadata. A
        // reviewed bibliography entry must retain the complete author list.
        let authors = self
            .contributors
            .as_ref()
            .and_then(|contributors| contributors.authors.as_ref())
            .ok_or("The zbMATH metadata has no authors.")?
            .iter()
            .map(|author| available(author.name.as_deref()?).map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .ok_or("The zbMATH metadata has an unavailable author name.")?;
        let mut citation = metadata::Record::new(
            if journal.is_some() { "article" } else { "misc" },
            self.title_candidates().next(),
            self.year(),
            &authors,
            self.doi().as_deref(),
            Some(&url),
        )?;
        citation.add("zbmath", Some(identifier.value()));
        if let Some(journal) = journal {
            citation.add("journal", Some(journal));
            citation.add(
                "volume",
                series.and_then(|series| available(series.volume.as_deref()?)),
            );
            citation.add(
                "number",
                series.and_then(|series| available(series.issue.as_deref()?)),
            );
            citation.add(
                "pages",
                self.source
                    .as_ref()
                    .and_then(|source| available(source.pages.as_deref()?)),
            );
        }
        network::citation(identifier, &citation.into_bibtex()?)
    }
}

fn unique_series(source: &Venue) -> Option<&Series> {
    let [series] = source.series.as_deref()? else {
        return None;
    };
    Some(series)
}

const WITHHELD: &str = "zbMATH Open Web Interface contents unavailable due to conflicting licenses";

/// The REST API documents this sentinel for licensed third-party fields.
/// Treat it as an unavailable field, including when bracketed or wrapped.
pub(super) fn is_withheld(text: &str) -> bool {
    let mut actual = text
        .trim_matches(|ch: char| ch.is_whitespace() || matches!(ch, '[' | ']' | '{' | '}' | '.'))
        .split_whitespace();
    WITHHELD.split_whitespace().all(|word| {
        actual
            .next()
            .is_some_and(|actual| actual.eq_ignore_ascii_case(word))
    }) && actual.next().is_none()
}

fn available(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty() && !is_withheld(text)).then_some(text)
}

impl Link {
    fn doi(&self) -> Option<String> {
        (self.kind.as_deref() == Some("doi"))
            .then_some(self.identifier.as_deref()?)
            .and_then(|value| identifier::doi(value).ok())
    }

    fn arxiv(&self) -> Option<String> {
        (self.kind.as_deref() == Some("arxiv"))
            .then_some(self.identifier.as_deref()?)
            .and_then(identifier::arxiv_identity)
    }
}

fn record_request(query: &Identifier) -> Result<(Url, bool), String> {
    let base = Url::parse("https://api.zbmath.org/v1/document/").unwrap();
    let field = match query {
        Identifier::ZbMath(id) if id.bytes().all(|byte| byte.is_ascii_digit()) => {
            return Ok((
                base.join(id).map_err(|_| "Invalid zbMATH record ID.")?,
                true,
            ));
        }
        Identifier::ZbMath(_) => "zbMATH Open document ID",
        Identifier::Doi(_) => "DOI",
        Identifier::Arxiv(id) => {
            let id = identifier::arxiv_identity(id).ok_or("Invalid arXiv ID.")?;
            return Ok((search_url(base, "arXiv ID", &id), false));
        }
        Identifier::PublicationUrl(_) => return Err("zbMATH lookup requires an identifier.".into()),
    };
    Ok((search_url(base, field, query.value()), false))
}

fn search_url(base: Url, field: &str, value: &str) -> Url {
    let mut url = base.join("_structured_search").unwrap();
    url.query_pairs_mut()
        .append_pair(field, value)
        .append_pair("results_per_page", "3");
    url
}

fn select_record(json: &str, query: &Identifier, direct: bool) -> Result<Record, String> {
    let invalid = |_| "zbMATH returned invalid record metadata.".to_owned();
    let no_match = || "zbMATH found no exact match for this citation.".to_owned();
    if direct {
        let response: Response<Record> = serde_json::from_str(json).map_err(invalid)?;
        return response
            .result
            .matches(query)
            .then_some(response.result)
            .ok_or_else(no_match);
    }
    let response: Response<Vec<Record>> = serde_json::from_str(json).map_err(invalid)?;
    let returned = response.result.len();
    let mut matches = response
        .result
        .into_iter()
        .filter(|record| record.matches(query));
    let record = matches.next().ok_or_else(no_match)?;
    if matches.next().is_some() || response.status.nr_total_results > returned {
        return Err(
            "zbMATH found multiple possible records. Use the individual zbMATH article link."
                .into(),
        );
    }
    Ok(record)
}

pub(super) fn record(query: &Identifier, cancel: &AtomicBool) -> Result<Record, String> {
    record_with_http(query, &LookupHttp::new(cancel))
}

fn record_with_http(query: &Identifier, http: &LookupHttp<'_>) -> Result<Record, String> {
    let (url, direct) = record_request(query)?;
    let json = http
        .fetch(
            url,
            "application/json",
            |url| url.host_str() == Some("api.zbmath.org"),
            512 * 1024,
        )
        .and_then(network::HttpResponse::into_body)
        .map_err(|error| format!("zbMATH record lookup failed. {error}"))?;
    select_record(&json, query, direct)
}

pub(super) fn lookup(query: &Identifier, cancel: &AtomicBool) -> Result<LookupResult, String> {
    let http = LookupHttp::new(cancel);
    let lookup_registry =
        |identifier: &Identifier| network::lookup_registry_with_http(identifier, &http);
    let (id, known_record) = if let Identifier::ZbMath(id) = query
        && let Ok(id) = id.parse::<u64>()
    {
        (id, None)
    } else {
        match record_with_http(query, &http) {
            Ok(record) => (record.id, Some(record)),
            Err(error) => return recover_export(error, None, query, cancel, lookup_registry),
        }
    };
    let export_error = match download(id, &http) {
        Ok(citation) => return Ok(LookupResult::from_citation(citation, "zbMATH BibTeX")),
        Err(error) => error,
    };
    check_cancel(cancel)?;
    let official_record = known_record.or_else(|| record_with_http(query, &http).ok());
    recover_export(
        export_error,
        official_record.as_ref(),
        query,
        cancel,
        lookup_registry,
    )
}

fn recover_export(
    failure: String,
    record: Option<&Record>,
    query: &Identifier,
    cancel: &AtomicBool,
    mut registry: impl FnMut(&Identifier) -> Result<(Citation, &'static str), String>,
) -> Result<LookupResult, String> {
    check_cancel(cancel)?;
    if let Some(record) = record
        && let Ok(citation) = record.structured_citation()
    {
        return Ok(LookupResult::from_citation(
            citation,
            "zbMATH Open metadata",
        ));
    }
    let doi = match query {
        Identifier::Doi(doi) => Some(doi.clone()),
        _ => record.and_then(Record::doi),
    };
    if let Some(doi) = doi
        && let Ok((citation, provider)) = registry(&Identifier::Doi(doi))
    {
        return Ok(LookupResult::from_citation(citation, provider));
    }
    check_cancel(cancel)?;
    let arxiv = match query {
        Identifier::Arxiv(id) => Some(id.clone()),
        _ => record.and_then(Record::arxiv),
    };
    if let Some(arxiv) = arxiv
        && let Ok((citation, provider)) = registry(&Identifier::Arxiv(arxiv))
    {
        return Ok(LookupResult::from_citation(citation, provider));
    }
    check_cancel(cancel)?;
    Err(format!(
        "{failure} No usable public metadata was returned for this record. Open the paper or import a downloaded citation file."
    ))
}

fn download(id: u64, http: &LookupHttp<'_>) -> Result<Citation, String> {
    // The individual article page uses this numeric export URL in data-biburl.
    let export = Url::parse(&format!("https://zbmath.org/bibtex/{id:08}.bib")).unwrap();
    let source = http
        .fetch(
            export,
            "text/x-bibtex",
            |url| url.host_str() == Some("zbmath.org"),
            MAX_ENTRY_BYTES,
        )
        .and_then(network::HttpResponse::into_body)
        .map_err(|error| format!("zbMATH BibTeX download failed. {error}"))?;
    let entry = bibtex::parse_entry(&source)?;
    if entry
        .fields
        .get("zbmath")
        .and_then(Option::as_deref)
        .and_then(|value| value.parse().ok())
        != Some(id)
    {
        return Err("zbMATH returned a BibTeX entry for a different record.".into());
    }
    if entry
        .fields
        .values()
        .flatten()
        .any(|value| is_withheld(value))
    {
        return Err("The zbMATH export includes withheld fields.".into());
    }
    Ok(Citation {
        identifier: Identifier::ZbMath(id.to_string()),
        key: entry.key,
        bibtex: entry.bibtex,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORD: &str = r#"{"id":6383667,"identifier":"1306.11073","links":[{"type":"doi","identifier":"10.4007/annals.2015.181.1.7"},{"type":"arxiv","identifier":"1311.4600"}]}"#;

    const PUBLISHED_DOI: &str = "10.1088/1361-6544/ab74b2";
    const OFFICIAL_ARTICLE: &str = r#"{
        "id":7459747, "identifier":"1502.35151",
        "document_type":{"code":"j"},
        "title":{"title":"On symmetry of traveling solitary waves for dispersion generalized NLS"},
        "contributors":{"authors":[{"name":"Bugiera, Lars"},{"name":"Lenzmann, Enno"},
                                   {"name":"Schikorra, Armin"},{"name":"Sok, Jérémy"}]},
        "year":"2020",
        "source":{"source":"Nonlinearity 33, No. 6, 2797-2819 (2020).", "pages":"2797-2819",
                  "series":[{"title":"Nonlinearity","volume":"33","issue":"6"}]},
        "links":[{"type":"doi","identifier":"10.1088/1361-6544/ab74b2"},
                 {"type":"arxiv","identifier":"1908.06771"}]
    }"#;

    #[test]
    fn forbidden_export_uses_verified_registry_and_reports_its_provenance() {
        let query = Identifier::ZbMath("7459747".into());
        let source = OFFICIAL_ARTICLE.replace("Lenzmann, Enno", &format!("{WITHHELD}."));
        let official_record = serde_json::from_str::<Record>(&source).unwrap();
        assert!(official_record.structured_citation().is_err());
        let result = recover_export(
            "HTTP 403".into(),
            Some(&official_record),
            &query,
            &AtomicBool::new(false),
            |identifier| {
                assert_eq!(*identifier, Identifier::Doi(PUBLISHED_DOI.into()));
                let source = format!(
                    "@article{{Published, title={{A published title}}, doi={{{PUBLISHED_DOI}}}}}"
                );
                Ok((
                    network::citation(identifier.clone(), &source).unwrap(),
                    "Crossref BibTeX",
                ))
            },
        )
        .unwrap();
        assert_eq!(result.provider, "Crossref BibTeX");
        assert_eq!(result.key, "Published");
    }

    #[test]
    fn matching_structured_metadata_builds_a_review_without_a_registry_request() {
        let query = Identifier::ZbMath("7459747".into());
        let official_record = serde_json::from_str(OFFICIAL_ARTICLE).unwrap();
        let result = recover_export(
            "HTTP 403".into(),
            Some(&official_record),
            &query,
            &AtomicBool::new(false),
            |_| panic!("complete zbMATH metadata needs no registry request"),
        )
        .unwrap();
        assert_eq!(result.provider, "zbMATH Open metadata");
        assert!(result.bibtex.starts_with("@article{"));
        let parsed = bibtex::parse_entry(&result.bibtex).unwrap();
        assert_eq!(parsed.doi().as_deref(), Some(PUBLISHED_DOI));
        for (field, value) in [
            ("journal", "Nonlinearity"),
            ("volume", "33"),
            ("number", "6"),
            ("pages", "2797-2819"),
            ("zbmath", "7459747"),
        ] {
            assert_eq!(parsed.fields[field].as_deref(), Some(value));
        }
        assert!(!result.bibtex.contains("conflicting licenses"));
    }

    #[test]
    fn withheld_record_metadata_cannot_become_an_invented_bibtex_entry() {
        let source = OFFICIAL_ARTICLE.replace(
            "On symmetry of traveling solitary waves for dispersion generalized NLS",
            &format!("{WITHHELD}."),
        );
        let record = serde_json::from_str::<Record>(&source).unwrap();
        assert!(record.structured_citation().is_err());
        let query = Identifier::ZbMath("7459747".into());
        let mut attempted = Vec::new();
        let result = recover_export(
            "HTTP 403".into(),
            Some(&record),
            &query,
            &AtomicBool::new(false),
            |identifier| {
                attempted.push(identifier.clone());
                Err("Registry unavailable".into())
            },
        );
        assert_eq!(
            attempted,
            [
                Identifier::Doi(PUBLISHED_DOI.into()),
                Identifier::Arxiv("1908.06771".into())
            ]
        );
        assert!(result.unwrap_err().contains("No usable public metadata"));
    }

    #[test]
    fn zbmath_routes_record_numbers_and_encodes_structured_queries() {
        let (direct, single) = record_request(&Identifier::ZbMath("6383667".into())).unwrap();
        assert!(single);
        assert_eq!(
            direct.as_str(),
            "https://api.zbmath.org/v1/document/6383667"
        );
        let (search, single) = record_request(&Identifier::Doi("10.1234/a&b+c".into())).unwrap();
        assert!(!single);
        assert_eq!(
            search.query_pairs().next().unwrap(),
            ("DOI".into(), "10.1234/a&b+c".into())
        );
    }

    #[test]
    fn zbmath_selects_exact_records_and_rejects_ambiguous_results() {
        let doi = Identifier::Doi("10.4007/annals.2015.181.1.7".into());
        let other = Identifier::Doi("10.1234/other".into());
        let response = |records: &str, count| {
            format!(r#"{{"result":[{records}],"status":{{"nr_total_results":{count}}}}}"#)
        };
        let single = response(RECORD, 1);
        let record = select_record(&single, &doi, false).unwrap();
        assert_eq!(record.doi().as_deref(), Some(doi.value()));
        assert!(record.matches(&Identifier::Arxiv("1311.4600v3".into())));
        assert!(record.matches(&Identifier::ZbMath("1306.11073".into())));
        assert!(select_record(&single, &other, false).is_err());
        assert!(select_record(&response(RECORD, 4), &doi, false).is_err());
        let ambiguous = response(&format!("{RECORD},{RECORD}"), 2);
        assert!(select_record(&ambiguous, &doi, false).is_err());
    }
}
