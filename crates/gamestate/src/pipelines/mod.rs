//! The pipelines, one per [`Region`]. Each reads only its own cut and owns its fields of the
//! [`crate::GameState`]; see each module for what it reads and how.
//!
//! What a pipeline reads right is locked in with cases: real cuts and the values they must read
//! as (tests/cases.rs). Change a pipeline only with its locked cases green.

use std::sync::Arc;

use buddy_vision::Frame;
use buddy_vision::ocr::TextReader;

use crate::cut::Region;
use crate::layout::Screen;
use crate::pipeline::Pipeline;

pub mod augments;
pub mod board;
pub mod glyph;
pub mod gold;
pub mod level;
pub mod loading;
pub mod players;
pub mod shop;
pub mod stage;
pub mod streak;
pub mod timer;
pub mod tips;
pub mod traits;
pub mod unit_panel;
pub mod xp;

/// Whether `region` is on screen, for those that only now and then are ([`Region::PASSING`]): the
/// others always say so.
pub fn shown(region: Region, frame: Frame<'_>, screen: &Screen) -> bool {
    match region {
        Region::Loading => loading::shown(frame, screen),
        Region::TraitTip | Region::UnitTip | Region::UnitPanel => {
            tips::edge(frame, region.px(screen), screen.scale).is_some()
        }
        _ => true,
    }
}

/// A new pipeline for a region, reading text with `ocr`.
pub fn make(region: Region, ocr: Arc<dyn TextReader>) -> Box<dyn Pipeline> {
    match region {
        Region::Stage => Box::new(stage::StagePipeline { ocr }),
        Region::Timer => Box::new(timer::TimerPipeline { ocr }),
        Region::Level => Box::new(level::LevelPipeline { ocr }),
        Region::Xp => Box::new(xp::XpPipeline { ocr }),
        Region::Gold => Box::new(gold::GoldPipeline { ocr }),
        Region::Streak => Box::new(streak::StreakPipeline { ocr }),
        Region::Shop => Box::new(shop::ShopPipeline::new(ocr)),
        Region::Players => Box::new(players::PlayersPipeline::new(ocr)),
        Region::Board => Box::new(board::BoardPipeline::default()),
        Region::Traits => Box::new(traits::TraitsPipeline::new(ocr)),
        Region::Augments => Box::new(augments::AugmentsPipeline),
        Region::Loading => Box::new(loading::LoadingPipeline::new(ocr)),
        Region::TraitTip | Region::UnitTip => Box::new(tips::TipPipeline { region }),
        Region::UnitPanel => Box::new(unit_panel::UnitPanelPipeline { ocr }),
    }
}
