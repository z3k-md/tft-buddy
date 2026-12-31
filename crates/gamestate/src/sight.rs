//! Which champion a unit is, by its picture alone: a small convolutional network over the pixels
//! under its health bar.
//!
//! It turns the picture into a [`Sign`], a direction in a space where every picture of one
//! champion points the same way, whatever arena it stands in, and names the champion whose own
//! direction is nearest. A picture of no unit (a tooltip over it, or the bare floor a unit left as a
//! fight began) has a direction of its own, which says [`Says::Nothing`]. And a unit that isn't near
//! any one champion's direction is a [`Says::Stranger`]: a champion it doesn't know, or one it can't
//! make out. So is one it knows too thinly to be trusted with: that champion keeps its own
//! direction, so that its pictures don't pass for a lookalike's, but gives no name. A wrong name is
//! much worse than none.
//!
//! The network is `sight.bin`, about 1 MB. It runs on the CPU in plain Rust, about 0.6 ms a unit
//! ([`net`]).

use std::sync::OnceLock;

use image::RgbImage;

use crate::cut::Cut;
use crate::layout::Px;

mod glances;
mod layers;
mod net;
mod picture;

pub use glances::Glances;
use net::{Net, run};
pub use picture::portrait;
use picture::{inside, picture};

/// The picture's sides, in network pixels: each covers 2×2 pixels of a 1440-tall window.
const SIDE: usize = 80;
const CELL: f32 = 2.0;
/// From the bar's top down to the picture's.
const BELOW_BAR: f32 = 8.0;
/// Cells a [`portrait`] has beyond the picture on each side, and above it: the bar itself shows.
const EDGE: usize = 12;
const ABOVE: usize = 17;

/// The sides of a [`portrait`].
pub const PORTRAIT: u32 = (SIDE + 2 * EDGE) as u32;

/// How sure sight must be for a name, from one look and from [`ENOUGH`] or more: how near the
/// champion's direction the picture points, as a cosine, and how much nearer than to the next one's,
/// added up.
const SURE_AT_ONCE: f32 = 0.9;
const SURE: f32 = 0.75;
/// Looks by which the bar is down to [`SURE`].
pub(crate) const ENOUGH: f32 = 3.0;
/// However near, it must be this much nearer than the next.
const CLEAR: f32 = 0.1;
/// How near a look at any champion is to one of them at least: an item anvil comes to 0.40, champions
/// on the bench in a fight to 0.44 and more.
const SHOWS: f32 = 0.42;

/// What a unit looks like: a unit-length direction, in 127ths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sign(Vec<i8>);

impl Sign {
    fn of(v: &[f32]) -> Sign {
        let length = length(v);
        let numbers = v.iter().map(|x| (x / length * 127.0).round() as i8);
        Sign(numbers.collect())
    }

    /// A sign along one axis of its own, for tests.
    #[cfg(test)]
    pub(crate) fn along(axis: usize) -> Sign {
        Sign((0..16).map(|i| if i == axis { 127 } else { 0 }).collect())
    }

    /// The same, leaning toward another axis: not quite half like it, for tests.
    #[cfg(test)]
    pub(crate) fn leaning(axis: usize, toward: usize) -> Sign {
        let mut sign = Sign::along(axis);
        sign.0[toward] = 64;
        sign
    }

    /// The cosine between two signs: 1 for the same picture.
    pub fn likeness(&self, other: &Sign) -> f32 {
        let dot = |a: &[i8], b: &[i8]| -> f32 {
            let sum: i32 = a.iter().zip(b).map(|(&a, &b)| a as i32 * b as i32).sum();
            sum as f32
        };
        let lengths = dot(&self.0, &self.0) * dot(&other.0, &other.0);
        dot(&self.0, &other.0) / lengths.sqrt().max(1.0)
    }
}

/// What a picture says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Says {
    /// This champion, by unit id.
    Champion(String),
    /// A unit, but not one it can name.
    Stranger,
    /// No unit: something lies over it, or it isn't there.
    Nothing,
}

/// One look at a unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub sign: Sign,
    /// How near it is to each direction the network knows, a cosine in 127ths. The mean over a few
    /// looks says more than any of them ([`Sight::settle`]).
    pub near: Vec<i8>,
    /// What it says by itself.
    pub says: Says,
    /// Whether the unit is larger than any should be ([`Sight::look`]).
    pub giant: bool,
}

impl Look {
    pub fn champion(&self) -> Option<&str> {
        match &self.says {
            Says::Champion(id) => Some(id),
            _ => None,
        }
    }

    /// How near it is to each direction, as cosines.
    pub(crate) fn cosines(&self) -> Vec<f32> {
        self.near.iter().map(|n| f32::from(*n) / 127.0).collect()
    }
}

/// The network and the champions it knows.
pub struct Sight {
    net: Net,
    /// `[toward][sign]`, each unit-length.
    directions: Vec<f32>,
    toward: Vec<Toward>,
}

/// What one of the network's directions is of.
enum Toward {
    /// This champion, by unit id.
    Champion(String),
    /// This one, too thinly known to name.
    Thin(String),
    /// A unit that's no champion there is.
    Other,
    Nothing,
}

impl Toward {
    /// The champion it's of, whether or not that one can be named.
    fn champion(&self) -> Option<&str> {
        match self {
            Toward::Champion(id) | Toward::Thin(id) => Some(id),
            Toward::Other | Toward::Nothing => None,
        }
    }

    fn name(&self) -> Option<&str> {
        match self {
            Toward::Champion(id) => Some(id),
            _ => None,
        }
    }
}

/// The network the app ships.
const SHIPPED: &[u8] = include_bytes!("sight.bin");

static SHARED: OnceLock<Sight> = OnceLock::new();

/// Looks at every unit from here on with the network in `file`, for the benchmark. Call it before
/// anything is looked at. Says whether it was in time.
pub fn use_network(file: &[u8]) -> Result<bool, String> {
    Ok(SHARED.set(Sight::parse(file)?).is_ok())
}

impl Sight {
    /// The network the app ships, unless [`use_network`] gave another.
    pub fn shared() -> &'static Sight {
        SHARED.get_or_init(|| Sight::parse(SHIPPED).expect("sight.bin is whole"))
    }

    /// Tells the network the app ships from any other: performance logs are told apart by it.
    pub fn shipped() -> String {
        // FNV-1a.
        let hash = SHIPPED
            .iter()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
            });
        format!("{:08x}", hash >> 32)
    }

    /// How near a look toward one champion, or no one, is to each direction, for tests.
    #[cfg(test)]
    pub(crate) fn toward(&self, champion: Option<(&str, f32)>) -> Vec<i8> {
        let near = |toward: &Toward| match champion {
            Some((id, how)) if toward.name() == Some(id) => (how * 127.0) as i8,
            _ => 0,
        };
        self.toward.iter().map(near).collect()
    }

    /// The champions it can name, by unit id.
    pub fn knows(&self) -> impl Iterator<Item = &str> {
        self.toward.iter().filter_map(Toward::name)
    }

    /// How near each champion that has a direction is, by unit id, the thinly known ones too: `near`
    /// is a look's or the mean of a few. In no order.
    pub fn champions(&self, near: &[f32]) -> impl Iterator<Item = (&str, f32)> {
        let all = self.toward.iter().zip(near);
        all.filter_map(|(toward, near)| Some((toward.champion()?, *near)))
    }

    /// The champion a look is nearest to, however far, and how near that is.
    pub fn nearest_champion(&self, look: &Look) -> Option<(&str, f32)> {
        self.champions(&look.cosines())
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Looks at the unit whose health bar is at `bar`, in frame pixels, through a picture `times` as
    /// wide and tall as usual: a unit that much larger than it should be looks its usual size in it.
    pub fn look(&self, cut: &Cut, bar: Px, times: f32) -> Look {
        Look {
            giant: times > 1.0,
            ..self.judge(&picture(cut, bar, times))
        }
    }

    /// The same from the unit's saved [`portrait`].
    pub fn look_at(&self, portrait: &RgbImage) -> Look {
        self.judge(&inside(portrait))
    }

    fn judge(&self, picture: &[f32]) -> Look {
        self.look_along(&run(&self.net, picture))
    }

    /// What the direction a picture points says.
    fn look_along(&self, v: &[f32]) -> Look {
        let length = length(v);
        let near: Vec<f32> = self
            .directions
            .chunks_exact(v.len())
            .map(|d| v.iter().zip(d).map(|(a, b)| a * b).sum::<f32>() / length)
            .collect();
        let nearest = nearest(&near).map(|(i, _, _)| &self.toward[i]);
        let says = match self.settle(&near, 1.0) {
            Some(name) => Says::Champion(name.to_owned()),
            None if matches!(nearest, Some(Toward::Nothing)) => Says::Nothing,
            None => Says::Stranger,
        };
        Look {
            sign: Sign::of(v),
            near: near.iter().map(|n| (n * 127.0).round() as i8).collect(),
            says,
            giant: false,
        }
    }

    /// Who a unit is, by how near its looks were to each direction, on average, and how many there
    /// were: the more, the less sure each must be. `None` for one it can't name.
    pub fn settle(&self, near: &[f32], looks: f32) -> Option<&str> {
        let (i, near, clear) = nearest(near)?;
        let name = self.toward[i].name()?;
        let spent = ((looks - 1.0) / (ENOUGH - 1.0)).clamp(0.0, 1.0);
        let sure = SURE_AT_ONCE + (SURE - SURE_AT_ONCE) * spent;
        (clear >= CLEAR && near + clear >= sure).then_some(name)
    }

    /// Whether a look shows a champion, whoever it is: far less than naming one takes.
    pub fn shows_a_champion(&self, look: &Look) -> bool {
        nearest(&look.cosines()).is_some_and(|(i, near, clear)| {
            self.toward[i].champion().is_some() && near >= SHOWS && clear >= CLEAR
        })
    }

    /// Whether more looks like those so far would name a unit they can't yet.
    pub fn unsettled(&self, near: &[f32], looks: f32) -> bool {
        looks < ENOUGH && self.settle(near, looks).is_none() && self.settle(near, ENOUGH).is_some()
    }
}

/// The nearest direction, how near it is, and how much nearer than the next.
fn nearest(near: &[f32]) -> Option<(usize, f32, f32)> {
    let (i, &best) = near.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    let others = near.iter().enumerate().filter(|(j, _)| *j != i);
    let next = others.map(|(_, n)| *n).fold(-1.0, f32::max);
    Some((i, best, best - next))
}

/// How long a vector is, or as good as nothing, to divide by.
fn length(v: &[f32]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_network_names_champions_of_the_catalog() {
        let catalog = buddy_set::Catalog::bundled();
        let known: Vec<&str> = Sight::shared().knows().collect();
        assert!(known.len() > 50);
        for id in known {
            let named = catalog.units.iter().any(|u| u.id == id)
                || catalog.summons.iter().any(|s| s.id == id)
                || buddy_set::is_dummy(id);
            assert!(named, "{id} is no one in the catalog");
        }
    }

    /// `sight` (`buddy_cases`) holds pictures checked by eye: `<unit id>.png` for one that must get
    /// its name, and `unnamed-<why>.png` for one that must get none.
    #[test]
    fn it_names_the_units_in_checked_pictures() {
        let Some(folder) = buddy_cases::dir("sight") else {
            return;
        };
        let mut seen = 0;
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            let who = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let picture = image::open(&path).unwrap().to_rgb8();
            let says = Sight::shared().look_at(&picture).says;
            if who.starts_with("unnamed") {
                assert!(!matches!(says, Says::Champion(_)), "{who}: {says:?}");
            } else {
                assert_eq!(says, Says::Champion(who));
            }
            seen += 1;
        }
        assert!(seen > 10);
    }

    /// Two champions, a champion too thinly known to name, and nothing, each along an axis of its own.
    fn axes() -> Sight {
        let mut directions = vec![0.0; 16];
        for i in 0..4 {
            directions[i * 5] = 1.0;
        }
        let toward = ["DA_Jinx19", "DA_Lux19", "?DA_Smeech19", ""];
        Sight {
            net: Net::empty(),
            directions,
            toward: toward.map(|name| Toward::read(name.into())).into(),
        }
    }

    fn judge(v: &[f32]) -> Says {
        axes().look_along(v).says
    }

    #[test]
    fn a_name_needs_to_be_near_and_clear_of_the_next() {
        assert_eq!(
            judge(&[2.0, 0.1, 0.0, 0.0]),
            Says::Champion("DA_Jinx19".into())
        );
        assert_eq!(judge(&[1.0, 0.9, 0.0, 0.0]), Says::Stranger);
        assert_eq!(judge(&[-0.9, -1.0, -1.0, -1.0]), Says::Stranger);
        assert_eq!(judge(&[0.1, 0.0, 0.0, 1.0]), Says::Nothing);
    }

    #[test]
    fn the_more_looks_the_less_sure_each_must_be() {
        let (sight, near) = (axes(), [0.6, 0.4, 0.0, 0.0]);
        assert_eq!(sight.settle(&near, 1.0), None);
        assert!(sight.unsettled(&near, 1.0), "more looks like it would do");
        assert_eq!(sight.settle(&near, ENOUGH), Some("DA_Jinx19"));
        // Never one as near the next champion, or too far from any.
        for near in [[0.8, 0.75, 0.0, 0.0], [0.4, 0.2, 0.0, 0.0]] {
            assert_eq!(sight.settle(&near, 60.0), None);
            assert!(!sight.unsettled(&near, 1.0));
        }
    }

    #[test]
    fn a_champion_too_thinly_known_is_a_stranger_not_its_lookalike() {
        assert_eq!(judge(&[0.1, 0.0, 1.0, 0.0]), Says::Stranger);
        // How near it is still says who it may be.
        let sight = axes();
        let near: Vec<_> = sight.champions(&[0.1, 0.0, 0.9, 0.3]).collect();
        assert_eq!(
            near,
            [("DA_Jinx19", 0.1), ("DA_Lux19", 0.0), ("DA_Smeech19", 0.9)]
        );
    }
}
