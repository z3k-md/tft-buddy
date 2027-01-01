//! Which of the loading screen's names is whose.

use super::{OTHERS, Opponents};
use crate::text::edits;

/// How alike a rough read and a name must be to be the same, and how much more alike than the
/// next name.
const ALIKE: f32 = 0.55;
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
        let clear = self.met.iter().enumerate().filter_map(|(who, o)| {
            let read = o.votes.likeliest().filter(|_| o.card.is_none())?;
            let near = |&card: &usize| Some((alike(read, self.cards[card].as_deref()?), card));
            let mut near: Vec<(f32, usize)> = open.iter().filter_map(near).collect();
            near.sort_by(|a, b| b.0.total_cmp(&a.0));
            let &(fit, card) = near.first()?;
            let next = near.get(1).map_or(0.0, |n| n.0);
            (fit >= ALIKE && fit - next >= ALIKE_LEAD).then_some((fit, who, card))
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
