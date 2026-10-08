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


## Design Choices
 
### Overview
 
```
CLI (submit / status / stats)  ──▶  Redis (in Docker)  ◀──▶  Node × N (10 workers each)
```
 
The CLI and the nodes never talk to each other: all shared state lives in Redis. This is why
the CLI works with any number of nodes, and why adding a node is just starting another process,
on any machine.
 
### How the nodes coordinate
 
- **One shared work queue per job.** Each job has a *frontier* (a Redis list). Any free worker
  on any node takes the next URL from it, instead of waiting for lock-step BFS rounds.
- **A fixed pool of 10 workers per node.** Each worker repeats the same loop:
  **take** a URL → **fetch and parse** it → **record** the results → **finish** the page.
  With exactly 10 workers, a node never has more than 10 requests in flight.
- **Each page is crawled once.** Before a link is queued, it is added to the job's *visited* set
  with `SADD`, which atomically reports whether the URL was new. If several workers find the same
  link at the same time, only one of them queues it.
- **Several jobs at once.** Every key of a job is prefixed with `job:{id}:`, so jobs never share
  a frontier, a visited set or counters. Nodes find work through a set of active jobs.
- **Submitting is idempotent.** `HSETNX` maps each base URL to one job ID, so submitting the same
  URL again returns the existing job.
- **Statistics are accumulated in Redis** with atomic `HINCRBY` operations. Since every URL is
  processed exactly once and every count is added atomically, the result does not depend on the
  number of nodes.
### How progress is tracked
 
Every discovered URL is in exactly one of three states: waiting in the **frontier**, **in flight**
(being processed), or **crawled**. Redis keeps a counter or collection for each, and `crawl status`
reads them all in one atomic snapshot, so that `discovered = frontier + in flight + crawled`.
`crawl status -f` simply polls this snapshot every second until the job is done.
 
### How the cluster knows a job is done
 
A job is done when its frontier is empty **and** nothing is in flight. An empty frontier alone is
not enough, because a worker in the middle of a page may be about to add new links.
 
This check is only reliable if a URL is never "in between" states, so:
 
- **Taking** a URL (pop from the frontier + count it as in flight) is one atomic Lua script.
- New links are **recorded before** the page is finished, while it still counts as in flight.
- **Finishing** a page (count it as crawled + leave in-flight + check whether the job is done)
  is also one atomic Lua script.
When the finish step sees nothing in flight and nothing waiting, no worker can produce new links
and no worker can take any, so the job is truly finished. That worker marks it done; its data is
kept so `crawl stats` works afterwards.
 
### Main corner-case decisions
 
- **URLs:** fragments are dropped; query strings are kept; a URL is in scope if it starts with
  the base URL. Links come from `a[href]`, `link[href]`, `img[src]` and `script[src]`, resolved
  against `<base href>` if present.
- **Fetching:** one `GET` per URL, but the body is only downloaded for HTML pages. A file exists
  if the final status is 2xx. Redirects are counted under their final URL (and not counted again
  if that URL was already seen). Requests time out after 30 seconds, so a hanging server cannot
  keep a job running forever.
- **HTML and words:** a page is HTML if its `Content-Type` says `text/html`, whatever its URL.
  Words are counted from visible text only (not tags, attributes, comments, scripts or styles),
  lowercased, and must start with `a-z`.
- **Extensions:** taken from the last part of the URL path and lowercased; no extension counts as
  `html`.