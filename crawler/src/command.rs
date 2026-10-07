use url::Url;

use crate::store;

pub async fn run_submit(redis_addr: &str, urls: Vec<Url>) -> Result<(), Box<dyn std::error::Error>> {
    let mut con = store::connect(redis_addr).await?;
    for mut base in urls {
        base.set_fragment(None);
        let job = store::submit_job(&mut con, &base).await?;
        let note = if job.is_new { "" } else { "  (already submitted)" };
        println!("job {}  {}{}", job.id, base, note);
    }
    Ok(())
}

pub async fn run_status(redis_addr: &str, job: u64, follow: bool,) -> Result<(), Box<dyn std::error::Error>> {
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

pub async fn run_stats(redis_addr: &str, job: u64) -> Result<(), Box<dyn std::error::Error>> {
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