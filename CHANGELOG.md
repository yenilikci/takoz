# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.2] - 2027-01-02

### Fixed

- Work that runs beside a suspended future is no longer left out of the time of its scope. The report called such a scope `nested`, even when it burned CPU all the time.
- The same for waiting: a scope or future that waits for something else beside a suspended future, such as a lock, has that as its own time. Futures that are suspended side by side count once for what is around them, and only from when they came in.

## [0.1.1] - 2027-01-01

### Added

- The report has a p95 column: the time that 95% of the calls stayed within. `ScopeStats::p95` returns it, and `to_json` has it as `p95_ns`.

## [0.1.0] - 2027-01-01

### Added

- `#[measure]`, `scope` and `future` measure the elapsed time and CPU time of a function, a piece of code and a future, on any thread and async runtime.
- `report` sums the scopes by name and says for each one whether it is CPU-bound, waiting, mixed or nested. It prints as a table, and `to_json` returns it as JSON.
- On Windows and Linux the report names what a scope waits for: sleep, I/O, another thread or something else. Futures have the reason async on every platform.
- The report points at code that blocks an async runtime for 10 ms or more in one poll.
- `reset` forgets what was measured so far.
- `default-features = false` turns all measuring off.
