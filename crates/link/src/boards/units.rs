use super::numbers::UnitNo;

/// A set of champions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct Units([u64; 4]);

impl Units {
    pub fn of(units: &[UnitNo]) -> Self {
        let mut set = Self::default();
        for UnitNo(u) in units {
            set.0[usize::from(u >> 6)] |= 1 << (u & 63);
        }
        set
    }

    pub fn len(self) -> usize {
        self.0.iter().map(|bits| bits.count_ones() as usize).sum()
    }

    pub fn without(self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] & !other.0[i]))
    }

    pub fn holds(self, all: Self) -> bool {
        all.without(self) == Self::default()
    }

    /// The only one in it.
    pub fn single(self) -> Option<UnitNo> {
        self.iter().next().filter(|_| self.len() == 1)
    }

    /// Lowest first.
    pub fn iter(self) -> impl Iterator<Item = UnitNo> {
        let has = move |u: &u8| self.0[usize::from(u >> 6)] >> (u & 63) & 1 == 1;
        (0..=u8::MAX).filter(has).map(UnitNo)
    }
}
