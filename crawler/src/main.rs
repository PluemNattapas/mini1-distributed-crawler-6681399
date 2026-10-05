mod stats;
mod page;

use reqwest::Client;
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

    Some(Fetched { 
        final_url, 
        html_body: None, 
    })
}


#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new();
    for arg in std::env::args().skip(1) {
        let url = Url::parse(&arg)?;
        match fetch(&client, &url).await {
            Some(f) => println!("ok      {}  html={}", f.final_url, f.html_body.is_some()),
            None => println!("none    {url}"),
        }
    }
    Ok(())
}