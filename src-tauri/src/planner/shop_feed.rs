//! What the shop worker reads, for the planner: each card's name resolved to catalog units, and each
//! read made a [`ShopFrame`] with its place among the rest.

use std::sync::Arc;
use std::time::SystemTime;

use buddy_planner::{NormRect, SHOP_SLOTS, ShopFrame, ShopSlot, SlotKind};
use buddy_set::{ShopNames, name_key};
use buddy_vision::shop::{CardRead, ShopRead};

use super::Planner;
use crate::live::shop_worker::{FrameInfo, ShopSink};
use crate::status::Shared;
use crate::windows::{collab_badge, panel};

/// Where the planner takes the shop worker's reads.
pub struct ShopFeed {
    planner: Arc<Planner>,
    shared: Arc<Shared>,
    names: ShopNames,
    keys: FrameKeys,
}

/// The `(epoch, seq)` of each frame the feed sends: each run of capture, and each client size
/// within one, is a new epoch, its reads counted from 0, so the matcher
/// (`buddy_planner::ShopMatcher`), which drops what isn't newer, takes a run that follows a restart
/// or a resize.
#[derive(Debug, Default)]
struct FrameKeys {
    epoch: u64,
    seq: u64,
    /// The run under way, and its frames' size: the next read of the same continues it.
    running: Option<(u64, (u32, u32))>,
}

impl FrameKeys {
    fn next(&mut self, frame: &FrameInfo) -> (u64, u64) {
        let run = (frame.run.generation, frame.size);
        if self.running == Some(run) {
            self.seq += 1;
        } else {
            self.epoch += 1;
            self.seq = 0;
            self.running = Some(run);
        }
        (self.epoch, self.seq)
    }

    /// Capture stopped or restarted: the next read starts a new run.
    fn restart(&mut self) {
        self.running = None;
    }
}

impl ShopFeed {
    pub fn new(planner: Arc<Planner>, shared: Arc<Shared>) -> Self {
        let names = ShopNames::new(planner.catalog());
        Self {
            planner,
            shared,
            names,
            keys: FrameKeys::default(),
        }
    }
}

impl ShopSink for ShopFeed {
    fn changed(&mut self, changed: [bool; SHOP_SLOTS], t_ms: u64, captured_at: SystemTime) {
        self.planner.cards_changed(changed, t_ms, captured_at);
    }

    fn read(&mut self, read: &ShopRead, info: FrameInfo) {
        let _span = buddy_perf::span("marks");
        let key = self.keys.next(&info);
        let frame = {
            let _span = buddy_perf::span("marks.names");
            frame(&self.names, read, key, info.t_ms)
        };
        if frame.visible {
            collab_badge::dock_seen(frame.t_ms);
        }
        let settings = self.shared.settings();
        // Marks while the game is in front or the planner panel is open over it; none while
        // alt-tabbed. The window as it is now; the game the frame came from, as it was then.
        let game_seen = self.shared.game().is_some_and(|g| {
            g.pid == info.run.pid && !g.minimized && (g.foreground || panel::is_over_game())
        });
        self.planner
            .shop_frame(&frame, settings.shop_marks && game_seen, info);
    }

    fn wants_traits(&self) -> bool {
        self.planner.wants_traits()
    }

    fn restart(&mut self) {
        self.keys.restart();
        self.planner.clear_marks();
    }
}

/// One card's slot; `Unknown` while the shop isn't on screen. Only a slot with no name and no card in
/// it is `Empty`: a card that couldn't be read is `Unknown`, so it contradicts no mark.
fn slot(names: &ShopNames, card: &CardRead, visible: bool) -> ShopSlot {
    let [x, y, w, h] = card.rect;
    let candidate_ids = if visible {
        names.units(&card.name)
    } else {
        &[]
    };
    let kind = match candidate_ids {
        [_] => SlotKind::Resolved,
        [_, ..] => SlotKind::Ambiguous,
        [] if visible && !card.occupied && name_key(&card.name).is_empty() => SlotKind::Empty,
        [] => SlotKind::Unknown,
    };
    ShopSlot {
        kind,
        candidate_ids: candidate_ids.to_vec(),
        // A name is a champion's or no one's: nothing in between comes out of the reader.
        confidence: if kind == SlotKind::Unknown { 0.0 } else { 1.0 },
        changed: card.changed,
        rect: NormRect { x, y, w, h },
        traits: visible.then(|| card.traits.clone()).flatten(),
        confirmed: visible && card.confirmed,
    }
}

/// The planner's frame for one read.
fn frame(names: &ShopNames, read: &ShopRead, (epoch, seq): (u64, u64), t_ms: u64) -> ShopFrame {
    ShopFrame {
        epoch,
        seq,
        t_ms,
        visible: read.visible,
        slots: std::array::from_fn(|i| slot(names, &read.cards[i], read.visible)),
    }
}

#[cfg(test)]
mod tests {
    use buddy_set::Catalog;

    use super::*;
    use crate::live::handoff::Run;

    /// The frozen Set 19 catalog, a copy of the bundled one (crates/planner/tests/fixtures).
    fn catalog() -> Catalog {
        let pack = include_str!("../../../crates/planner/tests/fixtures/setpack.set19.json");
        Catalog::from_setpack(&serde_json::from_str(pack).unwrap())
    }

    fn card(name: &str) -> CardRead {
        CardRead {
            name: name.into(),
            occupied: !name.is_empty(),
            confirmed: false,
            changed: false,
            rect: [0.3, 0.85, 0.07, 0.14],
            traits: None,
        }
    }

    #[test]
    fn a_slot_is_what_its_name_stands_for() {
        let names = ShopNames::new(&catalog());
        let akalis = ["DA_AkaliKDA19", "DA_Akali_TrueDamage19"];
        for (name, occupied, kind, ids, confidence) in [
            ("JINX", true, SlotKind::Resolved, &["DA_Jinx19"][..], 1.0),
            // A name read counts even where no card was seen.
            ("Jinx", false, SlotKind::Resolved, &["DA_Jinx19"], 1.0),
            ("Akali", true, SlotKind::Ambiguous, &akalis, 1.0),
            // The Vi case: a card whose name doesn't read is no bought slot, so it can't contradict
            // a held mark.
            ("Yi", true, SlotKind::Unknown, &[], 0.0),
            ("", true, SlotKind::Unknown, &[], 0.0),
            ("", false, SlotKind::Empty, &[], 1.0),
            ("-", false, SlotKind::Empty, &[], 1.0),
        ] {
            let read = CardRead {
                occupied,
                ..card(name)
            };
            let slot = slot(&names, &read, true);
            assert_eq!((slot.kind, slot.confidence), (kind, confidence), "{name:?}");
            assert_eq!(slot.candidate_ids, ids, "{name:?}");
        }
    }

    #[test]
    fn a_hidden_shops_cards_are_unknown() {
        let names = ShopNames::new(&catalog());
        let read = |visible| ShopRead {
            visible,
            cards: std::array::from_fn(|i| CardRead {
                changed: i == 2,
                rect: [0.1 * i as f32, 0.85, 0.07, 0.14],
                ..card("Jinx")
            }),
            ocr_ran: true,
            traits_ran: false,
            ms: 1.0,
        };
        let hidden = frame(&names, &read(false), (3, 4), 5);
        assert_eq!((hidden.epoch, hidden.seq, hidden.t_ms), (3, 4, 5));
        assert!(!hidden.visible);
        for (i, slot) in hidden.slots.iter().enumerate() {
            assert_eq!(slot.kind, SlotKind::Unknown);
            assert!(slot.candidate_ids.is_empty());
            assert_eq!(slot.confidence, 0.0);
            assert_eq!(slot.changed, i == 2);
            assert_eq!(slot.rect.x, 0.1 * i as f32);
        }
        let shown = frame(&names, &read(true), (3, 4), 5);
        assert!(shown.visible);
        for slot in &shown.slots {
            assert_eq!(slot.kind, SlotKind::Resolved);
            assert_eq!(slot.candidate_ids, ["DA_Jinx19"]);
        }
        assert!(shown.slots[2].changed && !shown.slots[1].changed);
    }

    #[test]
    fn a_restart_or_a_resize_starts_an_epoch() {
        let mut keys = FrameKeys::default();
        let info = |generation: u64, size: (u32, u32)| FrameInfo {
            run: Run { generation, pid: 7 },
            t_ms: 0,
            captured_at: SystemTime::UNIX_EPOCH,
            size,
            superseded: false,
        };
        let big = (3440, 1440);
        assert_eq!(keys.next(&info(1, big)), (1, 0));
        assert_eq!(keys.next(&info(1, big)), (1, 1));
        keys.restart();
        assert_eq!(keys.next(&info(1, big)), (2, 0));
        assert_eq!(keys.next(&info(1, big)), (2, 1));
        assert_eq!(keys.next(&info(2, big)), (3, 0), "no restart between");
        assert_eq!(keys.next(&info(2, (1920, 1080))), (4, 0));
        assert_eq!(keys.next(&info(2, (1920, 1080))), (4, 1));
    }
}
