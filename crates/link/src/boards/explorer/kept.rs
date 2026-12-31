//! Answers kept to give the next one faster.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// As many answers as fit. The one not asked for the longest makes room.
#[derive(Debug)]
pub(super) struct Kept<K, V> {
    /// The most bytes they take, and how many one of them does.
    room: usize,
    size: fn(&V) -> usize,
    answers: Mutex<Answers<K, V>>,
}

#[derive(Debug)]
struct Answers<K, V> {
    /// Each with when it was last asked for.
    each: HashMap<K, (Arc<V>, u64)>,
    asks: u64,
    size: usize,
}

/// All of them, for what there are only a few of.
impl<K, V> Default for Kept<K, V> {
    fn default() -> Self {
        Self::within(usize::MAX, |_| 0)
    }
}

impl<K, V> Kept<K, V> {
    pub fn within(room: usize, size: fn(&V) -> usize) -> Self {
        let answers = Answers {
            each: HashMap::new(),
            asks: 0,
            size: 0,
        };
        Self {
            room,
            size,
            answers: Mutex::new(answers),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Answers<K, V>> {
        // It only ever holds whole answers.
        self.answers.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<K: Clone + Eq + Hash, V> Kept<K, V> {
    /// The answer to `key`, worked out if it isn't kept. That may ask for others here.
    pub fn get(&self, key: K, answer: impl FnOnce(&K) -> V) -> Arc<V> {
        if let Some(kept) = self.lock().find(&key) {
            return kept;
        }
        let answer = Arc::new(answer(&key));
        self.keep(key, answer.clone());
        answer
    }

    fn keep(&self, key: K, answer: Arc<V>) {
        let mut answers = self.lock();
        answers.size += (self.size)(&answer);
        let now = answers.asks;
        let before = answers.each.insert(key, (answer, now));
        answers.size -= before.map_or(0, |(same, _)| (self.size)(&same));
        while answers.size > self.room
            && let Some(oldest) = answers.drop_oldest()
        {
            answers.size -= (self.size)(&oldest);
        }
    }
}

impl<K: Clone + Eq + Hash, V> Answers<K, V> {
    fn find(&mut self, key: &K) -> Option<Arc<V>> {
        self.asks += 1;
        let (answer, last) = self.each.get_mut(key)?;
        *last = self.asks;
        Some(answer.clone())
    }

    fn drop_oldest(&mut self) -> Option<Arc<V>> {
        let (oldest, _) = self.each.iter().min_by_key(|(_, (_, last))| *last)?;
        let oldest = oldest.clone();
        self.each.remove(&oldest).map(|(answer, _)| answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_not_asked_for_the_longest_makes_room() {
        let kept = Kept::within(10, |answer: &usize| *answer);
        let ask = |key: usize| {
            let mut kept_already = true;
            kept.get(key, |&key| {
                kept_already = false;
                key
            });
            kept_already
        };
        assert_eq!([3, 4, 3].map(ask), [false, false, true]);
        // 3, 4 and 5 are more than fit, and 4 was asked for before 3.
        assert_eq!([5, 3, 5, 4].map(ask), [false, true, true, false]);
    }
}
