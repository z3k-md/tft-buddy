//! The shop's five cards, read by buddy-vision's shop reader: the same reader the shop marks
//! use, given the same full-width band of rows it's built around, reading names only (the
//! debug panel shows no trait lines).

use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use buddy_vision::shop::{CardRead, ShopReader};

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
        let read = self
            .reader
            .read_band(&cut.image, cut.meta.y, cut.meta.frame_height)
            // A read that failed is not one that saw no shop.
            .expect("the text engine reads");
        let slot = |card: &CardRead| ShopSlot {
            name: (!card.name.is_empty()).then(|| card.name.clone()),
            unread: card.name.is_empty() && card.occupied,
            changed: card.changed,
        };
        Reading::Shop {
            shop: (read.visible).then(|| read.cards.iter().map(slot).collect()),
        }
    }

    fn reset(&mut self) {
        self.reader.reset();
    }
}
