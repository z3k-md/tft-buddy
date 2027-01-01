//! What has been read of the card in a slot, and what is still to be read of it.

use super::CardRead;
use super::look::Look;

/// The most reads of a card's name alone, and rereads of the names row, before the reader settles
/// for what it has.
pub const MAX_CHECKS: u8 = 3;
/// Trait reads of a still card: the second catches a line a tooltip or an animation covered the
/// first time.
const TRAIT_READS: u8 = 2;

#[derive(Default)]
pub struct Card {
    /// How it looked in the previous frame.
    last: Option<Look>,
    /// The names row's read of it, and how it looked then.
    name: String,
    named_from: Option<Look>,
    /// Its name read alone; empty when nothing was read.
    alone: Option<Latest<String>>,
    traits: Option<Latest<Vec<String>>>,
}

/// The latest read of one part of a card.
struct Latest<T> {
    what: T,
    /// How the card looked then: once its letters move, this says nothing of the one there now.
    from: Look,
    /// How many there have been of this card.
    times: u8,
}

impl<T> Latest<T> {
    fn after(before: Option<Self>, look: &Look, what: T) -> Self {
        let times = before.filter(|b| b.is_of(look)).map_or(0, |b| b.times);
        Self {
            what,
            from: *look,
            times: times.saturating_add(1),
        }
    }

    fn is_of(&self, look: &Look) -> bool {
        !look.redrawn(&self.from)
    }
}

impl Card {
    /// Another card since the previous frame.
    fn changed(&self, look: &Look) -> bool {
        self.last.is_none_or(|last| look.redrawn(&last))
    }

    /// Its name must be read afresh. A slow fade can move less from one frame to the next than
    /// tells cards apart, but adds up since the name was read.
    pub fn outdated(&self, look: &Look) -> bool {
        self.changed(look) || self.named_from.is_none_or(|from| look.redrawn(&from))
    }

    /// Its name is worth another read in the row though no letter moved: it looks different since,
    /// and its own read says otherwise. The row may have caught it still fading in.
    pub fn relit(&self, look: &Look) -> bool {
        look.occupied
            && self.alone(look).is_some_and(|read| !self.agrees(read))
            && self.named_from.is_some_and(|from| look.relit(&from))
    }

    /// The names row read nothing on it, and it hasn't been read alone.
    pub fn unread(&self, look: &Look) -> bool {
        look.occupied && self.name.is_empty() && self.alone(look).is_none()
    }

    /// Its name is to be read alone on a still frame: it never was, or on a `retry` the two reads
    /// disagree.
    pub fn check_due(&self, look: &Look, retry: bool) -> bool {
        look.occupied
            && self
                .alone(look)
                .is_none_or(|read| retry && read.times < MAX_CHECKS && !self.agrees(read))
    }

    /// Its trait lines are to be read on a still frame: they never were, or on a `retry` they
    /// changed or were read only once.
    pub fn traits_due(&self, look: &Look, retry: bool) -> bool {
        look.occupied
            && self.traits(look).is_none_or(|read| {
                retry && (look.traits_changed(&read.from) || read.times < TRAIT_READS)
            })
    }

    /// Takes in what the names row says.
    pub fn named(&mut self, look: &Look, name: String) {
        // A miss says nothing about letters that haven't moved.
        if self.outdated(look) || !name.is_empty() {
            self.name = name;
        }
        self.named_from = Some(*look);
    }

    /// Takes in its name read alone.
    pub fn checked(&mut self, look: &Look, name: String) {
        self.alone = Some(Latest::after(self.alone.take(), look, name));
    }

    /// Takes in its trait lines.
    pub fn lined(&mut self, look: &Look, lines: Vec<String>) {
        self.traits = Some(Latest::after(self.traits.take(), look, lines));
    }

    pub fn forget_traits(&mut self) {
        self.traits = None;
    }

    /// Ends a frame, whose look the next one's is held against: the card as it stands.
    pub fn end_frame(&mut self, look: &Look, rect: [f32; 4]) -> CardRead {
        let alone = self.alone(look);
        let read = CardRead {
            name: match alone {
                Some(read) if self.name.is_empty() => read.what.clone(),
                _ => self.name.clone(),
            },
            occupied: look.occupied,
            confirmed: alone.is_some_and(|read| self.agrees(read)),
            changed: self.changed(look),
            traits: self
                .traits(look)
                .filter(|read| !look.traits_changed(&read.from))
                .map(|read| read.what.clone()),
            rect,
        };
        self.last = Some(*look);
        read
    }

    fn alone(&self, look: &Look) -> Option<&Latest<String>> {
        self.alone.as_ref().filter(|read| read.is_of(look))
    }

    fn traits(&self, look: &Look) -> Option<&Latest<Vec<String>>> {
        self.traits.as_ref().filter(|read| read.is_of(look))
    }

    /// The names row and its own read say the same, ignoring case, spaces and punctuation; nothing
    /// never agrees.
    fn agrees(&self, alone: &Latest<String>) -> bool {
        let fold = |s: &str| -> String {
            s.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect()
        };
        let name = fold(&self.name);
        !name.is_empty() && name == fold(&alone.what)
    }
}
