//! Looks kept for the units left standing.

use image::RgbImage;

use super::picture::{apart, coarse, inside, picture};
use super::{Look, Sight};
use crate::cut::Cut;
use crate::layout::Px;

/// The last look at each unit that named it by itself. One that still looks the same where it stood
/// needs no other for a while: the network is most of what a board costs to read.
#[derive(Default)]
pub struct Glances(Vec<Glance>);

struct Glance {
    bar: Px,
    coarse: Vec<f32>,
    look: Look,
    t_ms: u64,
    /// Whether the board being read has its unit.
    there: bool,
}

/// How long a look does for a unit that hasn't changed, ms.
const LASTS_MS: u64 = 3_000;
/// How far a picture may be from the one looked at, both [`coarse`], of 255. A second apart, six in
/// ten pictures of a unit left standing are nearer, and of 126 put where another had stood none came
/// nearer than 5.
const SAME: f32 = 4.0;

impl Glances {
    /// Looks at the unit whose bar is at `bar` in a cut captured at `t_ms`, through a picture
    /// `times` its usual size ([`Sight::look`]).
    pub fn look(&mut self, cut: &Cut, bar: Px, times: f32) -> Look {
        let look = self.look_in(&picture(cut, bar, times), bar, cut.meta.t_ms);
        Look {
            giant: times > 1.0,
            ..look
        }
    }

    /// The same from the unit's saved [`portrait`](super::portrait).
    pub fn look_at(&mut self, portrait: &RgbImage, bar: Px, t_ms: u64) -> Look {
        self.look_in(&inside(portrait), bar, t_ms)
    }

    /// Forgets the units the board just read hadn't got. Call it after each.
    pub fn end_board(&mut self) {
        self.0.retain_mut(|g| std::mem::take(&mut g.there));
    }

    fn look_in(&mut self, picture: &[f32], bar: Px, t_ms: u64) -> Look {
        let coarse = coarse(picture);
        let last = self.0.iter_mut().find(|g| g.bar == bar);
        if let Some(g) = last
            && t_ms.saturating_sub(g.t_ms) < LASTS_MS
            && apart(&g.coarse, &coarse) < SAME
        {
            g.there = true;
            buddy_perf::count("sight.same", "");
            return g.look.clone();
        }
        let look = {
            let _span = buddy_perf::span("sight.look");
            Sight::shared().judge(picture)
        };
        self.0.retain(|g| g.bar != bar);
        if look.champion().is_some() {
            self.0.push(Glance {
                bar,
                coarse,
                look: look.clone(),
                t_ms,
                there: true,
            });
        }
        look
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sight::picture::scaled;
    use crate::sight::{SIDE, Says, Sign};

    #[test]
    fn a_unit_left_standing_keeps_its_last_look_for_a_while() {
        let grey = |v: f32| vec![scaled(v); SIDE * SIDE * 3];
        let bar = Px::default();
        let elsewhere = Px { x: 9, ..bar };
        let named = Look {
            sign: Sign::along(0),
            near: Vec::new(),
            says: Says::Champion("DA_Jinx19".into()),
            giant: false,
        };
        // Whether a look at `t_ms` is still the one from 1,000 ms.
        let kept = |v: f32, bar: Px, t_ms: u64| {
            let mut glances = Glances(vec![Glance {
                bar: Px::default(),
                coarse: coarse(&grey(0.5)),
                look: named.clone(),
                t_ms: 1_000,
                there: false,
            }]);
            glances.look_in(&grey(v), bar, t_ms) == named
        };
        assert!(kept(0.51, bar, 1_300));
        assert!(!kept(0.55, bar, 1_300), "it changed");
        assert!(!kept(0.5, elsewhere, 1_300), "it moved");
        assert!(!kept(0.5, bar, 1_000 + LASTS_MS), "it was long ago");
    }
}
