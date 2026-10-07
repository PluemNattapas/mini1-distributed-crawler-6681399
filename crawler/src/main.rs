mod cli;
mod command;
mod fetch;
mod local;
mod node;
mod page;
mod stats;
mod store;

use clap::Parser;
use cli::{Cli, Cmd};
use crate::node::run_node;
use crate::command::{run_stats, run_status, run_submit};
use crate::local::run_local;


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