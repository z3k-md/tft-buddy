//! The boards open in tabs over the planner's board, and which of them the shop highlights.
//!
//! A plan the player hasn't saved is always in a tab: closing that tab is throwing it away. A saved
//! one is there from when it's opened until it's closed. The active plan always has a tab.
//!
//! One or two tabs are lit: the shop marks the champions of a lit board. While one is lit, it's the
//! active plan's, whichever that is. Once the player lights a second, both stay lit as they move
//! from tab to tab, until they put one out or close it.

use serde::{Deserialize, Serialize};

use crate::plan::Plan;

/// The most boards the shop marks at once.
pub const MAX_LIT: usize = 2;

/// The colour of a board's flag, on its tab and on the shop's cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tab {
    pub plan_id: String,
    pub color: FlagColor,
    /// The shop marks its champions.
    pub lit: bool,
}

/// The open boards, in the order they were opened. The store calls [`Tabs::settle`] after every
/// change to the plans, which keeps the rules above.
#[derive(Debug, Clone, Default)]
pub(crate) struct Tabs(Vec<Tab>);

impl Tabs {
    pub fn new(tabs: Vec<Tab>) -> Tabs {
        Tabs(tabs)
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
    }

    /// Gives a tab a colour. One that has it already takes this tab's old one.
    pub fn paint(&mut self, plan_id: &str, color: FlagColor) {
        let Some(i) = self.position(plan_id) else {
            return;
        };
        let old = self.0[i].color;
        if let Some(other) = self.0.iter_mut().find(|t| t.color == color) {
            other.color = old;
        }
        self.0[i].color = color;
    }

    /// Brings the tabs in step with the plans.
    pub fn settle(&mut self, plans: &[Plan], active: &str) {
        self.0.retain(|t| plans.iter().any(|p| p.id == t.plan_id));
        for plan in plans {
            if (!plan.saved || plan.id == active) && self.position(&plan.id).is_none() {
                let color = self.free_color();
                self.0.push(Tab {
                    plan_id: plan.id.clone(),
                    color,
                    lit: false,
                });
            }
        }
        if self.lit().count() != MAX_LIT {
            for tab in &mut self.0 {
                tab.lit = tab.plan_id == active;
            }
        }
        // Past five tabs colours repeat, but never on the two the shop shows.
        let lit: Vec<usize> = (0..self.0.len()).filter(|&i| self.0[i].lit).collect();
        if let [a, b] = lit[..]
            && self.0[a].color == self.0[b].color
        {
            self.0[b].color = self.free_color();
        }
    }

    fn lit(&self) -> impl Iterator<Item = &Tab> {
        self.0.iter().filter(|t| t.lit)
    }

    fn position(&self, plan_id: &str) -> Option<usize> {
        self.0.iter().position(|t| t.plan_id == plan_id)
    }

    /// The colour the fewest tabs have, the first of them.
    fn free_color(&self) -> FlagColor {
        let used = |c: &FlagColor| self.0.iter().filter(|t| t.color == *c).count();
        FlagColor::ALL
            .into_iter()
            .min_by_key(used)
            .unwrap_or(FlagColor::Green)
    }
}
