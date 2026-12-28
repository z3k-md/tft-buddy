//! Threads the app can do without: one that won't start is logged, and the rest carries on.

/// Runs `work` on a thread of its own called `name`; `what` is what it does, for the log if it
/// can't start. Returns whether it did.
pub fn spawn(name: &str, what: &str, work: impl FnOnce() + Send + 'static) -> bool {
    let spawned = std::thread::Builder::new().name(name.into()).spawn(work);
    if let Err(e) = &spawned {
        log::warn!("couldn't start {what}: {e}");
    }
    spawned.is_ok()
}
