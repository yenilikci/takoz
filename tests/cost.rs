//! Measuring takes time. It must not show up in what is measured.

use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use takoz::{ScopeStats, future, scope};

const MANY: u32 = 100_000;

fn stats(name: &str) -> ScopeStats {
    let report = takoz::report();
    let found = report.scopes().iter().find(|scope| scope.name() == name);
    found.expect("scope is in the report").clone()
}

fn is_small(time: Duration, elapsed: Duration) -> bool {
    time < elapsed / 3
}

#[test]
fn a_scope_around_many_small_ones() {
    let start = Instant::now();
    {
        let _outermost = scope("outermost");
        let _outer = scope("outer");
        for _ in 0..MANY {
            let _middle = scope("middle");
            drop(scope("inner"));
        }
    }
    let elapsed = start.elapsed();
    for name in ["outermost", "outer", "middle"] {
        let stats = stats(name);
        assert!(is_small(stats.total(), elapsed), "{stats:?}, {elapsed:?}");
    }
    // The CPU clock misses part of its own time. That is no reason to report a wait.
    let outer = stats("outer");
    assert!(outer.cpu_share() > 0.6, "{outer:?}");
}

#[test]
fn a_future_with_many_polls() {
    let start = Instant::now();
    let mut polls = 0;
    let mut polled = pin!(future(
        "polled",
        std::future::poll_fn(|_| {
            drop(scope("in poll"));
            polls += 1;
            if polls < MANY {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
    ));
    let mut cx = Context::from_waker(Waker::noop());
    while polled.as_mut().poll(&mut cx).is_pending() {}
    let elapsed = start.elapsed();
    let stats = stats("polled");
    assert!(is_small(stats.total(), elapsed), "{stats:?}, {elapsed:?}");
}

#[test]
fn real_time_is_not_left_out() {
    let wait = Duration::from_millis(50);
    {
        let _scope = scope("real");
        for _ in 0..1000 {
            drop(scope("tiny"));
        }
        std::thread::sleep(wait);
        let _inner = scope("real inner");
        std::thread::sleep(wait);
    }
    let real = stats("real");
    assert!(real.total() >= wait * 2, "{real:?}");
    assert!(real.self_time() >= wait, "{real:?}");
    assert!(real.cpu_share() < 0.2, "{real:?}");
}
