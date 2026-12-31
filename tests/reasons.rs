//! What the system says a thread waits for, for each way to wait in the standard
//! library.
#![cfg(any(windows, target_os = "linux"))]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Condvar, Mutex, PoisonError, RwLock, mpsc};
use std::thread;
use std::time::Duration;

use takoz::WaitReason;

const WAIT: Duration = Duration::from_millis(150);

fn reason(name: &'static str, wait: impl FnOnce()) -> Option<WaitReason> {
    {
        let _scope = takoz::scope(name);
        wait();
    }
    let report = takoz::report();
    let stats = report.scopes().iter().find(|scope| scope.name() == name);
    stats.expect("scope is in the report").wait_reason()
}

/// Runs `release` on another thread after a while.
fn later<'scope>(
    threads: &'scope thread::Scope<'scope, '_>,
    release: impl FnOnce() + Send + 'scope,
) {
    threads.spawn(move || {
        thread::sleep(WAIT);
        release();
    });
}

#[test]
fn sleeping() {
    assert_eq!(
        reason("sleep", || thread::sleep(WAIT)),
        Some(WaitReason::Sleep)
    );
    let short = || (0..75).for_each(|_| thread::sleep(Duration::from_millis(1)));
    assert_eq!(reason("short sleeps", short), Some(WaitReason::Sleep));
}

#[test]
fn locks() {
    let (mutex, rwlock) = (Mutex::new(()), RwLock::new(()));
    let (held, ready) = mpsc::channel();
    thread::scope(|threads| {
        threads.spawn(|| {
            let _guard = mutex.lock();
            held.send(()).unwrap();
            thread::sleep(WAIT);
        });
        ready.recv().unwrap();
        let wait = || drop(mutex.lock().unwrap_or_else(PoisonError::into_inner));
        assert_eq!(reason("mutex", wait), Some(WaitReason::OtherThread));
        threads.spawn(|| {
            let _guard = rwlock.write();
            held.send(()).unwrap();
            thread::sleep(WAIT);
        });
        ready.recv().unwrap();
        let wait = || drop(rwlock.read().unwrap_or_else(PoisonError::into_inner));
        assert_eq!(reason("rwlock", wait), Some(WaitReason::OtherThread));
    });
}

#[test]
fn other_threads() {
    let (sender, receiver) = mpsc::channel();
    let (flag, changed) = (Mutex::new(false), Condvar::new());
    thread::scope(|threads| {
        later(threads, move || sender.send(()).unwrap());
        let wait = || receiver.recv().unwrap();
        assert_eq!(reason("channel", wait), Some(WaitReason::OtherThread));

        later(threads, || {
            *flag.lock().unwrap() = true;
            changed.notify_all();
        });
        let wait = || drop(changed.wait_while(flag.lock().unwrap(), |done| !*done));
        assert_eq!(reason("condvar", wait), Some(WaitReason::OtherThread));

        let sleeper = threads.spawn(|| thread::sleep(WAIT));
        let wait = || sleeper.join().unwrap();
        assert_eq!(reason("join", wait), Some(WaitReason::OtherThread));
    });
}

#[test]
fn sockets() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::scope(|threads| {
        later(threads, move || {
            let mut stream = TcpStream::connect(address).unwrap();
            thread::sleep(WAIT);
            stream.write_all(b"x").unwrap();
        });
        let mut stream = None;
        let wait = || stream = Some(listener.accept().unwrap().0);
        assert_eq!(reason("accept", wait), Some(WaitReason::Io));
        let wait = || stream.unwrap().read_exact(&mut [0]).unwrap();
        assert_eq!(reason("receive", wait), Some(WaitReason::Io));
    });
}

#[test]
fn cpu_work_has_no_reason_in_the_table() {
    reason("busy", || {
        let start = std::time::Instant::now();
        while start.elapsed() < WAIT {
            std::hint::spin_loop();
        }
    });
    let table = takoz::report().to_string();
    let line = table.lines().find(|line| line.starts_with("busy")).unwrap();
    assert!(!line.contains("waiting"), "{line}");
}

#[test]
fn each_scope_gets_its_own_waits() {
    let mut inner = None;
    let outer = reason("outer wait", || {
        thread::sleep(WAIT);
        inner = reason("inner wait", || {
            thread::spawn(|| thread::sleep(WAIT * 2)).join().unwrap();
        });
    });
    assert_eq!(inner, Some(WaitReason::OtherThread));
    assert_eq!(outer, Some(WaitReason::Sleep));
}

#[test]
fn the_sampler_wakes_up_again() {
    // Long enough for it to stop, unless other tests keep it busy.
    thread::sleep(Duration::from_millis(400));
    assert_eq!(
        reason("after a pause", || thread::sleep(WAIT)),
        Some(WaitReason::Sleep)
    );
}
