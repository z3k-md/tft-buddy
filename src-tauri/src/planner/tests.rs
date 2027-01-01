//! What the windows hear, and in which order, as the match and the plans change.

use std::cell::RefCell;
use std::time::{Duration, SystemTime};

use buddy_match::{Latest, MatchState, Sight, Spot, Unit};
use buddy_planner::{CollabPickArgs, DoneArgs, NormRect, PlanEdit, ShopFrame, ShopSlot, SlotKind};

use super::*;
use crate::data::testing::TempDir;
use crate::live::handoff::Run;
use crate::live::shop_worker::FrameInfo;
use crate::settings::ServerSettings;

const JINX: &str = "DA_Jinx19";

/// A read of a shop of five Jinxes, or of a screen without one.
pub(super) fn jinx_shop(t_ms: u64, visible: bool) -> ShopFrame {
    let slot = |i| ShopSlot {
        kind: if visible {
            SlotKind::Resolved
        } else {
            SlotKind::Unknown
        },
        candidate_ids: visible.then(|| JINX.into()).into_iter().collect(),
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
    /// The planner's files, for as long as it lives.
    _dir: TempDir,
}

impl Told {
    fn new(name: &str) -> Told {
        let dir = TempDir::new(name);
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
            _dir: dir,
        }
    }

    /// In a match of game process 1 whose shop was last shown at `t_ms`, with a comp up, a champion
    /// ticked off, a Collab group picked and a board seen.
    fn playing(name: &str, t_ms: u64) -> Told {
        let told = Told::new(name);
        told.planner.note_game(Some(1));
        told.shop(t_ms, true);
        let edit = PlanEdit::AddComp {
            name: Some("Comp".into()),
            unit_ids: vec![JINX.into()],
            bonus_traits: vec![],
            browsed: false,
        };
        let expected_revision = told.planner.state().revision;
        let args = PlannerEditArgs {
            expected_revision,
            edit,
        };
        told.planner.edit(args).unwrap();
        told.tick(JINX);
        told.planner.pick_collab(CollabPickArgs { group: Some(2) });
        told.planner.sight(Sight::Match(&one_jinx(t_ms)), false);
        told.heard();
        told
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
fn a_new_game_clears_the_last_ones_ticks_board_and_plan_once() {
    let told = Told::playing("planner-game", now_ms());
    told.planner.note_game(Some(1));
    assert!(told.heard().is_empty(), "the same one");
    told.planner.note_game(Some(2));
    assert_eq!(told.heard(), RESET);
    told.planner.note_game(Some(2));
    assert!(told.heard().is_empty());
}

#[test]
fn a_loading_screen_clears_the_last_match_once() {
    let told = Told::playing("planner-loading", now_ms());
    told.planner.sight(Sight::Loading, true);
    assert_eq!(told.heard(), RESET);
    told.planner.sight(Sight::Loading, true);
    assert!(told.heard().is_empty());
}

/// In the lobby, so a comp built in the queue stays.
#[test]
fn a_match_is_over_once_its_shop_has_been_away_a_while() {
    let start = now_ms();
    let told = Told::playing("planner-lobby", start);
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
    let start = now_ms();
    let told = Told::playing("planner-marks", start);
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
    let start = now_ms();
    let told = Told::playing("planner-log", start);
    LOGGED.take();
    told.planner.snapshot().unwrap();
    told.tick("DA_Lux19");
    told.shop(start + 80_000, false);
    told.planner.sight(Sight::Loading, true);
    told.planner.note_game(Some(2));
    assert!(told.heard().len() > RESET.len());
    assert_eq!(LOGGED.take(), [""; 0]);
}

/// One thread sees the board as another finds the match over.
#[test]
fn a_board_is_told_of_before_it_is_forgotten() {
    let start = now_ms();
    let mut told = Told::playing("planner-board-order", start);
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
