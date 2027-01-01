//! Keeps a panic in what the shop thread calls from ending the thread.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use crate::status::Shared;

/// Something whose panic mustn't stop the reads. [`Guarded::call`] is the only way to it.
pub struct Guarded<T> {
    inner: T,
    /// What the player is told panicked. Where it did is in the log.
    name: &'static str,
    shared: Arc<Shared>,
    /// A panic was reported: once is enough.
    warned: bool,
}

impl<T> Guarded<T> {
    pub fn new(inner: T, name: &'static str, shared: &Arc<Shared>) -> Self {
        Self {
            inner,
            name,
            shared: shared.clone(),
            warned: false,
        }
    }

    /// `None` when it panicked.
    pub fn call<R>(&mut self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        let called = catch_unwind(AssertUnwindSafe(|| f(&mut self.inner))).ok();
        if called.is_none() && !std::mem::replace(&mut self.warned, true) {
            self.shared.error(format!("{} panicked", self.name));
        }
        called
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsStore;

    #[test]
    fn a_panic_is_told_once_and_the_next_call_still_goes_through() {
        let settings = SettingsStore::open("unsaved.json".into());
        let shared = Arc::new(Shared::new(settings));
        let mut guarded = Guarded::new(0, "the count", &shared);
        assert_eq!(guarded.call(|_| -> u8 { panic!("a bad read") }), None);
        let told = |shared: &Shared| shared.status().last_error.map(|e| e.message);
        assert_eq!(told(&shared).as_deref(), Some("the count panicked"));
        shared.error("something since");
        assert_eq!(guarded.call(|_| -> u8 { panic!("another") }), None);
        assert_eq!(told(&shared).as_deref(), Some("something since"));
        assert_eq!(guarded.call(|count| *count + 1), Some(1));
    }
}
