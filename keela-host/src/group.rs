//! A command with everything that it starts, so that all of it can be stopped.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub(crate) use unix::{Group, watch};
#[cfg(windows)]
pub(crate) use windows::{Group, watch};
