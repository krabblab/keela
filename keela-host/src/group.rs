//! A command with everything that it starts, so that all of it can be stopped.

use std::time::Duration;

#[cfg(unix)]
mod kin;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub(crate) use unix::{Group, watch};
#[cfg(windows)]
pub(crate) use windows::{Group, watch};

/// How a command is held.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Hold {
    /// How many bytes of memory it can have.
    pub memory: Option<u64>,
    /// Whether it is an agent. Those start commands that leave the group, and need longer to end by themselves.
    pub is_agent: bool,
}

impl Hold {
    /// How long it gets to end by itself after it was asked to.
    pub fn patience(self) -> Duration {
        Duration::from_secs(if self.is_agent { 10 } else { 2 })
    }
}
