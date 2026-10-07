use redis::aio::MultiplexedConnection;
use reqwest::Client;

use crate::fetch::{http_client, process, WORKERS};
use crate::store;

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

pub async fn run_node(redis_addr: &str) -> Result<(), Box<dyn std::error::Error>> {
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