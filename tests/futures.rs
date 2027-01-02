//! Measures futures with a small executor. Limits are loose because the machine
//! may be busy.

use std::future::poll_fn;
use std::pin::pin;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use takoz::{ScopeStats, future, scope};

const WORK: Duration = Duration::from_millis(60);

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(output) => return output,
            Poll::Pending => thread::park(),
        }
    }
}

async fn sleep(time: Duration) {
    let end = Instant::now() + time;
    let mut started = false;
    poll_fn(|cx| {
        if Instant::now() >= end {
            return Poll::Ready(());
        }
        if !started {
            started = true;
            let waker = cx.waker().clone();
            thread::spawn(move || {
                thread::sleep(end.saturating_duration_since(Instant::now()));
                waker.wake();
            });
        }
        Poll::Pending
    })
    .await;
}

fn spin() {
    let start = Instant::now();
    while start.elapsed() < WORK {
        std::hint::spin_loop();
    }
}

/// Waits like for a lock. A channel would take the `unpark` that is for `block_on`.
fn block(time: Duration) {
    let (mutex, never) = (Mutex::new(()), Condvar::new());
    let guard = mutex.lock().unwrap_or_else(PoisonError::into_inner);
    let (_guard, result) = never.wait_timeout_while(guard, time, |()| true).unwrap();
    assert!(result.timed_out());
}

fn stats(name: &str) -> ScopeStats {
    let report = takoz::report();
    let found = report.scopes().iter().find(|scope| scope.name() == name);
    found.expect("scope is in the report").clone()
}

#[test]
fn time_between_polls_is_waiting() {
    block_on(future("async sleep", sleep(WORK)));
    let stats = stats("async sleep");
    assert_eq!(stats.calls(), 1);
    assert!(stats.total() >= WORK, "{stats:?}");
    assert!(stats.cpu_share() < 0.2, "{stats:?}");
    assert_eq!(stats.wait_reason(), Some(takoz::WaitReason::Async));
}

#[test]
fn work_in_polls_is_cpu_time() {
    block_on(future("async spin", async {
        spin();
        sleep(Duration::from_millis(1)).await;
        spin();
    }));
    let stats = stats("async spin");
    assert!(stats.total() >= WORK * 2, "{stats:?}");
    assert!(stats.cpu_share() > 0.25, "{stats:?}");
}

#[test]
fn a_parent_is_not_charged_for_what_runs_inside_it() {
    block_on(future("async outer", async {
        sleep(WORK).await;
        future("async inner", sleep(WORK)).await;
        let _scope = scope("sync inner");
        spin();
    }));
    let outer = stats("async outer");
    assert!(outer.total() >= WORK * 3, "{outer:?}");
    assert!(outer.self_time() >= WORK, "{outer:?}");
    assert!(
        outer.self_time() <= outer.total().saturating_sub(WORK * 2),
        "{outer:?}"
    );
    assert!(outer.cpu_share() < 0.2, "{outer:?}");
}

#[test]
fn work_beside_a_suspended_future_is_cpu_time() {
    let start = |name| {
        let mut inner = Box::pin(future(name, sleep(WORK)));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(inner.as_mut().poll(&mut cx).is_pending());
        inner
    };
    block_on(future("busy future", async {
        let inner = start("beside a future");
        spin();
        drop(inner);
    }));
    {
        let _scope = scope("busy scope");
        let inner = start("beside a scope");
        spin();
        drop(inner);
    }
    for name in ["busy future", "busy scope"] {
        let stats = stats(name);
        assert!(stats.self_time() >= stats.self_cpu(), "{stats:?}");
        assert_ne!(stats.verdict(), takoz::Verdict::Nested, "{stats:?}");
        assert!(stats.cpu_share() > 0.25, "{stats:?}");
    }
}

/// Waits for both at the same time.
async fn both(a: impl Future<Output = ()>, b: impl Future<Output = ()>) {
    let (mut a, mut b) = (pin!(a), pin!(b));
    let mut done = (false, false);
    poll_fn(|cx| {
        done.0 = done.0 || a.as_mut().poll(cx).is_ready();
        done.1 = done.1 || b.as_mut().poll(cx).is_ready();
        if done == (true, true) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}

#[test]
fn futures_side_by_side_leave_the_rest_to_their_parent() {
    block_on(future("around both", async {
        sleep(WORK).await;
        both(future("left", sleep(WORK)), future("right", sleep(WORK))).await;
    }));
    let around = stats("around both");
    assert!(around.self_time() >= WORK * 9 / 10, "{around:?}");
    assert!(
        around.self_time() <= around.total().saturating_sub(WORK * 9 / 10),
        "{around:?}"
    );
    assert_eq!(around.verdict(), takoz::Verdict::Waiting, "{around:?}");
}

#[test]
fn blocking_beside_a_suspended_future_is_waiting() {
    block_on(future("blocking future", async {
        both(future("beside blocking", sleep(WORK)), async {
            block(WORK);
        })
        .await;
    }));
    let stats = stats("blocking future");
    assert!(stats.self_time() >= WORK, "{stats:?}");
    assert_eq!(stats.verdict(), takoz::Verdict::Waiting, "{stats:?}");
}

/// Elsewhere takoz cannot tell a sleep from a runtime that waits for the future.
#[cfg(any(windows, target_os = "linux"))]
#[test]
fn a_sleep_beside_a_suspended_future_is_waiting() {
    {
        let _scope = scope("sleepy scope");
        let mut inner = pin!(future("beside a sleep", sleep(WORK * 4)));
        block_on(poll_fn(|cx| {
            assert!(inner.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        }));
        thread::sleep(WORK * 2);
        block_on(inner);
    }
    let stats = stats("sleepy scope");
    assert!(stats.self_time() >= WORK, "{stats:?}");
    assert!(stats.self_time() <= WORK * 3, "{stats:?}");
    assert_eq!(stats.wait_reason(), Some(takoz::WaitReason::Sleep));
}

#[test]
fn a_future_takes_no_time_from_before_it_came_in() {
    let mut early = Box::pin(future("early", sleep(WORK)));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(early.as_mut().poll(&mut cx).is_pending());
    {
        let _scope = scope("ends a future");
        block(WORK * 2);
        block_on(early);
    }
    let stats = stats("ends a future");
    assert!(stats.self_time() >= WORK * 2, "{stats:?}");
}

#[test]
fn cancelled_futures_are_charged_to_their_parent() {
    {
        let _around = scope("around");
        thread::sleep(WORK);
        let mut cancelled = Box::pin(future("cancelled", async {
            future("cancelled inner", sleep(WORK * 100)).await;
        }));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(cancelled.as_mut().poll(&mut cx).is_pending());
        thread::sleep(WORK);
    }
    let (around, cancelled) = (stats("around"), stats("cancelled"));
    assert_eq!(cancelled.calls(), 1);
    assert_eq!(stats("cancelled inner").calls(), 1);
    assert!(cancelled.self_time() < WORK / 2, "{cancelled:?}");
    // The first sleep. Charged for both cancelled futures, it would be zero.
    assert!(around.self_time() >= WORK, "{around:?}");
}

#[test]
fn a_future_can_move_between_threads() {
    let mut moved = Box::pin(future("moved", async {
        spin();
        std::future::poll_fn({
            let mut first = true;
            move |_| {
                if std::mem::take(&mut first) {
                    Poll::Pending
                } else {
                    Poll::Ready(())
                }
            }
        })
        .await;
        spin();
    }));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(moved.as_mut().poll(&mut cx).is_pending());
    thread::spawn(move || block_on(moved)).join().unwrap();
    let stats = stats("moved");
    assert_eq!(stats.calls(), 1);
    assert!(stats.self_cpu() > WORK / 2, "{stats:?}");
}

#[test]
fn a_panic_in_a_poll_closes_the_future() {
    let result = thread::spawn(|| {
        let caught = std::panic::catch_unwind(|| {
            block_on(future("async panic", async { panic!("on purpose") }));
        });
        assert!(caught.is_err());
        // A frame left open would count this as recursion, with no total.
        block_on(future("async panic", sleep(WORK)));
    })
    .join();
    assert!(result.is_ok());
    let stats = stats("async panic");
    assert_eq!(stats.calls(), 2);
    assert!(stats.total() >= WORK, "{stats:?}");
}
