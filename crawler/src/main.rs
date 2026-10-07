mod page;
mod stats;
mod store;

use page::{extension_of, in_scope, is_html, parse_html, ParsedPage};
use reqwest::{Client, header::CONTENT_TYPE};
use stats::WebStats;
use std::collections::{HashSet, VecDeque};
use url::Url;
use std::sync::{Arc, Mutex};
use redis::aio::MultiplexedConnection;
use clap::{Parser, Subcommand};


#[derive(Parser)]
#[command(name = "crawl")]
struct Cli {
    #[arg(
        long,
        global = true,
        env = "REDIS_URL",
        default_value = "redis://127.0.0.1:6379/"
    )]
    redis: String,

    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    Node,
    Submit {
        #[arg(required = true)]
        urls: Vec<Url>,
    },
    Local { url: Url },

    Status {
        job: u64,

        #[arg(short, long)]
        follow: bool,
    },
    Stats {
        job: u64
    },

}

const WORKERS: usize = 10;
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


enum Next {
    Work(Url),
    Wait,
    Done,
}

struct CrawlState {
    frontier: VecDeque<Url>,
    visited: HashSet<Url>,
    stats: WebStats,
    in_flight: usize,
}

impl CrawlState {
    fn new(base: &Url) -> Self {
        let mut state = CrawlState {
            frontier: VecDeque::new(),
            visited: HashSet::new(),
            stats: WebStats::default(),
            in_flight: 0,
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

    fn take(&mut self) -> Next {
        if let Some(url) = self.frontier.pop_front() {
            self.in_flight += 1;
            Next::Work(url)
        } else if self.in_flight == 0 {
            Next::Done
        } else {
            Next::Wait
        }
    }

    fn finish(&mut self) {
        self.in_flight -= 1;
    }
}


async fn worker(id: usize, client: Client, base: Url, state: Arc<Mutex<CrawlState>>) {
    loop {
        let next = state.lock().unwrap().take();
        let url = match next {
            Next::Work(url) => url,
            Next::Wait => {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                continue;
            }
            Next::Done => break,
        };
        println!("worker {id} takes {url}");

        let result = process(&client, &url).await;

        {
            let mut state = state.lock().unwrap();
            if let Some(result) = result {
                state.record(&base, &url, result);
            }
            state.finish();
        }
    }
    println!("worker {id} done");
}


async fn crawl(client: &Client, base: &Url) -> WebStats {
    let state = Arc::new(Mutex::new(CrawlState::new(base)));

    let mut handles = Vec::new();
    for id in 0..WORKERS {
        handles.push(tokio::spawn(worker(
            id,
            client.clone(),
            base.clone(),
            Arc::clone(&state),
        )));
    }
    for handle in handles {
        handle.await.unwrap();
    }

    let stats = std::mem::take(&mut state.lock().unwrap().stats);
    stats
}


fn http_client() -> reqwest::Result<Client> {
    Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
}


async fn node_worker(id: usize, client: Client, mut con: MultiplexedConnection) {
    loop {
        let task = match store::take(&mut con).await {
            Ok(Some(task)) => task,
            Ok(None) => {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                continue;
            }
            Err(e) => {
                eprintln!("worker {id}: redis error: {e}");
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                continue;
            }
        };
        println!("worker {id} takes job {} {}", task.job, task.url);


        let result = process(&client, &task.url).await;


        if let Some(result) = result {
            if let Err(e) = store::record(&mut con, &task, result).await {
                eprintln!("worker {id}: redis error: {e}");
            }
        }

        match store::finish(&mut con, task.job).await {
            Ok(true) => println!("job {} done", task.job),
            Ok(false) => {}
            Err(e) => eprintln!("worker {id}: redis error: {e}"),
        }
    }
}

async fn run_node(redis_addr: &str) -> Result<(), Box<dyn std::error::Error>> {
    let con = store::connect(redis_addr).await?;
    let client = http_client()?;
    println!("node started: {WORKERS} workers, redis {redis_addr}");

    let mut handles = Vec::new();
    for id in 0..WORKERS {
        handles.push(tokio::spawn(node_worker(id, client.clone(), con.clone())));
    }
    for handle in handles {
        handle.await?;
    }
    Ok(())
}

async fn run_local(mut base: Url) -> Result<(), Box<dyn std::error::Error>> {
    base.set_fragment(None);

    let client = Client::new();

    let start = std::time::Instant::now();
    let stats = crawl(&client, &base).await;
    let elapsed = start.elapsed();

    println!("\n{stats}");
    println!("took {elapsed:.2?}");
    Ok(())
}

async fn run_submit(redis_addr: &str, urls: Vec<Url>) -> Result<(), Box<dyn std::error::Error>> {
    let mut con = store::connect(redis_addr).await?;
    for mut base in urls {
        base.set_fragment(None);
        let job = store::submit_job(&mut con, &base).await?;
        let note = if job.is_new { "" } else { "  (already submitted)" };
        println!("job {}  {}{}", job.id, base, note);
    }
    Ok(())
}

async fn run_status(redis_addr: &str, job: u64, follow: bool,) -> Result<(), Box<dyn std::error::Error>> {
    let mut con = store::connect(redis_addr).await?;

    loop {
        let Some(status) = store::job_status(&mut con, job).await? else {
            return Err(format!("no job with id {job}").into());
        };
        println!("{status}");

        if !follow || status.status == "done" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }

    Ok(())
}

async fn run_stats(redis_addr: &str, job: u64) -> Result<(), Box<dyn std::error::Error>> {
    let mut con = store::connect(redis_addr).await?;
    match store::job_stats(&mut con, job).await? {
        store::StatsResult::Done(stats) => println!("{stats}"),
        store::StatsResult::NotDone => {
            return Err(format!(
                "job {job} is still running; watch it with `crawl status -f {job}`"
            )
            .into())
        }
        store::StatsResult::NotFound => return Err(format!("no job with id {job}").into()),
    }
    Ok(())
}

async fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    match cli.command {
        Cmd::Node => run_node(&cli.redis).await?,
        Cmd::Submit { urls } => run_submit(&cli.redis, urls).await?,
        Cmd::Local { url } => run_local(url).await?,
        Cmd::Status { job, follow } => run_status(&cli.redis, job, follow).await?,
        Cmd::Stats { job } => run_stats(&cli.redis, job).await?,
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli).await {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}