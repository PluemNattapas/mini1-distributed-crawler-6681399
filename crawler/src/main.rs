mod page;
mod stats;

use page::{extension_of, in_scope, is_html, parse_html};
use reqwest::{Client, header::CONTENT_TYPE};
use stats::WebStats;
use std::collections::{HashSet, VecDeque};
use url::Url;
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

async fn crawl(client: &Client, base: &Url) -> WebStats {
    let mut stats = WebStats::default();
    let mut visited: HashSet<Url> = HashSet::new();
    let mut frontier: VecDeque<Url> = VecDeque::new();

    visited.insert(base.clone());
    frontier.push_back(base.clone());

    while let Some(url) = frontier.pop_front() {
        let Some(fetched) = fetch(client, &url).await else {
            continue;
        };

        if fetched.final_url != url
            && (!in_scope(base, &fetched.final_url) || !visited.insert(fetched.final_url.clone()))
        {
            continue;
        }

        let url = fetched.final_url;
        stats.record_file(extension_of(&url));

        if let Some(body) = fetched.html_body {
            let parsed = parse_html(&url, &body);
            stats.add_words(parsed.word_count);

            for link in parsed.links {
                if in_scope(base, &link) && visited.insert(link.clone()) {
                    frontier.push_back(link);
                }
            }
        }
    }

    stats
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arg = std::env::args().nth(1).ok_or("usage: crawler <base-url>")?;
    let mut base = Url::parse(&arg)?;
    base.set_fragment(None);

    let client = Client::new();
    let stats = crawl(&client, &base).await;
    println!("{stats:?}");

    Ok(())
}
