use redis::{aio::MultiplexedConnection, AsyncCommands, RedisResult};
use url::Url;
use crate::page::{extension_of, in_scope};
use crate::PageResult;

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
        let popped: Option<String> = con.lpop(job_key(job, "frontier"), None).await?;
        let Some(url) = popped else {
            continue;
        };

        let _: i64 = con.incr(job_key(job, "in_flight"), 1).await?;

        let base: String = con.hget(job_key(job, "meta"), "url").await?;

        let url = Url::parse(&url).expect("stored URL is valid");
        let base = Url::parse(&base).expect("stored base URL is valid");
        return Ok(Some(Task { job, base, url }));
    }

    Ok(None)
}

pub async fn finish(con: &mut MultiplexedConnection, job: u64) -> RedisResult<bool> {
    let _: i64 = con.incr(job_key(job, "crawled"), 1).await?;
    let in_flight: i64 = con.decr(job_key(job, "in_flight"), 1).await?;
    if in_flight > 0 {
        return Ok(false);
    }

    let waiting: i64 = con.llen(job_key(job, "frontier")).await?;
    if waiting > 0 {
        return Ok(false);
    }

    let _: () = redis::pipe()
        .atomic()
        .hset(job_key(job, "meta"), "status", "done")
        .ignore()
        .srem("jobs:active", job)
        .ignore()
        .query_async(con)
        .await?;
    Ok(true)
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