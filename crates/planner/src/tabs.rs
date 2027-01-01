//! The boards open in tabs over the planner's board, and which of them the shop highlights.
//!
//! A plan the player hasn't saved is always in a tab: closing that tab is throwing it away. A saved
//! one is there from when it's opened until it's closed. The active plan always has a tab.
//!
//! Up to two tabs are lit: the shop marks the champions of a lit board. The board that's up starts lit
//! when it gets its tab, unless two are lit already. From then on only the player lights a tab or
//! puts it out, whichever is up, and none may be lit.
//!
//! A comp opened to have a look at it is [`Tab::browsed`] until the player does something with it: the
//! next one opened so takes its tab, and its flag as it is, so going through comps leaves one tab.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::plan::Plan;

/// The most boards the shop marks at once.
pub const MAX_LIT: usize = 2;

/// The most boards open at once: one for each colour.
pub const MAX_TABS: usize = FlagColor::ALL.len();

/// The colour of a board's flag, on its tab and on the shop's cards. A board keeps the one it opened
/// with until its tab closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum FlagColor {
    Green,
    Blue,
    Red,
    Purple,
    Orange,
}

impl FlagColor {
    /// In the order tabs take them.
    pub const ALL: [FlagColor; 5] = [
        FlagColor::Green,
        FlagColor::Blue,
        FlagColor::Red,
        FlagColor::Purple,
        FlagColor::Orange,
    ];
}

/// An open board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Tab {
    pub plan_id: String,
    pub color: FlagColor,
    /// The shop marks its champions.
    pub lit: bool,
    /// A comp the player opened and has done nothing with: not changed, saved nor its flag clicked.
    #[serde(default)]
    pub browsed: bool,
}

/// A plan the shop marks, as its cards and the plan strip show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lit {
    /// Its champions, copies included, in plan order.
    pub unit_ids: Vec<String>,
    /// Its flag while another is lit too: with one there's nothing to tell apart.
    pub flag: Option<FlagColor>,
}

/// The open boards, in the order they were opened. The store calls [`Tabs::settle`] after every
/// change to the plans, which keeps the rules above.
#[derive(Debug, Clone, Default)]
pub(crate) struct Tabs(Vec<Tab>);

impl Tabs {
    pub fn new(tabs: Vec<Tab>) -> Tabs {
        // A damaged file may light more than the shop has colours for, or have more than one browsed.
        let (mut lit, mut browsed) = (0, 0);
        let tabs = tabs.into_iter().map(|mut tab| {
            lit += usize::from(tab.lit);
            tab.lit &= lit <= MAX_LIT;
            browsed += usize::from(tab.browsed);
            tab.browsed &= browsed <= 1;
            tab
        });
        Tabs(tabs.collect())
    }

    pub fn list(&self) -> &[Tab] {
        &self.0
    }

    /// The tab that takes over when this plan's goes: the one after it, or else before it.
    pub fn next_to(&self, plan_id: &str) -> Option<&str> {
        let i = self.position(plan_id)?;
        let next = self.0.get(i + 1).or_else(|| self.0.get(i.checked_sub(1)?));
        next.map(|t| t.plan_id.as_str())
    }

    pub fn has(&self, plan_id: &str) -> bool {
        self.position(plan_id).is_some()
    }

    pub fn close(&mut self, plan_id: &str) {
        self.0.retain(|t| t.plan_id != plan_id);
    }

    /// Lights a tab or puts it out. A third one lit takes the place of one the player isn't on.
    pub fn light(&mut self, plan_id: &str, on: bool, active: &str) {
        let Some(i) = self.position(plan_id) else {
            return;
        };
        if on && !self.0[i].lit && self.lit().count() >= MAX_LIT {
            let away = |t: &Tab| t.lit && t.plan_id != active;
            if let Some(tab) = self.0.iter_mut().find(|t| away(t)) {
                tab.lit = false;
            }
        }
        self.0[i].lit = on;
        self.0[i].browsed = false;
    }

    /// Lights this tab and puts out every other.
    pub fn light_only(&mut self, plan_id: &str) {
        for tab in &mut self.0 {
            tab.lit = tab.plan_id == plan_id;
            tab.browsed &= !tab.lit;
        }
    }

    /// The comp being browsed.
    pub fn browsed(&self) -> Option<&str> {
        let tab = self.0.iter().find(|t| t.browsed)?;
        Some(&tab.plan_id)
    }

    pub fn set_browsed(&mut self, plan_id: &str, browsed: bool) {
        for tab in self.0.iter_mut().filter(|t| t.plan_id == plan_id) {
            tab.browsed = browsed;
        }
    }

    /// Gives a plan's tab to another plan.
    pub fn hand_over(&mut self, plan_id: &str, to: &str) {
        for tab in self.0.iter_mut().filter(|t| t.plan_id == plan_id) {
            to.clone_into(&mut tab.plan_id);
        }
    }

    /// Brings the tabs in step with the plans.
    pub fn settle(&mut self, plans: &[Plan], active: &str) {
        self.0.retain_mut(|t| {
            let plan = plans.iter().find(|p| p.id == t.plan_id);
            t.browsed &= plan.is_some_and(|p| !p.saved);
            plan.is_some()
        });
        for plan in plans {
            if (!plan.saved || plan.id == active) && self.position(&plan.id).is_none() {
                let color = self.free_color();
                let lit = plan.id == active && self.lit().count() < MAX_LIT;
                self.0.push(Tab {
                    plan_id: plan.id.clone(),
                    color,
                    lit,
                    browsed: false,
                });
            }
        }
    }

    pub fn lit(&self) -> impl Iterator<Item = &Tab> {
        self.0.iter().filter(|t| t.lit)
    }

    fn position(&self, plan_id: &str) -> Option<usize> {
        self.0.iter().position(|t| t.plan_id == plan_id)
    }

    /// The first colour no tab has. Only a file from before [`MAX_TABS`] can hold more tabs than
    /// colours: then the one the fewest have.
    fn free_color(&self) -> FlagColor {
        let used = |c: &FlagColor| self.0.iter().filter(|t| t.color == *c).count();
        FlagColor::ALL
            .into_iter()
            .min_by_key(used)
            .unwrap_or(FlagColor::Green)
    }
}
