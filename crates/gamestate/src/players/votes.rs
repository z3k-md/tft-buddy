//! What a player's name says, put to the vote: the OS engine slips now and then, so each read of a
//! name's picture is a vote, and no single one decides.

use std::collections::BTreeMap;

/// Whole reads the leading text needs, and the percent of them all, to settle a name.
const SETTLE_VOTES: usize = 4;
const SETTLE_PERCENT: usize = 60;
/// Reads of a name after which no more are made: of the whole of it, or of what shows while the
/// rest is hidden. The leading text is taken then if it came up a few times; a name in a script the
/// engine can't read stays unknown, and costs nothing more.
const GIVE_UP_READS: usize = 16;
const GIVE_UP_VOTES: usize = 3;
/// Half a name is no one's: what it says counts once so many reads of it agree.
const PARTIAL_VOTES: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extent {
    Whole,
    Part,
}

/// Reads of a name. One of the whole of it outweighs any number made while it was partly hidden:
/// those are enough to tell which loading-screen name it is, and settle nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Reads {
    whole: usize,
    part: usize,
}

impl Reads {
    fn add(&mut self, shown: Extent) {
        match shown {
            Extent::Whole => self.whole += 1,
            Extent::Part => self.part += 1,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct NameVotes {
    votes: BTreeMap<String, Reads>,
    /// Those that read nothing too.
    reads: Reads,
}

impl NameVotes {
    /// Makes up to `most` more reads of the name, none once it's settled. `read` is told how many
    /// came before it, and says `None` when it read nothing.
    pub fn ask(&mut self, most: usize, shown: Extent, read: impl Fn(usize) -> Option<String>) {
        for _ in 0..most {
            if !self.wants(shown) {
                break;
            }
            if let Some(text) = read(self.reads.whole + self.reads.part) {
                self.votes.entry(text).or_default().add(shown);
            }
            self.reads.add(shown);
        }
    }

    /// Whether another read of as much of the name as is shown could tell more.
    pub fn wants(&self, shown: Extent) -> bool {
        !self.settled() && (shown == Extent::Whole || self.reads.part < GIVE_UP_READS)
    }

    /// Whether it's decided, if only that it can't be read.
    fn settled(&self) -> bool {
        let lead = self.lead().map_or(0, |(_, votes)| votes.whole);
        let all: usize = self.votes.values().map(|votes| votes.whole).sum();
        (lead >= SETTLE_VOTES && lead * 100 >= all * SETTLE_PERCENT)
            || self.reads.whole >= GIVE_UP_READS
    }

    /// What the name says, as far as is known.
    pub fn text(&self) -> Option<&str> {
        let (text, votes) = self.lead()?;
        let known = if self.settled() {
            votes.whole >= GIVE_UP_VOTES
        } else {
            votes.whole > 0 || votes.part >= PARTIAL_VOTES
        };
        known.then_some(text)
    }

    /// What the most reads say, though it be one of half the name, and how much of it they saw.
    pub fn likeliest(&self) -> Option<(&str, Extent)> {
        let (text, votes) = self.lead()?;
        let part = votes.whole == 0;
        Some((text, if part { Extent::Part } else { Extent::Whole }))
    }

    fn lead(&self) -> Option<(&str, Reads)> {
        let lead = self.votes.iter().max_by_key(|(_, votes)| **votes)?;
        Some((lead.0, *lead.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vote(votes: &mut NameVotes, shown: Extent, text: Option<&str>) {
        votes.ask(1, shown, |_| text.map(String::from));
    }

    #[test]
    fn one_bad_read_never_settles_a_name() {
        let mut v = NameVotes::default();
        vote(&mut v, Extent::Whole, Some("Moonpic"));
        assert!(!v.settled());
        v.ask(9, Extent::Whole, |_| Some("Moonpie".into()));
        assert_eq!((v.text(), v.reads.whole), (Some("Moonpie"), 5));
    }

    #[test]
    fn a_name_that_never_reads_is_given_up_as_unknown() {
        let mut v = NameVotes::default();
        vote(&mut v, Extent::Whole, Some("ab"));
        v.ask(99, Extent::Whole, |_| None);
        assert_eq!((v.text(), v.reads.whole), (None, GIVE_UP_READS));
    }

    #[test]
    fn reads_of_a_name_partly_hidden_settle_nothing() {
        let mut v = NameVotes::default();
        vote(&mut v, Extent::Part, Some("Moonp"));
        assert_eq!(v.text(), None);
        v.ask(5, Extent::Part, |_| Some("Moonple".into()));
        assert_eq!((v.text(), v.settled()), (Some("Moonple"), false));
        // However many agree, and no more are made than of a whole one.
        v.ask(99, Extent::Part, |_| Some("Moonple".into()));
        assert_eq!((v.reads.part, v.settled()), (GIVE_UP_READS, false));
        // The first whole read outweighs them all.
        vote(&mut v, Extent::Whole, Some("Moonpie"));
        assert_eq!(v.text(), Some("Moonpie"));
        v.ask(9, Extent::Whole, |_| Some("Moonpie".into()));
        assert!(v.settled());
    }
}
