//! Locks that outlast a panic: a thread that panicked while holding one leaves the data as it
//! was, and the rest of the app carries on with it instead of panicking too.

use std::sync::{Condvar, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lets go of the lock until `heard` is notified, or `for_long` has passed.
pub fn wait<'a, T>(
    heard: &Condvar,
    held: MutexGuard<'a, T>,
    for_long: Duration,
) -> MutexGuard<'a, T> {
    match heard.wait_timeout(held, for_long) {
        Ok((held, _)) => held,
        Err(e) => e.into_inner().0,
    }
}

pub fn read<T>(l: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    l.read().unwrap_or_else(|e| e.into_inner())
}

pub fn write<T>(l: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    l.write().unwrap_or_else(|e| e.into_inner())
}
