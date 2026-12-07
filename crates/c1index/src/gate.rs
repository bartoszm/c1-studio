//! A gate that lets so many through at once, and a lock a panic does not spoil: for work
//! that holds a decoded image in memory (thumbnails, previews), so only a few run together.

use std::sync::{Condvar, Mutex, MutexGuard};

/// Lets `limit` through at once; the rest wait.
pub(crate) struct Gate {
    pub(crate) free: Mutex<usize>,
    freed: Condvar,
}

/// A place through a [`Gate`], given back when dropped, a panic included.
pub(crate) struct Turn<'a>(&'a Gate);

impl Gate {
    pub(crate) fn new(limit: usize) -> Self {
        Self { free: Mutex::new(limit.max(1)), freed: Condvar::new() }
    }

    pub(crate) fn enter(&self) -> Turn<'_> {
        let mut free = lock(&self.free);
        while *free == 0 {
            free = self.freed.wait(free).unwrap_or_else(|e| e.into_inner());
        }
        *free -= 1;
        Turn(self)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *lock(&self.0.free) += 1;
        self.0.freed.notify_one();
    }
}

/// A lock that a panic elsewhere does not spoil: what it guards is always left whole.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
