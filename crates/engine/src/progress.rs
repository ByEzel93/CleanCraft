//! How far a piece of work has come, and whether it was asked to stop.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

#[derive(Debug, Default)]
pub struct Progress {
    total: AtomicUsize,
    done: AtomicUsize,
    stopped: Arc<AtomicBool>,
    /// Which part of a longer piece of work it is at.
    turn: AtomicUsize,
    /// The name of what is being looked at.
    sight: Mutex<String>,
}

impl Progress {
    /// Says how many steps there will be.
    pub fn expect(&self, total: usize) {
        self.total.store(total, Relaxed);
    }
    /// Some steps are only known once the work has begun.
    pub fn expect_more(&self, steps: usize) {
        self.total.fetch_add(steps, Relaxed);
    }
    /// For work next to this one: it counts for itself, but stops when this stops.
    pub fn aside(&self) -> Self {
        Self { stopped: Arc::clone(&self.stopped), ..Self::default() }
    }
    /// Begins the next part of a longer piece of work, which counts its own steps.
    pub fn begin(&self, turn: usize, total: usize) {
        self.done.store(0, Relaxed);
        self.expect(total);
        self.turn.store(turn, Relaxed);
    }
    pub fn turn(&self) -> usize {
        self.turn.load(Relaxed)
    }
    /// Says what is being looked at. Only for the eye, so nobody waits for a turn to say it.
    pub fn look_at(&self, name: &str) {
        if let Ok(mut sight) = self.sight.try_lock() {
            sight.clear();
            sight.push_str(name);
        }
    }
    pub fn sight(&self) -> String {
        self.sight.lock().map(|s| s.clone()).unwrap_or_default()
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
