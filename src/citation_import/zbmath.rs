use super::{Citation, Identifier, bibtex, check_cancel, identifier, network};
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
    identifier: String,
    #[serde(default)]
    links: Vec<Link>,
}

#[derive(Deserialize)]
struct Link {
    #[serde(rename = "type")]
    kind: String,
    identifier: String,
}

impl Record {
    pub(super) fn doi(&self) -> Option<String> {
        let mut dois = self.links.iter().filter_map(Link::doi);
        let doi = dois.next()?;
        dois.all(|value| value == doi).then_some(doi)
    }

    fn matches(&self, query: &Identifier) -> bool {
        match query {
            Identifier::Doi(doi) => self
                .links
                .iter()
                .any(|link| link.doi().as_ref() == Some(doi)),
            Identifier::Arxiv(id) => self.links.iter().any(|link| {
                link.kind == "arxiv"
                    && identifier::arxiv_identity(&link.identifier)
                        == identifier::arxiv_identity(id)
            }),
            Identifier::ZbMath(id) => {
                id.eq_ignore_ascii_case(&self.identifier) || id.parse::<u64>() == Ok(self.id)
            }
            Identifier::PublicationUrl(_) => false,
        }
    }
}

impl Link {
    fn doi(&self) -> Option<String> {
        (self.kind == "doi")
            .then(|| identifier::doi(&self.identifier).ok())
            .flatten()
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
    let (url, direct) = record_request(query)?;
    let json = network::fetch_official(
        url,
        "application/json",
        |url| url.host_str() == Some("api.zbmath.org"),
        cancel,
    )
    .map_err(|error| format!("zbMATH record lookup failed. {error}"))?;
    select_record(&json, query, direct)
}

pub(super) fn lookup(query: &Identifier, cancel: &AtomicBool) -> Result<Citation, String> {
    let id = if let Identifier::ZbMath(id) = query
        && let Ok(id) = id.parse::<u64>()
    {
        id
    } else {
        record(query, cancel)?.id
    };
    check_cancel(cancel)?;
    // The individual article page uses this numeric export URL in data-biburl.
    let export = Url::parse(&format!("https://zbmath.org/bibtex/{id:08}.bib")).unwrap();
    let source = network::fetch_official(
        export,
        "text/x-bibtex",
        |url| url.host_str() == Some("zbmath.org"),
        cancel,
    )
    .map_err(|error| format!("zbMATH BibTeX download failed. {error}"))?;
    check_cancel(cancel)?;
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
