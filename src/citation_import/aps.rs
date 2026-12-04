//! Public APS Harvest article metadata.
use super::{
    Citation, Identifier, check_cancel, identifier,
    network::{LookupHttp, citation, doi_url},
    publisher::metadata::{Record, decode_entities},
};
use serde::Deserialize;
use std::sync::{OnceLock, atomic::AtomicBool};
use url::Url;

const ARTICLES: &str = "https://harvest.aps.org/v2/journals/articles/";
const ARTICLE_JSON: &str = "application/vnd.tesseract.article+json";
const RESPONSE_LIMIT: usize = 512 * 1024;

pub(super) fn lookup(
    http: &LookupHttp<'_>,
    doi: &str,
    cancel: &AtomicBool,
) -> Result<Citation, String> {
    check_cancel(cancel)?;
    let doi = identifier::doi(doi)?;
    let response = http.fetch(
        article_url(&doi)?,
        ARTICLE_JSON,
        harvest_url,
        RESPONSE_LIMIT,
    )?;
    check_cancel(cancel)?;
    if matches!(response.status, 401 | 403) {
        return Err("APS Harvest does not offer public metadata for this article.".into());
    }
    let result = parse_article(&response.into_body()?, &doi)?;
    check_cancel(cancel)?;
    Ok(result)
}

fn article_url(doi: &str) -> Result<Url, String> {
    let suffix = doi
        .strip_prefix("10.1103/")
        .filter(|suffix| !suffix.is_empty())
        .ok_or("APS Harvest requires an APS DOI.")?;
    let mut url = Url::parse(ARTICLES).unwrap();
    url.path_segments_mut()
        .unwrap()
        .pop_if_empty()
        .push("10.1103")
        .push(suffix);
    Ok(url)
}

fn harvest_url(url: &Url) -> bool {
    url.host_str() == Some("harvest.aps.org") && url.path().starts_with("/v2/journals/articles/")
}

#[derive(Deserialize)]
struct Response {
    data: Article,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Article {
    #[serde(rename = "type")]
    kind: String,
    identifiers: Identifiers,
    title: Title,
    authors: Vec<Author>,
    date: String,
    journal: Journal,
    volume: Option<Number>,
    issue: Option<Number>,
    page_start: Option<String>,
    page_end: Option<String>,
    #[serde(default)]
    has_article_id: bool,
}

#[derive(Deserialize)]
struct Identifiers {
    doi: String,
}

#[derive(Deserialize)]
struct Title {
    format: String,
    value: String,
}

#[derive(Deserialize)]
struct Author {
    name: String,
    firstname: Option<String>,
    surname: Option<String>,
}

#[derive(Deserialize)]
struct Journal {
    name: String,
}

#[derive(Deserialize)]
struct Number {
    number: String,
}

fn parse_article(source: &str, expected_doi: &str) -> Result<Citation, String> {
    let Response { data } = serde_json::from_str(source)
        .map_err(|_| "APS Harvest returned invalid article metadata.")?;
    // APS documents the top-level article ID as opaque. The DOI belongs in
    // the identifiers object and must match the requested article.
    if data.kind != "article"
        || identifier::doi(&data.identifiers.doi).as_deref() != Ok(expected_doi)
    {
        return Err("APS Harvest returned a different article.".into());
    }
    if data.title.format != "html" || data.journal.name.trim().is_empty() {
        return Err("APS Harvest returned incomplete article metadata.".into());
    }
    let title = title_text(&data.title.value);
    let authors: Vec<_> = data
        .authors
        .iter()
        .filter_map(|author| {
            match (
                nonempty(author.surname.as_deref()),
                nonempty(author.firstname.as_deref()),
            ) {
                (Some(surname), Some(firstname)) => Some(format!("{surname}, {firstname}")),
                _ => nonempty(Some(&author.name)).map(str::to_owned),
            }
        })
        .collect();
    let url = doi_url(expected_doi);
    let mut record = Record::new(
        "article",
        nonempty(Some(&title)),
        Some(&data.date),
        &authors,
        Some(expected_doi),
        Some(&url),
    )?;
    record.add("journal", Some(&data.journal.name));
    record.add(
        "volume",
        data.volume.as_ref().map(|volume| volume.number.as_str()),
    );
    record.add(
        "number",
        data.issue.as_ref().map(|issue| issue.number.as_str()),
    );
    if let Some(first) = nonempty(data.page_start.as_deref()) {
        let last = nonempty(data.page_end.as_deref())
            .filter(|last| !data.has_article_id && *last != first);
        let pages = last.map_or_else(|| first.to_owned(), |last| format!("{first}--{last}"));
        record.add("pages", Some(&pages));
    }
    citation(
        Identifier::Doi(expected_doi.to_owned()),
        &record.into_bibtex()?,
    )
}

fn nonempty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

fn title_text(html: &str) -> String {
    static MARKUP: OnceLock<regex::Regex> = OnceLock::new();
    let markup = MARKUP.get_or_init(|| {
        // MathML annotations are alternative encodings of the displayed
        // expression. Strip them with the markup to avoid duplicating it.
        regex::Regex::new(
            r#"(?is)<!--.*?-->|<(?:[\w-]+:)?annotation(?:-xml)?\b[^>]*>.*?</(?:[\w-]+:)?annotation(?:-xml)?\s*>|</?[a-z][\w:-]*(?:"[^"]*"|'[^']*'|[^"'<>])*>"#,
        )
        .unwrap()
    });
    decode_entities(&markup.replace_all(html, ""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::citation_import::bibtex;

    const DOI: &str = "10.1103/physrevx.5.021001";
    const ARTICLE: &str = r#"{
        "data": {
            "id": "opaque-harvest-id",
            "type": "article",
            "identifiers": { "doi": "10.1103/PhysRevX.5.021001" },
            "title": {
                "format": "html",
                "value": "The <em>coherence</em> of &alpha; &amp; <math><semantics><mi>x</mi><annotation encoding=\"TeX\">x</annotation></semantics></math>"
            },
            "date": "2015-04-01",
            "authors": [
                { "name": "Ana Sánchez", "firstname": "Ana", "surname": "Sánchez" },
                { "name": "Other Authors" }
            ],
            "journal": { "name": "Physical Review X" },
            "volume": { "number": "5" },
            "issue": { "number": "2" },
            "pageStart": "021001",
            "hasArticleId": true
        }
    }"#;

    #[test]
    fn harvest_uses_only_the_public_article_endpoint() {
        let requested = article_url(DOI).unwrap();
        assert_eq!(requested.as_str(), format!("{ARTICLES}{DOI}"));
        assert!(harvest_url(&requested));
        assert!(article_url("10.1000/other").is_err());
        assert!(!harvest_url(
            &Url::parse("https://harvest.aps.org.other.com/v2/journals/articles/x").unwrap()
        ));
        assert!(!harvest_url(
            &Url::parse("https://harvest.aps.org/unrelated").unwrap()
        ));
    }

    #[test]
    fn harvest_checks_the_article_doi_and_preserves_article_numbers_and_names() {
        let citation = parse_article(ARTICLE, DOI).unwrap();
        assert_eq!(citation.identifier, Identifier::Doi(DOI.into()));
        let entry = bibtex::parse_entry(&citation.bibtex).unwrap();
        assert_eq!(entry.doi().as_deref(), Some(DOI));
        for (field, value) in [
            ("title", r"The coherence of α \& x"),
            ("author", "Sánchez, Ana and Other Authors"),
            ("journal", "Physical Review X"),
            ("year", "2015"),
            ("volume", "5"),
            ("number", "2"),
            ("pages", "021001"),
        ] {
            assert_eq!(entry.fields[field].as_deref(), Some(value));
        }
        assert!(parse_article(ARTICLE, "10.1103/physrevx.5.021002").is_err());
        assert!(parse_article(&ARTICLE.replace(r#""article""#, r#""funding""#), DOI).is_err());
        assert!(parse_article(&ARTICLE.replace(r#""doi""#, r#""other""#), DOI).is_err());
    }

    #[test]
    fn harvest_distinguishes_page_ranges_and_cancels_before_contacting_aps() {
        let paginated = ARTICLE.replace(
            r#""hasArticleId": true"#,
            r#""hasArticleId": false, "pageEnd": "021009""#,
        );
        let entry = bibtex::parse_entry(&parse_article(&paginated, DOI).unwrap().bibtex).unwrap();
        assert_eq!(entry.fields["pages"].as_deref(), Some("021001--021009"));
        let cancel = AtomicBool::new(true);
        assert_eq!(
            lookup(&LookupHttp::new(&cancel), DOI, &cancel).unwrap_err(),
            "Citation import cancelled."
        );
    }
}
