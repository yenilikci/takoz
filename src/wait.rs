//! Asks Windows what a thread is waiting for.
//!
//! It uses calls that Microsoft does not document in full. Each can fail
//! without harm: the wait then has no reason.
#![allow(
    unsafe_code,
    reason = "only the operating system knows why a thread waits"
)]

use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::null_mut;

use crate::report::WaitReason;

const THREAD_GET_CONTEXT: u32 = 0x0008;
const THREAD_QUERY_INFORMATION: u32 = 0x0040;
const THREAD_LAST_SYSTEM_CALL: i32 = 21;
const OBJECT_TYPE_INFORMATION: i32 = 2;
const THREAD_PRIORITY_TIME_CRITICAL: i32 = 15;

#[link(name = "kernel32")]
unsafe extern "system" {
    safe fn GetCurrentThread() -> *mut c_void;
    safe fn GetCurrentThreadId() -> u32;
    safe fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
    safe fn OpenThread(access: u32, inherit: i32, id: u32) -> *mut c_void;
    fn GetThreadIOPendingFlag(thread: *mut c_void, pending: *mut i32) -> i32;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationThread(
        thread: *mut c_void,
        class: i32,
        buffer: *mut c_void,
        length: u32,
        returned: *mut u32,
    ) -> i32;
    fn NtQueryObject(
        handle: *mut c_void,
        class: i32,
        buffer: *mut c_void,
        length: u32,
        returned: *mut u32,
    ) -> i32;
}

/// Lets the current thread run before others when the CPU is busy. If it fails,
/// the thread only runs later.
pub(crate) fn raise_priority() {
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
}

/// The system call a waiting thread is in.
#[repr(C)]
#[derive(Clone, Copy)]
struct SystemCall {
    first_argument: *mut c_void,
    number: u16,
    /// Only newer versions of Windows fill this in, and they ask for the space.
    wait_time: u64,
}

/// The start of `OBJECT_TYPE_INFORMATION`, and room for the text it points to.
#[repr(C)]
struct TypeName {
    bytes: u16,
    capacity: u16,
    text: *const u16,
    rest: [u64; 64],
}

#[derive(Debug)]
pub(crate) struct ThreadHandle(OwnedHandle);

impl ThreadHandle {
    pub(crate) fn current() -> Option<Self> {
        let access = THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION;
        let handle = OpenThread(access, 0, GetCurrentThreadId());
        // SAFETY: the handle was just opened, is not null, and only this owns it.
        (!handle.is_null()).then(|| Self(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }

    /// What the thread waits for, or `None` if it is running.
    pub(crate) fn wait_reason(&self) -> Option<WaitReason> {
        // The call fails for a thread that does not wait.
        let Some(call) = self.system_call() else {
            return self.io_pending().then_some(WaitReason::Io);
        };
        // Locks, channels and parking wait on an address in memory, the rest on
        // a handle. Handles are small, and window calls start at 0x1000.
        if call.first_argument.addr() > 0xFF_FFFF && call.number < 0x1000 {
            return Some(WaitReason::OtherThread);
        }
        let object = object_type(call.first_argument).unwrap_or_default();
        Some(match object.as_str() {
            "IRTimer" | "Timer" => WaitReason::Sleep,
            "Thread" => WaitReason::OtherThread,
            _ if self.io_pending() => WaitReason::Io,
            "Event" | "Semaphore" | "Mutant" => WaitReason::OtherThread,
            "IoCompletion" => WaitReason::Io,
            _ => WaitReason::Other,
        })
    }

    fn system_call(&self) -> Option<SystemCall> {
        let mut call = SystemCall {
            first_argument: null_mut(),
            number: 0,
            wait_time: 0,
        };
        let short = std::mem::offset_of!(SystemCall, wait_time);
        [size_of::<SystemCall>(), short]
            .into_iter()
            .find_map(|size| {
                // SAFETY: `call` is writable for `size` bytes and any bytes are a
                // valid `SystemCall`; the handle is open while `self` lives.
                let status = unsafe {
                    NtQueryInformationThread(
                        self.0.as_raw_handle(),
                        THREAD_LAST_SYSTEM_CALL,
                        (&raw mut call).cast(),
                        u32::try_from(size).ok()?,
                        null_mut(),
                    )
                };
                (status == 0).then_some(call)
            })
    }

    fn io_pending(&self) -> bool {
        let mut pending = 0;
        // SAFETY: `pending` is writable; the handle is open while `self` lives.
        let ok = unsafe { GetThreadIOPendingFlag(self.0.as_raw_handle(), &raw mut pending) };
        ok != 0 && pending != 0
    }
}

/// The kind of object behind a handle. The handle belongs to another thread,
/// which may close it at any time; the call then fails.
fn object_type(handle: *mut c_void) -> Option<String> {
    let mut name = TypeName {
        bytes: 0,
        capacity: 0,
        text: null_mut(),
        rest: [0; 64],
    };
    // SAFETY: `name` is writable for its whole size and any bytes are valid.
    let status = unsafe {
        NtQueryObject(
            handle,
            OBJECT_TYPE_INFORMATION,
            (&raw mut name).cast(),
            u32::try_from(size_of::<TypeName>()).ok()?,
            null_mut(),
        )
    };
    if status != 0 || name.text.is_null() {
        return None;
    }
    // SAFETY: on success `text` points to `bytes` bytes inside `name`.
    let text = unsafe { std::slice::from_raw_parts(name.text, usize::from(name.bytes) / 2) };
    Some(String::from_utf16_lossy(text))
}
