//! On a busy machine a thread loses the CPU in the middle of a poll. That is not
//! the fault of the code. In a file of its own: it slows down every other test.
#![cfg(any(windows, target_os = "linux"))]

use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Waker};
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn losing_the_cpu_is_not_blocking() {
    let stop = AtomicBool::new(false);
    let threads = thread::available_parallelism().unwrap().get() * 3;
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    std::hint::spin_loop();
                }
            });
        }
        let spins = takoz::future("spins", async {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(1) {
                std::hint::spin_loop();
            }
        });
        let mut cx = Context::from_waker(Waker::noop());
        assert!(pin!(spins).poll(&mut cx).is_ready());
        stop.store(true, Ordering::Relaxed);
    });

    let report = takoz::report();
    let spins = &report.scopes()[0];
    let lost = spins.self_time().saturating_sub(spins.self_cpu());
    println!("lost the CPU for {lost:?}");
    assert!(spins.blocked().is_zero(), "{spins:?}");
}
