//! Measures real work. Limits are loose because the machine may be busy.

use std::thread;
use std::time::{Duration, Instant};

use takoz::{ScopeStats, Verdict, scope};

const WORK: Duration = Duration::from_millis(60);

fn spin() {
    let start = Instant::now();
    while start.elapsed() < WORK {
        std::hint::spin_loop();
    }
}

fn stats(name: &str) -> ScopeStats {
    let report = takoz::report();
    let found = report.scopes().iter().find(|scope| scope.name() == name);
    found.expect("scope is in the report").clone()
}

#[test]
fn tells_cpu_work_from_waiting() {
    {
        let _scope = scope("spin");
        spin();
    }
    {
        let _scope = scope("sleep");
        thread::sleep(WORK);
    }
    let (spin, sleep) = (stats("spin"), stats("sleep"));
    assert!(spin.cpu_share() > 0.25, "{spin:?}");
    assert!(sleep.cpu_share() < 0.2, "{sleep:?}");
    assert!(spin.total() >= WORK && sleep.total() >= WORK);
}

#[test]
fn short_scopes_do_not_look_like_waiting() {
    // Losing the CPU once spoils a try, so one good try is enough.
    let good = ["short 1", "short 2", "short 3", "short 4", "short 5"]
        .into_iter()
        .any(|name| {
            for _ in 0..10_000 {
                drop(scope(name));
            }
            stats(name).verdict() == Verdict::CpuBound
        });
    assert!(good, "{}", takoz::report());
}

#[test]
fn a_parent_is_not_charged_for_nested_scopes() {
    {
        let _outer = scope("outer");
        thread::sleep(WORK);
        let _inner = scope("inner");
        spin();
    }
    let outer = stats("outer");
    assert!(outer.total() >= WORK * 2, "{outer:?}");
    assert!(
        outer.self_time() <= outer.total().saturating_sub(WORK),
        "{outer:?}"
    );
    assert!(outer.cpu_share() < 0.2, "{outer:?}");
}

#[test]
fn recursion_counts_elapsed_time_once() {
    fn recurse(depth: u32) {
        let _scope = scope("recurse");
        thread::sleep(WORK / 3);
        if depth > 1 {
            recurse(depth - 1);
        }
    }
    let start = Instant::now();
    recurse(3);
    let elapsed = start.elapsed();
    let stats = stats("recurse");
    assert_eq!(stats.calls(), 3);
    assert!(stats.total() <= elapsed, "{stats:?}, elapsed {elapsed:?}");
    assert!(stats.self_time() <= stats.total(), "{stats:?}");
}

#[test]
fn adds_up_running_and_finished_threads() {
    {
        let _scope = scope("threads");
        thread::scope(|threads| {
            for _ in 0..4 {
                threads.spawn(|| drop(scope("threads")));
            }
        });
    }
    assert_eq!(stats("threads").calls(), 5);
}

#[test]
fn guards_can_be_dropped_in_any_order() {
    let first = scope("first");
    let second = scope("second");
    thread::sleep(WORK);
    drop(first);
    thread::sleep(WORK);
    drop(second);
    assert_eq!(stats("first").calls(), 1);
    assert_eq!(stats("second").calls(), 1);
    // The first sleep is inside both, but it is the own time of only one.
    assert!(stats("first").total() >= WORK);
    assert!(stats("first").self_time() < WORK);
    assert!(stats("second").self_time() >= WORK * 2);
}

#[test]
fn a_panic_still_ends_the_scope() {
    let result = thread::spawn(|| {
        let _scope = scope("panics");
        panic!("on purpose");
    })
    .join();
    assert!(result.is_err());
    assert_eq!(stats("panics").calls(), 1);
}

#[test]
fn p95_leaves_out_a_rare_slow_call() {
    thread::scope(|threads| {
        threads.spawn(|| {
            for _ in 0..99 {
                drop(scope("rarely slow"));
            }
        });
        threads.spawn(|| {
            let _scope = scope("rarely slow");
            thread::sleep(WORK);
        });
    });
    let stats = stats("rarely slow");
    assert!(stats.max() >= WORK && stats.p95() < WORK / 2, "{stats:?}");
}
