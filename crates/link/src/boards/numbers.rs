//! The boards name everything by a small number. A type for each keeps them apart.

/// A champion, the same across every file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct UnitNo(pub u8);

impl UnitNo {
    /// Past the last champion in a list of a fixed length. No champion is given this number.
    pub const NONE: Self = Self(u8::MAX);
}

/// An item, the same across every file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct ItemNo(pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CompNo(pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BoardNo(pub u32);
