mod page;
mod stats;

use page::{extension_of, in_scope, is_html, parse_html, ParsedPage};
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


struct PageResult {
    final_url: Url,
    parsed: Option<ParsedPage>,
}

async fn process(client: &Client, url: &Url) -> Option<PageResult> {
    let fetched = fetch(client, url).await?;
    let parsed = fetched
        .html_body
        .map(|body| parse_html(&fetched.final_url, &body));
    Some(PageResult { 
        final_url: fetched.final_url,
        parsed, 
    })
}


struct CrawlState {
    frontier: VecDeque<Url>,
    visited: HashSet<Url>,
    stats: WebStats,
}

impl CrawlState {
    fn new(base: &Url) -> Self {
        let mut state = CrawlState {
            frontier: VecDeque::new(),
            visited: HashSet::new(),
            stats: WebStats::default(),
        };
        state.visited.insert(base.clone());
        state.frontier.push_back(base.clone());
        state
    }


    fn record(&mut self, base: &Url, requested: &Url, result: PageResult) {
        let url = result.final_url;

        if url != *requested && (!in_scope(base, &url) || !self.visited.insert(url.clone())) {
            return;
        }

        self.stats.record_file(extension_of(&url));
        println!("file    {url}");

        if let Some(parsed) = result.parsed {
            self.stats.add_words(parsed.word_count);
            for link in parsed.links {
                if in_scope(base, &link) && self.visited.insert(link.clone()) {
                    self.frontier.push_back(link);
                }
            }
        }
    }
}


async fn crawl(client: &Client, base: &Url) -> WebStats {
    let mut state = CrawlState::new(base);

    loop {
        let Some(url) = state.frontier.pop_front() else {
            break;
        };

        let result = process(client, &url).await;

        if let Some(result) = result {
            state.record(base, &url, result);
        }
    }

    state.stats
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
