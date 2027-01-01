//! Who the players of a match are.
//!
//! The player list draws a player's name in the same font, at the same size and against the same
//! edge every time, so its picture is the same picture from the first round to the last.
//! [`Opponents`] keeps one of each of the other players ([`NamePicture`]) and knows a row's player
//! by laying what a cut shows of the row's name ([`Glimpse`]) against them ([`Opponents::place`]):
//! no text is read, so a name in any script matches as well as any other, and a player keeps the
//! same `id` wherever their row moves.
//!
//! What a name *says* is a separate question, asked of the OS engine ([`name`]) only until it's
//! settled ([`NameVotes`]). The loading screen shows every name larger; once it has been read
//! ([`Opponents::expect`]), a rough read of a row only has to say which of those it is
//! ([`pairing`]).
//!
//! [`standings`] is the list as the game state holds it, a player to a place.

pub mod name;
mod pairing;
mod picture;
pub mod standings;
mod votes;

use buddy_vision::ocr::TextReader;

use picture::Shift;
pub use picture::{Glimpse, NamePicture, Pixel};
pub use votes::{Extent, NameVotes};

const OTHERS: usize = 7;
/// A row this like a player's picture is theirs: pictures of one name are 0.95 alike and up, 0.75
/// in a list dimmed dark, and of two names 0.6 at most.
const SAME: f32 = 0.7;
/// A glimpse this like the picture is added to it.
const CLEAN: f32 = 0.88;
/// One seen in fewer reads than this is a passing thing (a popup over a row) when it hasn't been
/// seen for [`STALE_READS`].
const PROVEN: u32 = 3;
const STALE_READS: u32 = 6;
/// Reads in a row most rows must be like nobody known, once everyone is, to start over.
const STRANGE_READS: u32 = 8;

/// The height of a name's capitals in its picture.
const CAPITALS: f32 = 14.0;
/// How much a picture is scaled up for the OS engine: it slips differently at each, so each read of
/// a name is at the next of these.
const SCALES: [f32; 4] = [2.5, 3.5, 1.5, 4.0];
/// Reads of an unsettled name made from one cut.
const READS_PER_CUT: usize = 3;

#[derive(Debug, Clone)]
struct Opponent {
    /// Theirs for the whole match, wherever their row is.
    id: u32,
    picture: NamePicture,
    votes: NameVotes,
    /// Which of [`Opponents::cards`] is theirs, once that's clear.
    card: Option<usize>,
    sightings: u32,
    last_read: u32,
}

impl Opponent {
    fn is_proven(&self) -> bool {
        self.sightings >= PROVEN
    }

    /// Their name off the loading screen: the last word on it, if it could be read there.
    fn on_card<'a>(&self, cards: &'a [Option<String>]) -> Option<&'a str> {
        cards[self.card?].as_deref()
    }
}

/// The other players in a match.
#[derive(Debug, Clone, Default)]
pub struct Opponents {
    met: Vec<Opponent>,
    next_id: u32,
    reads: u32,
    /// Their names off the loading screen's cards, `None` for one that couldn't be read; empty when
    /// it wasn't seen.
    cards: Vec<Option<String>>,
    /// Reads in a row in which most rows were like nobody known.
    strange: u32,
    /// The rows to come may be another match's: the first read decides.
    doubted: bool,
}

struct Fit {
    likeness: f32,
    shift: Shift,
    row: usize,
    /// Their place in [`Opponents::met`].
    who: usize,
}

impl Opponents {
    /// The loading screen named the other players: hold the rows' names to these.
    pub fn expect(&mut self, cards: Vec<Option<String>>) {
        if cards != self.cards {
            self.cards = cards;
            self.met.iter_mut().for_each(|o| o.card = None);
        }
    }

    /// The rows to come are another match's. Ids go on from the last: none is ever another
    /// player's.
    pub fn start_over(&mut self) {
        *self = Self {
            next_id: self.next_id,
            ..Self::default()
        };
    }

    /// The rows to come may be another match's: keep the players only if they're still theirs.
    pub fn doubt(&mut self) {
        self.doubted = true;
    }

    /// Whose name each of a cut's rows shows, by id, given a glimpse of every row but the local
    /// player's, `None` where something covers the name. `None` for a row that's covered, or
    /// like nobody's while showing too little to be somebody new. Every row is a different
    /// player.
    pub fn place(&mut self, rows: &[Option<Glimpse>]) -> Vec<Option<u32>> {
        self.reads += 1;
        let mut fits = self.fits(rows);
        if let Some(strange) = most_are_strange(rows, &fits).filter(|_| !self.met.is_empty()) {
            self.strange = if strange { self.strange + 1 } else { 0 };
            if self.are_others() {
                self.start_over();
                fits.clear();
            }
            self.doubted = false;
        }
        let mut ids = self.recognize(rows, fits);
        self.find_missing(&mut ids);
        let gone = |o: &Opponent| !o.is_proven() && self.reads - o.last_read >= STALE_READS;
        self.met.retain(|o| !gone(o));
        self.meet(rows, &mut ids);
        ids
    }

    fn fits(&self, rows: &[Option<Glimpse>]) -> Vec<Fit> {
        let mut fits = Vec::new();
        for (row, glimpse) in rows.iter().enumerate() {
            let Some(glimpse) = glimpse else { continue };
            for (who, known) in self.met.iter().enumerate() {
                let (likeness, shift) = known.picture.likeness(glimpse);
                if likeness >= SAME {
                    fits.push(Fit {
                        likeness,
                        shift,
                        row,
                        who,
                    });
                }
            }
        }
        fits
    }

    /// Whether the rows are another match's: most of them like nobody known, once if that was
    /// in doubt, and for a while if not (something over the list does it for a moment).
    fn are_others(&self) -> bool {
        let long = self.proven() >= OTHERS && self.strange >= STRANGE_READS;
        self.strange > 0 && (self.doubted || long)
    }

    /// Gives each row to the player it fits, the best fits first, each row and each player once.
    fn recognize(&mut self, rows: &[Option<Glimpse>], mut fits: Vec<Fit>) -> Vec<Option<u32>> {
        fits.sort_by(|a, b| b.likeness.total_cmp(&a.likeness));
        let mut ids = vec![None; rows.len()];
        for fit in fits {
            let known = &mut self.met[fit.who];
            if ids[fit.row].is_some() || ids.contains(&Some(known.id)) {
                continue;
            }
            ids[fit.row] = Some(known.id);
            known.sightings += 1;
            known.last_read = self.reads;
            if let Some(glimpse) = rows[fit.row].as_ref().filter(|_| fit.likeness >= CLEAN) {
                known.picture.add(glimpse, fit.shift);
            }
        }
        ids
    }

    /// When everyone is known and one row isn't, something covers its name, and whoever is missing
    /// is under it.
    fn find_missing(&mut self, ids: &mut [Option<u32>]) {
        let everyone = [ids.len(), self.met.len(), self.proven()] == [OTHERS; 3];
        let mut open = (0..ids.len()).filter(|&row| ids[row].is_none());
        if everyone
            && let (Some(row), None) = (open.next(), open.next())
            && let Some(missing) = self.met.iter_mut().find(|o| !ids.contains(&Some(o.id)))
        {
            missing.last_read = self.reads;
            ids[row] = Some(missing.id);
        }
    }

    /// Makes a new player of each row that shows a name and has no id yet, while there are players
    /// left to meet: once everyone is known it's one of them, too covered to tell which.
    fn meet(&mut self, rows: &[Option<Glimpse>], ids: &mut [Option<u32>]) {
        if self.proven() >= OTHERS {
            return;
        }
        for (glimpse, id) in rows.iter().zip(ids) {
            let Some(glimpse) = glimpse.as_ref().filter(|g| id.is_none() && g.has_ink()) else {
                continue;
            };
            *id = Some(self.next_id);
            self.met.push(Opponent {
                id: self.next_id,
                picture: NamePicture::new(glimpse),
                votes: NameVotes::default(),
                card: None,
                sightings: 1,
                last_read: self.reads,
            });
            self.next_id += 1;
        }
    }

    fn proven(&self) -> usize {
        self.met.iter().filter(|o| o.is_proven()).count()
    }

    /// Reads the names of `ids` that aren't settled yet, off their pictures.
    pub fn read_names(&mut self, ids: &[Option<u32>], ocr: &dyn TextReader) {
        let cards = &self.cards;
        let unread = |o: &&mut Opponent| ids.contains(&Some(o.id)) && o.on_card(cards).is_none();
        for who in self.met.iter_mut().filter(unread) {
            let shown = who.picture.extent();
            if !who.votes.wants(shown) {
                continue;
            }
            let _span = buddy_perf::span("players.name");
            let image = who.picture.draw();
            let read = |n| name::read(ocr, &image, SCALES[n % SCALES.len()], CAPITALS);
            who.votes.ask(READS_PER_CUT, shown, read);
        }
        self.pair();
    }

    /// A player's name, as far as is known.
    pub fn name(&self, id: u32) -> Option<&str> {
        let who = self.met.iter().find(|o| o.id == id)?;
        who.on_card(&self.cards).or_else(|| who.votes.text())
    }
}

/// Whether most of the rows that show a name fit nobody: two matches share a few players at most,
/// friends queueing together. `None` when none shows one.
fn most_are_strange(rows: &[Option<Glimpse>], fits: &[Fit]) -> Option<bool> {
    let named = rows.iter().flatten().filter(|g| g.has_ink()).count();
    let is_known = |row: &usize| fits.iter().any(|f| f.row == *row);
    let known = (0..rows.len()).filter(is_known).count();
    (named > 0).then_some(known * 2 <= named)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Says;

    const W: usize = Glimpse::W;

    /// A made-up name: strokes no other seed has, with its columns from `covered` on hidden.
    fn glimpse(seed: u32, covered: usize) -> Glimpse {
        let mut ink = vec![0; W * Glimpse::H];
        let mut n = seed.wrapping_mul(2_654_435_761).wrapping_add(12_345);
        let mut x = W - 90;
        while x + 6 < W {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let (wide, tall) = (1 + (n >> 16) as usize % 4, 6 + (n >> 20) as usize % 8);
            for y in 17 - tall..17 {
                ink[y * W + x..][..wide].fill(255);
            }
            x += wide + 2;
        }
        Glimpse::new(|x, y| {
            if x < covered {
                Pixel::Clear(ink[y * W + x])
            } else {
                Pixel::Hidden
            }
        })
    }

    fn rows(seeds: &[u32]) -> Vec<Option<Glimpse>> {
        seeds.iter().map(|&s| Some(glimpse(s, W))).collect()
    }

    const ALL: [u32; 7] = [1, 2, 3, 4, 5, 6, 7];

    /// Opponents all seen a few times with their names' columns from `covered` on hidden, and their
    /// ids.
    fn full(covered: usize) -> (Opponents, Vec<Option<u32>>) {
        let mut o = Opponents::default();
        let mut ids = Vec::new();
        for _ in 0..4 {
            ids = o.place(&ALL.map(|seed| Some(glimpse(seed, covered))));
        }
        assert!(ids.iter().all(Option::is_some));
        (o, ids)
    }

    fn cards(names: &[&str]) -> Vec<Option<String>> {
        names.iter().map(|n| Some(n.to_string())).collect()
    }

    /// Reads each player's name as this.
    fn read(o: &mut Opponents, ids: &[Option<u32>], says: &[&'static str]) {
        for (id, text) in ids.iter().zip(says) {
            o.read_names(&[*id], &Says(text));
        }
    }

    fn names<'a>(o: &'a Opponents, ids: &[Option<u32>]) -> Vec<Option<&'a str>> {
        ids.iter().map(|id| o.name((*id)?)).collect()
    }

    #[test]
    fn a_player_keeps_their_id_wherever_their_row_moves() {
        let (mut o, ids) = full(W);
        let moved = o.place(&rows(&[7, 3, 1, 2, 6, 5, 4]));
        assert_eq!(moved, [6, 2, 0, 1, 5, 4, 3].map(|i| ids[i]));
    }

    #[test]
    fn a_half_covered_name_still_matches_and_one_covered_row_is_who_is_missing() {
        let (mut o, ids) = full(W);
        let mut seen = rows(&ALL);
        seen[1] = Some(glimpse(2, W - 40));
        seen[4] = None;
        assert_eq!(o.place(&seen), ids);
        // Two of them could be either.
        seen[5] = None;
        let got = o.place(&seen);
        assert_eq!((got[4], got[5]), (None, None));
        assert_eq!(got[1], ids[1]);
    }

    #[test]
    fn a_name_seen_in_parts_becomes_whole() {
        let mut o = Opponents::default();
        let id = o.place(&[Some(glimpse(3, W - 30))]);
        read(&mut o, &id, &["Moonp"]);
        read(&mut o, &id, &["Moonp"]);
        assert_eq!(names(&o, &id), [Some("Moonp")]);
        // Fewer reads, but of all of it.
        assert_eq!(o.place(&rows(&[3])), id);
        read(&mut o, &id, &["Moonpie"]);
        assert_eq!(names(&o, &id), [Some("Moonpie")]);
    }

    #[test]
    fn a_passing_thing_over_a_row_is_forgotten() {
        let mut o = Opponents::default();
        let passing = o.place(&rows(&[1, 2, 9]))[2];
        for _ in 0..STALE_READS + 1 {
            o.place(&rows(&[1, 2, 3]));
        }
        assert_ne!(o.place(&rows(&[1, 2, 9]))[2], passing);
    }

    #[test]
    fn after_a_doubt_the_same_players_stay_and_others_start_over() {
        let (mut o, ids) = full(W);
        o.expect(cards(&["Moonpie"]));
        o.doubt();
        // One popup and a changed order don't matter.
        let got = o.place(&rows(&[2, 1, 3, 4, 5, 6, 20]));
        assert_eq!(got[..2], [ids[1], ids[0]]);
        read(&mut o, &ids, &["Moonpic"]);
        assert_eq!(names(&o, &ids)[0], Some("Moonpie"));

        // Another match, one friend along.
        o.doubt();
        let got = o.place(&rows(&[11, 12, 1, 13, 14, 15, 16]));
        assert!(got.iter().all(|id| id.is_some() && !ids.contains(id)));
        read(&mut o, &got, &["Moonpic"]);
        assert_eq!(names(&o, &got)[0], Some("Moonpic"), "the cards are gone");
    }

    #[test]
    fn players_who_fit_nobody_for_long_are_given_up() {
        let (mut o, _) = full(W);
        let others = rows(&[11, 12, 13, 14, 15, 16, 17]);
        for _ in 1..STRANGE_READS {
            assert!(o.place(&others).iter().all(Option::is_none));
        }
        assert!(o.place(&others).iter().all(Option::is_some));
    }

    #[test]
    fn rough_reads_pair_with_the_loading_screens_names() {
        let on_cards = [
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
        let (mut o, ids) = full(W - 20);
        let mut all = cards(&on_cards);
        // The seventh couldn't be read there either.
        all.insert(2, None);
        o.expect(all.clone());
        read(&mut o, &ids, &rough);
        let mut want = on_cards.map(Some).to_vec();
        want.push(None);
        assert_eq!(names(&o, &ids), want);
        // Told the same again, nothing is reopened.
        o.expect(all);
        assert_eq!(names(&o, &ids), want);
    }

    #[test]
    fn a_name_much_like_a_cards_may_be_the_one_that_couldnt_be_read() {
        let (mut o, ids) = full(W);
        o.expect(vec![Some("Iron Lynx".into()), None]);
        read(&mut o, &ids[..1], &["Iron Lamb"]);
        assert_eq!(names(&o, &ids[..1]), [Some("Iron Lamb")]);
        // With every card read, it's the one it comes closest to.
        o.expect(cards(&["Iron Lynx", "Moonpie"]));
        read(&mut o, &ids[..1], &["Iron Lamb"]);
        assert_eq!(names(&o, &ids[..1]), [Some("Iron Lynx")]);
    }

    #[test]
    fn the_last_player_goes_with_the_last_card() {
        let (mut o, ids) = full(W);
        let on_cards = [
            "Moonpie",
            "Iron Lynx",
            "Sir Quack",
            "Vexing",
            "Hazelnut",
            "Boldone",
        ];
        let mut all = cards(&on_cards);
        all.push(Some("Tidepool".into()));
        o.expect(all.clone());
        read(&mut o, &ids, &on_cards);
        assert_eq!(names(&o, &ids)[6], Some("Tidepool"));
        // One that couldn't be read says nothing: their name is still read off the list, and kept.
        all[6] = None;
        o.expect(all);
        read(&mut o, &ids, &on_cards);
        assert_eq!(names(&o, &ids)[6], None);
        read(&mut o, &ids[6..], &["Tidepool"]);
        assert_eq!(names(&o, &ids)[6], Some("Tidepool"));
    }

    #[test]
    fn two_names_too_close_to_call_wait() {
        let mut o = Opponents::default();
        let ids = o.place(&rows(&[1]));
        o.expect(cards(&["Moonpie1", "Moonpie2"]));
        read(&mut o, &ids, &["Moonpie"]);
        assert_eq!(names(&o, &ids), [Some("Moonpie")]);
    }

    #[test]
    fn part_of_a_name_that_two_cards_begin_with_waits_for_the_rest() {
        let mut o = Opponents::default();
        let ids = o.place(&[Some(glimpse(1, W - 40))]);
        o.expect(cards(&["Moonpie", "Moonstruck"]));
        read(&mut o, &ids, &["Moon"]);
        assert_eq!(names(&o, &ids), [Some("Moon")]);
        o.place(&rows(&[1]));
        read(&mut o, &ids, &["Moonstruk"]);
        assert_eq!(names(&o, &ids), [Some("Moonstruck")]);
    }
}
