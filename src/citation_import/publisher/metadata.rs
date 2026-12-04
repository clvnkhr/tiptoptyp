use super::{Export, Format};
use crate::citation_import::{Identifier, bibtex, identifier, publisher_identity};
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::OnceLock};
use url::Url;

type Fields = BTreeMap<String, Vec<String>>;

#[derive(Default)]
pub(super) struct ArticlePage {
    fields: Fields,
    links: Vec<(String, String)>,
}

impl ArticlePage {
    pub(super) fn parse(html: &str, headers: &[String]) -> Self {
        static ELEMENT: OnceLock<Regex> = OnceLock::new();
        static HTTP_LINK: OnceLock<Regex> = OnceLock::new();
        let elements = ELEMENT.get_or_init(|| {
            Regex::new(r#"(?is)<!--.*?-->|<(?P<script>script)\b(?P<parameters>(?:"[^"]*"|'[^']*'|[^"'<>])*)>(?P<json>.*?)</script\s*>|<(?P<name>meta|link|a)\b(?P<attributes>(?:"[^"]*"|'[^']*'|[^"'<>])*)>"#).unwrap()
        });
        let http_links = HTTP_LINK.get_or_init(|| Regex::new(r"<([^>]*)>([^<]*)").unwrap());
        let mut page = Self::default();
        for header in headers {
            for captures in http_links.captures_iter(header).take(16) {
                let attributes = attributes(&captures[2]);
                if attributes
                    .get("rel")
                    .is_some_and(|rel| describes_metadata(rel))
                {
                    page.links.push((
                        captures[1].to_owned(),
                        attributes.get("type").cloned().unwrap_or_default(),
                    ));
                }
            }
        }
        for captures in elements.captures_iter(html) {
            if let Some(script) = captures.name("parameters") {
                if attributes(script.as_str())
                    .get("type")
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("application/ld+json"))
                    && let Ok(value) = serde_json::from_str::<Value>(&captures["json"])
                {
                    page.json_ld(&value);
                }
                continue;
            }
            let Some(name) = captures.name("name") else {
                continue;
            };
            let attrs = attributes(&captures["attributes"]);
            if name.as_str().eq_ignore_ascii_case("meta") {
                let name = attrs.get("name").or_else(|| attrs.get("property"));
                let content = attrs.get("content");
                if let (Some(name), Some(content)) = (name, content) {
                    let name = name.to_ascii_lowercase();
                    if name.starts_with("citation_")
                        || name.starts_with("dc.")
                        || name.starts_with("dc:")
                    {
                        page.push(name, content.clone());
                    }
                }
            } else if page.links.len() < 32
                && let Some(href) = attrs.get("href")
                && (acs_download_link(href)
                    || attrs.contains_key("download")
                    || attrs.get("rel").is_some_and(|rel| describes_metadata(rel))
                    || attrs.get("type").is_some_and(|mime| {
                        mime.to_ascii_lowercase().contains("bibtex")
                            || mime.to_ascii_lowercase().contains("research-info-systems")
                    }))
            {
                page.links
                    .push((href.clone(), attrs.get("type").cloned().unwrap_or_default()));
            }
        }
        page
    }

    pub(super) fn exports(&self, page: &Url) -> Vec<Export> {
        self.links
            .iter()
            .filter_map(|(href, mime)| {
                let url = page.join(href).ok()?;
                if acs_download_link(href) {
                    return acs_ris_export(page, &url);
                }
                let format = Format::detect(&url, mime)?;
                Some(Export { url, format })
            })
            .collect()
    }

    pub(super) fn doi(&self) -> Result<Option<String>, String> {
        let dois = ["citation_doi", "dc.identifier", "dc:identifier", "json_doi"]
            .iter()
            .filter_map(|name| self.fields.get(*name))
            .flatten()
            .filter_map(|value| parse_doi(value))
            .collect::<std::collections::BTreeSet<_>>();
        if dois.len() > 1 {
            return Err("The publication page advertises more than one DOI.".into());
        }
        Ok(dois.into_iter().next())
    }

    fn push(&mut self, name: String, value: String) {
        if value.len() <= 8192 && (self.fields.contains_key(&name) || self.fields.len() < 128) {
            let values = self.fields.entry(name).or_default();
            if values.len() < 256 && !value.trim().is_empty() && !values.contains(&value) {
                values.push(value);
            }
        }
    }

    fn json_ld(&mut self, value: &Value) {
        if let Some(array) = value.as_array() {
            for element in array.iter().take(24) {
                self.json_ld(element);
            }
            return;
        }
        if let Some(graph) = value.get("@graph") {
            self.json_ld(graph);
        }
        let has_article_type = |value: &Value| {
            value.as_str().is_some_and(|kind| {
                matches!(
                    kind.rsplit('/').next(),
                    Some("ScholarlyArticle" | "MedicalScholarlyArticle" | "Article")
                )
            })
        };
        let Some(kind) = value.get("@type") else {
            return;
        };
        if !has_article_type(kind)
            && !kind
                .as_array()
                .is_some_and(|types| types.iter().any(has_article_type))
        {
            return;
        }
        for (field, key) in [
            ("headline", "json_title"),
            ("name", "json_title"),
            ("datePublished", "json_date"),
            ("pagination", "json_pages"),
            ("volumeNumber", "json_volume"),
            ("issueNumber", "json_issue"),
        ] {
            if let Some(value) = value.get(field).and_then(Value::as_str) {
                self.push(key.into(), value.to_owned());
            }
        }
        if let Some(authors) = value.get("author") {
            for author in authors
                .as_array()
                .map_or_else(|| std::slice::from_ref(authors), Vec::as_slice)
                .iter()
                .take(256)
            {
                if let Some(name) = author
                    .as_str()
                    .or_else(|| author.get("name").and_then(Value::as_str))
                {
                    self.push("json_author".into(), name.to_owned());
                }
            }
        }
        if let Some(ids) = value.get("identifier") {
            for id in ids
                .as_array()
                .map_or_else(|| std::slice::from_ref(ids), Vec::as_slice)
                .iter()
                .take(16)
            {
                if let Some(doi) = id
                    .as_str()
                    .or_else(|| id.get("value").and_then(Value::as_str))
                    .and_then(parse_doi)
                {
                    self.push("json_doi".into(), doi);
                }
            }
        }
        let mut parent = value.get("isPartOf");
        for _ in 0..4 {
            let Some(part) = parent else {
                break;
            };
            if part.get("@type").and_then(Value::as_str) == Some("Periodical")
                && let Some(name) = part.get("name").and_then(Value::as_str)
            {
                self.push("json_journal".into(), name.to_owned());
            }
            for (field, key) in [
                ("volumeNumber", "json_volume"),
                ("issueNumber", "json_issue"),
            ] {
                if let Some(value) = part.get(field).and_then(Value::as_str) {
                    self.push(key.into(), value.to_owned());
                }
            }
            parent = part.get("isPartOf");
        }
    }

    pub(super) fn into_record(self, page: &Url, doi: Option<&str>) -> Result<Record, String> {
        let journal = first(&self.fields, &["citation_journal_title", "json_journal"]);
        let book = first(&self.fields, &["citation_book_title"]);
        let conference = first(&self.fields, &["citation_conference_title"]);
        let title = first(
            &self.fields,
            &["citation_title", "dc.title", "dc:title", "json_title"],
        );
        let date = first(
            &self.fields,
            &[
                "citation_publication_date",
                "citation_date",
                "dc.date",
                "dc:date",
                "json_date",
            ],
        );
        let authors = all(
            &self.fields,
            &["citation_author", "dc.creator", "dc:creator", "json_author"],
        );
        let kind = if journal.is_some() {
            "article"
        } else if conference.is_some() {
            "inproceedings"
        } else if book.is_some() {
            "incollection"
        } else {
            "misc"
        };
        let mut record = Record::new(kind, title, date, authors, doi, Some(page))?;
        for (output, value) in [
            ("journal", journal),
            ("booktitle", conference.or(book)),
            (
                "publisher",
                first(
                    &self.fields,
                    &["citation_publisher", "dc.publisher", "dc:publisher"],
                ),
            ),
            (
                "volume",
                first(&self.fields, &["citation_volume", "json_volume"]),
            ),
            (
                "number",
                first(&self.fields, &["citation_issue", "json_issue"]),
            ),
            ("issn", first(&self.fields, &["citation_issn"])),
            ("isbn", first(&self.fields, &["citation_isbn"])),
        ] {
            record.add(output, value);
        }
        let pages = pages(
            first(&self.fields, &["citation_firstpage"]),
            first(&self.fields, &["citation_lastpage"]),
        );
        record.add(
            "pages",
            pages.as_deref().or(first(&self.fields, &["json_pages"])),
        );
        Ok(record)
    }
}

fn acs_download_link(href: &str) -> bool {
    let path = href.split('?').next().unwrap_or(href);
    path.strip_prefix("https://pubs.acs.org")
        .unwrap_or(path)
        .eq_ignore_ascii_case("/Citation/Download")
}

fn acs_ris_export(page: &Url, link: &Url) -> Option<Export> {
    let record = publisher_identity::acs_article_id(page)?;
    if link.host_str() != page.host_str() || !identifier::public_web_url(link) {
        return None;
    }
    let mut resource = None;
    let mut kind = None;
    for (field, value) in link.query_pairs() {
        match field.as_ref() {
            "resourceId" if resource.is_none() && value == record => resource = Some(value),
            "resourceType" if kind.is_none() && value.parse::<u8>().is_ok() => kind = Some(value),
            "citationFormat" if value == "0" => {}
            _ => return None,
        }
    }
    // An ACS article advertises its own Silverchair citation form. RIS is format 0.
    let mut url = page.join("/Citation/Download").ok()?;
    url.query_pairs_mut()
        .append_pair("resourceId", &resource?)
        .append_pair("resourceType", &kind?)
        .append_pair("citationFormat", "0");
    Some(Export {
        url,
        format: Format::Ris,
    })
}

fn describes_metadata(rel: &str) -> bool {
    rel.split_ascii_whitespace().any(|relation| {
        matches!(
            relation.to_ascii_lowercase().as_str(),
            "describedby" | "alternate"
        )
    })
}

fn attributes(source: &str) -> BTreeMap<String, String> {
    static ATTRIBUTE: OnceLock<Regex> = OnceLock::new();
    let matcher = ATTRIBUTE.get_or_init(|| {
        Regex::new(
        r#"(?is)(?:^|[\s;])([a-z_:][a-z0-9_:\-.]*)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s;>]+)))?"#
    ).unwrap()
    });
    matcher
        .captures_iter(source)
        .take(48)
        .map(|capture| {
            let value = (2..=4)
                .find_map(|index| capture.get(index))
                .map_or("", |value| value.as_str());
            (capture[1].to_ascii_lowercase(), decode_entities(value))
        })
        .collect()
}

pub(in crate::citation_import) fn decode_entities(source: &str) -> String {
    static ENTITY: OnceLock<Regex> = OnceLock::new();
    let entities = ENTITY.get_or_init(|| Regex::new(r"&([a-zA-Z]+|#[a-zA-Z0-9]+);").unwrap());
    entities
        .replace_all(source, |entry: &regex::Captures<'_>| {
            let entity = &entry[1];
            let character = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "apos" => Some('\''),
                "quot" => Some('"'),
                "nbsp" => Some(' '),
                "ndash" => Some('–'),
                "mdash" => Some('—'),
                "rsquo" => Some('’'),
                "lsquo" => Some('‘'),
                "rdquo" => Some('”'),
                "ldquo" => Some('“'),
                "eacute" => Some('é'),
                "Eacute" => Some('É'),
                "uuml" => Some('ü'),
                "ouml" => Some('ö'),
                "alpha" => Some('α'),
                "beta" => Some('β'),
                "gamma" => Some('γ'),
                "delta" => Some('δ'),
                "epsilon" => Some('ε'),
                "lambda" => Some('λ'),
                "mu" => Some('μ'),
                "pi" => Some('π'),
                "sigma" => Some('σ'),
                "omega" => Some('ω'),
                _ => entity.strip_prefix('#').and_then(|number| {
                    (if let Some(hex) = number.strip_prefix(['x', 'X']) {
                        u32::from_str_radix(hex, 16)
                    } else {
                        number.parse()
                    })
                    .ok()
                    .and_then(char::from_u32)
                    .filter(|character| !character.is_control())
                }),
            };
            character.map_or_else(|| entry[0].to_owned(), |value| value.to_string())
        })
        .into_owned()
}

pub(in crate::citation_import) struct Record {
    kind: &'static str,
    pub(super) doi: Option<String>,
    url: Option<String>,
    fields: Vec<(&'static str, String)>,
}

impl Record {
    pub(in crate::citation_import) fn new(
        kind: &'static str,
        title: Option<&str>,
        date: Option<&str>,
        authors: &[String],
        doi: Option<&str>,
        url: Option<&Url>,
    ) -> Result<Self, String> {
        let title = title.ok_or("The citation metadata has no article title.")?;
        let year = date
            .and_then(|date| date.get(..4))
            .filter(|year| year.bytes().all(|digit| digit.is_ascii_digit()))
            .ok_or("The citation metadata has no publication year.")?;
        if authors.is_empty() {
            return Err("The citation metadata has no authors.".into());
        }
        let mut record = Self {
            kind,
            doi: doi.map(str::to_owned),
            url: url.map(|url| url.as_str().to_owned()),
            fields: Vec::new(),
        };
        record.add("title", Some(title));
        record.fields.push((
            "author",
            authors
                .iter()
                .map(|name| {
                    let name = text(name);
                    if name
                        .split_ascii_whitespace()
                        .any(|part| part.eq_ignore_ascii_case("and"))
                    {
                        format!("{{{name}}}")
                    } else {
                        name
                    }
                })
                .collect::<Vec<_>>()
                .join(" and "),
        ));
        record.add("year", Some(year));
        Ok(record)
    }

    pub(in crate::citation_import) fn add(&mut self, key: &'static str, value: Option<&str>) {
        if let Some(value) = value {
            self.fields.push((key, text(value)));
        }
    }

    pub(in crate::citation_import) fn from_ris(
        source: &str,
        page: Option<&Url>,
        expected_doi: Option<&str>,
    ) -> Result<Self, String> {
        let fields = ris_fields(source)?;
        let kind = match first(&fields, &["TY"]) {
            Some("JOUR" | "JFULL" | "EJOUR" | "INPR" | "MGZN") => "article",
            Some("BOOK" | "EBOOK") => "book",
            Some("CHAP" | "ECHAP") => "incollection",
            Some("CONF" | "CPAPER") => "inproceedings",
            Some("RPRT") => "techreport",
            Some("THES") => "phdthesis",
            _ => "misc",
        };
        let raw_doi = first(&fields, &["DO"])
            .or_else(|| first(&fields, &["UR"]).filter(|url| parse_doi(url).is_some()));
        let doi = raw_doi.and_then(parse_doi);
        if raw_doi.is_some() && doi.is_none()
            || expected_doi.is_some() && doi.as_deref() != expected_doi
        {
            return Err("The publisher RIS export returned a different or missing DOI.".into());
        }
        let url = first(&fields, &["UR"])
            .and_then(|url| Url::parse(url).ok())
            .filter(identifier::public_web_url);
        let mut record = Self::new(
            kind,
            first(&fields, &["TI", "T1", "CT", "BT"]),
            first(&fields, &["PY", "Y1", "DA"]),
            all(&fields, &["AU", "A1"]),
            doi.as_deref(),
            url.as_ref().or(page),
        )?;
        let container = match kind {
            "article" => ("journal", first(&fields, &["JF", "JO", "T2", "JA"])),
            "incollection" | "inproceedings" => ("booktitle", first(&fields, &["T2", "BT"])),
            _ => ("series", first(&fields, &["T3"])),
        };
        record.add(container.0, container.1);
        let pages = pages(first(&fields, &["SP"]), first(&fields, &["EP"]));
        for (key, value) in [
            ("pages", pages.as_deref()),
            ("publisher", first(&fields, &["PB"])),
            ("volume", first(&fields, &["VL"])),
            ("number", first(&fields, &["IS"])),
            ("edition", first(&fields, &["ET"])),
            ("address", first(&fields, &["CY", "PP"])),
            (
                if kind == "article" { "issn" } else { "isbn" },
                first(&fields, &["SN"]),
            ),
        ] {
            record.add(key, value);
        }
        Ok(record)
    }

    pub(in crate::citation_import) fn into_bibtex(self) -> Result<String, String> {
        let digest = if let Some(identity) = self.doi.as_ref().or(self.url.as_ref()) {
            Sha256::digest(identity.as_bytes())
        } else {
            let mut digest = Sha256::new();
            digest.update(self.kind);
            for (field, value) in &self.fields {
                digest.update([0]);
                digest.update(field);
                digest.update([0]);
                digest.update(value);
            }
            digest.finalize()
        };
        let key = format!(
            "paper{:02x}{:02x}{:02x}{:02x}{:02x}",
            digest[0], digest[1], digest[2], digest[3], digest[4]
        );
        let mut result = format!("@{}{{{key}", self.kind);
        for (field, value) in self.fields {
            result.push_str(&format!(",\n  {field} = {{{value}}}"));
        }
        if let Some(doi) = self.doi {
            result.push_str(&format!(",\n  doi = {{{}}}", text(&doi)));
        }
        if let Some(url) = self.url {
            result.push_str(&format!(
                ",\n  url = {{{}}}",
                url.replace('{', "%7B").replace('}', "%7D")
            ));
        }
        result.push_str("\n}");
        Ok(bibtex::parse_entry(&result)?.bibtex)
    }
}

fn first<'a>(fields: &'a Fields, keys: &[&str]) -> Option<&'a str> {
    all(fields, keys).first().map(String::as_str)
}

fn all<'a>(fields: &'a Fields, keys: &[&str]) -> &'a [String] {
    keys.iter()
        .find_map(|key| fields.get(*key))
        .map_or(&[], Vec::as_slice)
}

fn parse_doi(value: &str) -> Option<String> {
    match Identifier::parse(value).ok()? {
        Identifier::Doi(doi) => Some(doi),
        _ => None,
    }
}

fn ris_fields(source: &str) -> Result<Fields, String> {
    let mut fields = Fields::new();
    let mut active: Option<String> = None;
    let mut closed = false;
    let malformed =
        || "The citation export did not contain exactly one complete RIS record.".to_owned();
    for line in source
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.trim().is_empty())
    {
        if closed {
            return Err(malformed());
        }
        if let Some(key) = line.get(..2).filter(|key| {
            key.bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
        }) && let Some(value) = line.get(2..).and_then(|rest| rest.strip_prefix("  -"))
        {
            if fields.is_empty() && key != "TY" || fields.contains_key("TY") && key == "TY" {
                return Err(malformed());
            }
            if key == "ER" {
                closed = true;
            } else {
                fields
                    .entry(key.to_owned())
                    .or_default()
                    .push(value.trim().to_owned());
                active = Some(key.to_owned());
            }
        } else if line.starts_with(char::is_whitespace)
            && let Some(value) = active
                .as_ref()
                .and_then(|key| fields.get_mut(key))
                .and_then(|values| values.last_mut())
        {
            value.push(' ');
            value.push_str(line.trim());
        } else {
            return Err(malformed());
        }
    }
    if closed && fields.contains_key("TY") {
        Ok(fields)
    } else {
        Err(malformed())
    }
}

fn pages(first: Option<&str>, last: Option<&str>) -> Option<String> {
    match (first, last) {
        (Some(first), Some(last)) if first != last => Some(format!("{first}--{last}")),
        (Some(first), _) => Some(first.to_owned()),
        _ => None,
    }
}

fn text(value: &str) -> String {
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut escaped = String::with_capacity(normalized.len());
    for character in normalized
        .chars()
        .filter(|character| !character.is_control())
    {
        match character {
            '\\' => escaped.push_str(r"\textbackslash{}"),
            '^' => escaped.push_str(r"\textasciicircum{}"),
            '~' => escaped.push_str(r"\textasciitilde{}"),
            '{' | '}' | '$' | '&' | '#' | '_' | '%' => {
                escaped.push('\\');
                escaped.push(character);
            }
            _ => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acs_silverchair_only_uses_the_advertised_ris_form_for_the_current_article() {
        let source = r#"
            <a href="/Citation/Download?resourceId=5445325&amp;resourceType=3">Other citation</a>
            <a href="/Citation/Download?resourceId=5445324&amp;resourceType=3">Download citation</a>
            <a href="/Citation/Download?resourceId=5445324&amp;resourceType=3&amp;citationFormat=9">Other format</a>
        "#;
        let page = ArticlePage::parse(source, &[]);
        let url =
            Url::parse("https://pubs.acs.org/acscii/article/12/10/1672/5445324/Example-paper")
                .unwrap();
        let exports = page.exports(&url);
        assert_eq!(exports.len(), 1);
        assert_eq!(exports[0].format, Format::Ris);
        assert_eq!(
            exports[0].url.as_str(),
            "https://pubs.acs.org/Citation/Download?resourceId=5445324&resourceType=3&citationFormat=0"
        );
        assert!(
            page.exports(&Url::parse("https://example.org/article").unwrap())
                .is_empty()
        );
    }

    #[test]
    fn extracts_typed_downloads_and_highwire_fields_without_following_scripts_or_comments() {
        let source = r#"
            <!-- <meta name="citation_doi" content="10.1000/commented"> -->
            <script>const bad = '<meta name="citation_doi" content="10.1000/scripted">';</script>
            <META CONTENT="The &alpha; &amp; &#x3B2; result" NAME="Citation_Title">
            <meta name="citation_author" content="Sánchez, Ana">
            <meta name="citation_author" content='Ng, Bo'>
            <meta name="citation_publication_date" content="2025/10/04">
            <meta name="citation_journal_title" content="Journal of Tests">
            <meta name="citation_doi" content="https://doi.org/10.1000/Test">
            <link href="/download/result.bib?x=1&amp;y=2" rel="alternate" type="application/x-bibtex">
            <a href="/other-paper.bib">Another article in the references</a>
        "#;
        let headers = vec![
            r#"</article>; rel="canonical", </export?x=1>; rel="describedby"; type="application/x-research-info-systems""#.into(),
        ];
        let page = ArticlePage::parse(source, &headers);
        let url = Url::parse("https://paper.example/article").unwrap();
        let links = page.exports(&url);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].format, Format::Ris);
        assert_eq!(
            links[1].url.as_str(),
            "https://paper.example/download/result.bib?x=1&y=2"
        );
        let doi = page.doi().unwrap();
        assert_eq!(doi.as_deref(), Some("10.1000/test"));
        let generated = page
            .into_record(&url, doi.as_deref())
            .unwrap()
            .into_bibtex()
            .unwrap();
        let entry = bibtex::parse_entry(&generated).unwrap();
        assert_eq!(
            entry.fields["author"].as_deref(),
            Some("Sánchez, Ana and Ng, Bo")
        );
        assert_eq!(entry.fields["title"].as_deref(), Some(r"The α \& β result"));
        assert_eq!(entry.fields["journal"].as_deref(), Some("Journal of Tests"));
    }

    #[test]
    fn extracts_article_json_ld_and_refuses_ambiguous_dois() {
        let only_doi =
            ArticlePage::parse(r#"<meta content="10.1000/only" name="citation_doi">"#, &[]);
        assert_eq!(only_doi.doi().unwrap().as_deref(), Some("10.1000/only"));
        let source = r#"<script type="application/ld+json">{
          "@graph": [{"@type": "WebSite", "name": "Not the paper"},
            {"@type": ["Article", "ScholarlyArticle"], "headline": "On Catalan's constant",
             "author": [{"name": "Doe, Jane"}, {"name": "Roe, Richard"}],
             "datePublished": "2026-02-12",
             "identifier": {"propertyID": "DOI", "value": "10.1000/Second"},
             "isPartOf": {"@type": "PublicationIssue", "issueNumber": "10",
                 "isPartOf": {"@type": "PublicationVolume", "volumeNumber": "2",
                     "isPartOf": {"@type": "Periodical", "name": "Test Journal"}}}}
          ]}</script>"#;
        let conflict = format!(r#"<meta name="DC.Identifier" content="10.1000/first">{source}"#);
        assert!(ArticlePage::parse(&conflict, &[]).doi().is_err());
        let url = Url::parse("https://paper.example/json").unwrap();
        let page = ArticlePage::parse(source, &[]);
        let doi = page.doi().unwrap();
        assert_eq!(doi.as_deref(), Some("10.1000/second"));
        let record = page
            .into_record(&url, doi.as_deref())
            .unwrap()
            .into_bibtex()
            .unwrap();
        let entry = bibtex::parse_entry(&record).unwrap();
        assert_eq!(entry.fields["journal"].as_deref(), Some("Test Journal"));
        assert_eq!(entry.fields["number"].as_deref(), Some("10"));
        assert_eq!(entry.fields["volume"].as_deref(), Some("2"));
    }
}
