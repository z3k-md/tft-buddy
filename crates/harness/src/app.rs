//! The commands, answered as `src-tauri` answers them.

use std::sync::Arc;

use buddy_link::{Boards, Builds, Filter, Levels, Term};
use buddy_planner::{
    BoardSeen, CollabPickArgs, DoneArgs, EditError, EditOutcome, FieldedUnit, HeldChampion, Hex,
    Match, Plan, PlanState, PlanStore, PlanUnit, PlannerEditArgs, PlansFile, Said, SnapshotOutcome,
    Team, arrange,
};
use buddy_set::{Catalog, SetPack};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::stats::Stats;

/// What each takes is in `src/contract.ts`.
#[derive(Deserialize)]
#[serde(tag = "command", content = "args", rename_all = "snake_case")]
enum Command {
    /// The harness's own: starts the planner.
    Start(Box<Start>),
    PlannerCatalog,
    PlannerState,
    PlannerEdit {
        args: PlannerEditArgs,
    },
    PlannerArrange {
        teams: Vec<Vec<String>>,
    },
    PlannerBoard,
    PlannerSnapshot,
    PlannerCollab,
    PlannerCollabPick {
        args: CollabPickArgs,
    },
    PlannerDoneList,
    PlannerDone {
        args: DoneArgs,
    },
    StatsOverview,
    StatsBuilds {
        unit_id: String,
        holding: Vec<String>,
    },
    StatsFinishes {
        unit_ids: Vec<String>,
    },
    StatsExplore {
        terms: Vec<Term>,
        levels: Option<Levels>,
    },
    StatsTable {
        filters: Vec<Filter>,
        levels: Option<Levels>,
    },
    StatsFit {
        team: Vec<String>,
        unit_id: String,
        levels: Option<Levels>,
    },
    StatsBreakdown {
        unit_ids: Vec<String>,
        bonus_traits: Vec<String>,
    },
    StatsEmblemSplit,
}

#[derive(Deserialize)]
struct Start {
    /// The bundled one when `None`.
    pack: Option<SetPack>,
    /// The first is up.
    plans: Vec<Plan>,
    /// Who stands on the board in the game.
    fielded: Vec<PlanUnit>,
    /// Whether there's a stats server.
    stats: bool,
}

pub struct App {
    catalog: Arc<Catalog>,
    store: PlanStore,
    this_match: Match,
    fielded: Vec<PlanUnit>,
    stats: Option<Stats>,
}

/// Answers a call, `[now_ms, { command, args }]`, with `{ Ok }` or, refused, `{ Err }`.
pub fn answer(app: &mut Option<App>, call: &[u8]) -> String {
    match run(app, call) {
        Ok(answer) => format!(r#"{{"Ok":{answer}}}"#),
        Err(why) => format!(r#"{{"Err":{why}}}"#),
    }
}

fn run(app: &mut Option<App>, call: &[u8]) -> Result<String, Value> {
    let (now_ms, command) = serde_json::from_slice(call).map_err(|e| e.to_string())?;
    if let Command::Start(start) = command {
        *app = Some(App::new(*start, now_ms));
        return written(&());
    }
    let app = app.as_mut().ok_or("the planner hasn't started")?;
    app.answer(command, now_ms)
}

/// As the app sends it: through a [`Value`], 0.97 becomes 0.9700000286102295.
fn written(answer: &impl Serialize) -> Result<String, Value> {
    serde_json::to_string(answer).map_err(|e| e.to_string().into())
}

fn refused(e: EditError) -> Value {
    json!(e)
}

impl App {
    fn new(start: Start, now_ms: u64) -> Self {
        let pack = start.pack.unwrap_or_else(SetPack::bundled);
        let catalog = Arc::new(Catalog::from_setpack(&pack));
        let file = PlansFile {
            plans: start.plans,
            ..PlansFile::default()
        };
        Self {
            store: PlanStore::new(catalog.clone(), Some(file), now_ms),
            this_match: Match::resume(catalog.clone(), None, now_ms),
            fielded: start.fielded,
            stats: start.stats.then(|| Stats::new(catalog.clone())),
            catalog,
        }
    }

    fn answer(&mut self, command: Command, now_ms: u64) -> Result<String, Value> {
        match command {
            Command::Start(_) => Err("the planner has started".into()),
            Command::PlannerCatalog => written(&*self.catalog),
            Command::PlannerState => written(&self.store.state()),
            Command::PlannerEdit { args } => written(&self.edit(args, now_ms).map_err(refused)?),
            Command::PlannerArrange { teams } => {
                let hexes = teams.into_iter().map(|team| self.arrange(team));
                written(&hexes.collect::<Vec<_>>())
            }
            Command::PlannerBoard => written(&BoardSeen {
                units: self.fielded.len(),
            }),
            Command::PlannerSnapshot => written(&self.snapshot(now_ms).map_err(refused)?),
            Command::PlannerCollab => written(&self.this_match.collab()),
            Command::PlannerCollabPick { args } => {
                self.this_match.say(Said::Collab(args.group));
                written(&self.this_match.collab())
            }
            Command::PlannerDoneList => written(self.this_match.done()),
            Command::PlannerDone { args } => {
                if self.catalog.unit(&args.unit_id).is_some() {
                    self.this_match.say(Said::Done(args));
                }
                written(self.this_match.done())
            }
            Command::StatsOverview => written(&match &self.stats {
                Some(stats) => json!({
                    "status": { "kind": "ready" },
                    "fetched_ms": now_ms,
                    "pack": stats.overview(),
                }),
                None => json!({ "status": { "kind": "off" }, "fetched_ms": null, "pack": null }),
            }),
            Command::StatsBuilds { unit_id, holding } => {
                let stats = self.stats.as_ref();
                written(&stats.map(|s| Builds::of(&s.pack, &unit_id, &holding)))
            }
            Command::StatsFinishes { unit_ids } => {
                let stats = self.stats.as_ref();
                written(&stats.map_or_else(Vec::new, |s| s.pack.finishes_for(&unit_ids)))
            }
            Command::StatsExplore { terms, levels } => {
                let answer = self.boards()?.explore(&terms, levels.unwrap_or_default());
                written(&answer.map_err(|e| e.to_string())?)
            }
            Command::StatsTable { filters, levels } => {
                let answer = self.boards()?.table(&filters, levels.unwrap_or_default());
                written(&answer.map_err(|e| e.to_string())?)
            }
            Command::StatsFit {
                team,
                unit_id,
                levels,
            } => {
                let levels = levels.unwrap_or_default();
                written(&self.boards()?.fit(&team, &unit_id, levels))
            }
            Command::StatsBreakdown {
                unit_ids,
                bonus_traits,
            } => written(&self.boards()?.breakdown(&unit_ids, &bonus_traits)),
            Command::StatsEmblemSplit => written(&self.boards()?.emblem_split()),
        }
    }

    fn boards(&self) -> Result<&Boards, &'static str> {
        let stats = self.stats.as_ref().map(Stats::boards);
        stats.ok_or("This needs a catalog server with stats for this set.")
    }

    fn holders(&self, team: &Team) -> Vec<String> {
        let stats = self.stats.as_ref();
        stats.map_or_else(Vec::new, |s| s.holders(team))
    }

    fn edit(&mut self, args: PlannerEditArgs, now_ms: u64) -> Result<EditOutcome, EditError> {
        let team = self.store.team_of(&args.edit);
        let holders = team.map_or_else(Vec::new, |team| self.holders(&team));
        let revision = args.expected_revision;
        let report = self.store.edit(revision, args.edit, &holders, now_ms)?;
        let state = self.saved();
        Ok(EditOutcome { state, report })
    }

    fn arrange(&self, unit_ids: Vec<String>) -> Vec<Option<Hex>> {
        let team = Team {
            unit_ids,
            ..Team::default()
        };
        arrange(&self.catalog, &team, &self.holders(&team))
    }

    /// Everyone on the board in the game has one star, and two on the bench have two.
    fn snapshot(&mut self, now_ms: u64) -> Result<SnapshotOutcome, EditError> {
        let fielded = |unit: &PlanUnit| {
            Some(FieldedUnit {
                unit_id: Some(unit.unit_id.clone()),
                star: Some(1),
                hex: unit.hex?,
            })
        };
        let units: Vec<FieldedUnit> = self.fielded.iter().filter_map(fielded).collect();
        let copied = self.store.snapshot(&units, Vec::new(), now_ms)?;
        let state = self.saved();
        let held = |id: &str, star| HeldChampion {
            unit_id: id.to_owned(),
            star,
        };
        let on_board = self.fielded.iter().map(|u| held(&u.unit_id, 1));
        let on_bench = ["DA_Kayn19", "DA_Neeko19"].map(|id| held(id, 2));
        Ok(SnapshotOutcome {
            state,
            added: copied.added,
            unread: copied.unread,
            extra: copied.extra,
            round: Some("3-2".into()),
            changing: false,
            emblems_read: true,
            held: on_board.chain(on_bench).collect(),
        })
    }

    /// With no disk, a change is as good as written.
    fn saved(&mut self) -> PlanState {
        self.store.written(self.store.revision(), Ok(()));
        self.store.state()
    }
}
