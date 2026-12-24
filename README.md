<h1 align="center">cloudflare challenge solver</h1>

<h3 align="center">Solves and fetches an endpoint that is behind CloudFlare's UAM/Bot-Fight/Turnstile/Captcha challenge page. Works perfectly with datacenter / bad-rep IPs, but residential IPs are faster as they don't require PoW.</h3>

<p align="center">
  <b>It does not use a browser. A new, slightly different, synthetic fingerprint is generated on runtime for each solve.</b>
</p>

<h1 align="center">
  <a href="https://discord.gg/PQQUNm7CJa">Discord</a>
</h1>

## Demo

![uam demo](images/uam.png)

## Speed demo


![uam demo](images/leaderboard.png)
![uam demo](images/speed.png)


## Build

```sh
cargo build --release
```

## CLI

```sh
./scripts/solve.sh https://graph.vshield.pro/
./target/release/cf-solve https://graph.vshield.pro/ --tunnel
./target/release/cf-solve https://graph.vshield.pro/ --clearance   
```

## Examples

```sh
# minimal just logs out the response HTTP status
./scripts/solve.sh https://stackoverflow.com --minimal
# -> HTTP/2 200
 

./scripts/solve.sh https://uam.satellitelayer7.st/nginx_status
# -> ok
# HTTP 200 after 2669 ms, escalated: bad IP rep, solving PoW
# fingerprint mac (MacIntel, Chrome 158, Apple M3, 8 cores, 16 GB, 1710x1107 @2x), TLS Chrome 149 (BoringSSL)
# state seed 0x84f6fefd8da6b78f, battery 23% discharging, downlink 1.4 Mbps, rtt 300 ms (3g), quota 10.00 GiB
# exit FI (HEL)
# cookies cf_clearance
# 2706 ms

```

| flag | meaning |
|---|---|
| `--wait <seconds>` | time limit, default 20 |
| `--proxy <url>` | `http://` or `socks5h://` |
| `--tunnel` | shorthand for `socks5h://127.0.0.1:1080` |
| `--machine <dir>` | another machine profile than the compiled-in `profiles/mac` |
| `--seed <number>` | pins the machine state and identity |
| `--country <code>` | sets the reported time zone |
| `--detect-country` | reads the exit country first, then sets the time zone from it |
| `--synthetic` | composes a fresh coherent identity from the seed |
| `--unsafe-gpu` | lets that identity use another Apple GPU class |
| `--clearance` | print the request headers to reuse, instead of the body |
| `--embedded` / `--turnstile` | page mode: load a normal page, pass a Cloudflare challenge if present, and run its Turnstile widget |
| `--sitekey <key>` | render a standalone Turnstile widget at the hostname in `<url>` without fetching the target page |
| `--action <value>` | optional Turnstile action for sitekey mode |
| `--cdata <value>` | optional Turnstile cData for sitekey mode |
| `--eval-file <path>` | evaluate a JavaScript file in the page context (embedded mode) |
| `--json` | print the result as one JSON object |
| `--rounds <n>` | challenges to solve in one call, default 3 |
| `--v8-flags <flags>` | passed to V8 |
| `--repeat <n>` `--concurrency <n>` | load mode, one seed per solve, prints aggregate stats |

`CF_LOG=1` prints the run's timeline.

Sitekey mode example (the hostname in the URL must be authorized for the sitekey):

```sh
./target/release/cf-solve https://example.com/login --sitekey 0x4AAAA... --wait 60 --json
```

In this mode the target URL is used only as the synthetic document URL; its page is not fetched. The solver explicitly loads the Turnstile API and renders one widget. The hostname must be allowed for the sitekey. `--action` (maximum 32 characters) and `--cdata` (maximum 255 characters) are optional and must match the values expected by the target site's verification logic.

Page mode loads the actual page and lets its own widget render:

```sh
./target/release/cf-solve https://example.com/login --turnstile --wait 60 --json
```

With `--json`, Turnstile mode includes `token`, `mode` (`sitekey` or `page`), `sitekey`, `action`, `cdata` and a compact `verdict` (`passed` or `escalated` on successful widget completion). The token is returned to the caller; the solver does not submit the target site's form for you.

## Site suite

`tests/sites.txt` lists targets as `url | status | body marker`, one per line, `#` for comments. The runner solves them one at a time and checks both:

```sh
./target/release/cf-sites                               # tests/sites.txt, direct
./target/release/cf-sites --only npmjs --wait 30
```

```
ok   https://stackoverflow.com/               200 in 2.7 s, 269483 bytes, not escalated: passed without PoW
ok   https://www.npmjs.com/                   200 in 3.2 s, 32708 bytes, not escalated: passed without PoW
ok   https://djobiden.space/                  403 in 3.1 s, 555 bytes, not escalated: passed without PoW
3 of 3 sites ok
```

A non-zero exit means a site missed its status or marker. `djobiden.space` expects the origin's own nginx 403: the challenge is solved, the origin refuses, and that counts as cleared. A Cloudflare block (`cf-mitigated: block`) does not.

## Library

```toml
[dependencies]
cloudflare-challenge-solver = { path = "../cloudflare-challenge-solver" }
```

Solve and read the response:

```rust
let options = research_cf::Options::new("https://graph.vshield.pro/").with_tunnel();
let outcome = research_cf::solve(&options)?;
println!("{} {}", outcome.status, outcome.body);
```

Let the library solve, then make the requests yourself:

```rust
let outcome = research_cf::solve(&research_cf::Options::new(url))?;
let clearance = &outcome.clearance;

let cookie = clearance.cookie("cf_clearance").expect("clearance cookie");
let cookie_line = clearance.cookie_header().unwrap();
let user_agent = &clearance.user_agent;

let mut request = ureq::get("https://graph.vshield.pro/");
for (name, value) in &clearance.headers {
    request = request.set(name, value);
}
let body = request.call()?.into_string()?;
```

`clearance.headers` is the exact header list, in Chrome's order, that the library would send for a document request to that host, cookie included. The cookie is bound to the exit address, so send it from the same address (`clearance.exit_address`), and keep the user agent identical.

Bring your own HTTP stack:

```rust
use research_cf::{HttpRequest, HttpResponse, Reply, Transport};

struct MyStack;

impl Transport for MyStack {
    fn dispatch(&self, request: HttpRequest, reply: Reply) {
        std::thread::spawn(move || match my_https_call(&request) {
            Ok((status, headers, body)) => reply.respond(HttpResponse::new(status, headers, body)),
            Err(error) => reply.fail(error.to_string()),
        });
    }
}

let options = research_cf::Options::new(url).with_transport(std::sync::Arc::new(MyStack));
let outcome = research_cf::solve(&options)?;
```

A working one is in `examples/curl_transport.rs`, which drives the whole challenge through `curl` subprocesses:

```sh
CF_CURL_PROXY=socks5h://127.0.0.1:1080 cargo run --release --example curl_transport -- https://graph.vshield.pro/
```

## Concurrency

State is per solve, not per process. Each solve runs on its own thread with its own V8 isolate, cookie jar, seed, identity and exit, so a process can run many at once.

```rust
let jobs: Vec<_> = (0..200).map(|index| Options::new(url).with_seed(index).with_synthetic_identity()).collect();
let results = research_cf::solve_many(jobs, 20);
```

`solve_many` keeps at most `concurrency` solves in flight and returns results in job order. `solve` itself is safe to call from any thread if you would rather drive it yourself. The network runtime is shared; everything else is per solve, including the machine directory and the time zone.

```sh
./target/release/cf-solve https://graph.vshield.pro/ --tunnel --repeat 200 --concurrency 20
```

Machine directories and time zones can differ between concurrent solves:

- Each machine directory (`--machine`) is loaded once and kept for the life of the process, and the tables derived from it (canvas, WebGL, fonts, layout, the realm shape) are parsed once per directory, so switching between directories costs nothing after the first solve on each.
- ICU keeps one default time zone per process, and V8 reads it for the Date cache, `Intl.DateTimeFormat` without a `timeZone` and `toLocale*String`. The build links with `-Wl,--wrap=_ZN6icu_788TimeZone13createDefaultEv` (see `build.rs`), which sends those reads to the zone of the solve running on the calling thread. A program that links this library itself, for example as part of a static library linked by a C toolchain, has to pass the same flag to its final link. Without it the zone falls back to process wide: the first zone wins and a solve asking for another fails instead of reporting an incoherent one. The symbol name carries the ICU major version, so a `v8` upgrade that moves ICU needs the name updated in `build.rs` and `src/session.rs` (the link then fails on the old `__real_` symbol until it is).

Synthetic identities are drawn from the locales of each solve's time zone.

Measured on 20 cores, through the tunnel and direct, 40 solves per run:

| | passed without PoW | escalated to checkbox |
|---|---|---|
| CPU per solve | 4.6 s | 7.8 s |
| wall per solve, uncontended | 3.1 s | 3.1 s |
| throughput ceiling | about 4 solves per second | about 2.5 solves per second |

Most of that CPU is Cloudflare's proof of work, which runs in six worker threads per solve, so throughput is bounded by cores, not by the library. Concurrency above the core count only adds latency: at 20 concurrent, p50 was 8.7 s and 16 of 20 cores were busy; at 40 concurrent, p50 was 14.2 s and throughput did not move.

Peak resident memory is about 140 MB per concurrent solve. `CF_HEAP_MB` (default 192) caps each isolate's heap; 96 still works, 64 crashes V8. `CF_NET_THREADS` sizes the shared network runtime, which defaults to the core count.

## Machine state

Battery and connection come from the seed and the wall clock, so runs minutes apart agree and runs hours apart differ like one laptop would, with no state on disk. The shapes are taken from measured Chrome-on-macOS telemetry: plugged in about 77 percent of the time and at exactly 100 percent in two thirds of samples, 8 to 12 hour discharges, a CC/CV recharge, and the two connection clusters that population shows (4g at 10 Mbps, 3g at 1.4 Mbps, RTT quantised to 50 ms). `storageQuota` and `jsHeapSizeLimit` are the constants Chrome reports there, so they never move.

`--synthetic` composes the reported display, window, cores, memory, colour depth, time zone and languages from corpus (`data/mac-corpus.json`), keeps them coherent, and keeps the GPU the profile was recorded on so canvas, WebGL, audio and font data still match the reported hardware. `--unsafe-gpu` also swaps the GPU class and the WebGL renderer strings, which leaves the rendered output disagreeing with the reported hardware. The corpus is mined offline by scripts outside this repository; nothing here reads telemetry at build or run time.
