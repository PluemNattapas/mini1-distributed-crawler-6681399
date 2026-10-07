use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use reqwest::Client;
use url::Url;

use crate::fetch::{process, PageResult, WORKERS};
use crate::page::{extension_of, in_scope};
use crate::stats::WebStats;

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

pub async fn run_local(mut base: Url) -> Result<(), Box<dyn std::error::Error>> {
    base.set_fragment(None);

    let client = Client::new();

    let start = std::time::Instant::now();
    let stats = crawl(&client, &base).await;
    let elapsed = start.elapsed();

    println!("\n{stats}");
    println!("took {elapsed:.2?}");
    Ok(())
}