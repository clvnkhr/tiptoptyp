//! Resolve known publisher links through their deposited Crossref identities.
use super::{
    check_cancel,
    identifier::{doi, percent_decode, public_web_url},
    network,
};
use serde::Deserialize;
use std::sync::atomic::AtomicBool;
use url::Url;

const PII_ROWS: usize = 2;
const ACS_ROWS: usize = 8;

pub(super) fn lookup_doi(url: &Url, cancel: &AtomicBool) -> Result<Option<String>, String> {
    check_cancel(cancel)?;
    let Some(link) = PublisherLink::parse(url) else {
        return Ok(None);
    };
    let response = network::fetch_official(
        link.request(),
        "application/json",
        |url| url.host_str() == Some("api.crossref.org"),
        cancel,
    );
    check_cancel(cancel)?;
    let body = response
        .map_err(|error| format!("Crossref could not resolve the publication link. {error}"))?;
    link.resolve(&body)
}

pub(super) fn acs_article_id(url: &Url) -> Option<String> {
    match PublisherLink::parse(url)? {
        PublisherLink::Acs { article, .. } => Some(article.record),
        PublisherLink::Elsevier { .. } => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum PublisherLink {
    Elsevier { pii: String },
    Acs { article: AcsArticle, title: String },
}

#[derive(Debug, PartialEq, Eq)]
struct AcsArticle {
    journal: String,
    volume: String,
    issue: String,
    page: String,
    record: String,
}

impl PublisherLink {
    fn parse(url: &Url) -> Option<Self> {
        if !public_web_url(url) {
            return None;
        }
        let segments: Vec<_> = url
            .path()
            .trim_end_matches('/')
            .strip_prefix('/')?
            .split('/')
            .collect();
        match (url.host_str()?, segments.as_slice()) {
            (
                "sciencedirect.com" | "www.sciencedirect.com",
                ["science", "article" | "chapter", "pii", pii]
                | ["science", "article", "abs", "pii", pii],
            )
            | ("linkinghub.elsevier.com", ["retrieve", "pii", pii]) => Some(Self::Elsevier {
                pii: parse_pii(pii)?,
            }),
            (
                "pubs.acs.org",
                [
                    journal,
                    "article" | "article-abstract",
                    volume,
                    issue,
                    page,
                    record,
                    slug,
                ],
            ) => Some(Self::Acs {
                article: AcsArticle {
                    journal: path_segment(journal, 32)?,
                    volume: numeric_segment(volume, 4)?,
                    issue: path_segment(issue, 16)?,
                    page: path_segment(page, 24)?,
                    record: numeric_segment(record, 12)?,
                },
                title: acs_title(slug)?,
            }),
            _ => None,
        }
    }

    fn request(&self) -> Url {
        let mut url = Url::parse("https://api.crossref.org/works").unwrap();
        let mut query = url.query_pairs_mut();
        match self {
            Self::Elsevier { pii } => {
                query
                    .append_pair("filter", &format!("alternative-id:{pii}"))
                    .append_pair("select", "DOI,alternative-id,resource");
            }
            Self::Acs { title, .. } => {
                query
                    .append_pair("query.title", title)
                    .append_pair("filter", "prefix:10.1021,type:journal-article")
                    .append_pair("select", "DOI,resource");
            }
        }
        query.append_pair("rows", &self.page_size().to_string());
        drop(query);
        url
    }

    fn page_size(&self) -> usize {
        match self {
            Self::Elsevier { .. } => PII_ROWS,
            Self::Acs { .. } => ACS_ROWS,
        }
    }

    fn resolve(&self, source: &str) -> Result<Option<String>, String> {
        let RegistryResponse { message } = serde_json::from_str(source)
            .map_err(|_| "Crossref returned invalid publication identity data.")?;
        if message.items.len() != self.page_size().min(message.total_results) {
            return Err("Crossref returned an incomplete publication identity response.".into());
        }
        if matches!(self, Self::Elsevier { .. }) && message.total_results > 1 {
            return Err(
                "Crossref found multiple records with this Elsevier article identifier.".into(),
            );
        }
        let mut identified = None;
        for work in message.items.into_iter().filter(|work| self.matches(work)) {
            let found = doi(&work.doi)
                .map_err(|_| "Crossref returned an invalid DOI for this publication link.")?;
            if matches!(self, Self::Acs { .. }) && !found.starts_with("10.1021/") {
                return Err(
                    "Crossref returned a different publisher DOI for this ACS article.".into(),
                );
            }
            if identified.as_ref().is_some_and(|prior| prior != &found) {
                return Err("Crossref found multiple DOIs for this publication link.".into());
            }
            identified = Some(found);
        }
        Ok(identified)
    }

    fn matches(&self, work: &RegistryWork) -> bool {
        let Some(url) = work
            .resource
            .as_ref()
            .and_then(|resource| resource.primary.as_ref())
            .and_then(|resource| deposited_url(&resource.url))
        else {
            return false;
        };
        match (self, Self::parse(&url)) {
            (Self::Elsevier { pii }, Some(Self::Elsevier { pii: deposited })) => {
                &deposited == pii
                    && work
                        .alternative_id
                        .iter()
                        .any(|id| id.eq_ignore_ascii_case(pii))
            }
            (
                Self::Acs { article, .. },
                Some(Self::Acs {
                    article: deposited, ..
                }),
            ) => article == &deposited,
            _ => false,
        }
    }
}

fn deposited_url(value: &str) -> Option<Url> {
    let mut url = Url::parse(value).ok()?;
    // The deposit is identity evidence only. Older deposits can spell the
    // same publication route as HTTP. This URL is never sent a request.
    if url.scheme() == "http" {
        url.set_scheme("https").ok()?;
    }
    url.set_fragment(None);
    Some(url)
}

fn parse_pii(value: &str) -> Option<String> {
    let pii = percent_decode(value).ok()?.to_ascii_uppercase();
    let (kind, digits) = pii.split_at_checked(1)?;
    let (checksum, body) = digits.as_bytes().split_last()?;
    if !matches!((kind, pii.len()), ("S" | "B", 17) | ("B", 20))
        || !body.iter().all(u8::is_ascii_digit)
        || !(checksum.is_ascii_digit() || *checksum == b'X')
    {
        return None;
    }
    Some(pii)
}

fn path_segment(value: &str, max: usize) -> Option<String> {
    let value = percent_decode(value).ok()?;
    (!value.is_empty()
        && value.len() <= max
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')))
    .then(|| value.to_ascii_lowercase())
}

fn numeric_segment(value: &str, max: usize) -> Option<String> {
    path_segment(value, max).filter(|value| value.bytes().all(|byte| byte.is_ascii_digit()))
}

fn acs_title(value: &str) -> Option<String> {
    let value = percent_decode(value).ok()?;
    if value.len() > 320
        || value
            .chars()
            .any(|character| character.is_control() || matches!(character, '/' | '\\'))
    {
        return None;
    }
    let title = value
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!title.is_empty()).then_some(title)
}

#[derive(Deserialize)]
struct RegistryResponse {
    message: RegistryMessage,
}

#[derive(Deserialize)]
struct RegistryMessage {
    #[serde(rename = "total-results")]
    total_results: usize,
    items: Vec<RegistryWork>,
}

#[derive(Deserialize)]
struct RegistryWork {
    #[serde(rename = "DOI")]
    doi: String,
    #[serde(default, rename = "alternative-id")]
    alternative_id: Vec<String>,
    resource: Option<RegistryResource>,
}

#[derive(Deserialize)]
struct RegistryResource {
    primary: Option<RegistryLocation>,
}

#[derive(Deserialize)]
struct RegistryLocation {
    #[serde(rename = "URL")]
    url: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const ELSEVIER: &str = "https://www.sciencedirect.com/science/article/pii/S0022123620303785";
    const HUB: &str = "https://linkinghub.elsevier.com/retrieve/pii/S0022123620303785";
    const ACS: &str = "https://pubs.acs.org/acscii/article/12/10/1672/5445324/RNA-Synthesis-and-Degradation-Regulate";

    fn link(url: &str) -> PublisherLink {
        PublisherLink::parse(&Url::parse(url).unwrap()).unwrap()
    }

    fn work(doi: &str, resource: &str, alternatives: &[&str]) -> Value {
        json!({
            "DOI": doi,
            "resource": {"primary": {"URL": resource}},
            "alternative-id": alternatives
        })
    }

    fn page(total: usize, items: Vec<Value>) -> String {
        json!({"message": {"total-results": total, "items": items}}).to_string()
    }

    #[test]
    fn builds_bounded_queries_only_for_recognized_article_routes() {
        let elsevier = link(ELSEVIER);
        assert_eq!(elsevier, link(HUB));
        assert_eq!(
            elsevier,
            link("https://sciencedirect.com/science/article/abs/pii/s0022123620303785?via%3Dihub")
        );
        assert_eq!(
            elsevier.request().query_pairs().next().unwrap(),
            ("filter".into(), "alternative-id:S0022123620303785".into())
        );
        let acs = link(ACS);
        let url = acs.request();
        let parameters: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(url.host_str(), Some("api.crossref.org"));
        assert_eq!(
            parameters["query.title"],
            "RNA Synthesis and Degradation Regulate"
        );
        assert_eq!(parameters["filter"], "prefix:10.1021,type:journal-article");
        assert_eq!(parameters["rows"], ACS_ROWS.to_string());
        for private_or_unrelated in [
            "https://pubs.acs.org.evil/acscii/article/12/10/1672/5445324/title",
            "https://elsevier.example/science/article/pii/S0022123620303785",
            "https://user@pubs.acs.org/acscii/article/12/10/1672/5445324/title",
            "https://www.sciencedirect.com/science/article/pii/S0022123620303785/anything",
            "https://www.sciencedirect.com/science/article/pii/S00221236203037%2F5",
            "https://pubs.acs.org/acscii/article/12/10/1672/not-a-record/title",
            "https://pubs.acs.org/acscii/article/12/10/1672/5445324/title%2Fanother",
        ] {
            assert!(
                PublisherLink::parse(&Url::parse(private_or_unrelated).unwrap()).is_none(),
                "{private_or_unrelated}"
            );
        }
        assert!(lookup_doi(&Url::parse(ACS).unwrap(), &AtomicBool::new(true)).is_err());
    }

    #[test]
    fn elsevier_requires_one_complete_record_with_exact_pii_and_publisher_resource() {
        let link = link(ELSEVIER);
        let exact = work("10.1016/j.jfa.2020.108835", HUB, &["S0022123620303785"]);
        assert_eq!(
            link.resolve(&page(1, vec![exact.clone()]))
                .unwrap()
                .as_deref(),
            Some("10.1016/j.jfa.2020.108835")
        );
        assert_eq!(link.resolve(&page(0, vec![])).unwrap(), None);
        assert!(link.resolve(&page(2, vec![exact.clone()])).is_err());
        assert!(
            link.resolve(&page(3, vec![exact.clone(), exact.clone()]))
                .is_err()
        );
        assert!(link.resolve(&page(2, vec![exact.clone(), exact])).is_err());
        for mismatched in [
            work("10.1016/wrong", HUB, &["S002212362030378X"]),
            work(
                "10.1016/wrong",
                "https://www.sciencedirect.com/science/article/pii/S002212362030378X",
                &["S0022123620303785"],
            ),
            work(
                "10.1016/wrong",
                "https://linkinghub.elsevier.com.evil/retrieve/pii/S0022123620303785",
                &["S0022123620303785"],
            ),
        ] {
            assert_eq!(link.resolve(&page(1, vec![mismatched])).unwrap(), None);
        }
    }

    #[test]
    fn acs_discovery_only_accepts_the_deposited_article_identity() {
        let link = link(ACS);
        let exact = work("10.1021/acscentsci.6c00933", ACS, &[]);
        let changed_slug = work(
            "10.1021/acscentsci.6c00933",
            "http://pubs.acs.org/acscii/article-abstract/12/10/1672/5445324/Updated-title?tracking=1",
            &[],
        );
        let different = work(
            "10.1021/not-an-exact-match",
            "https://pubs.acs.org/acscii/article/12/10/1672/5555555/RNA-Synthesis-and-Degradation-Regulate",
            &[],
        );
        let mut ranked = vec![different.clone(); ACS_ROWS - 2];
        ranked.extend([exact.clone(), changed_slug]);
        assert_eq!(
            link.resolve(&page(241588, ranked)).unwrap().as_deref(),
            Some("10.1021/acscentsci.6c00933")
        );
        assert_eq!(link.resolve(&page(1, vec![different])).unwrap(), None);
        assert!(link.resolve(&page(30, vec![exact.clone()])).is_err());
        assert!(
            link.resolve(&page(
                2,
                vec![exact, work("10.1021/duplicate-article", ACS, &[])]
            ))
            .is_err()
        );
        assert!(
            link.resolve(&page(1, vec![work("10.1016/wrong", ACS, &[])]))
                .is_err()
        );
        assert!(
            link.resolve(r#"{"message":{"total-results":1,"items":["#)
                .is_err()
        );
    }
}
