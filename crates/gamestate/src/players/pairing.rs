//! Which of the loading screen's names is whose.

use super::{Extent, OTHERS, Opponents};
use crate::text::edits;

/// How alike a rough read and a name must be to be the same, and how much more alike than the
/// next name.
const ALIKE: f32 = 0.55;
/// How alike while a card that couldn't be read is open, for the name may be that one's. Of 10,000
/// pairs of players' names about five are [`ALIKE`], and hardly one is this.
const ALIKE_DESPITE_UNREAD: f32 = 0.7;
const ALIKE_LEAD: f32 = 0.15;

impl Opponents {
    /// Gives each player the card their own reads come closest to, once it's clear which that is.
    /// When all but one are paired up, the last goes with the last.
    pub(super) fn pair(&mut self) {
        while let Some((who, card)) = self.clearest() {
            self.met[who].card = Some(card);
        }
        self.pair_last();
    }

    fn open_cards(&self) -> Vec<usize> {
        let paired = |card: &usize| self.met.iter().any(|o| o.card == Some(*card));
        (0..self.cards.len()).filter(|c| !paired(c)).collect()
    }

    /// Of the players it's clear for, the one whose reads come closest to a card still open, by
    /// their place in [`Opponents::met`], and that card.
    fn clearest(&self) -> Option<(usize, usize)> {
        let open = self.open_cards();
        let unread = open.iter().any(|&card| self.cards[card].is_none());
        let enough = if unread { ALIKE_DESPITE_UNREAD } else { ALIKE };
        let clear = self.met.iter().enumerate().filter_map(|(who, o)| {
            let (read, seen) = o.votes.likeliest().filter(|_| o.card.is_none())?;
            let named = |&card: &usize| Some((card, self.cards[card].as_deref()?));
            let named = open.iter().filter_map(named);
            let fits = named.clone().map(|(card, name)| (alike(read, name), card));
            let (fit, card) = fits.max_by(|a, b| a.0.total_cmp(&b.0))?;
            let others = named.filter(|(other, _)| *other != card);
            let could_be = others.map(|(_, name)| may_be(read, seen, name));
            let next = could_be.fold(0.0, f32::max);
            (fit >= enough && fit - next >= ALIKE_LEAD).then_some((fit, who, card))
        });
        let (_, who, card) = clear.reduce(|best, c| if c.0 > best.0 { c } else { best })?;
        Some((who, card))
    }

    /// Gives the one player left the one card left, readable or not, once everyone has been met.
    fn pair_last(&mut self) {
        if [self.cards.len(), self.proven()] != [OTHERS; 2] {
            return;
        }
        let open = self.open_cards();
        let unpaired = |o: &&mut super::Opponent| o.card.is_none() && o.is_proven();
        let mut left = self.met.iter_mut().filter(unpaired);
        if let (&[card], Some(last), None) = (&open[..], left.next(), left.next()) {
            last.card = Some(card);
        }
    }
}

/// How alike a read and a name may prove to be: of part of a name, it goes for any that begins so.
fn may_be(read: &str, seen: Extent, name: &str) -> f32 {
    if seen == Extent::Whole {
        return alike(read, name);
    }
    let start: String = name.chars().take(read.chars().count()).collect();
    alike(read, name).max(alike(read, &start))
}

/// How alike two texts are, 0 to 1, by the edits between them, the engine's usual slips
/// forgiven: case, spaces, accents, and letters that look the same.
fn alike(a: &str, b: &str) -> f32 {
    let (a, b) = (fold(a), fold(b));
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 0.0;
    }
    1.0 - edits(&a, &b) as f32 / longest as f32
}

fn fold(s: &str) -> Vec<char> {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            '1' | 'l' | 'i' | '|' | '!' | 'j' | 'í' | 'ì' | 'î' | 'ï' => 'i',
            '0' | 'o' | 'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            '5' | 's' => 's',
            '8' | 'b' => 'b',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engines_usual_slips_are_alike() {
        assert_eq!(alike("Il1 o0", "l1Ioo"), 1.0);
        assert_eq!(alike("Zoë", "zoe"), 1.0);
        assert!(alike("Moonpie", "Vexing") < 0.4);
        assert_eq!(alike("", ""), 0.0);
    }
}
