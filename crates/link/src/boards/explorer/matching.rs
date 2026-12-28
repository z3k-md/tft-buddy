//! Which ranked boards hold what the player has.

use super::super::Boards;
use super::super::numbers::{BoardNo, ItemNo, UnitNo};
use super::Holding;
use super::crafting::{Craft, crafts};

/// Everything the player would hold with the components crafted one way.
pub(super) struct Set {
    pub craft: Craft,
    /// Sorted; equal ones are copies.
    pub items: Vec<ItemNo>,
    mask: u64,
}

pub(super) struct Matches {
    /// One for each way to craft that makes only items on these boards.
    pub sets: Vec<Set>,
    /// By board number: what it has of the sets, 0 when it lacks a champion asked for.
    masks: Vec<u64>,
}

impl Matches {
    pub fn new(boards: &Boards, held: &Holding) -> Self {
        let mut bits = CopyBits::new();
        let sets = crafts(&held.components, &boards.rules.recipes)
            .into_iter()
            .filter_map(|craft| {
                let ids = held.items.iter().chain(&craft.items);
                let mut items: Vec<ItemNo> =
                    ids.map(|id| boards.item(id)).collect::<Option<_>>()?;
                items.sort_unstable();
                let mask = bits.of_set(&items);
                Some(Set { craft, items, mask })
            })
            .collect();
        let units: Option<Vec<UnitNo>> = held.units.iter().map(|id| boards.unit(id)).collect();
        let fields_all = |b| {
            units.as_ref().is_some_and(|units| {
                let on = boards.units_of(b);
                units.iter().all(|u| on.contains(u))
            })
        };
        let mask = |b| match fields_all(b) {
            true => bits.of_board(boards.items_of(b)),
            false => 0,
        };
        Self {
            sets,
            masks: boards.all().map(mask).collect(),
        }
    }

    /// Where the sets the board holds are in `sets`.
    pub fn held_by(&self, b: BoardNo) -> impl Iterator<Item = usize> {
        let mask = self.masks[b.0 as usize];
        let sets = if mask == 0 { &[] } else { &self.sets[..] };
        let held = sets.iter().enumerate();
        held.filter(move |(_, set)| mask & set.mask == set.mask)
            .map(|(at, _)| at)
    }

    pub fn holds(&self, b: BoardNo, set: usize) -> bool {
        let need = self.sets[set].mask;
        self.masks[b.0 as usize] & need == need
    }
}

/// A bit for each item copy some set asks for: the first copy of an item, its second and so on. A
/// board holds a set when its mask has all the set's bits. They fit: eight components pair up as at
/// most 28 items, beside four more.
struct CopyBits {
    /// By item number, its copies in order.
    copies: Vec<Vec<u64>>,
    next: u64,
}

impl CopyBits {
    /// In every mask, so a set of nothing isn't held by a board that lacks a champion.
    const FIELDED: u64 = 1;

    fn new() -> Self {
        Self {
            copies: vec![Vec::new(); 256],
            next: Self::FIELDED << 1,
        }
    }

    /// The mask of a set, new copies given bits as needed.
    fn of_set(&mut self, set: &[ItemNo]) -> u64 {
        let mut mask = Self::FIELDED;
        for item in set {
            let copies = &mut self.copies[usize::from(item.0)];
            let bit = copies.iter().copied().find(|bit| mask & bit == 0);
            mask |= bit.unwrap_or_else(|| {
                let new = self.next;
                copies.push(new);
                self.next <<= 1;
                new
            });
        }
        mask
    }

    fn of_board(&self, items: &[ItemNo]) -> u64 {
        items.iter().fold(Self::FIELDED, |mask, item| {
            let copies = &self.copies[usize::from(item.0)];
            mask | copies.iter().find(|&bit| mask & bit == 0).unwrap_or(&0)
        })
    }
}
