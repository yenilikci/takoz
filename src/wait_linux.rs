//! Asks Linux what a thread is waiting for.
//!
//! `/proc` shows the system call that a waiting thread is in. A process may
//! always read this about its own threads. Where the file does not exist, as in
//! some sandboxes, waits have no reason.

use std::fs::File;
use std::os::unix::fs::FileExt;

use crate::report::WaitReason;

/// `/proc/thread-self/syscall`, which stays tied to the thread that opened it.
#[derive(Debug)]
pub(crate) struct ThreadHandle(File);

impl ThreadHandle {
    pub(crate) fn current() -> Option<Self> {
        let file = File::open("/proc/thread-self/syscall").ok()?;
        // Opening it works even where reading it is not allowed.
        file.read_at(&mut [0; 8], 0).ok()?;
        Some(Self(file))
    }

    /// What the thread waits for, or `None` if it is running.
    pub(crate) fn wait_reason(&self) -> Option<WaitReason> {
        let mut line = [0; 32];
        let length = self.0.read_at(&mut line, 0).ok()?;
        reason(std::str::from_utf8(line.get(..length)?).ok()?)
    }
}

/// The line is `running`, or starts with the number of the system call. That is
/// -1 for a thread that waits outside of one, such as for a page of memory.
fn reason(line: &str) -> Option<WaitReason> {
    let number: libc::c_long = line.split_whitespace().next()?.parse().ok()?;
    Some(match number {
        libc::SYS_nanosleep | libc::SYS_clock_nanosleep => WaitReason::Sleep,
        // Locks, channels, condition variables, parking and joins.
        libc::SYS_futex | libc::SYS_futex_waitv => WaitReason::OtherThread,
        libc::SYS_read
        | libc::SYS_readv
        | libc::SYS_pread64
        | libc::SYS_preadv
        | libc::SYS_write
        | libc::SYS_writev
        | libc::SYS_pwrite64
        | libc::SYS_pwritev
        | libc::SYS_recvfrom
        | libc::SYS_recvmsg
        | libc::SYS_recvmmsg
        | libc::SYS_sendto
        | libc::SYS_sendmsg
        | libc::SYS_sendmmsg
        | libc::SYS_accept
        | libc::SYS_accept4
        | libc::SYS_connect
        | libc::SYS_ppoll
        | libc::SYS_pselect6
        | libc::SYS_epoll_pwait
        | libc::SYS_openat
        | libc::SYS_fsync
        | libc::SYS_fdatasync
        | libc::SYS_sendfile
        | libc::SYS_splice
        | libc::SYS_copy_file_range
        | libc::SYS_io_uring_enter => WaitReason::Io,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_poll | libc::SYS_select | libc::SYS_epoll_wait | libc::SYS_open => WaitReason::Io,
        _ => WaitReason::Other,
    })
}

/// Linux runs a thread that slept soon after it wakes up, and a higher priority
/// needs special rights.
pub(crate) fn raise_priority() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_line_from_proc() {
        let futex = format!(
            "{} 0x7f12 0x80 0x0 0x0 0x0 0x0 0x7ffc 0x7f13\n",
            libc::SYS_futex
        );
        assert_eq!(reason(&futex), Some(WaitReason::OtherThread));
        assert_eq!(reason("running\n"), None);
        assert_eq!(reason("-1 0x7ffc 0x7f13\n"), Some(WaitReason::Other));
        assert_eq!(reason(""), None);
    }
}
