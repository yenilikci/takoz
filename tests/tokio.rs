//! Measures tasks on both Tokio runtimes. Limits are loose because the machine
//! may be busy.

use std::sync::Arc;
use std::time::{Duration, Instant};

use takoz::{ScopeStats, Verdict, measure};
use tokio::runtime::Builder;
use tokio::sync::Mutex;
use tokio::time::{sleep, timeout};

const WAIT: Duration = Duration::from_millis(100);

fn spin(time: Duration) {
    let start = Instant::now();
    while start.elapsed() < time {
        std::hint::spin_loop();
    }
}

fn stats(name: &str) -> ScopeStats {
    let report = takoz::report();
    let found = report.scopes().iter().find(|scope| scope.name() == name);
    found.expect("scope is in the report").clone()
}

#[measure("handler")]
async fn handler() {
    fetch().await;
    parse();
}

#[measure("fetch")]
async fn fetch() {
    sleep(WAIT).await;
}

#[measure("parse")]
fn parse() {
    spin(Duration::from_millis(10));
}

/// Many tasks share each thread, so their time could end up in each other.
async fn handlers() {
    let tasks: Vec<_> = (0..8).map(|_| tokio::spawn(handler())).collect();
    for task in tasks {
        task.await.unwrap();
    }
}

#[test]
fn tasks_that_share_threads_stay_apart() {
    let current = Builder::new_current_thread().enable_time().build().unwrap();
    current.block_on(handlers());
    let multi = Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    multi.block_on(handlers());

    let (handler, fetch, parse) = (stats("handler"), stats("fetch"), stats("parse"));
    assert_eq!(
        (handler.calls(), fetch.calls(), parse.calls()),
        (16, 16, 16)
    );
    assert_eq!(fetch.verdict(), Verdict::Waiting, "{fetch:?}");
    assert!(fetch.self_time() >= WAIT * 16, "{fetch:?}");
    assert!(parse.cpu_share() > 0.25, "{parse:?}");
    // Its time is in the other two.
    assert!(handler.self_time() < WAIT, "{handler:?}");
}

#[measure("joined")]
async fn joined() {
    tokio::join!(side(), side());
}

#[measure("side")]
async fn side() {
    sleep(WAIT).await;
}

#[tokio::test]
async fn futures_that_run_side_by_side() {
    joined().await;
    let (joined, side) = (stats("joined"), stats("side"));
    assert!(side.total() >= WAIT * 2, "{side:?}");
    assert!(joined.total() < WAIT * 2, "{joined:?}");
    // Not the verdict: on a busy computer, the pauses of a thread can be more than 1%.
    assert!(joined.self_time() < WAIT / 2, "{joined:?}");
}

#[measure("cancelled")]
async fn cancelled() {
    sleep(WAIT * 100).await;
}

#[tokio::test]
async fn cancelled_tasks_are_counted() {
    assert!(timeout(WAIT, cancelled()).await.is_err());
    tokio::select! {
        () = cancelled() => {}
        () = sleep(WAIT) => {}
    }
    let task = tokio::spawn(cancelled());
    sleep(WAIT).await;
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());

    let stats = stats("cancelled");
    assert_eq!(stats.calls(), 3);
    assert!(stats.total() < WAIT * 100, "{stats:?}");
}

#[measure("locked")]
async fn locked(mutex: Arc<Mutex<()>>) {
    let _guard = mutex.lock().await;
    sleep(WAIT).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn waiting_for_an_async_lock() {
    let mutex = Arc::new(Mutex::new(()));
    let first = tokio::spawn(locked(Arc::clone(&mutex)));
    let second = tokio::spawn(locked(mutex));
    first.await.unwrap();
    second.await.unwrap();
    assert!(stats("locked").self_time() >= WAIT * 3);
}

#[measure("blocks")]
#[allow(clippy::unused_async, reason = "the mistake under test")]
async fn blocks() {
    std::thread::sleep(WAIT);
}

#[measure("calls blocking")]
async fn calls_blocking() {
    sleep(WAIT).await;
    blocking();
}

#[measure("blocking")]
fn blocking() {
    std::thread::sleep(WAIT);
}

#[measure("moves blocking")]
async fn moves_blocking() {
    tokio::task::spawn_blocking(|| {
        let _scope = takoz::scope("may block");
        std::thread::sleep(WAIT);
    })
    .await
    .unwrap();
}

#[measure("around blocks")]
async fn around_blocks() {
    blocks().await;
}

#[tokio::test]
async fn blocking_the_runtime() {
    around_blocks().await;
    calls_blocking().await;
    moves_blocking().await;

    // The code that waits gets the blame, not what calls it.
    for name in ["blocks", "blocking"] {
        let stats = stats(name);
        assert!(stats.blocked() >= WAIT * 9 / 10, "{stats:?}");
        assert!(stats.blocked() <= stats.total(), "{stats:?}");
    }
    for name in [
        "around blocks",
        "calls blocking",
        "moves blocking",
        "may block",
    ] {
        let stats = stats(name);
        assert!(stats.blocked().is_zero(), "{stats:?}");
    }
    let table = takoz::report().to_string();
    assert_eq!(table.matches("blocks the runtime").count(), 2, "{table}");

    #[cfg(any(windows, target_os = "linux"))]
    {
        use takoz::WaitReason;
        assert_eq!(stats("blocks").wait_reason(), Some(WaitReason::Sleep));
        assert_eq!(
            stats("moves blocking").wait_reason(),
            Some(WaitReason::Async)
        );
    }
}
