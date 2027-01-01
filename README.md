# takoz

[![crates.io](https://img.shields.io/crates/v/takoz.svg)](https://crates.io/crates/takoz)
[![Documentation](https://docs.rs/takoz/badge.svg)](https://docs.rs/takoz)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

Finds out why Rust code is slow: whether each scope burns CPU or waits. A timer says a function took two seconds; takoz says whether to optimise the code or look for what it waits on.

[See it on its page](https://yenilikci.github.io/takoz/): pull the wedge, and the wheel rolls.

## Install

```sh
cargo add takoz
```

## Usage

```rust
#[takoz::measure("fetch_user")] // a whole function, async or not
async fn fetch_user() {
    let bytes = takoz::future("download", download()).await; // one future
    let _scope = takoz::scope("parse"); // from here until the guard is dropped
    parse(&bytes);
}

println!("{}", takoz::report());
```

The report puts the slowest scope first. This is `cargo run --release --example demo`:

```text
scope            calls      total        p95        max       self   cpu  wait  verdict
fetch_user           5    152.3ms     30.6ms     30.6ms    152.3ms    0%  100%  waiting: sleep
save: lock           4     61.9ms     30.8ms     30.8ms     61.9ms    0%  100%  waiting: other thread
save                 4    103.6ms     41.4ms     41.4ms     41.7ms    0%  100%  waiting: sleep
sum_squares          1     19.7ms     19.7ms     19.7ms     19.7ms   96%    4%  CPU-bound
```

- **total** is the elapsed time, **p95** what 95% of the calls stayed within and **max** the longest call. A max far above p95 means that slow calls are rare. With fewer than 20 calls the two are the same. **self** leaves out what was measured inside the scope, and the columns after it are about self.
- **CPU-bound** (80% CPU or more): make the code do less work. A profiler such as [samply](https://github.com/mstange/samply) shows where.
- **waiting** (20% CPU or less): look at what it waits for. A flame graph of CPU samples leaves this time out.
- **mixed**: in between. Split it into smaller scopes.
- **nested**: nearly all of the time is in scopes inside this one. Look at those.

On Windows and Linux takoz also finds out what a scope waited for the longest, without changes to your code:

| Reason | What it covers |
|---|---|
| sleep | timers |
| I/O | files, sockets, pipes |
| other thread | locks, channels, condition variables, joins |
| async | a future that was not ready, on every platform |
| other | anything else, such as the end of another program |

### Code that blocks an async runtime

`std::thread::sleep`, blocking I/O or a contended `std::sync::Mutex` inside an async function stops every other task on that thread. The report points at the code that does it:

```text
blocks         1    100.6ms    100.6ms    100.6ms    100.6ms    0%  100%  waiting: sleep, blocks the runtime for 100.6ms
```

It counts waits of 10 ms or more in one poll of a measured future, also in plain functions that the future calls. Code in `tokio::task::spawn_blocking` is fine and is not reported.

### JSON and turning it off

`takoz::report().to_json()` gives the same numbers to scripts. `takoz::reset()` forgets what was measured so far, such as the start of the program.

To leave the calls in your code but measure nothing, depend on takoz with `default-features = false` and turn on its `enabled` feature when you profile.

## Limits

- On macOS it says that a scope waits, not what for. Put a scope around each suspect to find out.
- The reason comes from a look every 5 ms, so it can be missing for a scope that waited only a few milliseconds in all. On Windows it relies on calls that Microsoft does not document in full, and on Linux (x86-64 and Arm64) on `/proc`, which some sandboxes hide. If that fails, the reason is missing and the rest still works.
- Waiting also covers a thread that is ready to run on a machine that is too busy.
- On macOS, code can be reported as blocking the runtime when the machine was only too busy to run the thread.
- Do not hold a `scope` across an `.await`; use `#[measure]` or `future` there.
- A scope, and each poll of a measured future, costs about 0.5 µs, and on a busy machine it was up to 4 µs. The reported times leave out most of this cost, but the program does get slower: a million scopes take half a second.
- It is tested on Windows and on Linux (x86-64). It compiles for macOS and for Linux on Arm64, but nobody has run it there yet. On targets that are neither Windows nor Unix, such as WebAssembly, it compiles only with `default-features = false`.

## Alternatives

[hotpath](https://github.com/pawurb/hotpath-rs) does much more: memory, locks, channels, SQL, HTTP, a live dashboard and CI comparisons. It also separates CPU work from waiting, by sampling with samply. Choose it when you want a full profiling toolkit. [samply](https://github.com/mstange/samply) needs no changes to your code and, on Windows and macOS, also records the stacks of waiting threads. Choose it to find slow code you do not suspect yet. Takoz is for a quick answer: it reads the CPU clock of the thread around each scope, needs no other program, and puts the verdict in one table. On Windows and Linux it names the reason for a wait without wrapping your locks and streams.

## Development

Requires [rustup](https://rustup.rs). The toolchain version comes from `rust-toolchain.toml`.

```sh
cargo fmt --all
scripts/check.sh   # every check; it says what to install if a tool is missing
```

On Windows, run the script from Git Bash. See [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow.

## Security

Please report vulnerabilities privately, as described in [SECURITY.md](SECURITY.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
