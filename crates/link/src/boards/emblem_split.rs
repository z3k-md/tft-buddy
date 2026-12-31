//! Every comp's numbers for the Meta list, with an emblem on the board and without.

use serde::Serialize;
use ts_rs::TS;

use super::numbers::BoardNo;
use super::{Boards, Comp};
use crate::stats::StatsLineup;

/// Fewest boards for a side's numbers to be shown.
const MIN_BOARDS: u32 = 25;

/// A comp's numbers over its boards with an emblem and over those without.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct EmblemSplit {
    pub key: String,
    pub with: Option<CompSlice>,
    pub without: Option<CompSlice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct CompSlice {
    pub count: u32,
    pub avg_place: f64,
    pub top4_rate: f64,
    pub win_rate: f64,
    pub lineup: Option<StatsLineup>,
}

impl Boards {
    pub fn emblem_split(&self) -> Vec<EmblemSplit> {
        let split = |comp: &Comp| {
            let boards = comp.boards.iter();
            let (with, without): (Vec<_>, Vec<_>) = boards.partition(|&&b| self.has_emblem(b));
            EmblemSplit {
                key: comp.name.key.clone(),
                with: self.slice(&with),
                without: self.slice(&without),
            }
        };
        self.comps.iter().map(split).collect()
    }

    fn slice(&self, boards: &[BoardNo]) -> Option<CompSlice> {
        let count = boards.len() as u32;
        if count < MIN_BOARDS {
            return None;
        }
        let places = || boards.iter().map(|&b| self.finish(b).place);
        let share = |most: u8| places().filter(|&p| p <= most).count() as f64 / f64::from(count);
        Some(CompSlice {
            count,
            avg_place: f64::from(places().map(u32::from).sum::<u32>()) / f64::from(count),
            top4_rate: share(4),
            win_rate: share(1),
            lineup: self.top_lineup(boards),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::Sample;

    #[test]
    fn a_comps_numbers_split_by_whether_an_emblem_was_held() {
        let mut b = Sample::default();
        b.add(60, "c", 8, &[1, 4], &[("a", &["jazz"])]);
        b.add(24, "c", 8, &[8], &[("a", &["blade"])]);
        let [split] = &b.boards().emblem_split()[..] else {
            panic!()
        };
        let with = split.with.as_ref().unwrap();
        assert_eq!((with.count, with.avg_place), (60, 2.5));
        assert_eq!((with.top4_rate, with.win_rate), (1.0, 0.5));
        assert_eq!(with.lineup.as_ref().unwrap().count, 60);
        // Too few to say.
        assert_eq!(split.without, None);
    }
}
