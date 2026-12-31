//! The player's augments: what the strip shows of each, and the round it came in.

use buddy_match::Stage;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::GameState;
use crate::augments::{PICKS, Pack, Tier};
use crate::rules;

/// One of the player's augments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Augment {
    /// Riot's id. More than one when several augments share the icon and the round it came in
    /// doesn't say which it is; none for an icon that isn't known.
    pub ids: Vec<String>,
    /// Of several, the first's: the plain version's, mostly.
    pub name: Option<String>,
    pub tier: Option<Tier>,
    /// The round it first showed in; `None` when it was there before the reader was.
    pub since: Option<Stage>,
    /// Its icon's place in the [`Pack`].
    #[serde(skip)]
    pub icon: Option<usize>,
}

impl Augment {
    /// One whose icon isn't known, or has something over it.
    pub fn unknown() -> Self {
        Self {
            ids: Vec::new(),
            name: None,
            tier: None,
            since: None,
            icon: None,
        }
    }

    /// The one with the pack's icon `icon`, first seen in the round `since`.
    pub fn of(icon: usize, since: Option<Stage>) -> Self {
        let picks = PICKS.into_iter();
        let pick = since.and_then(|since| picks.rev().find(|&p| p <= since));
        let fits = Pack::bundled().icons[icon].at(pick);
        Self {
            ids: fits.iter().map(|a| a.id.clone()).collect(),
            name: fits.first().map(|a| a.name.clone()),
            tier: fits.first().map(|a| a.tier),
            since,
            icon: Some(icon),
        }
    }
}

impl GameState {
    /// Takes in the strip of augments. An augment keeps the round it was first seen in, which also
    /// tells the versions with one icon apart, so a round is given only when it's sure: when no
    /// more than one pick has come since the strip was last known.
    pub(super) fn read_augments(&mut self, read: Option<Vec<Augment>>, t_ms: u64) -> bool {
        let now = self.stage.value;
        let Some(read) = read else {
            // Nothing there means no augments only before the first pick: later, it's covered.
            if now.is_some_and(|now| now < PICKS[0]) {
                self.augments_in = now;
            }
            return self.augments.read(None, t_ms, &rules::AUGMENTS);
        };
        let known_since = |known: Stage| {
            let picks = PICKS
                .iter()
                .filter(|&&p| known < p && now.is_some_and(|now| p <= now));
            picks.count() <= 1
        };
        let sure = now == Some(PICKS[0]) || self.augments_in.is_some_and(known_since);
        let since = now.filter(|_| sure);
        let held = self.augments.value.as_deref().unwrap_or_default();
        let merge = |(i, seen): (usize, Augment)| match (held.get(i), seen.icon) {
            // The same, or something lies over it.
            (Some(held), icon) if icon.is_none() || icon == held.icon => held.clone(),
            // Its name can be read at last.
            (Some(held), Some(icon)) if held.icon.is_none() => Augment::of(icon, held.since),
            (_, Some(icon)) => Augment::of(icon, since),
            (_, None) => Augment { since, ..seen },
        };
        let read: Vec<_> = read.into_iter().enumerate().map(merge).collect();
        let doubt = self
            .augments
            .read(Some(read.into()), t_ms, &rules::AUGMENTS);
        if !doubt {
            self.augments_in = now.or(self.augments_in);
        }
        doubt
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::augments::Icon;
    use crate::known::Sight;
    use crate::state::Reading;

    /// The pack's icon an augment has.
    fn icon(name: &str) -> usize {
        let icons = &Pack::bundled().icons;
        let has = |i: &Icon| i.augments.iter().any(|a| a.name == name);
        icons.iter().position(has).expect("an augment")
    }

    /// A round, and the strip then: its augments' names.
    type Step<'a> = ((u8, u8), Option<&'a [Option<&'a str>]>);
    /// An augment's name, how many it could be, and the round it came in.
    type Told<'a> = (&'a str, usize, Option<(u8, u8)>);

    /// A match as the lanes saw it.
    fn picked(steps: &[Step]) -> GameState {
        let mut s = GameState::default();
        for (&((stage, round), strip), t_ms) in steps.iter().zip(1..) {
            // Twice, as a round that doesn't follow takes a second look.
            for t in [t_ms * 10, t_ms * 10 + 1] {
                let stage = Some(Stage { stage, round }.into());
                s.apply(Reading::Stage { stage }, t);
            }
            let read = |name: &Option<&str>| {
                name.map_or_else(Augment::unknown, |n| Augment::of(icon(n), None))
            };
            let strip = strip.map(|names| names.iter().map(read).collect());
            s.read_augments(strip, t_ms * 10 + 2);
        }
        s
    }

    fn known(s: &GameState) -> Vec<Told<'_>> {
        let augments = s.augments.value.as_deref().unwrap_or_default();
        let told = augments.iter().map(|a| {
            let since = a.since.map(|s| (s.stage, s.round));
            (a.name.as_deref().unwrap_or("?"), a.ids.len(), since)
        });
        told.collect()
    }

    const TREE: Option<&str> = Some("The Trait Tree");
    const TRACK: Option<&str> = Some("Management Track");
    const STATS: Option<&str> = Some("TONS of Stats!");

    #[test]
    fn an_augment_keeps_the_round_it_came_in_and_goes_by_it() {
        let pack = Pack::bundled();
        let first = &pack.icons[icon("The Trait Tree")];
        assert!(first.augments.len() > 1, "two versions with one icon");
        let version = |pick| first.at(Some(pick))[0].name.as_str();
        let [early, late, _] = PICKS;
        assert_ne!(version(early), version(late));

        let s = picked(&[
            ((1, 4), None),
            ((2, 1), Some(&[TREE])),
            ((2, 5), Some(&[TREE])),
        ]);
        assert_eq!(known(&s), [(version(early), 1, Some((2, 1)))]);
        // Not seen until the round after the pick, it's still that pick's.
        let s = picked(&[
            ((2, 1), Some(&[STATS])),
            ((2, 7), None),
            ((3, 3), Some(&[STATS, TREE])),
        ]);
        assert_eq!(known(&s)[1], (version(late), 1, Some((3, 3))));
    }

    #[test]
    fn an_augment_there_before_the_reader_has_no_round() {
        let s = picked(&[((4, 5), Some(&[TREE, TRACK]))]);
        let told = known(&s);
        assert!(told.iter().all(|a| a.1 == 2 && a.2.is_none()), "{told:?}");
        // Nor has one that came while two picks went unseen; the next to come has.
        let s = picked(&[
            ((2, 1), Some(&[TREE])),
            ((4, 3), Some(&[TREE, TRACK])),
            ((4, 5), Some(&[TREE, TRACK, STATS])),
        ]);
        let rounds: Vec<_> = known(&s).iter().map(|a| a.2).collect();
        assert_eq!(rounds, [Some((2, 1)), None, Some((4, 5))]);
    }

    #[test]
    fn a_covered_augment_keeps_its_name_and_an_unknown_one_gets_it() {
        let covered = [None, STATS];
        let s = picked(&[((2, 1), Some(&[TREE])), ((3, 2), Some(&covered))]);
        assert_eq!(known(&s)[0].2, Some((2, 1)));
        assert_ne!(known(&s)[0].0, "?");
        let s = picked(&[((2, 1), Some(&[None])), ((2, 2), Some(&[STATS]))]);
        assert_eq!(known(&s), [("TONS of Stats!", 1, Some((2, 1)))]);
    }

    #[test]
    fn augments_that_go_missing_take_a_second_look() {
        let both: &[_] = &[TREE, STATS];
        let mut s = picked(&[((2, 1), Some(&[TREE])), ((3, 2), Some(both))]);
        let one = || Some(vec![Augment::of(icon("The Trait Tree"), None)]);
        assert!(s.read_augments(one(), 100));
        assert_eq!((known(&s).len(), s.augments.sight), (2, Sight::Doubted));
        assert!(!s.read_augments(one(), 200));
        assert_eq!(known(&s).len(), 1);
    }
}
