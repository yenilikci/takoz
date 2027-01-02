//! Records scopes and futures, one map per thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::take;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use crate::clock;
use crate::report::{Spread, Stats, Totals, WaitReason, Waits};
use crate::sampler::Probe;

/// A poll that waits this long keeps other tasks from running. Shorter waits
/// are common even in good code, such as for a lock that is held briefly.
const BLOCKED: Duration = Duration::from_millis(10);

/// Every thread writes to its own map, so scopes on different threads never
/// wait for each other. That would show up in the very numbers we report.
#[derive(Default)]
struct Registry {
    live: Vec<Arc<Mutex<Stats>>>,
    finished: Stats,
}

static REGISTRY: Mutex<Option<Registry>> = Mutex::new(None);

thread_local! {
    static THREAD: RefCell<ThreadState> = RefCell::new(ThreadState::new());
}

struct ThreadState {
    open: Vec<Frame>,
    next_id: u64,
    stats: Arc<Mutex<Stats>>,
    probe: Probe,
    /// Both clocks when the code last went on after measuring.
    resumed: (Instant, Duration),
}

/// A scope that is open, or a future that is being polled.
struct Frame {
    id: u64,
    name: &'static str,
    /// Time in this frame itself, without the frames inside it.
    own: Spent,
    /// Time in the frames inside this one.
    inner: Spent,
    /// Waiting that counts for the suspended futures inside, not for this frame.
    covered: Duration,
    suspended: Suspended,
    waits: Waits,
    /// Whether this is one poll of a future.
    poll: bool,
}

#[derive(Clone, Copy, Default)]
struct Spent {
    wall: Duration,
    cpu: Duration,
}

impl Spent {
    fn add(&mut self, other: Self) {
        self.wall += other.wall;
        self.cpu += other.cpu;
    }
}

/// How many futures inside a frame have been polled and are not done. A future can move to
/// another thread, so it takes a share of this with it. `None` until there is one.
#[derive(Default)]
struct Suspended(Option<Arc<AtomicUsize>>);

impl Suspended {
    fn any(&self) -> bool {
        let count = self.0.as_ref();
        count.is_some_and(|count| count.load(Ordering::Relaxed) > 0)
    }
}

impl ThreadState {
    fn new() -> Self {
        let stats = Arc::default();
        lock(&REGISTRY)
            .get_or_insert_default()
            .live
            .push(Arc::clone(&stats));
        Self {
            open: Vec::new(),
            next_id: 0,
            stats,
            probe: Probe::new(),
            resumed: (Instant::now(), Duration::ZERO),
        }
    }

    /// Gives the time since the last `resume` to the innermost frame. What
    /// happens until the next `resume` is the cost of measuring and counts
    /// nowhere. Returns when the pause began.
    fn pause(&mut self) -> Instant {
        let now = Instant::now();
        let cpu = clock::thread_cpu_time();
        let (resumed, resumed_cpu) = self.resumed;
        self.resumed.1 = cpu;
        let covered = self.waits_for_future();
        if let Some(frame) = self.open.last_mut() {
            let wall = now - resumed;
            // The CPU time includes some measuring, so it can be the larger one.
            let cpu = cpu.saturating_sub(resumed_cpu).min(wall);
            frame.own.add(Spent { wall, cpu });
            if covered {
                frame.covered += wall.saturating_sub(cpu);
            }
        }
        now
    }

    /// Ends a pause and returns when.
    fn resume(&mut self) -> Instant {
        self.resumed.0 = Instant::now();
        self.resumed.0
    }

    /// Opens a frame. Call it in a pause.
    fn open(&mut self, name: &'static str, poll: bool, suspended: Suspended) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.collect_waits(true);
        self.open.push(Frame {
            id,
            name,
            own: Spent::default(),
            inner: Spent::default(),
            covered: Duration::ZERO,
            suspended,
            waits: Waits::default(),
            poll,
        });
        id
    }

    /// Moves the waits seen so far into the innermost frame. Call it before
    /// that frame changes; `open` says whether there is one afterwards.
    fn collect_waits(&mut self, open: bool) {
        let waits = self.probe.take(open);
        let covered = self.waits_for_future();
        if let Some(frame) = self.open.last_mut() {
            if covered {
                // No runtime sleeps until a future is ready, so this was the frame itself.
                let slept = waits.get(WaitReason::Sleep).min(frame.covered);
                frame.covered -= slept;
                frame.waits.add(WaitReason::Sleep, slept);
            } else {
                frame.waits.merge(waits);
            }
        }
    }

    /// Whether waiting in the innermost frame counts for a future inside it. Not inside a
    /// poll: a runtime lets that end to wait.
    fn waits_for_future(&self) -> bool {
        let frame = self.open.last();
        frame.is_some_and(|frame| frame.suspended.any()) && !self.open.iter().any(|f| f.poll)
    }

    /// Closes a frame. Returns it, its whole elapsed time and for how long it
    /// blocked the async runtime. Call it in a pause.
    fn close(&mut self, id: u64) -> Option<(Frame, Duration, Duration)> {
        // By id, not by popping: guards can be dropped in any order.
        let index = self.open.iter().rposition(|frame| frame.id == id)?;
        self.collect_waits(self.open.len() > 1);
        let frame = self.open.remove(index);
        let (outer, still_open) = self.open.split_at_mut(index);
        let mut spent = frame.own;
        spent.add(frame.inner);
        if let Some(parent) = outer.last_mut() {
            parent.inner.add(spent);
        }
        let overlap: Duration = still_open
            .iter()
            .map(|inner| inner.own.wall + inner.inner.wall)
            .sum();
        let in_poll = frame.poll || outer.iter().any(|outer| outer.poll);
        let idle = frame.own.wall.saturating_sub(frame.own.cpu);
        let blocked = if in_poll && idle >= BLOCKED && self.probe.may_have_waited(&frame.waits) {
            idle
        } else {
            Duration::ZERO
        };
        Some((frame, spent.wall + overlap, blocked))
    }

    /// Adds one finished call. `own` is the part of `total` outside other scopes.
    fn record(
        &mut self,
        name: &'static str,
        total: Duration,
        own: Spent,
        waits: Waits,
        blocked: Duration,
    ) {
        // A recursive call is already inside the total of the outer one.
        let recursive = self.open.iter().any(|outer| outer.name == name);
        let call = Totals {
            calls: 1,
            total: if recursive { Duration::ZERO } else { total },
            max: total,
            spread: Spread::default(),
            self_time: own.wall,
            self_cpu: own.cpu,
            waits,
            blocked,
        };
        let mut stats = lock(&self.stats);
        let totals = stats.entry(name).or_default();
        totals.spread.add(total);
        add(totals, &call);
    }
}

impl Drop for ThreadState {
    fn drop(&mut self) {
        let mut registry = lock(&REGISTRY);
        let registry = registry.get_or_insert_default();
        registry
            .live
            .retain(|stats| !Arc::ptr_eq(stats, &self.stats));
        merge(&mut registry.finished, &lock(&self.stats));
    }
}

fn add(into: &mut Totals, from: &Totals) {
    into.calls += from.calls;
    into.total += from.total;
    into.max = into.max.max(from.max);
    into.spread.merge(&from.spread);
    into.self_time += from.self_time;
    into.self_cpu += from.self_cpu;
    into.waits.merge(from.waits);
    into.blocked += from.blocked;
}

fn merge(into: &mut Stats, from: &Stats) {
    for (name, totals) in from {
        add(into.entry(name).or_default(), totals);
    }
}

/// The data stays valid if a thread panics while holding the lock.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `None` while the thread is shutting down; then nothing is measured.
fn with_thread<T>(run: impl FnOnce(&mut ThreadState) -> T) -> Option<T> {
    THREAD.try_with(|thread| run(&mut thread.borrow_mut())).ok()
}

#[derive(Debug)]
pub(crate) struct ScopeId(Option<u64>);

impl ScopeId {
    pub(crate) fn open(name: &'static str) -> Self {
        Self(with_thread(|thread| {
            thread.pause();
            let id = thread.open(name, false, Suspended::default());
            thread.resume();
            id
        }))
    }
}

impl Drop for ScopeId {
    fn drop(&mut self) {
        let Some(id) = self.0 else { return };
        with_thread(|thread| {
            thread.pause();
            if let Some((frame, total, blocked)) = thread.close(id) {
                let own = Spent {
                    wall: frame.own.wall.saturating_sub(frame.covered),
                    cpu: frame.own.cpu,
                };
                thread.record(frame.name, total, own, frame.waits, blocked);
            }
            thread.resume();
        });
    }
}

pub(crate) fn snapshot() -> Stats {
    let mut all = HashMap::new();
    if let Some(registry) = lock(&REGISTRY).as_ref() {
        merge(&mut all, &registry.finished);
        for stats in &registry.live {
            merge(&mut all, &lock(stats));
        }
    }
    all
}

pub(crate) fn reset() {
    if let Some(registry) = lock(&REGISTRY).as_mut() {
        registry.finished.clear();
        for stats in &registry.live {
            lock(stats).clear();
        }
    }
}

/// What a future has used so far. It may be polled on several threads, so this
/// travels with the future. Dropping it records the call.
struct Task {
    name: &'static str,
    /// When the last poll ended, or when the future started.
    since: Instant,
    /// Elapsed time in the polls.
    polled: Duration,
    /// Elapsed time between the polls.
    between: Duration,
    /// The part of it in which a future inside was suspended too.
    covered: Duration,
    own: Spent,
    suspended: Suspended,
    /// The frames around the last poll, which wait for this future until the next one.
    around: Vec<Arc<AtomicUsize>>,
    waits: Waits,
    blocked: Duration,
}

impl Task {
    fn poll(&mut self) -> TaskPoll<'_> {
        let id = with_thread(|thread| {
            let between = thread.pause().saturating_duration_since(self.since);
            self.between += between;
            if self.suspended.any() {
                self.covered += between;
            }
            let id = thread.open(self.name, true, take(&mut self.suspended));
            self.leave();
            thread.resume();
            id
        });
        TaskPoll { task: self, id }
    }

    /// Nothing waits for this future any more.
    fn leave(&mut self) {
        for count in self.around.drain(..) {
            count.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        let suspended = self.between.saturating_sub(self.covered);
        self.waits.add(WaitReason::Async, suspended);
        let own = Spent {
            wall: self.own.wall + suspended,
            cpu: self.own.cpu,
        };
        self.leave();
        with_thread(|thread| {
            thread.pause();
            let total = self.polled + self.between;
            thread.record(self.name, total, own, self.waits, self.blocked);
            thread.resume();
        });
    }
}

/// One poll. A guard, so that a panic in the future still closes the frame.
struct TaskPoll<'a> {
    task: &'a mut Task,
    id: Option<u64>,
}

impl Drop for TaskPoll<'_> {
    fn drop(&mut self) {
        let Some(id) = self.id else { return };
        with_thread(|thread| {
            thread.pause();
            if let Some((frame, polled, blocked)) = thread.close(id) {
                self.task.polled += polled;
                self.task.own.add(frame.own);
                self.task.suspended = frame.suspended;
                self.task.waits.merge(frame.waits);
                self.task.blocked += blocked;
            }
            for frame in &mut thread.open {
                let count = frame.suspended.0.get_or_insert_default();
                count.fetch_add(1, Ordering::Relaxed);
                self.task.around.push(Arc::clone(count));
            }
            self.task.since = thread.resume();
        });
    }
}

pub(crate) struct Running<'a, F> {
    future: Pin<&'a mut Option<F>>,
    task: Task,
}

impl<'a, F: Future> Running<'a, F> {
    pub(crate) fn new(name: &'static str, future: Pin<&'a mut Option<F>>) -> Self {
        Self {
            future,
            task: Task {
                name,
                since: Instant::now(),
                polled: Duration::ZERO,
                between: Duration::ZERO,
                covered: Duration::ZERO,
                own: Spent::default(),
                suspended: Suspended::default(),
                around: Vec::new(),
                waits: Waits::default(),
                blocked: Duration::ZERO,
            },
        }
    }

    pub(crate) fn poll(&mut self, cx: &mut Context<'_>) -> Poll<F::Output> {
        let _poll = self.task.poll();
        match self.future.as_mut().as_pin_mut() {
            Some(future) => future.poll(cx),
            None => Poll::Pending,
        }
    }
}

impl<F> Drop for Running<'_, F> {
    /// Drops the future as part of its own time. Futures cancelled inside it
    /// are then charged to it, not to whatever is around it.
    fn drop(&mut self) {
        let _poll = self.task.poll();
        self.future.set(None);
    }
}
