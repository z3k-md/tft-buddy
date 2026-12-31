//! What a player's name says, put to the vote: the OS engine slips now and then, so each read of a
//! name's picture is a vote, and no single one decides.

use std::collections::BTreeMap;

/// Votes the leading text needs, and the share of all votes, to settle a name.
const SETTLE_VOTES: f32 = 4.0;
const SETTLE_SHARE: f32 = 0.6;
/// Reads of the whole name after which no more are made. The leading text is taken then if it
/// came up a few times; a name in a script the engine can't read stays unknown, and costs
/// nothing more.
const GIVE_UP_READS: u32 = 16;
const GIVE_UP_VOTES: f32 = 3.0;
/// What a read of a name still partly hidden counts for: enough to tell which loading-screen
/// name it is, too little to settle anything.
const PARTIAL: f32 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extent {
    Whole,
    Part,
}

#[derive(Debug, Clone, Default)]
pub struct NameVotes {
    votes: BTreeMap<String, f32>,
    reads: usize,
    whole_reads: u32,
}

impl NameVotes {
    /// Makes up to `most` more reads of the name, none once it's settled. `read` is told how many
    /// came before it, and says `None` when it read nothing.
    pub fn ask(&mut self, most: usize, shown: Extent, read: impl Fn(usize) -> Option<String>) {
        for _ in 0..most {
            if self.settled() {
                break;
            }
            self.vote(read(self.reads), shown);
        }
    }

    fn vote(&mut self, text: Option<String>, shown: Extent) {
        let whole = shown == Extent::Whole;
        if let Some(text) = text {
            *self.votes.entry(text).or_default() += if whole { 1.0 } else { PARTIAL };
        }
        self.reads += 1;
        self.whole_reads += u32::from(whole);
    }

    /// Whether it's decided, if only that it can't be read.
    pub fn settled(&self) -> bool {
        let lead = self.lead().map_or(0.0, |(_, votes)| votes);
        let all: f32 = self.votes.values().sum();
        (lead >= SETTLE_VOTES && lead >= SETTLE_SHARE * all) || self.whole_reads >= GIVE_UP_READS
    }

    /// What the name says, as far as is known. Half a name is no one's: one that's partly hidden
    /// says nothing until two reads of it agree.
    pub fn text(&self) -> Option<&str> {
        let least = if self.settled() {
            GIVE_UP_VOTES
        } else {
            2.0 * PARTIAL
        };
        self.lead()
            .filter(|lead| lead.1 >= least)
            .map(|lead| lead.0)
    }

    /// The text with the most votes, and how many.
    pub fn lead(&self) -> Option<(&str, f32)> {
        let lead = self.votes.iter().max_by(|a, b| a.1.total_cmp(b.1));
        lead.map(|(text, &votes)| (text.as_str(), votes))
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
        assert_eq!((v.text(), v.reads), (Some("Moonpie"), 5));
    }

    #[test]
    fn a_name_that_never_reads_is_given_up_as_unknown() {
        let mut v = NameVotes::default();
        vote(&mut v, Extent::Whole, Some("ab"));
        v.ask(99, Extent::Whole, |_| None);
        assert_eq!((v.text(), v.whole_reads), (None, GIVE_UP_READS));
    }

    #[test]
    fn reads_of_a_name_partly_hidden_settle_nothing() {
        let mut v = NameVotes::default();
        vote(&mut v, Extent::Part, Some("Moonp"));
        assert_eq!(v.text(), None);
        v.ask(5, Extent::Part, |_| Some("Moonple".into()));
        assert_eq!((v.text(), v.settled()), (Some("Moonple"), false));
        // The first whole read outweighs them.
        vote(&mut v, Extent::Whole, Some("Moonpie"));
        assert_eq!(v.text(), Some("Moonpie"));
    }
}
