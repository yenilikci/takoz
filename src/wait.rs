//! For systems where takoz cannot find out what a thread waits for.

use std::convert::Infallible;

use crate::report::WaitReason;

#[derive(Debug)]
pub(crate) struct ThreadHandle(Infallible);

impl ThreadHandle {
    pub(crate) fn current() -> Option<Self> {
        None
    }

    pub(crate) fn wait_reason(&self) -> Option<WaitReason> {
        match self.0 {}
    }
}

pub(crate) fn raise_priority() {}
