//! The parts of the screen that are cut out.

use serde::{Deserialize, Serialize};

use crate::layout::{self, Px, Screen};

/// A part of the screen with a pipeline of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Region {
    /// The stage and round in the bar at the top, "2-1".
    Stage,
    /// The phase timer in the bar at the top.
    Timer,
    /// "Lvl. 3" over the shop.
    Level,
    /// The XP toward the next level over the shop, "2/6".
    Xp,
    Gold,
    Streak,
    /// The shop's five cards.
    Shop,
    /// The player list down the right edge: every player's place and HP.
    Players,
    /// The player's board and bench.
    Board,
    /// The active and started traits down the left edge.
    Traits,
    /// The player's augments, over the item bench left of their board.
    Augments,
    /// The loading screen's cards, a player's name on each. Cut only while it's on screen.
    Loading,
    /// A trait's tooltip beside the trait list. Cut only while one is open, as are the next two.
    TraitTip,
    /// A trait's tooltip beside the panel of a unit.
    UnitTip,
    /// The top of the panel a right-click on a unit opens: its traits and name.
    UnitPanel,
}

impl Region {
    pub const ALL: [Region; 15] = [
        Region::Stage,
        Region::Timer,
        Region::Level,
        Region::Xp,
        Region::Gold,
        Region::Streak,
        Region::Shop,
        Region::Players,
        Region::Board,
        Region::Traits,
        Region::Augments,
        Region::Loading,
        Region::TraitTip,
        Region::UnitTip,
        Region::UnitPanel,
    ];

    /// The regions that are only now and then on screen, and cut only then
    /// ([`crate::pipelines::shown`]).
    pub const PASSING: [Region; 4] = [
        Region::Loading,
        Region::TraitTip,
        Region::UnitTip,
        Region::UnitPanel,
    ];

    /// The regions no feature uses what's read in: only dev builds show it. They're read when asked
    /// for ([`crate::hub::Lanes::extras`]).
    pub const EXTRAS: [Region; 5] = [
        Region::Timer,
        Region::Xp,
        Region::Gold,
        Region::Streak,
        Region::Augments,
    ];

    /// The regions that move with the bottom HUD.
    pub const ON_HUD: [Region; 4] = [Region::Level, Region::Xp, Region::Gold, Region::Streak];

    /// Regions no longer read, whose cuts may still lie in an older dataset: walks over it skip
    /// their folders. The shop odds follow from the level ([`crate::odds`]).
    pub const RETIRED: [&str; 1] = ["odds"];

    /// Stable: it names the region's case and dataset folders.
    pub fn name(self) -> &'static str {
        match self {
            Region::Stage => "stage",
            Region::Timer => "timer",
            Region::Level => "level",
            Region::Xp => "xp",
            Region::Gold => "gold",
            Region::Streak => "streak",
            Region::Shop => "shop",
            Region::Players => "players",
            Region::Board => "board",
            Region::Traits => "traits",
            Region::Augments => "augments",
            Region::Loading => "loading",
            Region::TraitTip => "trait_tip",
            Region::UnitTip => "unit_tip",
            Region::UnitPanel => "unit_panel",
        }
    }

    /// Where the region is on a frame.
    pub fn px(self, screen: &Screen) -> Px {
        let spot = match self {
            Region::Stage => layout::STAGE,
            Region::Timer => layout::TIMER,
            Region::Level => layout::LEVEL,
            Region::Xp => layout::XP,
            Region::Gold => layout::GOLD,
            Region::Streak => layout::STREAK,
            Region::Players => layout::PLAYER_LIST,
            Region::Board => layout::BOARD,
            Region::Traits => layout::TRAITS,
            Region::Augments => layout::AUGMENTS,
            Region::Loading => layout::LOADING,
            Region::TraitTip => layout::TRAIT_TIP,
            Region::UnitTip => layout::UNIT_TIP,
            Region::UnitPanel => layout::UNIT_PANEL,
            // The full-width band the shop reader is built around.
            Region::Shop => {
                let rows = buddy_vision::shop::rows(screen.width, screen.height);
                return Px {
                    x: 0,
                    y: rows.start,
                    w: screen.width,
                    h: rows.end - rows.start,
                };
            }
        };
        spot.px(screen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shop_band_runs_the_width_of_the_frame() {
        let screen = Screen::new(3440, 1440);
        let band = Region::Shop.px(&screen);
        assert_eq!((band.x, band.w), (0, 3440));
        assert_eq!(band.y + band.h, 1440);
    }
}
