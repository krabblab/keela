//! How much memory the values of a program take.
//!
//! Every value that takes some carries a `Charge`, which gives it back when the value goes. So the
//! sum is exact, and a limit ends the program with an error before the system has to.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug)]
pub(crate) struct Meter {
    used: AtomicUsize,
    peak: AtomicUsize,
    limit: usize,
}

/// Memory that something takes for as long as it lives.
#[derive(Debug)]
pub(crate) struct Charge {
    meter: Arc<Meter>,
    bytes: usize,
}

impl Meter {
    pub fn new(limit: usize) -> Self {
        Self { used: AtomicUsize::new(0), peak: AtomicUsize::new(0), limit }
    }

    pub fn used(&self) -> usize {
        self.used.load(Ordering::Relaxed)
    }

    pub fn peak(&self) -> usize {
        self.peak.load(Ordering::Relaxed)
    }

    pub fn limit(&self) -> usize {
        self.limit
    }

    /// Whether so much more is still allowed.
    pub fn has_room(&self, bytes: usize) -> bool {
        self.used().checked_add(bytes).is_some_and(|sum| sum <= self.limit)
    }

    fn take(&self, bytes: usize) {
        let used = self.used.fetch_add(bytes, Ordering::Relaxed) + bytes;

        self.peak.fetch_max(used, Ordering::Relaxed);
    }
}

impl Charge {
    /// Takes memory without asking whether there is room, which whoever calls this did.
    pub fn new(meter: &Arc<Meter>, bytes: usize) -> Self {
        meter.take(bytes);

        Self { meter: meter.clone(), bytes }
    }

    pub fn grow(&mut self, bytes: usize) {
        self.meter.take(bytes);
        self.bytes += bytes;
    }
}

impl Drop for Charge {
    fn drop(&mut self) {
        self.meter.used.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}
