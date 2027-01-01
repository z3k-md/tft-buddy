//! What the windows hear, and in which order, as the match and the plans change.

use std::cell::RefCell;
use std::time::{Duration, SystemTime};

use buddy_match::{Latest, MatchState, MatchUpdate, ShopSlot, Spot, Unit};
use buddy_planner::{CollabPickArgs, DoneArgs, NormRect, PlanEdit, ShopFrame, SlotRead};

use super::*;
use crate::data::testing::TempDir;
use crate::live::handoff::Run;
use crate::live::shop_worker::FrameInfo;
use crate::settings::ServerSettings;

const JINX: &str = "DA_Jinx19";

/// A read of a shop of five Jinxes, or of a screen without one.
pub(super) fn jinx_shop(t_ms: u64, visible: bool) -> ShopFrame {
    let slot = |i| SlotRead {
        slot: ShopSlot::Card {
            unit_ids: visible.then(|| JINX.into()).into_iter().collect(),
        },
        changed: false,
        rect: NormRect {
            x: 0.25 + i as f32 * 0.1,
            y: 0.86,
            w: 0.09,
            h: 0.12,
        },
        traits: None,
        confirmed: false,
    };
    ShopFrame {
        epoch: 1,
        seq: t_ms,
        t_ms,
        visible,
        slots: std::array::from_fn(slot),
    }
}

/// A board of one Jinx, seen at `t_ms`.
fn one_jinx(t_ms: u64) -> MatchState {
    let jinx = Unit {
        unit_id: Some(JINX.into()),
        star: Some(1),
        spot: Spot::Hex { row: 3, column: 6 },
    };
    MatchState {
        units: Some(Latest {
            value: vec![jinx],
            as_of_ms: t_ms,
        }),
        ..MatchState::default()
    }
}

/// A planner, and a word for each thing it told the windows.
struct Told {
    planner: Planner,
    news: Arc<Mutex<Vec<String>>>,
    /// When the shop was last shown, Unix ms.
    shop_ms: u64,
    /// The planner's files, for as long as it lives.
    dir: TempDir,
}

impl Told {
    fn new(name: &str) -> Told {
        Told::start(TempDir::new(name))
    }

    /// The app is closed, and started again.
    fn restarted(self) -> Told {
        self.planner.flush();
        let Told { shop_ms, dir, .. } = self;
        Told {
            shop_ms,
            ..Told::start(dir)
        }
    }

    fn start(dir: TempDir) -> Told {
        let catalog = Arc::new(Catalog::bundled());
        let off = ServerSettings {
            server_url: "off".into(),
            ..ServerSettings::default()
        };
        let stats = Stats::start(|| (), &dir, catalog.clone(), &off);
        let news = Arc::<Mutex<Vec<String>>>::default();
        let heard = news.clone();
        let tell: Tell = Box::new(move |news| {
            lock(&heard).push(match news {
                // Said with every look.
                News::InMatch(_) | News::Dock(_) => return,
                News::State(state) => format!("{:?}", state.active.name),
                News::Marks(_) => "marks".into(),
                News::Boxes(marks) => format!("boxes {}", marks.marks.len()),
                News::Collab(_) => "collab".into(),
                News::Done(done) => format!("done {}", done.len()),
                News::Board(seen) => format!("board {}", seen.units),
                News::Strip(strip) => format!("strip {}", strip.rows.len()),
            });
        });
        let planner = Planner::new(tell, catalog, stats, &dir, None);
        Told {
            planner,
            news,
            shop_ms: 0,
            dir,
        }
    }

    /// In a match of game process 1, with a comp up, a champion ticked off, a Collab group picked, a
    /// board seen, and then the shop.
    fn playing(name: &str) -> Told {
        let mut told = Told::new(name);
        told.planner.note_game(Some(1));
        told.shop(now_ms(), true);
        told.comp("Comp");
        told.tick(JINX);
        told.planner.pick_collab(CollabPickArgs { group: Some(2) });
        told.shop_ms = now_ms();
        let board = one_jinx(told.shop_ms);
        told.planner.match_update(MatchUpdate::Match(&board), false);
        told.shop(told.shop_ms, true);
        told.heard();
        told
    }

    /// Opens a comp's board.
    fn comp(&self, name: &str) {
        let edit = PlanEdit::AddComp {
            name: Some(name.into()),
            unit_ids: vec![JINX.into()],
            bonus_traits: vec![],
            browsed: false,
        };
        let expected_revision = self.planner.state().revision;
        let args = PlannerEditArgs {
            expected_revision,
            edit,
        };
        self.planner.edit(args).unwrap();
    }

    /// The comp the player builds once the match is played: a moment later, by the clock.
    fn built_in_the_queue(&self) {
        std::thread::sleep(Duration::from_millis(5));
        self.comp("Next");
        self.heard();
    }

    /// What was told since this was last asked.
    fn heard(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.news))
    }

    fn tick(&self, unit_id: &str) -> Vec<String> {
        self.set_done(unit_id, true)
    }

    fn set_done(&self, unit_id: &str, done: bool) -> Vec<String> {
        let unit_id = unit_id.into();
        self.planner.set_done(DoneArgs { unit_id, done })
    }

    fn shop(&self, t_ms: u64, visible: bool) {
        self.read_shop(t_ms, visible, false);
    }

    fn read_shop(&self, t_ms: u64, visible: bool, marks_on: bool) {
        let frame = jinx_shop(t_ms, visible);
        let info = FrameInfo {
            run: Run {
                generation: 1,
                pid: 1,
            },
            captured_at: SystemTime::now(),
            size: (3440, 1440),
            superseded: false,
        };
        let change = self.planner.shop_frame(&frame, marks_on, info);
        self.planner.settle(change);
    }
}

/// All that was known of the last match goes, then its plan.
const RESET: [&str; 4] = ["collab", "done 0", "board 0", "\"New board\""];

#[test]
fn a_reconnect_changes_nothing() {
    let told = Told::playing("planner-reconnect");
    told.planner.note_game(Some(1));
    told.planner.note_game(None);
    told.planner.note_game(Some(2));
    told.planner.match_update(MatchUpdate::Loading, true);
    assert!(told.heard().is_empty());
    assert_eq!(told.planner.done(), [JINX]);
}

#[test]
fn a_loading_screen_clears_the_last_match_once() {
    let told = Told::playing("planner-loading");
    told.planner.match_update(MatchUpdate::Loading, true);
    assert_eq!(told.heard(), RESET);
    told.planner.match_update(MatchUpdate::Loading, true);
    assert!(told.heard().is_empty());
}

/// A quick queue: the last match isn't known to be over until the loading screen of the next.
#[test]
fn a_comp_built_in_the_queue_outlives_a_loading_screen() {
    let told = Told::playing("planner-queue-loading");
    told.built_in_the_queue();
    told.planner.match_update(MatchUpdate::Loading, true);
    assert_eq!(told.heard(), ["collab", "done 0", "board 0", "\"Next\""]);
    assert_eq!(told.planner.state().plans.len(), 1);
}

#[test]
fn a_comp_built_in_the_queue_outlives_the_wait_that_ends_the_match() {
    let told = Told::playing("planner-queue-wait");
    told.shop(told.shop_ms + 3_000, false);
    told.built_in_the_queue();
    told.shop(told.shop_ms + 80_000, false);
    assert_eq!(told.heard(), ["collab", "done 0", "board 0", "\"Next\""]);
    assert_eq!(told.planner.state().plans.len(), 1);
}

/// The last match's goes, though the app wasn't there to see it end.
#[test]
fn a_comp_built_in_the_queue_outlives_an_app_restart() {
    let told = Told::playing("planner-queue-restart");
    told.built_in_the_queue();
    let told = told.restarted();
    told.planner.note_game(Some(1));
    told.planner.match_update(MatchUpdate::Loading, true);
    let plans = told.planner.state().plans;
    let names: Vec<_> = plans.iter().map(|plan| plan.name.as_str()).collect();
    assert_eq!(names, ["Next"]);
}

#[test]
fn a_match_is_over_once_its_shop_has_been_away_a_while() {
    let told = Told::playing("planner-lobby");
    let start = told.shop_ms;
    for s in (1..=70).step_by(3) {
        told.shop(start + s * 1000, false);
    }
    assert!(told.heard().is_empty(), "a carousel");
    told.shop(start + 80_000, false);
    assert_eq!(told.heard(), RESET);
    told.shop(start + 90_000, false);
    assert!(told.heard().is_empty());
}

#[test]
fn a_tick_goes_out_with_the_rest_unless_the_set_has_no_such_champion() {
    let told = Told::new("planner-ticks");
    assert_eq!(told.tick(JINX), [JINX]);
    assert_eq!(told.tick("DA_Nobody"), [JINX]);
    assert_eq!(told.heard(), ["done 1", "done 1"]);
}

#[test]
fn a_planned_champions_cards_are_marked_until_its_ticked_off() {
    let told = Told::playing("planner-marks");
    let start = told.shop_ms;
    told.set_done(JINX, false);
    told.heard();
    told.read_shop(start + 20, true, true);
    assert_eq!(told.heard(), ["marks", "boxes 5"]);
    told.tick(JINX);
    told.heard();
    told.read_shop(start + 40, true, true);
    assert_eq!(told.heard(), ["marks", "boxes 0"]);
}

thread_local! {
    /// What this thread logged at the level a release build writes down.
    static LOGGED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

struct Heard;

impl log::Log for Heard {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, line: &log::Record<'_>) {
        LOGGED.with_borrow_mut(|logged| logged.push(line.args().to_string()));
    }

    fn flush(&self) {}
}

/// docs/compliance.md promises it.
#[test]
fn a_release_build_logs_nothing_of_a_match() {
    log::set_logger(&Heard).unwrap();
    log::set_max_level(log::LevelFilter::Info);
    let told = Told::playing("planner-log");
    let start = told.shop_ms;
    LOGGED.take();
    told.planner.snapshot().unwrap();
    told.tick("DA_Lux19");
    told.shop(start + 80_000, false);
    told.planner.match_update(MatchUpdate::Loading, true);
    told.planner.note_game(Some(2));
    assert!(told.heard().len() > RESET.len());
    assert_eq!(LOGGED.take(), [""; 0]);
}

/// One thread sees the board as another finds the match over.
#[test]
fn a_board_is_told_of_before_it_is_forgotten() {
    let mut told = Told::playing("planner-board-order");
    let start = told.shop_ms;
    told.planner.forget_board(start + 1);
    told.heard();
    let (telling, is_telling) = std::sync::mpsc::channel();
    let (news, telling) = (told.news.clone(), Mutex::new(telling));
    told.planner.tell = Box::new(move |said| {
        let News::Board(seen) = said else { return };
        if seen.units > 0 {
            lock(&telling).send(()).unwrap();
            std::thread::sleep(Duration::from_millis(100));
        }
        lock(&news).push(format!("board {}", seen.units));
    });
    std::thread::scope(|s| {
        s.spawn(|| told.planner.sync_board(&one_jinx(start + 2)));
        is_telling.recv().unwrap();
        told.planner.forget_board(start + 3);
    });
    assert_eq!(told.heard(), ["board 1", "board 0"]);
}
