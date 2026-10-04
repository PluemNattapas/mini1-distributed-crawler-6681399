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