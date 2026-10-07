# mini1-distributed-crawler-6681399
Mini Project 1 for course ICCS472 Topics In Software Technology II

# Step-by-Step instructions to run the project:
### 1. Start Redis

From the repository root:

```sh
docker compose up -d
```

and to stop it and delete all crawl data:

```sh
docker compose down
```

### 2. Build and install CLI

```sh
cargo install --path crawler
```

### 3. Launch N nodes

Start one node per terminal, Run this N times for N nodes:

```sh
crawl node
```

Each node runs 10 worker tasks and keeps running until stopped with "Ctrl + C".
Nodes pick up new jobs automatically, so they can be started before or after submitting.

By default, nodes and the CLI connect to Redis at `redis://127.0.0.1:6379/`.

To use different address, pass `--redis` or set `REDIS_URL`:


```sh
crawl --redis redis://192.168.1.23:6379/ node
# or
REDIS_URL=redis://192.168.1.23:6379/ crawl node
```

### 4. Submit jobs

```sh
crawl submit https://quotes.toscrape.com/ http://localhost:8000/docs/
```

Each URL becomes its own job, with that URL as both starting point and base URL path.
The command prints a job ID for each URL:

```
job 1  https://quotes.toscrape.com/
job 2  https://crawler-test.com/
```

Submitting a URL that was already submitted prints the existing job instead of creating a new one:

```
job 2  https://crawler-test.com/ (already submitted)
```

### 5. Watch Progress

To check for job status at that time:

```sh
crawl status 2
```

To keep tracking jobs every second until finishes:

```sh
crawl status -f 2
```

```
job 2  https://crawler-test.com/
  status:     done
  crawled:    12
  frontier:   0
  in flight:  0
  discovered: 12
```

### 6. Get the results

```sh
crawl stats 2
```

```
files: 10   extensions: 4   words: 63
   html 7   jpg 1   png 1   zip 1
```

If the job is still running, `stats` will not print partial numbers:

```
error: job 2 is still running; watch it with `crawl status -f 2`
```

Stats stay available until Redis is cleared or shut down.


## Running nodes on several machines

Redis runs on one machine. Other machines only need Rust and this repository.

1. On the Redis host, find its address on the local network (`ipconfig getifaddr en0`).
2. On each other machine, install the CLI (step 3) and start nodes pointed at that address:

```sh
   crawl --redis redis://<redis-host-ip>:6379/ node
```

3. Submit and monitor jobs from any machine, the same way as above.