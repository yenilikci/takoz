//! Records scopes and futures, one map per thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use crate::clock;
use crate::report::{Stats, Totals, WaitReason, Waits};
#[cfg(windows)]
use crate::sampler::Probe;

/// Finding out what a thread waits for works only on Windows so far.
#[cfg(not(windows))]
struct Probe;

#[cfg(not(windows))]
impl Probe {
    fn new() -> Self {
        Self
    }

    #[allow(clippy::unused_self, reason = "the same calls as on Windows")]
    fn take(&self, _open: bool) -> Waits {
        Waits::default()
    }

    #[allow(clippy::unused_self, reason = "the same calls as on Windows")]
    fn may_have_waited(&self, _waits: &Waits) -> bool {
        true
    }
}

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
}

/// A scope that is open, or a future that is being polled.
struct Frame {
    id: u64,
    name: &'static str,
    wall: Instant,
    cpu: Duration,
    waits: Waits,
    children: Spent,
    /// Whether this is one poll of a future.
    poll: bool,
    /// Time off the CPU in the frames that were inside this one.
    inner_idle: Duration,
    /// Time this frame itself blocked the async runtime.
    blocked: Duration,
}

#[derive(Clone, Copy, Default)]
struct Spent {
    wall: Duration,
    cpu: Duration,
    /// Time between the polls of a future.
    suspended: Duration,
}

impl Spent {
    fn add(&mut self, other: Self) {
        self.wall += other.wall;
        self.cpu += other.cpu;
        self.suspended += other.suspended;
    }
}

impl ThreadState {
    fn new() -> Self {
        // The first call may calibrate the clock; keep that out of the scope.
        clock::thread_cpu_time();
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
        }
    }

    fn open(&mut self, name: &'static str, poll: bool) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.open.reserve(1);
        self.collect_waits(true);
        // Wall time starts before and ends after CPU time, so CPU <= wall.
        let wall = Instant::now();
        self.open.push(Frame {
            id,
            name,
            wall,
            cpu: clock::thread_cpu_time(),
            waits: Waits::default(),
            children: Spent::default(),
            poll,
            inner_idle: Duration::ZERO,
            blocked: Duration::ZERO,
        });
        id
    }

    /// Moves the waits seen so far into the innermost frame. Call it before
    /// that frame changes; `open` says whether there is one afterwards.
    fn collect_waits(&mut self, open: bool) {
        let waits = self.probe.take(open);
        if let Some(frame) = self.open.last_mut() {
            frame.waits.merge(waits);
        }
    }

    /// Closes a frame. Returns its index, what it spent and what its children did.
    fn close(&mut self, id: u64) -> Option<(usize, Frame, Spent)> {
        let cpu = clock::thread_cpu_time();
        let wall = Instant::now();
        // By id, not by popping: guards can be dropped in any order.
        let index = self.open.iter().rposition(|frame| frame.id == id)?;
        self.collect_waits(self.open.len() > 1);
        let mut frame = self.open.remove(index);
        let spent = Spent {
            wall: wall - frame.wall,
            cpu: cpu.saturating_sub(frame.cpu),
            suspended: Duration::ZERO,
        };
        let idle = spent.wall.saturating_sub(spent.cpu);
        let outer = &mut self.open[..index];
        let in_poll = frame.poll || outer.iter().any(|outer| outer.poll);
        if let Some(parent) = outer.last_mut() {
            parent.inner_idle += idle;
        }
        let own_idle = idle.saturating_sub(frame.inner_idle);
        if in_poll && own_idle >= BLOCKED && self.probe.may_have_waited(&frame.waits) {
            frame.blocked = own_idle;
        }
        Some((index, frame, spent))
    }

    /// Adds one finished call; `parent` is the index of the frame around it.
    fn record(
        &mut self,
        parent: Option<usize>,
        name: &'static str,
        spent: Spent,
        children: Spent,
        waits: Waits,
        blocked: Duration,
    ) {
        if let Some(parent) = parent.and_then(|index| self.open.get_mut(index)) {
            parent.children.add(spent);
        }
        // A recursive call is already inside the total of the outer one.
        let recursive = self.open.iter().any(|outer| outer.name == name);
        let call = Totals {
            calls: 1,
            total: if recursive {
                Duration::ZERO
            } else {
                spent.wall
            },
            max: spent.wall,
            self_time: spent.wall.saturating_sub(children.wall),
            self_cpu: spent.cpu.saturating_sub(children.cpu),
            waits,
            blocked,
        };
        add(lock(&self.stats).entry(name).or_default(), call);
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

fn add(into: &mut Totals, from: Totals) {
    into.calls += from.calls;
    into.total += from.total;
    into.max = into.max.max(from.max);
    into.self_time += from.self_time;
    into.self_cpu += from.self_cpu;
    into.waits.merge(from.waits);
    into.blocked += from.blocked;
}

fn merge(into: &mut Stats, from: &Stats) {
    for (name, totals) in from {
        add(into.entry(name).or_default(), *totals);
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
        Self(with_thread(|thread| thread.open(name, false)))
    }
}

impl Drop for ScopeId {
    fn drop(&mut self) {
        let Some(id) = self.0 else { return };
        with_thread(|thread| {
            if let Some((index, frame, spent)) = thread.close(id) {
                let parent = index.checked_sub(1);
                thread.record(
                    parent,
                    frame.name,
                    spent,
                    frame.children,
                    frame.waits,
                    frame.blocked,
                );
            }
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

/// What a future has used so far. It may be polled on several threads, so this
/// travels with the future. Dropping it records the call.
struct Task {
    name: &'static str,
    start: Instant,
    polled: Spent,
    children: Spent,
    waits: Waits,
    blocked: Duration,
}

impl Task {
    fn poll(&mut self) -> TaskPoll<'_> {
        let id = with_thread(|thread| thread.open(self.name, true));
        TaskPoll { task: self, id }
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        let wall = self.start.elapsed();
        let spent = Spent {
            wall,
            cpu: self.polled.cpu,
            suspended: wall.saturating_sub(self.polled.wall),
        };
        let suspended = spent.suspended.saturating_sub(self.children.suspended);
        self.waits.add(WaitReason::Async, suspended);
        with_thread(|thread| {
            let parent = thread.open.len().checked_sub(1);
            thread.record(
                parent,
                self.name,
                spent,
                self.children,
                self.waits,
                self.blocked,
            );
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
        if let Some((_, frame, spent)) = with_thread(|thread| thread.close(id)).flatten() {
            self.task.polled.add(spent);
            self.task.children.add(frame.children);
            self.task.waits.merge(frame.waits);
            self.task.blocked += frame.blocked;
        }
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
                start: Instant::now(),
                polled: Spent::default(),
                children: Spent::default(),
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
