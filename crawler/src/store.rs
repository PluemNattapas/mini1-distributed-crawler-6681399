use redis::{aio::MultiplexedConnection, AsyncCommands, RedisResult};
use url::Url;
use crate::page::{extension_of, in_scope};
use crate::fetch::PageResult;
use std::sync::LazyLock;
use std::collections::HashMap;
use crate::stats::WebStats;

static TAKE_SCRIPT: LazyLock<redis::Script> = LazyLock::new(|| {
    redis::Script::new(
        r#"
        local url = redis.call('LPOP', KEYS[1])
        if url then
            redis.call('INCR', KEYS[2])
        end
        return url
        "#,
    )
});

static FINISH_SCRIPT: LazyLock<redis::Script> = LazyLock::new(|| {
    redis::Script::new(
        r#"
        redis.call('INCR', KEYS[1])
        local in_flight = redis.call('DECR', KEYS[2])
        if in_flight == 0 and redis.call('LLEN', KEYS[3]) == 0 then
            redis.call('HSET', KEYS[4], 'status', 'done')
            redis.call('SREM', KEYS[5], ARGV[1])
            return 1
        end
        return 0
        "#,
    )
});

pub async fn connect(addr: &str) -> RedisResult<MultiplexedConnection> {
    let client = redis::Client::open(addr)?;
    client.get_multiplexed_async_connection().await
}

pub fn job_key(id: u64, part: &str) -> String {
    format!("job:{id}:{part}")
}

pub struct Submitted {
    pub id: u64,
    pub is_new: bool,
}

pub async fn submit_job(con: &mut MultiplexedConnection, base: &Url) -> RedisResult<Submitted> {
    let url = base.as_str();

    let id: u64 = con.incr("jobs:next_id", 1).await?;

    let created: bool = con.hset_nx("jobs:by_url", url, id).await?;
    if !created {
        let existing: u64 = con.hget("jobs:by_url", url).await?;
        return Ok(Submitted { id: existing, is_new: false });
    }

    let _: () = redis::pipe()
        .atomic()
        .hset_multiple(job_key(id, "meta"), &[("url", url), ("status", "running")])
        .ignore()
        .rpush(job_key(id, "frontier"), url)
        .ignore()
        .sadd(job_key(id, "visited"), url)
        .ignore()
        .sadd("jobs:active", id)
        .ignore()
        .query_async(con)
        .await?;

    Ok(Submitted { id, is_new: true })
}



pub struct Task {
    pub job: u64,
    pub base: Url,
    pub url: Url,
}

pub async fn take(con: &mut MultiplexedConnection) -> RedisResult<Option<Task>> {
    let jobs: Vec<u64> = con.smembers("jobs:active").await?;

    for job in jobs {
        let popped: Option<String> = TAKE_SCRIPT
            .key(job_key(job, "frontier"))
            .key(job_key(job, "in_flight"))
            .invoke_async(con)
            .await?;
        let Some(url) = popped else {
            continue;
        };

        let base: String = con.hget(job_key(job, "meta"), "url").await?;
        let url = Url::parse(&url).expect("stored URL is valid");
        let base = Url::parse(&base).expect("stored base URL is valid");
        return Ok(Some(Task { job, base, url }));
    }

    Ok(None)
}

pub async fn finish(con: &mut MultiplexedConnection, job: u64) -> RedisResult<bool> {
    let done: bool = FINISH_SCRIPT
        .key(job_key(job, "crawled"))
        .key(job_key(job, "in_flight"))
        .key(job_key(job, "frontier"))
        .key(job_key(job, "meta"))
        .key("jobs:active")
        .arg(job)
        .invoke_async(con)
        .await?;
    Ok(done)
}


pub async fn record(
    con: &mut MultiplexedConnection,
    task: &Task,
    result: PageResult,
) -> RedisResult<()> {
    let job = task.job;
    let url = result.final_url;

    if url != task.url {
        if !in_scope(&task.base, &url) {
            return Ok(());
        }
        let added: bool = con.sadd(job_key(job, "visited"), url.as_str()).await?;
        if !added {
            return Ok(());
        }
    }

    let _: () = redis::pipe()
        .atomic()
        .hincr(job_key(job, "stats"), "num_files", 1)
        .ignore()
        .hincr(job_key(job, "exts"), extension_of(&url), 1)
        .ignore()
        .query_async(con)
        .await?;

    if let Some(parsed) = result.parsed {
        let _: i64 = con
            .hincr(job_key(job, "stats"), "total_word_count", parsed.word_count)
            .await?;

        for link in parsed.links {
            if !in_scope(&task.base, &link) {
                continue;
            }

            let added: bool = con.sadd(job_key(job, "visited"), link.as_str()).await?;
            if added {
                let _: i64 = con.rpush(job_key(job, "frontier"), link.as_str()).await?;
            }
        }
    }

    Ok(())
}


pub struct JobStatus {
    pub id: u64,
    pub url: String,
    pub status: String,
    pub visited: u64,
    pub crawled: u64,
    pub frontier: u64,
    pub in_flight: u64,
}


pub async fn job_status(con: &mut MultiplexedConnection, job: u64) -> RedisResult<Option<JobStatus>> {
    let (url, status, visited, crawled, frontier, in_flight): (
        Option<String>,
        Option<String>,
        u64,
        Option<u64>,
        u64,
        Option<u64>,
    ) = redis::pipe()
        .atomic()
        .hget(job_key(job, "meta"), "url")
        .hget(job_key(job, "meta"), "status")
        .scard(job_key(job, "visited"))
        .get(job_key(job, "crawled"))
        .llen(job_key(job, "frontier"))
        .get(job_key(job, "in_flight"))
        .query_async(con)
        .await?;

    let (Some(url), Some(status)) = (url, status) else {
        return Ok(None);
    };

    Ok(Some(JobStatus {
        id: job,
        url,
        status,
        visited,
        crawled: crawled.unwrap_or(0),
        frontier,
        in_flight: in_flight.unwrap_or(0),
    }))
}

impl std::fmt::Display for JobStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        writeln!(f, "job {}  {}", self.id, self.url)?;
        writeln!(f, "  status: {}", self.status)?;
        writeln!(f, "  crawled: {}", self.crawled)?;
        writeln!(f, "  frontier: {}", self.frontier)?;
        writeln!(f, "  in flight: {}", self.in_flight)?;
        write!(f, "  visited: {}", self.visited)
    }
}

pub enum StatsResult {
    NotFound,
    NotDone,
    Done(WebStats),
}

pub async fn job_stats(con: &mut MultiplexedConnection, job: u64) -> RedisResult<StatsResult> {
    let (status, totals, exts): (Option<String>, HashMap<String, u64>, HashMap<String, usize>) =
        redis::pipe()
            .atomic()
            .hget(job_key(job, "meta"), "status")
            .hgetall(job_key(job, "stats"))
            .hgetall(job_key(job, "exts"))
            .query_async(con)
            .await?;

    match status.as_deref() {
        None => Ok(StatsResult::NotFound),
        Some("done") => Ok(StatsResult::Done(WebStats {
            num_files: totals.get("num_files").copied().unwrap_or(0) as usize,
            num_exts: exts.len(),
            total_word_count: totals.get("total_word_count").copied().unwrap_or(0),
            ext_counts: exts,
        })),
        Some(_) => Ok(StatsResult::NotDone),
    }
}