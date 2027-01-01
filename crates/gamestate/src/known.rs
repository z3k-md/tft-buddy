//! What the game state knows of one field: the last value it trusts, and how the field looks now.
//!
//! A pipeline's reading is what one cut showed, and a cut often shows nothing: a tooltip lies over
//! the gold, or a fight hides the bench. So a good value stands until a new cut gives good reason
//! to change it. [`Known`] keeps that value with when it was last confirmed and when it last
//! changed, and says apart from it whether the field is in sight now ([`Visibility`]). Take the value
//! ([`Known::value`]) for "the last we know", and [`Known::now`] for "what the screen shows now".
//!
//! A change the game could have made is taken at once. One it couldn't ([`Rule::plausible`]) is
//! doubted: the trusted value stands until the next read that makes a value agrees with the new
//! one. Two agreeing reads win over any rule, so a wrong value that was trusted first is put
//! right as soon as the field is read right twice.

use serde::Serialize;
use ts_rs::TS;

use crate::state::Field;

/// How a field looked in the newest cut its lane took.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// On screen, showing the trusted value.
    Seen,
    /// On screen, reading as a value that doesn't follow from the trusted one: it waits for a
    /// second read ([`Known::doubt`]).
    Doubted,
    /// There, but nothing could be made of it.
    Unreadable,
    /// Nothing there to read: off screen, or covered.
    #[default]
    Hidden,
}

/// A value read once that doesn't follow from the trusted one.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Doubt<T> {
    pub value: T,
    /// The capture time of the cut it was read from, Unix ms.
    pub t_ms: u64,
}

/// One field as the game state knows it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Known<T> {
    /// The last trusted value, held while the field is out of sight; `None` until there is one.
    pub value: Option<T>,
    /// The capture time of the newest cut that showed the value, read or skipped as unchanged,
    /// Unix ms; 0 without a value.
    pub confirmed_ms: u64,
    /// The capture time of the first cut that showed the value, Unix ms; 0 without a value.
    pub changed_ms: u64,
    /// As of the newest cut the field's lane took. A lane that stops taking cuts leaves it as it
    /// was, so what must be current checks the time too ([`Known::fresh`]).
    pub sight: Visibility,
    /// The text recognized in the newest read, for debugging; empty when there was none, and for
    /// the regions that don't keep theirs (the shop, the player list, the board).
    pub raw: String,
    /// A value read once and not trusted yet.
    pub doubt: Option<Doubt<T>>,
}

impl<T> Default for Known<T> {
    fn default() -> Self {
        Self {
            value: None,
            confirmed_ms: 0,
            changed_ms: 0,
            sight: Visibility::default(),
            raw: String::new(),
            doubt: None,
        }
    }
}

/// How a field's values are compared.
pub struct Rule<T> {
    /// Two reads show the same value.
    pub same: fn(&T, &T) -> bool,
    /// The game could have gone from the first value to the second between two reads.
    pub plausible: fn(&T, &T) -> bool,
}

impl<T> Known<T> {
    /// The value, if the newest cut showed it.
    pub fn now(&self) -> Option<&T> {
        self.value
            .as_ref()
            .filter(|_| self.sight == Visibility::Seen)
    }

    /// The value, if the newest cut showed it and was captured less than `within_ms` ago: a lane
    /// that is stuck, or a capture that stopped, shows nothing.
    pub fn fresh(&self, now_ms: u64, within_ms: u64) -> Option<&T> {
        self.now()
            .filter(|_| now_ms.saturating_sub(self.confirmed_ms) < within_ms)
    }

    /// Takes in a read of a cut captured at `t_ms`: `None` when there was nothing to read. Says
    /// whether it left the field in doubt.
    pub(crate) fn read(&mut self, read: Option<Field<T>>, t_ms: u64, rule: &Rule<T>) -> bool {
        match read {
            None => self.lost(Visibility::Hidden),
            Some(Field { value: None, raw }) => {
                self.lost(Visibility::Unreadable);
                self.raw = raw;
            }
            Some(Field {
                value: Some(value),
                raw,
            }) => {
                self.raw = raw;
                self.take(value, t_ms, rule);
            }
        }
        self.sight == Visibility::Doubted
    }

    /// The newest cut gave no value. The trusted one stands, and so does a doubt: the next read
    /// that makes a value settles it.
    pub(crate) fn lost(&mut self, sight: Visibility) {
        self.sight = sight;
        self.raw = String::new();
    }

    fn take(&mut self, value: T, t_ms: u64, rule: &Rule<T>) {
        let doubt = self.doubt.take();
        let unchanged = self.value.as_ref().is_some_and(|v| (rule.same)(v, &value));
        if !unchanged {
            // The same frame read twice is still one look at it.
            let seconded = doubt.filter(|d| d.t_ms != t_ms && (rule.same)(&d.value, &value));
            let follows = self
                .value
                .as_ref()
                .is_none_or(|v| (rule.plausible)(v, &value));
            if !follows && seconded.is_none() {
                self.sight = Visibility::Doubted;
                self.doubt = Some(Doubt { value, t_ms });
                return;
            }
            self.changed_ms = seconded.map_or(t_ms, |d| d.t_ms);
        }
        // Taken even when it's the same: a board's units keep the pixels they were last seen at.
        self.value = Some(value);
        self.confirmed_ms = t_ms;
        self.sight = Visibility::Seen;
    }

    /// A cut captured at `t_ms` looks the same as the last one read: it shows what that one did.
    pub(crate) fn still(&mut self, t_ms: u64) {
        if self.sight == Visibility::Seen {
            self.confirmed_ms = t_ms;
        }
    }

    /// Forgets the value unless it's in sight, for one that moves on by itself: held, it would
    /// be wrong within a second.
    pub(crate) fn drop_unseen(&mut self) {
        if self.sight != Visibility::Seen {
            self.value = None;
            self.confirmed_ms = 0;
            self.changed_ms = 0;
        }
    }
}

/// When a field last changed, and since when it has been read as something not trusted yet, if it
/// has: by capture time, Unix ms, the first 0 without a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Since {
    pub changed_ms: u64,
    pub doubt_ms: Option<u64>,
}

/// What a reading did to a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Same,
    /// It has another value.
    Changed,
    /// It was read as something not trusted yet.
    Doubted,
    /// What was doubted is trusted now: it was first read from the frame of then, Unix ms.
    Seconded(u64),
}

impl Since {
    /// What happened since it was `was`.
    pub fn after(&self, was: &Self) -> Outcome {
        let changed = self.changed_ms > 0 && self.changed_ms != was.changed_ms;
        // A value taken at its second reading counts from the first.
        match was.doubt_ms {
            Some(first) if changed && self.changed_ms == first => Outcome::Seconded(first),
            _ if changed => Outcome::Changed,
            _ if self.doubt_ms.is_some() && self.doubt_ms != was.doubt_ms => Outcome::Doubted,
            _ => Outcome::Same,
        }
    }
}

impl<T> From<&Known<T>> for Since {
    fn from(field: &Known<T>) -> Self {
        Self {
            changed_ms: field.changed_ms,
            doubt_ms: field.doubt.as_ref().map(|d| d.t_ms),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::known::Visibility::{Doubted, Hidden, Seen, Unreadable};

    /// Values only go up, by one at a time.
    const UP: Rule<u32> = Rule {
        same: |a, b| a == b,
        plausible: |a, b| *b == a + 1,
    };

    fn read(k: &mut Known<u32>, value: u32, t_ms: u64) -> bool {
        k.read(Some(Field::new(value.to_string(), Some(value))), t_ms, &UP)
    }

    fn at(k: &Known<u32>) -> (Option<u32>, u64, u64, Visibility) {
        (k.value, k.confirmed_ms, k.changed_ms, k.sight)
    }

    #[test]
    fn a_value_is_held_while_the_field_is_covered_or_unreadable() {
        let mut k = Known::default();
        assert_eq!(at(&k), (None, 0, 0, Hidden));
        read(&mut k, 4, 10);
        assert_eq!(at(&k), (Some(4), 10, 10, Seen));
        assert_eq!(k.now(), Some(&4));

        k.read(None, 20, &UP);
        assert_eq!(at(&k), (Some(4), 10, 10, Hidden));
        assert_eq!((k.now(), k.raw.as_str()), (None, ""));
        k.read(Some(Field::new("?!", None)), 30, &UP);
        assert_eq!(at(&k), (Some(4), 10, 10, Unreadable));
        assert_eq!((k.now(), k.raw.as_str()), (None, "?!"));

        // Back in sight: confirmed again, and unchanged all along.
        read(&mut k, 4, 40);
        assert_eq!(at(&k), (Some(4), 40, 10, Seen));
    }

    #[test]
    fn a_plausible_change_is_taken_at_once() {
        let mut k = Known::default();
        read(&mut k, 4, 10);
        assert!(!read(&mut k, 5, 20));
        assert_eq!(at(&k), (Some(5), 20, 20, Seen));
    }

    #[test]
    fn an_implausible_change_waits_for_a_second_read_that_agrees() {
        let mut k = Known::default();
        read(&mut k, 4, 10);
        assert!(read(&mut k, 7, 20));
        assert_eq!(at(&k), (Some(4), 10, 10, Doubted));
        assert_eq!(k.doubt, Some(Doubt { value: 7, t_ms: 20 }));
        assert_eq!(k.now(), None, "the screen doesn't show the trusted value");
        // The same frame again is no second look.
        assert!(read(&mut k, 7, 20));
        // Another value doesn't agree: it's the one waiting now.
        assert!(read(&mut k, 9, 30));
        assert!(!read(&mut k, 9, 40));
        // Changed when it was first read.
        assert_eq!(at(&k), (Some(9), 40, 30, Seen));
        assert_eq!(k.doubt, None);
    }

    #[test]
    fn a_read_of_the_trusted_value_rejects_the_doubted_one() {
        let mut k = Known::default();
        read(&mut k, 4, 10);
        read(&mut k, 7, 20);
        assert!(!read(&mut k, 4, 30));
        assert_eq!((at(&k), &k.doubt), ((Some(4), 30, 10, Seen), &None));
        // The misread again, much later, starts from nothing.
        assert!(read(&mut k, 7, 40));
        assert_eq!(k.value, Some(4));
    }

    #[test]
    fn a_doubt_outlasts_reads_that_make_no_value() {
        let mut k = Known::default();
        read(&mut k, 4, 10);
        read(&mut k, 2, 20);
        assert!(!k.read(None, 30, &UP), "nothing to look at again now");
        k.read(Some(Field::new("?", None)), 40, &UP);
        assert_eq!(k.value, Some(4));
        assert!(!read(&mut k, 2, 50));
        assert_eq!(at(&k), (Some(2), 50, 20, Seen));
    }

    #[test]
    fn a_read_leaves_a_field_the_same_changed_doubted_or_seconded() {
        let mut k = Known::default();
        let mut outcome = |value, t_ms| {
            let was = Since::from(&k);
            read(&mut k, value, t_ms);
            Since::from(&k).after(&was)
        };
        assert_eq!(outcome(4, 10), Outcome::Changed);
        assert_eq!(outcome(4, 11), Outcome::Same);
        assert_eq!(outcome(7, 20), Outcome::Doubted);
        assert_eq!(outcome(7, 21), Outcome::Seconded(20));
        assert_eq!(outcome(7, 22), Outcome::Same);
        assert_eq!(outcome(4, 30), Outcome::Doubted);
        assert_eq!(outcome(7, 31), Outcome::Same);
    }

    #[test]
    fn an_unchanged_cut_confirms_only_what_was_in_sight() {
        let mut k = Known::default();
        read(&mut k, 4, 10);
        k.still(20);
        assert_eq!(at(&k), (Some(4), 20, 10, Seen));
        k.read(None, 30, &UP);
        k.still(40);
        assert_eq!(at(&k), (Some(4), 20, 10, Hidden));
    }

    #[test]
    fn only_a_recent_sighting_is_fresh() {
        let mut k = Known::default();
        read(&mut k, 4, 1_000);
        assert_eq!(k.fresh(1_500, 1_000), Some(&4));
        assert_eq!(k.fresh(2_000, 1_000), None, "the lane stopped");
        k.read(None, 1_600, &UP);
        assert_eq!(k.fresh(1_600, 1_000), None, "held, not seen");
    }
}
