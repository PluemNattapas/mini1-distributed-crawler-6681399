#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "http://localhost:8000/".to_string());

    let client = reqwest::Client::new();
    let response = client.get(&url).send().await?;

    let status = response.status();
    let final_url = response.url().clone();

    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|val| val.to_str().ok())
        .unwrap_or("Unknown")
        .to_string();

    println!("{url}");
    println!("{final_url}");
    println!("{status}");
    println!("{content_type}");
    println!("{}", is_html(&content_type));

    Ok(())
}

fn is_html(content_type: &str) -> bool {
    let mime = content_type
        .split(':')
        .next()
        .unwrap_or("")
        .trim();
    mime.eq_ignore_ascii_case("text/html")
}

// pub struct WebStats {
//     // the total number of (unique) files found
//     pub num_files: usize,
//     // the total number of (unique) file extensions (.jpg is different from .jpeg)
//     pub num_exts: usize,
//     // the total number of files for each extension
//     pub ext_counts: HashMap<String, usize>,
//     // the total number of words in all HTML files combined, excluding
//     // all HTML tags, attributes, and HTML comments
//     pub total_word_count: u64,
// }