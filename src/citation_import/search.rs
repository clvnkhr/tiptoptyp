use super::{Identifier, Source, check_cancel, identifier, network::LookupHttp};
use serde::Deserialize;
use std::sync::{OnceLock, atomic::AtomicBool};
use url::Url;

const RESULT_LIMIT: usize = 10;
const RESPONSE_LIMIT: usize = 512 * 1024;
const QUERY_BYTE_LIMIT: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SearchHit {
    pub(crate) identifier: Identifier,
    pub(crate) title: String,
    pub(crate) authors: String,
    pub(crate) year: Option<u16>,
    pub(crate) venue: Option<String>,
}

pub(crate) fn search(
    query: &str,
    source: Source,
    cancel: &AtomicBool,
) -> Result<Vec<SearchHit>, String> {
    check_cancel(cancel)?;
    let query = search_query(query)?;
    let http = LookupHttp::new(cancel);
    let zbmath = || {
        search_or_else(
            Provider::ZbMathMatcher.search(&http, &query, cancel),
            cancel,
            || Provider::ZbMathIndex.search(&http, &query, cancel),
        )
    };
    match source {
        Source::ZbMath => zbmath(),
        Source::Publisher => Provider::Crossref.search(&http, &query, cancel),
        Source::Automatic => search_or_else(
            Provider::Crossref.search(&http, &query, cancel),
            cancel,
            zbmath,
        ),
    }
}

fn search_query(query: &str) -> Result<String, String> {
    let query = query.trim();
    if query.len() > QUERY_BYTE_LIMIT
        || query
            .chars()
            .any(|character| character.is_control() && !character.is_whitespace())
    {
        return Err("Enter a shorter title, author name, or citation.".into());
    }
    if !query.chars().any(char::is_alphanumeric) {
        return Err("Enter a title, author name, or citation to search.".into());
    }
    Ok(query.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn search_or_else(
    primary: Result<Vec<SearchHit>, String>,
    cancel: &AtomicBool,
    fallback: impl FnOnce() -> Result<Vec<SearchHit>, String>,
) -> Result<Vec<SearchHit>, String> {
    check_cancel(cancel)?;
    if let Ok(hits) = &primary
        && !hits.is_empty()
    {
        return primary;
    }
    match (primary, fallback()) {
        (Err(first), Ok(hits)) if hits.is_empty() => Err(first),
        (_, Ok(hits)) => Ok(hits),
        (Ok(_), Err(error)) => Err(error),
        (Err(first), Err(second)) => Err(format!("{first}\n{second}")),
    }
}

#[derive(Clone, Copy, Debug)]
enum Provider {
    Crossref,
    ZbMathMatcher,
    ZbMathIndex,
}

impl Provider {
    fn label(self) -> &'static str {
        match self {
            Self::Crossref => "Crossref",
            Self::ZbMathMatcher => "zbMATH citation matcher",
            Self::ZbMathIndex => "zbMATH document search",
        }
    }

    fn request(self, query: &str) -> Url {
        let (endpoint, query_key, limit_key) = match self {
            Self::Crossref => (
                "https://api.crossref.org/works",
                "query.bibliographic",
                "rows",
            ),
            Self::ZbMathMatcher => ("https://zbmath.org/citationmatching/match", "q", "n"),
            Self::ZbMathIndex => (
                "https://api.zbmath.org/v1/document/_structured_search",
                "Anywhere",
                "results_per_page",
            ),
        };
        let mut url = Url::parse(endpoint).unwrap();
        url.query_pairs_mut()
            .append_pair(query_key, query)
            .append_pair(limit_key, &RESULT_LIMIT.to_string());
        if matches!(self, Self::Crossref) {
            url.query_pairs_mut()
                .append_pair("select", "DOI,title,author,published,container-title");
        }
        url
    }

    fn search(
        self,
        http: &LookupHttp<'_>,
        query: &str,
        cancel: &AtomicBool,
    ) -> Result<Vec<SearchHit>, String> {
        check_cancel(cancel)?;
        let url = self.request(query);
        let host = url.host_str().unwrap().to_owned();
        let requested = http.fetch(
            url,
            "application/json",
            |other| other.host_str() == Some(host.as_str()),
            RESPONSE_LIMIT,
        );
        check_cancel(cancel)?;
        let response = requested.map_err(|error| self.request_error(&error))?;
        if matches!(self, Self::ZbMathIndex) && response.status == 404 {
            // The document search uses HTTP 404 for a well-formed query with no hits.
            return Ok(Vec::new());
        }
        let body = response
            .into_body()
            .map_err(|error| self.request_error(&error))?;
        self.parse(&body)
    }

    fn request_error(self, message: &str) -> String {
        format!("{} search failed. {message}", self.label())
    }

    fn parse(self, body: &str) -> Result<Vec<SearchHit>, String> {
        let invalid = |_| format!("{} returned unreadable search results.", self.label());
        let hits = match self {
            Self::Crossref => {
                let response: Crossref = serde_json::from_str(body).map_err(invalid)?;
                unique_results(
                    response
                        .message
                        .items
                        .into_iter()
                        .filter_map(CrossrefWork::hit),
                )
            }
            Self::ZbMathMatcher => {
                let response: Matcher = serde_json::from_str(body).map_err(invalid)?;
                unique_results(response.results.into_iter().filter_map(MatcherWork::hit))
            }
            Self::ZbMathIndex => {
                let response: ZbMathIndex = serde_json::from_str(body).map_err(invalid)?;
                unique_results(response.result.into_iter().filter_map(ZbMathWork::hit))
            }
        };
        Ok(hits)
    }
}

fn unique_results(results: impl Iterator<Item = SearchHit>) -> Vec<SearchHit> {
    let mut hits: Vec<SearchHit> = Vec::new();
    for result in results {
        if !hits.iter().any(|hit| hit.identifier == result.identifier) {
            hits.push(result);
        }
        if hits.len() == RESULT_LIMIT {
            break;
        }
    }
    hits
}

#[derive(Deserialize)]
struct Crossref {
    message: CrossrefMessage,
}

#[derive(Deserialize)]
struct CrossrefMessage {
    items: Vec<CrossrefWork>,
}

#[derive(Deserialize)]
struct CrossrefWork {
    #[serde(rename = "DOI")]
    doi: Option<String>,
    title: Option<Vec<String>>,
    author: Option<Vec<CrossrefAuthor>>,
    published: Option<CrossrefDate>,
    #[serde(rename = "container-title")]
    venue: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct CrossrefAuthor {
    given: Option<String>,
    family: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
struct CrossrefDate {
    #[serde(rename = "date-parts")]
    parts: Vec<Vec<u16>>,
}

impl CrossrefWork {
    fn hit(self) -> Option<SearchHit> {
        let doi = identifier::doi(self.doi.as_deref()?).ok()?;
        let title = self
            .title?
            .iter()
            .find_map(|title| display_text(title, 300))?;
        let authors = self
            .author
            .unwrap_or_default()
            .into_iter()
            .filter_map(|author| {
                let mut name = [author.given, author.family]
                    .into_iter()
                    .flatten()
                    .filter(|name| !name.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                if name.is_empty() {
                    name = author.name?;
                }
                Some(name)
            });
        Some(SearchHit {
            identifier: Identifier::Doi(doi),
            title,
            authors: display_authors(authors),
            year: self
                .published
                .and_then(|date| date.parts.first()?.first().copied())
                .filter(|year| *year > 0),
            venue: self
                .venue
                .and_then(|venues| venues.iter().find_map(|venue| display_text(venue, 160))),
        })
    }
}

#[derive(Deserialize)]
struct Matcher {
    results: Vec<MatcherWork>,
}

#[derive(Deserialize)]
struct MatcherWork {
    zbl_id: Option<String>,
    arxiv_id: Option<String>,
    title: Option<String>,
    authors: Option<String>,
    year: Option<String>,
    source: Option<String>,
}

impl MatcherWork {
    fn hit(self) -> Option<SearchHit> {
        let identifier = self
            .zbl_id
            .as_deref()
            .and_then(matcher_identifier)
            .or_else(|| {
                self.arxiv_id
                    .as_deref()
                    .and_then(|id| identifier::arxiv(id).ok())
                    .map(Identifier::Arxiv)
            })?;
        Some(SearchHit {
            identifier,
            title: display_text(self.title.as_deref()?, 300)?,
            authors: self
                .authors
                .as_deref()
                .and_then(|authors| display_text(authors, 220))
                .unwrap_or_default(),
            year: self.year.and_then(|year| year.parse().ok()),
            venue: self
                .source
                .as_deref()
                .and_then(|venue| display_text(venue, 160)),
        })
    }
}

fn matcher_identifier(id: &str) -> Option<Identifier> {
    if let Ok(identifier) = Identifier::parse(id)
        && matches!(identifier, Identifier::Arxiv(_))
        && id.starts_with("arXiv:")
    {
        return Some(identifier);
    }
    if let Ok(identifier) = Identifier::parse(&format!("zbl:{id}")) {
        return Some(identifier);
    }
    // Jahrbuch records have a three-part number in the same exact-lookup field.
    let parts: Vec<&str> = id.split('.').collect();
    (matches!(parts.as_slice(), [volume, section, number]
        if (2..=3).contains(&volume.len()) && section.len() == 4 && number.len() == 2)
        && parts
            .iter()
            .all(|part| part.bytes().all(|byte| byte.is_ascii_digit())))
    .then(|| Identifier::ZbMath(id.to_owned()))
}

#[derive(Deserialize)]
struct ZbMathIndex {
    result: Vec<ZbMathWork>,
}

#[derive(Deserialize)]
struct ZbMathWork {
    id: u64,
    title: Option<ZbMathTitle>,
    contributors: Option<ZbMathContributors>,
    year: Option<String>,
    source: Option<ZbMathSource>,
}

#[derive(Deserialize)]
struct ZbMathTitle {
    title: Option<String>,
    original: Option<String>,
}

#[derive(Deserialize)]
struct ZbMathContributors {
    #[serde(default)]
    authors: Vec<ZbMathPerson>,
}

#[derive(Deserialize)]
struct ZbMathPerson {
    name: Option<String>,
}

#[derive(Deserialize)]
struct ZbMathSource {
    source: Option<String>,
}

impl ZbMathWork {
    fn hit(self) -> Option<SearchHit> {
        let id = self.id.to_string();
        let identifier = Identifier::parse(&format!("zbmath:{id}")).ok()?;
        let title = self.title?;
        Some(SearchHit {
            identifier,
            title: title
                .title
                .as_deref()
                .and_then(|title| display_text(title, 300))
                .or_else(|| {
                    title
                        .original
                        .as_deref()
                        .and_then(|title| display_text(title, 300))
                })?,
            authors: display_authors(
                self.contributors
                    .into_iter()
                    .flat_map(|group| group.authors.into_iter().filter_map(|author| author.name)),
            ),
            year: self.year.and_then(|year| year.parse().ok()),
            venue: self
                .source
                .and_then(|source| display_text(source.source.as_deref()?, 160)),
        })
    }
}

fn display_authors(names: impl Iterator<Item = String>) -> String {
    display_text(&names.take(8).collect::<Vec<_>>().join("; "), 220).unwrap_or_default()
}

fn display_text(raw: &str, limit: usize) -> Option<String> {
    static MARKUP: OnceLock<regex::Regex> = OnceLock::new();
    let tags = MARKUP.get_or_init(|| {
        regex::Regex::new(
            r"(?i)</?(?:jats:)?(?:italic|bold|i|b|em|strong|sub|sup|span)(?:\s[^<>]*|\s*)>",
        )
        .unwrap()
    });
    let plain = tags.replace_all(raw, "");
    let decoded = quick_xml::escape::unescape(&plain).ok();
    let normalized = decoded
        .as_deref()
        .unwrap_or(&plain)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut text = String::new();
    let mut characters = normalized
        .chars()
        .filter(|character| !character.is_control());
    text.extend(characters.by_ref().take(limit));
    if characters.next().is_some() {
        text.push('…');
    }
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CROSSREF: &str = r#"{"message":{"items":[
        {"DOI":"10.1000/Same","title":["A <jats:italic>compact</jats:italic> result &amp; a proof"],
         "author":[{"given":"Ana","family":"Sánchez"},{"name":"Collaboration"}],
         "published":{"date-parts":[[2025,2,3]]},"container-title":["Journal"]},
        {"DOI":"10.1000/same","title":["Duplicate DOI"]},
        {"DOI":"10.1000/Preprint","title":["A different work"]},
        {"DOI":"invalid","title":["No selectable identity"]},
        {"DOI":"10.1000/no-title"},
        {"DOI":"10.1000/empty","title":[" "]}
    ]}}"#;

    #[test]
    fn search_requests_encode_the_query_and_bound_service_results() {
        assert_eq!(
            search_query("  Sánchez & co.\nTorsion points   ").unwrap(),
            "Sánchez & co. Torsion points"
        );
        for invalid in [
            " \n ",
            "---",
            "bad\0name",
            &"a".repeat(QUERY_BYTE_LIMIT + 1),
        ] {
            assert!(search_query(invalid).is_err());
        }

        for (provider, host, query_key, limit_key) in [
            (
                Provider::Crossref,
                "api.crossref.org",
                "query.bibliographic",
                "rows",
            ),
            (Provider::ZbMathMatcher, "zbmath.org", "q", "n"),
            (
                Provider::ZbMathIndex,
                "api.zbmath.org",
                "Anywhere",
                "results_per_page",
            ),
        ] {
            let url = provider.request("Ngô & Lie + algebras");
            assert_eq!(url.host_str(), Some(host));
            let pairs = url
                .query_pairs()
                .collect::<std::collections::BTreeMap<_, _>>();
            assert_eq!(pairs[query_key], "Ngô & Lie + algebras");
            assert_eq!(pairs[limit_key], RESULT_LIMIT.to_string());
        }
        let cancel = AtomicBool::new(true);
        for source in Source::ALL {
            assert!(
                search("Torsion points", source, &cancel)
                    .unwrap_err()
                    .contains("cancelled")
            );
        }
    }

    #[test]
    fn crossref_rows_require_exact_dois_and_preserve_ranking_with_optional_metadata() {
        let hits = Provider::Crossref.parse(CROSSREF).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(
            hits[0],
            SearchHit {
                identifier: Identifier::Doi("10.1000/same".into()),
                title: "A compact result & a proof".into(),
                authors: "Ana Sánchez; Collaboration".into(),
                year: Some(2025),
                venue: Some("Journal".into()),
            }
        );
        assert_eq!(
            hits[1].identifier,
            Identifier::Doi("10.1000/preprint".into())
        );
        assert_eq!(hits[1].venue, None);

        let many = (0..RESULT_LIMIT * 2)
            .map(|index| serde_json::json!({"DOI": format!("10.1000/{index}"), "title": ["One paper"]}))
            .collect::<Vec<_>>();
        let response = serde_json::json!({"message": {"items": many}}).to_string();
        assert_eq!(
            Provider::Crossref.parse(&response).unwrap().len(),
            RESULT_LIMIT
        );
        assert!(
            Provider::Crossref
                .parse(r#"{"message":"not works"}"#)
                .is_err()
        );
    }

    #[test]
    fn zbmath_results_keep_verifiable_numeric_historical_and_arxiv_identities() {
        let response = r#"{"results":[
          {"zbl_id":"0001.01234","title":"A result","authors":"Smith, A.; Jones, B.","year":"2001","source":"Journal"},
          {"zbl_id":"63.0202.01","title":"A historic result"},
          {"zbl_id":"arXiv:2308.14567","title":"A preprint","arxiv_id":"2308.14567"},
          {"zbl_id":"invalid","arxiv_id":"1105.4435","title":"Another preprint"},
          {"zbl_id":"bad","title":"Cannot be opened"}
        ]}"#;
        let hits = Provider::ZbMathMatcher.parse(response).unwrap();
        assert_eq!(hits.len(), 4);
        assert_eq!(hits[0].identifier, Identifier::ZbMath("0001.01234".into()));
        assert_eq!(hits[0].authors, "Smith, A.; Jones, B.");
        assert_eq!(hits[1].identifier, Identifier::ZbMath("63.0202.01".into()));
        assert_eq!(hits[2].identifier, Identifier::Arxiv("2308.14567".into()));
        assert_eq!(hits[3].identifier, Identifier::Arxiv("1105.4435".into()));

        let response = r#"{"result":[
          {"id":5729450, "title":{"original":"Le lemme fondamental pour les algèbres de Lie"},
           "contributors":{"authors":[{"name":"Ngô, Báo Châu"}]},
           "year":"2010","source":{"source":"Publications Mathématiques"}}]}"#;
        let hits = Provider::ZbMathIndex.parse(response).unwrap();
        assert_eq!(hits[0].identifier, Identifier::ZbMath("5729450".into()));
        assert_eq!(
            hits[0].title,
            "Le lemme fondamental pour les algèbres de Lie"
        );
        assert_eq!(hits[0].authors, "Ngô, Báo Châu");
        assert_eq!(hits[0].year, Some(2010));
    }

    #[test]
    fn fallback_only_queries_another_provider_when_needed_and_preserves_errors() {
        let cancel = AtomicBool::new(false);
        let hits = Provider::Crossref.parse(CROSSREF).unwrap();
        assert_eq!(
            search_or_else(Ok(hits.clone()), &cancel, || panic!("unneeded fallback")).unwrap(),
            hits
        );
        assert_eq!(
            search_or_else(Ok(Vec::new()), &cancel, || Ok(hits.clone())).unwrap(),
            hits
        );
        assert_eq!(
            search_or_else(
                Err("primary unavailable".into()),
                &cancel,
                || Ok(Vec::new())
            )
            .unwrap_err(),
            "primary unavailable"
        );
        assert_eq!(
            search_or_else(Ok(Vec::new()), &cancel, || Err(
                "fallback unavailable".into()
            ))
            .unwrap_err(),
            "fallback unavailable"
        );
        let cancelled = AtomicBool::new(true);
        assert!(
            search_or_else(Ok(Vec::new()), &cancelled, || panic!("cancelled fallback")).is_err()
        );
    }
}
