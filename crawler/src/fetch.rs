use reqwest::{header::CONTENT_TYPE, Client};
use url::Url;
use crate::page::{is_html, parse_html, ParsedPage};

pub const WORKERS: usize = 10;

pub fn http_client() -> reqwest::Result<Client> {
    Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
}

struct Fetched {
    final_url: Url,
    html_body: Option<String>,
}

async fn fetch(client: &Client, url: &Url) -> Option<Fetched> {
    let response = match client.get(url.clone()).send().await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error  {url}: {e}");
            return None;
        }
    };

    if !response.status().is_success() {
        eprintln!("broken   {url}: {}", response.status());
        return None;
    }

    let mut final_url = response.url().clone();
    final_url.set_fragment(None);

    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let html = is_html(content_type);

    let html_body = if html {
        Some(response.text().await.ok()?)
    } else {
        None
    };

    Some(Fetched {
        final_url,
        html_body,
    })
}


pub struct PageResult {
    pub final_url: Url,
    pub parsed: Option<ParsedPage>,
}

pub async fn process(client: &Client, url: &Url) -> Option<PageResult> {
    let fetched = fetch(client, url).await?;
    let parsed = fetched
        .html_body
        .map(|body| parse_html(&fetched.final_url, &body));
    Some(PageResult { 
        final_url: fetched.final_url,
        parsed, 
    })
}