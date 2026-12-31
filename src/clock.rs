//! CPU time of the current thread. The standard library has no clock for it.
#![allow(unsafe_code, reason = "thread CPU time needs an operating system call")]

#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
pub(crate) fn thread_cpu_time() -> Duration {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `time` is a valid, writable timespec for the whole call.
    let status = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &raw mut time) };
    debug_assert_eq!(status, 0, "clock_gettime failed");
    Duration::new(
        u64::try_from(time.tv_sec).unwrap_or(0),
        u32::try_from(time.tv_nsec).unwrap_or(0),
    )
}

#[cfg(windows)]
pub(crate) use windows::thread_cpu_time;

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    // Declared by hand: two functions do not justify a dependency.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        safe fn GetCurrentThread() -> *mut c_void;
        fn QueryThreadCycleTime(thread: *mut c_void, cycles: *mut u64) -> i32;
    }

    /// How many thread cycles pass in `nanos` nanoseconds of pure CPU work.
    #[derive(Clone, Copy)]
    struct Rate {
        cycles: u128,
        nanos: u128,
    }

    /// `GetThreadTimes` moves in steps of about 15 ms, too coarse for a scope.
    /// Cycles are precise, but have to be converted to time.
    pub(crate) fn thread_cpu_time() -> Duration {
        static RATE: OnceLock<Rate> = OnceLock::new();
        let rate = RATE.get_or_init(calibrate);
        let nanos = u128::from(thread_cycles()) * rate.nanos / rate.cycles;
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    }

    fn thread_cycles() -> u64 {
        let mut cycles = 0;
        // SAFETY: the handle is the current thread's pseudo handle, which is
        // always valid, and `cycles` is writable for the whole call.
        let ok = unsafe { QueryThreadCycleTime(GetCurrentThread(), &raw mut cycles) };
        debug_assert_ne!(ok, 0, "QueryThreadCycleTime failed");
        cycles
    }

    /// Spins for about 2 ms. Losing the CPU during a window only lowers its
    /// rate, so the fastest window is the closest to the truth.
    fn calibrate() -> Rate {
        let mut best = Rate {
            cycles: 1,
            nanos: 1_000_000,
        };
        for _ in 0..10 {
            let start = Instant::now();
            let first = thread_cycles();
            while start.elapsed() < Duration::from_micros(200) {
                std::hint::spin_loop();
            }
            let window = Rate {
                cycles: u128::from(thread_cycles() - first),
                nanos: start.elapsed().as_nanos(),
            };
            if window.cycles * best.nanos > best.cycles * window.nanos {
                best = window;
            }
        }
        best
    }
}

#[cfg(not(any(unix, windows)))]
compile_error!("takoz needs a thread CPU clock, which it only knows on Unix and Windows");
