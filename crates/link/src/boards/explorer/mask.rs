use super::super::numbers::BoardNo;

/// Some of the boards, a bit for each: the fast way to ask about many of them.
#[derive(Debug, Clone)]
pub(super) struct Mask(Vec<u64>);

impl Mask {
    /// None of `n` boards.
    pub fn new(n: usize) -> Self {
        Self(vec![0; n.div_ceil(64)])
    }

    pub fn insert(&mut self, b: BoardNo) {
        self.0[b.0 as usize / 64] |= 1 << (b.0 % 64);
    }

    pub fn has(&self, b: BoardNo) -> bool {
        self.0[b.0 as usize / 64] & (1 << (b.0 % 64)) != 0
    }

    /// The boards in this and `other`, lowest first.
    pub fn and(&self, other: &Self) -> impl Iterator<Item = BoardNo> {
        let words = (0u32..).zip(self.0.iter().zip(&other.0));
        words.flat_map(|(at, (a, b))| {
            let mut left = a & b;
            std::iter::from_fn(move || {
                let bit = (left != 0).then(|| left.trailing_zeros())?;
                left &= left - 1;
                Some(BoardNo(at * 64 + bit))
            })
        })
    }
}
