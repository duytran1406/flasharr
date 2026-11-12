//! Scripting and recording helpers shared by the fakes.

use std::{
    collections::VecDeque,
    sync::{Mutex, MutexGuard, PoisonError},
};

use crate::domain::CoreError;

/// Locks a mutex, keeping the data if another thread panicked while holding it.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The error a fake returns when a test did not script a result it needs.
pub(crate) fn nothing_scripted(what: &str) -> CoreError {
    CoreError::unavailable(format!("fake: no result scripted for {what}"))
}

/// Values a fake hands out: queued ones first, one per call, then the default.
pub struct Script<T> {
    queue: Mutex<VecDeque<T>>,
    fallback: Mutex<Option<T>>,
}

impl<T> Default for Script<T> {
    fn default() -> Self {
        Self {
            queue: Mutex::new(VecDeque::new()),
            fallback: Mutex::new(None),
        }
    }
}

impl<T: Clone> Script<T> {
    /// An empty script with no default.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues a value for exactly one call.
    pub fn push(&self, value: T) {
        lock(&self.queue).push_back(value);
    }

    /// The value every call gets once the queue is empty.
    pub fn set_default(&self, value: T) {
        *lock(&self.fallback) = Some(value);
    }

    /// The next queued value, else the default, else `None`.
    pub fn next(&self) -> Option<T> {
        let queued = lock(&self.queue).pop_front();
        queued.or_else(|| lock(&self.fallback).clone())
    }

    /// How many queued values are left.
    pub fn pending(&self) -> usize {
        lock(&self.queue).len()
    }
}

/// The arguments of every call a fake received, in order.
pub struct Recorder<T> {
    calls: Mutex<Vec<T>>,
}

impl<T> Default for Recorder<T> {
    fn default() -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl<T: Clone> Recorder<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one call.
    pub fn record(&self, call: T) {
        lock(&self.calls).push(call);
    }

    /// Every call so far.
    pub fn calls(&self) -> Vec<T> {
        lock(&self.calls).clone()
    }

    pub fn count(&self) -> usize {
        lock(&self.calls).len()
    }

    pub fn last(&self) -> Option<T> {
        lock(&self.calls).last().cloned()
    }

    pub fn clear(&self) {
        lock(&self.calls).clear();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn queued_values_come_first_then_the_default() {
        let script = Script::new();
        assert_eq!(script.next(), None::<u8>);
        script.push(1);
        script.push(2);
        script.set_default(9);
        assert_eq!(script.pending(), 2);
        let seen = [script.next(), script.next(), script.next(), script.next()];
        assert_eq!(seen, [Some(1), Some(2), Some(9), Some(9)]);
    }

    #[test]
    fn recorder_keeps_calls_in_order() {
        let recorder = Recorder::new();
        recorder.record("a");
        recorder.record("b");
        assert_eq!(recorder.calls(), vec!["a", "b"]);
        assert_eq!((recorder.count(), recorder.last()), (2, Some("b")));
        recorder.clear();
        assert_eq!(recorder.count(), 0);
    }

    #[test]
    fn a_poisoned_lock_still_yields_its_data() {
        let script = Arc::new(Script::new());
        script.push(5);
        let clone = Arc::clone(&script);
        let _ = std::thread::spawn(move || {
            let _guard = clone.queue.lock();
            panic!("poison the lock");
        })
        .join();
        assert!(script.queue.is_poisoned());
        assert_eq!(script.next(), Some(5));
    }
}
