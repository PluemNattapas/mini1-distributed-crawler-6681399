use scraper::{Html, Selector};
use url::Url;

pub fn normalize_link(page: &Url, href: &str) -> Option<Url> {
    let mut url = page.join(href.trim()).ok()?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    url.set_fragment(None);
    Some(url)
}

pub fn in_scope(base: &Url, url: &Url) -> bool {
    url.as_str().starts_with(base.as_str())
}

pub fn extension_of(url: &Url) -> String {
    let last = url
        .path_segments()
        .and_then(|segments| segments.last())
        .unwrap_or("");
    match last.rsplit_once('.') {
        Some((_, ext)) if !ext.is_empty() => ext.to_lowercase(),
        _ => "html".to_string(),
    }
}

pub fn is_html(content_type: &str) -> bool {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("text/html")
}

pub fn count_words(text: &str) -> u64 {
    let mut count = 0;
    let mut in_word = false;

    for c in text.to_lowercase().chars() {
        let continues_word = c.is_ascii_lowercase() || c.is_ascii_digit() || c == '\'' || c == '’';

        if in_word {
            if !continues_word {
                in_word = false;
            }
        } else if c.is_ascii_lowercase() {
            in_word = true;
            count += 1;
        }
    }

    count
}

pub struct ParsedPage {
    pub links: Vec<Url>,
    pub word_count: u64,
}

pub fn parse_html(page: &Url, body: &str) -> ParsedPage {
    let document = Html::parse_document(body);

    let selector = Selector::parse("a[href], link[href], img[src], script[src]").unwrap();
    let links = document
        .select(&selector)
        .filter_map(|elem| {
            elem.value()
                .attr("href")
                .or_else(|| elem.value().attr("src"))
        })
        .filter_map(|href| normalize_link(page, href))
        .collect();

    let mut word_count = 0;
    for node in document.root_element().descendants() {
        if let Some(text) = node.value().as_text() {
            let inside_code = node.ancestors().any(|ancestor| {
                ancestor
                    .value()
                    .as_element()
                    .is_some_and(|elem| elem.name() == "script" || elem.name() == "style")
            });
            if !inside_code {
                word_count += count_words(text);
            }
        }
    }

    ParsedPage { links, word_count }
}
