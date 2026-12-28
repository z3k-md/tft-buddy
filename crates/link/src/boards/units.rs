use super::numbers::UnitNo;

/// A set of champions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct Units([u64; 4]);

impl Units {
    pub fn of(units: &[UnitNo]) -> Self {
        let mut set = Self::default();
        units.iter().for_each(|&u| set.insert(u));
        set
    }

    pub fn insert(&mut self, UnitNo(u): UnitNo) {
        self.0[usize::from(u >> 6)] |= 1 << (u & 63);
    }

    pub fn has(self, UnitNo(u): UnitNo) -> bool {
        self.0[usize::from(u >> 6)] >> (u & 63) & 1 == 1
    }

    pub fn len(self) -> usize {
        self.0.iter().map(|bits| bits.count_ones() as usize).sum()
    }

    pub fn without(self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] & !other.0[i]))
    }

    pub fn shared(self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] & other.0[i]))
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
        [0u8, 64, 128, 192]
            .into_iter()
            .zip(self.0)
            .flat_map(|(first, mut bits)| {
                std::iter::from_fn(move || {
                    let at = bits.trailing_zeros();
                    bits &= bits.wrapping_sub(1);
                    (at < 64).then(|| UnitNo(first + at as u8))
                })
            })
    }
}
