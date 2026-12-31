//! Looks at every thread with an open scope from time to time and notes what it
//! waits for. The operating system does not keep a record of that.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use crate::engine::lock;
use crate::report::Waits;
use crate::wait::{ThreadHandle, raise_priority};

const INTERVAL: Duration = Duration::from_millis(5);
/// Looks without an open scope before the sampler goes to sleep.
const IDLE_AFTER: u32 = 20;

static PROBES: Mutex<Vec<Arc<Probed>>> = Mutex::new(Vec::new());
static IDLE: AtomicBool = AtomicBool::new(false);
static SAMPLER: OnceLock<Option<Thread>> = OnceLock::new();

struct Probed {
    thread: ThreadHandle,
    /// Waits since the innermost scope last changed. `None` without a scope.
    waits: Mutex<Option<Waits>>,
}

/// One measured thread. Without a handle to it, its waits have no reason.
pub(crate) struct Probe(Option<Arc<Probed>>);

impl Probe {
    /// Starts watching the current thread, and the sampler if it is the first.
    pub(crate) fn new() -> Self {
        let probed = ThreadHandle::current().map(|thread| {
            Arc::new(Probed {
                thread,
                waits: Mutex::new(None),
            })
        });
        if let Some(probed) = &probed {
            lock(&PROBES).push(Arc::clone(probed));
            SAMPLER.get_or_init(|| {
                let sampler = thread::Builder::new().name("takoz".into()).spawn(run);
                sampler.ok().map(|handle| handle.thread().clone())
            });
        }
        Self(probed)
    }

    /// Returns the waits since the last call. Call it when the innermost scope
    /// changes; `open` says whether there still is one.
    pub(crate) fn take(&self, open: bool) -> Waits {
        let Some(probed) = &self.0 else {
            return Waits::default();
        };
        let next = open.then(Waits::default);
        let waits = std::mem::replace(&mut *lock(&probed.waits), next);
        // The lock orders this after `IDLE = true` if the sampler missed us.
        if open && IDLE.load(Ordering::SeqCst) && IDLE.swap(false, Ordering::SeqCst) {
            if let Some(Some(sampler)) = SAMPLER.get() {
                sampler.unpark();
            }
        }
        waits.unwrap_or_default()
    }

    /// Whether time off the CPU can have been a wait. Without one in `waits` the
    /// thread was ready to run, and other programs had the CPU.
    pub(crate) fn may_have_waited(&self, waits: &Waits) -> bool {
        self.0.is_none() || waits.longest().is_some()
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        if let Some(gone) = &self.0 {
            lock(&PROBES).retain(|probed| !Arc::ptr_eq(probed, gone));
        }
    }
}

fn run() {
    // Otherwise it sees nothing on a busy machine. It runs for microseconds.
    raise_priority();
    loop {
        let mut last = Instant::now();
        let mut unused = 0;
        while unused < IDLE_AFTER {
            thread::sleep(INTERVAL);
            let now = Instant::now();
            let used = look(now - last);
            last = now;
            unused = if used { 0 } else { unused + 1 };
        }
        IDLE.store(true, Ordering::SeqCst);
        if look(Duration::ZERO) {
            IDLE.store(false, Ordering::SeqCst);
        }
        while IDLE.load(Ordering::SeqCst) {
            thread::park();
        }
    }
}

/// Adds `time` to what each thread waits for. Returns whether a scope is open.
fn look(time: Duration) -> bool {
    let mut open = false;
    for probed in lock(&PROBES).iter() {
        // Held during the question, so the answer belongs to this scope.
        if let Some(waits) = lock(&probed.waits).as_mut() {
            open = true;
            if let Some(reason) = probed.thread.wait_reason() {
                waits.add(reason, time);
            }
        }
    }
    open
}
