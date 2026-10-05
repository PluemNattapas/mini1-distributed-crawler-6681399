mod stats;
mod page;

use reqwest::{header::CONTENT_TYPE, Client};
use url::Url;

use page::is_html;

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

    Some(Fetched{ final_url, html_body })
}


#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new();
    for arg in std::env::args().skip(1) {

        let url = Url::parse(&arg)?;
        match fetch(&client, &url).await {

            Some(f) => println!("ok      {}  html={}  body_bytes={}", 
                f.final_url, 
                f.html_body.is_some(),
                f.html_body.as_ref().map_or(0, |b| b.len())
            ),
            None => println!("none    {url}"),
        }
    }
    Ok(())
}