//! Finds out why Rust code is slow: whether each scope burns CPU or waits.
//!
//! A timer tells you that a function took two seconds. Takoz also measures how
//! much of that was spent on the CPU. The rest is waiting: I/O, locks,
//! sleeping, or a machine too busy to run the thread.
//!
//! # Example
//!
//! ```
//! #[takoz::measure("load_user")]
//! fn load_user() {
//!     std::thread::sleep(std::time::Duration::from_millis(20));
//! }
//!
//! load_user();
//! let report = takoz::report();
//! println!("{report}");
//! assert_eq!(report.scopes()[0].verdict(), takoz::Verdict::Waiting);
//! ```
//!
//! Use [`macro@measure`] for a whole function, [`scope`] for a part of one and
//! [`future`] for a single future.
//!
//! # What a scope waits for
//!
//! On Windows and Linux the report also names the [`WaitReason`]. The code needs no
//! changes for it: from the first scope on, a background thread looks every 5 ms
//! at what the threads with an open scope wait for. It stops while there are
//! none.
//!
//! # Nested scopes
//!
//! Each scope is judged on its own time, without the scopes that ran inside it.
//! Work handed to another thread or task counts as waiting here; measure it
//! there to see it. Futures that run side by side inside a scope can together
//! take longer than the scope. Its own time is then only the work it did itself.
//!
//! # Accuracy
//!
//! Measuring slows the program down, but the reported times leave out most of the
//! cost: about 0.1 µs remains in the scope around each one that ends.
//!
//! # Turning it off
//!
//! With `default-features = false` nothing is measured: scopes and futures cost
//! nothing and the report is empty. Any crate in the build that enables the
//! `enabled` feature turns it back on.

#[cfg(feature = "enabled")]
mod clock;
#[cfg(feature = "enabled")]
mod engine;
mod report;
#[cfg(feature = "enabled")]
mod sampler;
#[cfg(feature = "enabled")]
#[cfg_attr(windows, path = "wait_windows.rs")]
#[cfg_attr(
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ),
    path = "wait_linux.rs"
)]
mod wait;

use std::marker::PhantomData;

pub use report::{Report, ScopeStats, Verdict, WaitReason};
pub use takoz_macros::measure;

/// Measures the code from [`scope`] until it is dropped.
///
/// It stays on the thread that opened it:
///
/// ```compile_fail,E0277
/// let scope = takoz::scope("moved");
/// std::thread::spawn(move || drop(scope));
/// ```
#[derive(Debug)]
#[must_use = "the scope ends when this is dropped; bind it with `let _scope = ...`"]
pub struct Scope {
    #[cfg(feature = "enabled")]
    _id: engine::ScopeId,
    not_send: PhantomData<*const ()>,
}

/// Starts measuring; the scope ends when the returned value is dropped.
///
/// Scopes with the same name are added together, across threads too. Bind the
/// result to a name such as `_scope`: a plain `_` drops it at once.
///
/// Do not hold it across an `.await`: the thread runs other tasks in the
/// meantime, and their CPU time would be counted. Use [`future`] there.
/// `Scope` is not `Send`, so multi-threaded runtimes reject the mistake at
/// compile time.
#[cfg_attr(
    not(feature = "enabled"),
    allow(unused_variables, reason = "nothing is measured")
)]
pub fn scope(name: &'static str) -> Scope {
    Scope {
        #[cfg(feature = "enabled")]
        _id: engine::ScopeId::open(name),
        not_send: PhantomData,
    }
}

/// Measures a future from its first poll until it finishes or is dropped.
///
/// CPU time is what its polls use, on whichever threads they run. The time
/// between polls is waiting. It needs no
/// particular async runtime; the tests use Tokio.
///
/// ```
/// # async fn fetch() -> u32 { 7 }
/// # async fn example() {
/// let user = takoz::future("fetch", fetch()).await;
/// # }
/// ```
#[cfg(feature = "enabled")]
pub async fn future<F: Future>(name: &'static str, future: F) -> F::Output {
    let future = std::pin::pin!(Some(future));
    let mut running = engine::Running::new(name, future);
    std::future::poll_fn(|cx| running.poll(cx)).await
}

/// Runs the future without measuring it: the `enabled` feature is off.
#[cfg(not(feature = "enabled"))]
pub fn future<F: Future>(_name: &'static str, future: F) -> F {
    future
}

/// Returns what every thread has measured so far.
///
/// Only scopes that have ended are included.
pub fn report() -> Report {
    #[cfg(feature = "enabled")]
    let stats = engine::snapshot();
    #[cfg(not(feature = "enabled"))]
    let stats = report::Stats::new();
    Report::new(stats)
}

/// Forgets what was measured so far, for example the time a program took to start.
///
/// Scopes that are still open are not affected: they count in full when they end.
pub fn reset() {
    #[cfg(feature = "enabled")]
    engine::reset();
}
