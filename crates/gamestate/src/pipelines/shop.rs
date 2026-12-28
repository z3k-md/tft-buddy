//! The shop's five cards, read by buddy-vision's shop reader: the same reader the shop marks
//! use, given the same full-width band of rows it's built around, reading names only (the
//! stats window shows no trait lines).

use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use buddy_vision::shop::ShopReader;

use crate::cut::{Cut, Region};
use crate::pipeline::Pipeline;
use crate::state::{Reading, ShopSlot};

pub struct ShopPipeline {
    reader: ShopReader,
}

impl ShopPipeline {
    pub fn new(ocr: Arc<dyn TextReader>) -> Self {
        Self {
            reader: ShopReader::names_only(Box::new(ocr)),
        }
    }
}

impl Pipeline for ShopPipeline {
    fn region(&self) -> Region {
        Region::Shop
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let shop = self
            .reader
            .read_band(&cut.image, cut.meta.y, cut.meta.frame_height)
            .ok()
            .filter(|r| r.visible)
            .map(|r| {
                r.cards
                    .iter()
                    .map(|c| ShopSlot {
                        name: (!c.name.is_empty()).then(|| c.name.clone()),
                        unread: c.name.is_empty() && c.occupied,
                        changed: c.changed,
                    })
                    .collect()
            });
        Reading::Shop { shop }
    }

    fn reset(&mut self) {
        self.reader.reset();
    }
}
