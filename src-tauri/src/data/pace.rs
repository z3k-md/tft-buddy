//! How often a server is asked for newer data.

use std::time::Duration;

/// When to ask again: so often while the server answers, and sooner when it didn't, so an app
/// started before the network was there has its data soon after it is.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    every: Duration,
    /// After a first failure. Each one more in a row doubles it.
    retry: Duration,
    failures: u32,
}

impl Pace {
    pub const fn every(every: Duration) -> Self {
        Self {
            every,
            retry: Duration::from_secs(15),
            failures: 0,
        }
    }

    #[cfg(test)]
    pub fn retrying_after(self, retry: Duration) -> Self {
        Self { retry, ..self }
    }

    /// How long to wait, now that it `answered` or didn't.
    pub fn next(&mut self, answered: bool) -> Duration {
        if answered {
            self.failures = 0;
            return self.every;
        }
        let times = 2u32.saturating_pow(self.failures);
        self.failures += 1;
        self.retry.saturating_mul(times).min(self.every)
    }

    /// Another server is asked from here on.
    pub fn start_over(&mut self) {
        self.failures = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_is_tried_again_soon_and_later_each_time() {
        let mut pace = Pace::every(Duration::from_secs(600));
        let mut waits = |answers: &[bool]| -> Vec<u64> {
            answers.iter().map(|&a| pace.next(a).as_secs()).collect()
        };
        let failed = [15, 30, 60, 120, 240, 480, 600, 600];
        assert_eq!(waits(&[false; 8]), failed);
        assert_eq!(waits(&[true, false, false]), [600, 15, 30]);
    }
}
