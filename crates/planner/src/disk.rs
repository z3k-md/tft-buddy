//! `plans.json`: the plans on disk, written off the store's lock.
//!
//! A write goes to `plans.json.tmp`, which is flushed; then the file there is becomes
//! `plans.json.bak`, and the new one takes its place. So `.bak` is the state before the last change,
//! and a crash at any point leaves a readable file.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::plan::Plan;
use crate::store::PlanStore;
use crate::tabs::Tab;
use buddy_set::Catalog;

/// The plans file's name, in the app's data folder.
pub const PLANS_FILE: &str = "plans.json";
/// How often a file that can't be read is tried again at the start, as another program may hold it for
/// a moment, and how long apart.
const RETRIES: usize = 4;
const RETRY_AFTER: Duration = Duration::from_millis(200);
/// The version of [`PlansFile`]. A file with a higher one is treated as damaged.
pub const PLANS_FORMAT: u32 = 1;
/// The set of a file that doesn't say: the only one there was up to 0.3.1.
const FIRST_SET: u32 = 19;

/// What `plans.json` holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlansFile {
    /// [`PLANS_FORMAT`].
    pub format: u32,
    /// The set the plans are for. They go when a later one is out.
    #[serde(default = "first_set")]
    pub set: u32,
    /// [`crate::PlanState::revision`].
    pub revision: u64,
    /// The counter new plan ids are made from, so an id is never reused.
    pub next_id: u64,
    pub active_id: String,
    /// As [`crate::PlanState::tabs`]; empty in files written before tabs.
    #[serde(default)]
    pub tabs: Vec<Tab>,
    /// When the player last had a hand in each open plan, by its id, Unix ms; one that isn't here
    /// was last changed then ([`Plan::updated_ms`]).
    #[serde(default)]
    pub touched: BTreeMap<String, u64>,
    /// In list order.
    pub plans: Vec<Plan>,
}

fn first_set() -> u32 {
    FIRST_SET
}

/// A [`PlansFile`] whose tabs and plans are still to be read, so one that can't be costs no other.
#[derive(Deserialize)]
struct Unread {
    format: u32,
    #[serde(default = "first_set")]
    set: u32,
    revision: u64,
    next_id: u64,
    active_id: String,
    #[serde(default)]
    tabs: Vec<Value>,
    #[serde(default)]
    touched: Value,
    plans: Vec<Value>,
}

/// Where the plans are kept. Whoever holds the [`PlanStore`] writes what is
/// [`PlanStore::unsaved`] here, and tells the store how it went ([`PlanStore::written`]).
pub struct Disk {
    path: PathBuf,
    /// The `.bak` there at the start couldn't be read. It may be worth saving by hand, so it stays as
    /// it is for the session.
    bad_backup: bool,
    /// Held while a write runs, so they land one at a time.
    last: Mutex<Last>,
}

/// The file as the last write left it.
struct Last {
    /// `None` until this session writes it.
    revision: Option<u64>,
    there: There,
}

/// What a write does with the file it takes the place of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum There {
    /// A good copy: it becomes the `.bak`.
    Good,
    /// Nothing, or something kept elsewhere: it's written over.
    Spare,
    /// The only copy of what couldn't be opened: it's kept first, with this after its name.
    ToKeep(&'static str),
}

impl Disk {
    /// Opens the plans in `path`, and those that can't be read there from the `.bak` beside it. Never
    /// fails: a damaged file is kept as `.damaged`, with nothing to open there is one empty plan, and [`crate::PlanState::error`] says
    /// what happened. The last set's plans are of no use in this one: they're deleted. What was
    /// restored, or is left, is written at once. With a file left that may hold more, only an edit is,
    /// so the next start tries that file again.
    pub fn open(catalog: Arc<Catalog>, path: PathBuf, now_ms: u64) -> (PlanStore, Disk) {
        let Found {
            file,
            there,
            bad_backup,
            note,
        } = find(&path);
        let set = catalog.set;
        let (file, old) = match file {
            Some(file) if file.set < set => (None, Some(file)),
            file => (file, None),
        };
        let mut store = PlanStore::new(catalog, file, now_ms);
        if let Some(old) = old
            .as_ref()
            .filter(|old| old.plans.iter().any(|p| !p.is_empty()))
        {
            store.opened(format!(
                "Set {set} is here: your Set {} boards were deleted",
                old.set
            ));
        }
        if let Some(note) = note {
            store.opened(note);
        }
        let last = Mutex::new(Last {
            revision: None,
            there,
        });
        let disk = Disk {
            path,
            bad_backup,
            last,
        };
        let changed = there == There::Spare || (there == There::Good && old.is_some());
        if changed && !bad_backup {
            let file = store.file();
            store.written(file.revision, disk.write(&file));
        }
        (store, disk)
    }

    /// Writes the plans, after any write under way. When a newer revision is there already, it
    /// writes nothing and succeeds.
    pub fn write(&self, file: &PlansFile) -> io::Result<()> {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if last.revision.is_some_and(|there| file.revision <= there) {
            return Ok(());
        }
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = sibling(&self.path, ".tmp");
        let mut writer = File::create(&new)?;
        writer.write_all(&serde_json::to_vec_pretty(file)?)?;
        writer.sync_all()?;
        // Windows doesn't rename an open file.
        drop(writer);
        match last.there {
            There::Good if !self.bad_backup && self.path.exists() => {
                fs::rename(&self.path, sibling(&self.path, ".bak"))?;
            }
            There::ToKeep(ext) => keep(&self.path, ext).map_err(|e| {
                let why = format!("the old file can't be kept as plans.json{ext}: {e}");
                io::Error::new(e.kind(), why)
            })?,
            There::Good | There::Spare => {}
        }
        fs::rename(&new, &self.path)?;
        *last = Last {
            revision: Some(file.revision),
            there: There::Good,
        };
        Ok(())
    }
}

/// `path` with `ext` after its file name: `plans.json.bak`.
fn sibling(path: &Path, ext: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(ext);
    path.with_file_name(name)
}

/// Keeps what's at `path` under its name with `ext` after it, where a rename will do if it can't be
/// copied. When this fails it's still at `path`.
fn keep(path: &Path, ext: &str) -> io::Result<()> {
    let kept = sibling(path, ext);
    match fs::copy(path, &kept) {
        Ok(_) => Ok(()),
        // Gone since: there's nothing to keep.
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => fs::rename(path, &kept),
    }
}

/// Why a file that's there doesn't give all its plans.
enum Bad {
    /// It couldn't be read, as when another program holds it: it may well be good.
    Unread(io::Error),
    /// It was read, and isn't the plans, or is a newer version's, or some of them make no sense.
    Damaged {
        why: String,
        /// The file without the plans that couldn't be read, when the others could.
        rest: Option<Box<PlansFile>>,
    },
}

impl Bad {
    fn damaged(why: impl ToString) -> Bad {
        Bad::Damaged {
            why: why.to_string(),
            rest: None,
        }
    }

    fn rest(self) -> Option<PlansFile> {
        match self {
            Bad::Unread(_) => None,
            Bad::Damaged { rest, .. } => rest.map(|rest| *rest),
        }
    }

    /// What its name ends in once it's kept.
    fn ext(&self) -> &'static str {
        match self {
            Bad::Unread(_) => ".unread",
            Bad::Damaged { .. } => ".damaged",
        }
    }

    fn told_of(&self, file: &str) -> String {
        match self {
            Bad::Unread(why) => format!("{file} couldn't be read ({why})"),
            Bad::Damaged { why, .. } => format!("{file} was damaged ({why})"),
        }
    }
}

/// `Ok(None)` when there's no such file.
fn read(path: &Path) -> Result<Option<PlansFile>, Bad> {
    let mut retries = 0..RETRIES;
    let text = loop {
        match fs::read_to_string(path) {
            Ok(text) => break text,
            // Unix says apart that a file stands where the folder goes.
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                return Ok(None);
            }
            // It isn't text.
            Err(e) if e.kind() == ErrorKind::InvalidData => {
                return Err(Bad::damaged(e));
            }
            Err(e) if retries.next().is_none() => return Err(Bad::Unread(e)),
            Err(_) => thread::sleep(RETRY_AFTER),
        }
    };
    let file: Unread = serde_json::from_str(&text).map_err(Bad::damaged)?;
    if file.format > PLANS_FORMAT {
        let why = format!("format {} is from a newer TFT Buddy", file.format);
        return Err(Bad::damaged(why));
    }
    let there = file.plans.len();
    let file = PlansFile {
        format: file.format,
        set: file.set,
        revision: file.revision,
        next_id: file.next_id,
        active_id: file.active_id,
        // A plan is as good without its tab.
        tabs: readable(file.tabs),
        touched: serde_json::from_value(file.touched).unwrap_or_default(),
        plans: readable(file.plans),
    };
    match there - file.plans.len() {
        0 => Ok(Some(file)),
        lost => Err(Bad::Damaged {
            why: format!("{lost} of its plans can't be read"),
            rest: Some(Box::new(file)),
        }),
    }
}

/// Those of `values` that are what they should be.
fn readable<T: DeserializeOwned>(values: Vec<Value>) -> Vec<T> {
    let read = values.into_iter().map(serde_json::from_value);
    read.filter_map(Result::ok).collect()
}

/// What there is to open.
struct Found {
    /// From `path`, and what that lacks from the `.bak`.
    file: Option<PlansFile>,
    /// What's at `path`.
    there: There,
    /// The `.bak` was needed and couldn't be read, or not all of it.
    bad_backup: bool,
    /// What the player is told of it.
    note: Option<String>,
}

fn find(path: &Path) -> Found {
    let bad = match read(path) {
        Ok(Some(file)) => {
            return Found {
                file: Some(file),
                there: There::Good,
                bad_backup: false,
                note: None,
            };
        }
        // A crash between the two renames leaves only the .bak.
        Ok(None) => None,
        Err(bad) => Some(bad),
    };
    let (there, kept) = match &bad {
        None => (There::Spare, String::new()),
        Some(bad @ Bad::Damaged { .. }) if keep(path, bad.ext()).is_ok() => {
            let kept = format!(". The old file is kept as plans.json{}", bad.ext());
            (There::Spare, kept)
        }
        // One not read may be whole: it's moved only once there's an edit to save.
        Some(bad) => {
            let kept = format!(
                ". Nothing is saved until the old file can be kept as plans.json{}",
                bad.ext()
            );
            (There::ToKeep(bad.ext()), kept)
        }
    };
    let plans = match &bad {
        None => "plans.json is missing".to_owned(),
        Some(bad) => bad.told_of("plans.json"),
    };
    let backup = read(&sibling(path, ".bak"));
    let bad_backup = backup.as_ref().err();
    let bad_backup = bad_backup.map(|bak| bak.told_of("plans.json.bak"));
    let good = bad.is_none() && bad_backup.is_none();
    let (file, done) = put_together(
        bad.and_then(Bad::rest),
        backup.unwrap_or_else(Bad::rest),
        bad_backup.is_none(),
    );
    let and = match &bad_backup {
        Some(told) => format!(" and {told}"),
        None if file.is_none() => " and no good copy was found".to_owned(),
        None => String::new(),
    };
    let left = match &bad_backup {
        Some(_) => ". plans.json.bak is left as it is until the next start",
        None => "",
    };
    Found {
        file,
        there,
        bad_backup: bad_backup.is_some(),
        note: (!good).then(|| format!("{plans}{and}; {done}{kept}{left}")),
    }
}

/// The plans to open, and what the player is told was done: what could be read of a damaged
/// `plans.json`, with the plans only the `.bak` has. One of those may have been deleted just before, as
/// with the whole of it restored: better back than lost.
fn put_together(
    rest: Option<PlansFile>,
    backup: Option<PlansFile>,
    whole_backup: bool,
) -> (Option<PlansFile>, String) {
    let Some(mut file) = rest else {
        let done = match &backup {
            Some(_) if whole_backup => "restored the last good copy",
            Some(_) => "restored the others",
            None => "started over",
        };
        return (backup, done.to_owned());
    };
    let backup = backup.filter(|backup| backup.set == file.set);
    let mut lacked = backup.map(|backup| backup.plans).unwrap_or_default();
    lacked.retain(|plan| file.plans.iter().all(|there| there.id != plan.id));
    let done = match lacked.len() {
        0 => "opened the others".to_owned(),
        n => format!("opened the others, and restored {n} from the last good copy"),
    };
    file.plans.extend(lacked);
    (Some(file), done)
}
