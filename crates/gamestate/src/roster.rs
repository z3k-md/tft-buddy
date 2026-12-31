//! Who is in the match: up to seven other players, each known by what their name looks like.
//!
//! The player list draws a player's name in the same font, at the same size and against the same
//! edge every time, so its picture is the same picture from the first round to the last. The
//! roster keeps one of each player ([`Entry`]) and knows a row's player by laying the row's
//! picture ([`Look`]) against them ([`Roster::place`]): no text is read, so a name in any script
//! matches as well as any other, and a player keeps the same `id` wherever their row moves.
//!
//! What a name *says* is a separate question, asked of the OS engine only until it's settled
//! ([`Names`]): each read of an entry's picture is a vote, and no single one decides. The
//! picture is the mean of every look at the row, so a letter one look had covered by a status
//! badge is there from another. The loading screen shows every name larger; once it has been
//! read ([`Roster::expect`]), a rough read of a row only has to say which of those it is.

use std::collections::BTreeMap;

use image::RgbaImage;

use buddy_vision::wide;

use crate::correlation::Sums;
use crate::text::edits;

/// The other players in a match.
pub const OTHERS: usize = 7;
/// A row this like an entry is that player: pictures of one name are 0.95 alike and up, 0.75 in
/// a list dimmed dark, and of two names 0.6 at most.
const SAME: f32 = 0.7;
/// Less like than this where it sits, and no small move makes them one name.
const APART: f32 = 0.35;
/// A look this like its entry is added to the entry's picture.
const CLEAN: f32 = 0.88;
/// Looks an entry's picture is the mean of, at most: enough to even out the scene behind the
/// plate, few enough to follow a change.
const LOOKS: f32 = 8.0;
/// An entry seen fewer times than this is a passing thing (a popup over a row) when it hasn't
/// been seen for [`STALE_READS`].
const PROVEN: u32 = 3;
const STALE_READS: u32 = 6;
/// Reads in a row most rows must be like nobody known, once everyone is, to start over.
const STRANGE_READS: u32 = 8;

/// One row's name as seen in one cut: how much ink each pixel of its spot holds, and which
/// pixels were hidden or dimmed (under a badge or its shadow, or off the cut).
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub w: usize,
    pub h: usize,
    /// 0 to 255.
    pub ink: Vec<u8>,
    /// 255 where it's seen clearly, 0 where it isn't.
    pub seen: Vec<u8>,
    /// Whether it's hidden altogether. What's neither seen nor hidden is in a shadow: its ink
    /// counts for nothing against a picture, and is better than none for reading the name.
    pub hidden: Vec<bool>,
}

/// More than this is ink.
const INKED: u8 = 140;

impl Look {
    /// Whether there's a name in it at all: a few pixels of solid ink.
    pub fn has_ink(&self) -> bool {
        self.ink.iter().filter(|&&i| i > INKED).count() >= self.h
    }

    /// The last column with ink in it, `None` when that may be hidden.
    pub fn end(&self) -> Option<usize> {
        let column = |x: usize| (0..self.h).map(move |y| y * self.w + x);
        let last = (0..self.w).rfind(|&x| column(x).any(|i| self.ink[i] > INKED))?;
        let open = (last + 1..self.w).any(|x| column(x).any(|i| self.seen[i] == 0));
        (!open).then_some(last)
    }
}

wide! {
    /// What a correlation of two rows is made of, of the pixels seen in both: how many, the sums of
    /// their inks, of those squared, and of their products. A row is far too short for an overflow,
    /// so there are no checks for one: the compiler does a dozen pixels at once.
    fn row_sums(ours: (&[u8], &[u8]), looked: (&[u8], &[u8])) -> [u32; 6] {
        let mut sums = [0u32; 6];
        let (ours, looked) = (ours.0.iter().zip(ours.1), looked.0.iter().zip(looked.1));
        for ((&p, &ps), (&q, &qs)) in ours.zip(looked) {
            let both = ps & qs;
            let (p, q) = (u32::from(p & both), u32::from(q & both));
            let of = [
                u32::from(both & 1),
                p,
                q,
                p.wrapping_mul(p),
                q.wrapping_mul(q),
                p.wrapping_mul(q),
            ];
            for (sum, v) in sums.iter_mut().zip(of) {
                *sum = sum.wrapping_add(v);
            }
        }
        sums
    }
}

/// A player's name, as the mean of the looks at it.
#[derive(Debug, Clone)]
pub struct Picture {
    w: usize,
    h: usize,
    /// How many looks each pixel is the mean of; 0 where it has never been seen clearly.
    looks: Vec<f32>,
    mean: Vec<f32>,
    /// The mean as a [`Look`] has it.
    ink: Vec<u8>,
    seen: Vec<u8>,
    hidden: Vec<bool>,
}

impl Picture {
    fn new(look: &Look) -> Self {
        let mut p = Self {
            w: look.w,
            h: look.h,
            looks: vec![0.0; look.ink.len()],
            mean: vec![0.0; look.ink.len()],
            ink: vec![0; look.ink.len()],
            seen: vec![0; look.ink.len()],
            hidden: vec![true; look.ink.len()],
        };
        p.add(look, (0, 0));
        p
    }

    /// Adds a look that fits it moved by `(dx, dy)`.
    fn add(&mut self, look: &Look, (dx, dy): (i32, i32)) {
        for y in 0..self.h {
            for x in 0..self.w {
                let i = y * self.w + x;
                let Some(j) = moved(x, y, (dx, dy), self.w, self.h) else {
                    continue;
                };
                if look.hidden[j] {
                    continue;
                }
                if look.seen[j] == 0 {
                    if self.looks[i] == 0.0 {
                        (self.ink[i], self.hidden[i]) = (look.ink[j], false);
                    }
                    continue;
                }
                let n = self.looks[i].min(LOOKS - 1.0);
                self.mean[i] = (self.mean[i] * n + f32::from(look.ink[j])) / (n + 1.0);
                self.looks[i] = n + 1.0;
                self.ink[i] = self.mean[i] as u8;
                self.seen[i] = 255;
                self.hidden[i] = false;
            }
        }
    }

    /// How like the look is, and how far it's moved: the best correlation of their ink within a
    /// pixel each way, over what neither has hidden.
    fn like(&self, look: &Look) -> (f32, (i32, i32)) {
        if (look.w, look.h) != (self.w, self.h) {
            return (0.0, (0, 0));
        }
        let mut best = (f32::MIN, (0, 0));
        // Rows sit on whole pixels, so most looks fit unmoved: nothing else is tried then.
        for d in [
            (0, 0),
            (0, -1),
            (0, 1),
            (-1, 0),
            (1, 0),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ] {
            let fit = self.correlation(look, d);
            if fit > best.0 {
                best = (fit, d);
            }
            if best.0 > 0.95 || best.0 < APART {
                break;
            }
        }
        best
    }

    fn correlation(&self, look: &Look, (dx, dy): (i32, i32)) -> f32 {
        // Whole numbers, a row at a time.
        let (mut n, mut a, mut b, mut aa, mut bb, mut ab) = (0u32, 0u32, 0u32, 0u64, 0u64, 0u64);
        let w = self.w as i32;
        let (x0, x1) = ((-dx).max(0) as usize, (w - dx).min(w) as usize);
        let from_x = (x0 as i32 + dx) as usize;
        let len = x1 - x0;
        for y in 0..self.h as i32 {
            let from = y + dy;
            if from < 0 || from >= self.h as i32 {
                continue;
            }
            let mine = (y * w) as usize + x0;
            let theirs = (from * w) as usize + from_x;
            let (mine, theirs) = (mine..mine + len, theirs..theirs + len);
            let ours = (&self.ink[mine.clone()], &self.seen[mine]);
            let looked = (&look.ink[theirs.clone()], &look.seen[theirs]);
            let row = row_sums(ours, looked);
            (n, a, b) = (n + row[0], a + row[1], b + row[2]);
            aa += u64::from(row[3]);
            bb += u64::from(row[4]);
            ab += u64::from(row[5]);
        }
        let (one, two) = (1.0 / 255.0, 1.0 / (255.0 * 255.0));
        Sums {
            n: n as f32,
            a: a as f32 * one,
            b: b as f32 * one,
            aa: aa as f32 * two,
            bb: bb as f32 * two,
            ab: ab as f32 * two,
        }
        .correlation()
    }

    /// Whether every part of the name has been seen, if only in a shadow: no hidden pixel within
    /// its ink's columns.
    pub fn whole(&self) -> bool {
        let inked = |x: usize| (0..self.h).any(|y| self.ink[y * self.w + x] > INKED);
        let Some(first) = (0..self.w).find(|&x| inked(x)) else {
            return false;
        };
        // From a column before it: a name cut off at the left is not whole.
        let first = first.saturating_sub(2);
        !(0..self.h).any(|y| (first..self.w).any(|x| self.hidden[y * self.w + x]))
    }

    /// The name drawn clean: white ink on black, cut to its columns.
    pub fn draw(&self) -> RgbaImage {
        let inked = |x: usize| (0..self.h).any(|y| self.ink[y * self.w + x] > INKED);
        let first = (0..self.w).find(|&x| inked(x)).unwrap_or(0);
        let last = (0..self.w).rfind(|&x| inked(x)).unwrap_or(0);
        let (x0, x1) = (first.saturating_sub(2), (last + 3).min(self.w));
        RgbaImage::from_fn((x1 - x0) as u32, self.h as u32, |x, y| {
            let v = self.ink[y as usize * self.w + x0 + x as usize];
            image::Rgba([v, v, v, 255])
        })
    }
}

/// The index of the pixel at `(x, y)` moved by `d` in a `w`×`h` picture, if it's inside.
fn moved(x: usize, y: usize, (dx, dy): (i32, i32), w: usize, h: usize) -> Option<usize> {
    let (x, y) = (x as i32 + dx, y as i32 + dy);
    (x >= 0 && y >= 0 && x < w as i32 && y < h as i32).then(|| y as usize * w + x as usize)
}

/// The votes on what a name says.
#[derive(Debug, Clone, Default)]
pub struct Names {
    votes: BTreeMap<String, f32>,
    tries: usize,
    /// Reads made of the whole name, blank ones too.
    reads: u32,
    /// Decided: read no more.
    settled: bool,
    /// Where the answer came from the loading screen, that answer (`None` inside: it couldn't
    /// be read there either).
    known: Option<Option<String>>,
}

/// Votes the leading text needs, and the share of all votes, to settle a name.
const SETTLE_VOTES: f32 = 4.0;
const SETTLE_SHARE: f32 = 0.6;
/// Reads of the whole name after which no more are made. The leading text is taken then if it
/// came up a few times; a name in a script the engine can't read stays unknown, and costs
/// nothing more.
const GIVE_UP_READS: u32 = 16;
const GIVE_UP_VOTES: f32 = 3.0;
/// What a read of a name still partly hidden counts for: enough to tell which loading-screen
/// name it is, too little to settle anything.
const PARTIAL: f32 = 0.1;

impl Names {
    /// Takes in one read of the name: `None` when it read as nothing.
    pub fn vote(&mut self, text: Option<String>, whole: bool) {
        if self.settled {
            return;
        }
        if let Some(t) = text {
            *self.votes.entry(t).or_default() += if whole { 1.0 } else { PARTIAL };
        }
        self.tries += 1;
        self.reads += u32::from(whole);
        let total: f32 = self.votes.values().sum();
        let lead = self.votes.values().copied().fold(0.0, f32::max);
        self.settled =
            (lead >= SETTLE_VOTES && lead >= SETTLE_SHARE * total) || self.reads >= GIVE_UP_READS;
    }

    /// What the name says, as far as is known. Half a name is no one's: one that's partly hidden
    /// says nothing until two reads of it agree.
    pub fn text(&self) -> Option<&str> {
        if let Some(known) = &self.known {
            return known.as_deref();
        }
        let least = if self.settled {
            GIVE_UP_VOTES
        } else {
            2.0 * PARTIAL
        };
        self.lead().filter(|l| l.1 >= least).map(|l| l.0)
    }

    /// The text with the most votes, and how many.
    fn lead(&self) -> Option<(&str, f32)> {
        let lead = self.votes.iter().max_by(|a, b| a.1.total_cmp(b.1));
        lead.map(|(t, &votes)| (t.as_str(), votes))
    }

    /// How many votes there have been: which way to read it next.
    pub fn tries(&self) -> usize {
        self.tries
    }

    pub fn settled(&self) -> bool {
        self.settled
    }

    fn know(&mut self, text: Option<String>) {
        self.known = Some(text);
        self.settled = true;
    }
}

/// One of the other players.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Theirs for the whole match, wherever their row is.
    pub id: u32,
    pub picture: Picture,
    pub names: Names,
    /// Reads they were seen in, and the last of them.
    seen: u32,
    last: u32,
}

/// The other players in a match. See the module's docs.
#[derive(Debug, Clone, Default)]
pub struct Roster {
    entries: Vec<Entry>,
    next_id: u32,
    reads: u32,
    /// The other players' names off the loading screen, `None` for one that couldn't be read;
    /// empty when it wasn't seen.
    expected: Vec<Option<String>>,
    /// Reads in a row in which most rows were like nobody known.
    strange: u32,
    /// The rows to come may be another match's: the first read decides.
    doubted: bool,
}

impl Roster {
    /// The loading screen named the other players: hold the rows' names to these.
    pub fn expect(&mut self, others: Vec<Option<String>>) {
        if others == self.expected {
            return;
        }
        self.expected = others;
        for e in &mut self.entries {
            if e.names.known.take().is_some() {
                e.names.settled = false;
            }
        }
    }

    /// The rows to come may be another match's: keep the players only if they're still theirs.
    pub fn doubt(&mut self) {
        self.doubted = true;
    }

    /// Whether the rows are another match's: most of them like nobody known, once if that was
    /// in doubt, and for a while if not (something over the list does it for a moment). Two
    /// matches share a few players at most: friends queueing together.
    fn strangers(&mut self, rows: usize, known: usize) -> bool {
        if rows == 0 || self.entries.is_empty() {
            return false;
        }
        let strange = known * 2 <= rows;
        self.strange = if strange { self.strange + 1 } else { 0 };
        let doubted = std::mem::take(&mut self.doubted);
        let full = self.proven() >= OTHERS;
        strange && (doubted || (full && self.strange >= STRANGE_READS))
    }

    /// How many players have been seen often enough to be sure of.
    fn proven(&self) -> usize {
        self.entries.iter().filter(|e| e.seen >= PROVEN).count()
    }

    /// Whose name each of a cut's rows shows, by id, given a look at every row but the local
    /// player's, `None` where something covers the name. `None` for a row that's covered, or
    /// like nobody's while showing too little to be somebody new. Every row is a different
    /// player.
    pub fn place(&mut self, looks: &[Option<Look>]) -> Vec<Option<u32>> {
        self.reads += 1;
        let mut fits: Vec<(f32, usize, usize, (i32, i32))> = Vec::new();
        for (row, look) in looks.iter().enumerate() {
            let Some(look) = look else { continue };
            for (at, e) in self.entries.iter().enumerate() {
                let (fit, d) = e.picture.like(look);
                if fit >= SAME {
                    fits.push((fit, row, at, d));
                }
            }
        }
        let named = looks.iter().flatten().filter(|l| l.has_ink()).count();
        let known = (0..looks.len())
            .filter(|&row| fits.iter().any(|f| f.1 == row))
            .count();
        if self.strangers(named, known) {
            // Ids go on from the last: none is ever another player's.
            *self = Self {
                next_id: self.next_id,
                reads: self.reads,
                ..Self::default()
            };
            fits.clear();
        }
        // The best fits first, each row and each player once.
        fits.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut ids = vec![None; looks.len()];
        let mut taken = vec![false; self.entries.len()];
        for (fit, row, at, d) in fits {
            if ids[row].is_some() || taken[at] {
                continue;
            }
            taken[at] = true;
            let e = &mut self.entries[at];
            ids[row] = Some(e.id);
            e.seen += 1;
            e.last = self.reads;
            if let Some(look) = looks[row].as_ref().filter(|_| fit >= CLEAN) {
                e.picture.add(look, d);
            }
        }
        // Everyone is known and one row isn't: something covers its name, and whoever is
        // missing is under it.
        let everyone = looks.len() == OTHERS && self.entries.len() == OTHERS;
        let open: Vec<usize> = (0..looks.len()).filter(|&r| ids[r].is_none()).collect();
        if everyone
            && self.proven() == OTHERS
            && let [row] = open[..]
            && let Some(e) = self.entries.iter_mut().find(|e| !ids.contains(&Some(e.id)))
        {
            ids[row] = Some(e.id);
            e.last = self.reads;
        }
        let now = self.reads;
        self.entries
            .retain(|e| e.seen >= PROVEN || now - e.last < STALE_READS);
        self.admit(looks, &mut ids);
        ids
    }

    /// Makes a new player of each row that shows a name and has no id yet, while there are players
    /// left to meet.
    fn admit(&mut self, looks: &[Option<Look>], ids: &mut [Option<u32>]) {
        for (row, look) in looks.iter().enumerate() {
            let Some(look) = look.as_ref().filter(|l| ids[row].is_none() && l.has_ink()) else {
                continue;
            };
            // Everyone is known: this is one of them, too covered to tell which.
            if self.proven() >= OTHERS {
                continue;
            }
            ids[row] = Some(self.next_id);
            self.entries.push(Entry {
                id: self.next_id,
                picture: Picture::new(look),
                names: Names::default(),
                seen: 1,
                last: self.reads,
            });
            self.next_id += 1;
        }
    }

    #[cfg(test)]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn get(&self, id: u32) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.id == id)
    }

    /// Gives each player the loading-screen name their own reads come closest to, once it's
    /// clear which that is. When all but one are paired up, the last goes with the last.
    pub fn pair(&mut self) {
        if self.expected.is_empty() {
            return;
        }
        while let Some((at, name)) = self.clearest() {
            self.entries[at].names.know(Some(name));
        }
        self.pair_last();
    }

    /// The player whose reads come closest to a name still open, of those it's clear for, by
    /// their place among the entries, and that name.
    fn clearest(&self) -> Option<(usize, String)> {
        let taken = |name: &String| {
            let mut known = self.entries.iter().filter_map(|e| e.names.known.as_ref());
            known.any(|k| k.as_ref() == Some(name))
        };
        let mut best: Option<(f32, usize, &String)> = None;
        for (at, e) in self.entries.iter().enumerate() {
            if e.names.known.is_some() {
                continue;
            }
            let Some((read, _)) = e.names.lead() else {
                continue;
            };
            let mut near: Vec<(f32, &String)> = self
                .expected
                .iter()
                .flatten()
                .filter(|n| !taken(n))
                .map(|n| (alike(read, n), n))
                .collect();
            near.sort_by(|a, b| b.0.total_cmp(&a.0));
            let Some(&(fit, name)) = near.first() else {
                continue;
            };
            let next = near.get(1).map_or(0.0, |n| n.0);
            if fit >= ALIKE && fit - next >= ALIKE_LEAD && best.is_none_or(|b| fit > b.0) {
                best = Some((fit, at, name));
            }
        }
        best.map(|(_, at, name)| (at, name.clone()))
    }

    /// Gives the one player left the one name left, readable or not, once everyone has been met.
    fn pair_last(&mut self) {
        let mut open: Vec<Option<String>> = self.expected.clone();
        for e in &self.entries {
            if let Some(known) = &e.names.known
                && let Some(i) = open.iter().position(|n| n == known)
            {
                open.remove(i);
            }
        }
        let proven = self.proven();
        let mut left: Vec<&mut Entry> = self
            .entries
            .iter_mut()
            .filter(|e| e.names.known.is_none() && e.seen >= PROVEN)
            .collect();
        if proven == OTHERS
            && self.expected.len() == OTHERS
            && let [last] = &open[..]
            && let [e] = &mut left[..]
        {
            e.names.know(last.clone());
        }
    }
}

/// How alike a rough read and a name must be to be the same, and how much more alike than the
/// next name.
const ALIKE: f32 = 0.55;
const ALIKE_LEAD: f32 = 0.15;

/// How alike two texts are, 0 to 1, by the edits between them, the engine's usual slips
/// forgiven: case, spaces, accents, and letters that look the same.
pub fn alike(a: &str, b: &str) -> f32 {
    let (a, b) = (fold(a), fold(b));
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 0.0;
    }
    1.0 - edits(&a, &b) as f32 / longest as f32
}

fn fold(s: &str) -> Vec<char> {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            '1' | 'l' | 'i' | '|' | '!' | 'j' | 'í' | 'ì' | 'î' | 'ï' => 'i',
            '0' | 'o' | 'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            '5' | 's' => 's',
            '8' | 'b' => 'b',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 120;
    const H: usize = 24;

    /// A made-up name's look: strokes no other seed has.
    fn look(seed: u32) -> Look {
        let mut ink = vec![0; W * H];
        let mut n = seed.wrapping_mul(2_654_435_761).wrapping_add(12_345);
        let mut x = 30;
        while x + 6 < W {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let (wide, tall) = (1 + (n >> 16) as usize % 4, 6 + (n >> 20) as usize % 8);
            for y in 17 - tall..17 {
                for i in 0..wide {
                    ink[y * W + x + i] = 255;
                }
            }
            x += wide + 2;
        }
        Look {
            w: W,
            h: H,
            ink,
            seen: vec![255; W * H],
            hidden: vec![false; W * H],
        }
    }

    /// The look with its columns from `x` on hidden.
    fn covered(mut look: Look, from: usize) -> Look {
        for i in (0..W * H).filter(|i| i % W >= from) {
            (look.ink[i], look.seen[i], look.hidden[i]) = (0, 0, true);
        }
        look
    }

    fn rows(seeds: &[u32]) -> Vec<Option<Look>> {
        seeds.iter().map(|&s| Some(look(s))).collect()
    }

    const ALL: [u32; 7] = [1, 2, 3, 4, 5, 6, 7];

    /// A roster that has seen all seven a few times, and their ids.
    fn full() -> (Roster, Vec<Option<u32>>) {
        let mut r = Roster::default();
        let mut ids = Vec::new();
        for _ in 0..4 {
            ids = r.place(&rows(&ALL));
        }
        assert!(ids.iter().all(Option::is_some));
        (r, ids)
    }

    #[test]
    fn a_player_keeps_their_id_wherever_their_row_moves() {
        let (mut r, ids) = full();
        let moved = r.place(&rows(&[7, 3, 1, 2, 6, 5, 4]));
        let want = [6, 2, 0, 1, 5, 4, 3].map(|i| ids[i]);
        assert_eq!(moved, want);
        assert_eq!(r.entries().len(), OTHERS);
    }

    #[test]
    fn a_half_covered_name_still_matches_and_one_covered_row_is_who_is_missing() {
        let (mut r, ids) = full();
        let mut looks = rows(&ALL);
        looks[1] = Some(covered(look(2), 80));
        looks[4] = None;
        assert_eq!(r.place(&looks), ids);
        // Two of them could be either.
        looks[5] = None;
        let got = r.place(&looks);
        assert_eq!((got[4], got[5]), (None, None));
        assert_eq!(got[1], ids[1]);
    }

    #[test]
    fn a_name_seen_in_parts_becomes_whole() {
        let mut r = Roster::default();
        let id = r.place(&[Some(covered(look(3), 90))])[0].expect("an id");
        assert!(!r.get(id).expect("an entry").picture.whole());
        assert_eq!(r.place(&[Some(look(3))]), [Some(id)]);
        assert!(r.get(id).expect("an entry").picture.whole());
    }

    #[test]
    fn a_passing_thing_over_a_row_is_forgotten() {
        let mut r = Roster::default();
        r.place(&rows(&[1, 2, 9]));
        for _ in 0..STALE_READS + 1 {
            r.place(&rows(&[1, 2, 3]));
        }
        assert_eq!(r.entries().len(), 3);
    }

    #[test]
    fn after_a_doubt_the_same_players_stay_and_others_start_over() {
        let (mut r, ids) = full();
        r.expect(vec![Some("Moonpie".into())]);
        r.doubt();
        // One popup and a changed order don't matter.
        let got = r.place(&rows(&[2, 1, 3, 4, 5, 6, 20]));
        assert_eq!(got[..2], [ids[1], ids[0]]);
        assert_eq!(r.expected.len(), 1);

        // Another match, one friend along.
        r.doubt();
        let got = r.place(&rows(&[11, 12, 1, 13, 14, 15, 16]));
        assert!(got.iter().all(|id| id.is_some() && !ids.contains(id)));
        assert_eq!(r.entries().len(), OTHERS);
        assert!(r.expected.is_empty());
    }

    #[test]
    fn a_roster_that_fits_nobody_for_long_is_given_up() {
        let (mut r, _) = full();
        let others = rows(&[11, 12, 13, 14, 15, 16, 17]);
        assert!(r.place(&others).iter().all(Option::is_none));
        for _ in 0..STRANGE_READS {
            r.place(&others);
        }
        assert!(r.place(&others).iter().all(Option::is_some));
    }

    #[test]
    fn one_bad_read_never_settles_a_name() {
        let mut n = Names::default();
        n.vote(Some("Moonpic".into()), true);
        assert!(!n.settled());
        for _ in 0..4 {
            n.vote(Some("Moonpie".into()), true);
        }
        assert!(n.settled());
        assert_eq!(n.text(), Some("Moonpie"));
        n.vote(Some("Moonpic".into()), true);
        assert_eq!(n.text(), Some("Moonpie"));
    }

    #[test]
    fn a_name_that_never_reads_is_given_up_as_unknown() {
        let mut n = Names::default();
        n.vote(Some("ab".into()), true);
        while !n.settled() {
            n.vote(None, true);
        }
        assert_eq!(n.reads, GIVE_UP_READS);
        assert_eq!(n.text(), None);
    }

    #[test]
    fn reads_of_a_name_partly_hidden_settle_nothing() {
        let mut n = Names::default();
        n.vote(Some("Moonp".into()), false);
        assert_eq!(n.text(), None);
        for _ in 0..5 {
            n.vote(Some("Moonple".into()), false);
        }
        assert_eq!((n.text(), n.settled()), (Some("Moonple"), false));
        // The first whole read outweighs them.
        n.vote(Some("Moonpie".into()), true);
        assert_eq!(n.text(), Some("Moonpie"));
    }

    #[test]
    fn rough_reads_pair_with_the_loading_screens_names_and_the_last_goes_with_the_last() {
        let names = [
            "Moonpie",
            "Iron Lynx",
            "Sir Quack",
            "bold0ne",
            "Vexing",
            "Tidepool",
        ];
        let rough = [
            "Moonpic", "lron Lyn", "slrQuack", "boldOne", "Vex1ng", "Tidepo",
        ];
        let (mut r, ids) = full();
        let mut expected: Vec<Option<String>> = names.iter().map(|n| Some(n.to_string())).collect();
        // The seventh couldn't be read there either.
        expected.insert(2, None);
        r.expect(expected.clone());
        for (id, text) in ids.iter().flatten().zip(rough) {
            let e = r.get_mut(*id).expect("an entry");
            e.names.vote(Some(text.into()), false);
        }
        r.pair();
        let texts: Vec<Option<&str>> = r.entries().iter().map(|e| e.names.text()).collect();
        assert_eq!(texts[..6], names.map(Some));
        assert_eq!(texts[6], None);
        assert!(r.entries().iter().all(|e| e.names.settled()));
        // Told the same again, nothing is reopened.
        r.expect(expected);
        assert!(r.entries().iter().all(|e| e.names.settled()));
    }

    #[test]
    fn two_names_too_close_to_call_wait() {
        let mut r = Roster::default();
        let id = r.place(&rows(&[1]))[0].expect("an id");
        r.expect(vec![Some("Moonpie1".into()), Some("Moonpie2".into())]);
        let e = r.get_mut(id).expect("an entry");
        e.names.vote(Some("Moonpie".into()), true);
        r.pair();
        assert!(!r.entries()[0].names.settled());
    }

    #[test]
    fn the_engines_usual_slips_are_alike() {
        assert_eq!(alike("Il1 o0", "l1Ioo"), 1.0);
        assert_eq!(alike("Zoë", "zoe"), 1.0);
        assert!(alike("Moonpie", "Vexing") < 0.4);
        assert_eq!(alike("", ""), 0.0);
    }
}
