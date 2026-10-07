use clap::{Parser, Subcommand};
use url::Url;

#[derive(Parser)]
#[command(name = "crawl")]
pub struct Cli {
    #[arg(
        long,
        global = true,
        env = "REDIS_URL",
        default_value = "redis://127.0.0.1:6379/"
    )]
    pub redis: String,

    #[command(subcommand)]
    pub command: Cmd,
}

#[derive(Subcommand)]
pub enum Cmd {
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