//! How far a piece of work has come, and whether it was asked to stop.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

#[derive(Debug, Default)]
pub struct Progress {
    total: AtomicUsize,
    done: AtomicUsize,
    stopped: AtomicBool,
}

impl Progress {
    /// Says how many steps there will be.
    pub fn expect(&self, total: usize) {
        self.total.store(total, Relaxed);
    }
    pub fn step(&self) {
        self.done.fetch_add(1, Relaxed);
    }
    pub fn advance(&self, steps: usize) {
        self.done.fetch_add(steps, Relaxed);
    }
    /// Steps done and steps in all.
    pub fn steps(&self) -> (usize, usize) {
        (self.done.load(Relaxed), self.total.load(Relaxed))
    }
    pub fn stop(&self) {
        self.stopped.store(true, Relaxed);
    }
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Relaxed)
    }
}
