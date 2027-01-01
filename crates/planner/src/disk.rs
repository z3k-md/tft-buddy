//! `plans.json`: the plans on disk, written off the store's lock.
//!
//! A write goes to `plans.json.tmp`, which is flushed; then the file there is becomes
//! `plans.json.bak`, and the new one takes its place. So `.bak` is the state before the last change,
//! and a crash at any point leaves a readable file.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::plan::Plan;
use crate::store::PlanStore;
use crate::tabs::Tab;
use buddy_set::Catalog;

/// The plans file's name, in the app's data folder.
pub const PLANS_FILE: &str = "plans.json";
/// The version of [`PlansFile`]. A file with a higher one is treated as damaged.
pub const PLANS_FORMAT: u32 = 1;

/// What `plans.json` holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlansFile {
    /// [`PLANS_FORMAT`].
    pub format: u32,
    /// [`crate::PlanState::revision`].
    pub revision: u64,
    /// The counter new plan ids are made from, so an id is never reused.
    pub next_id: u64,
    pub active_id: String,
    /// As [`crate::PlanState::tabs`]; empty in files written before tabs.
    #[serde(default)]
    pub tabs: Vec<Tab>,
    /// In list order; each plan's own `schema` versions its JSON.
    pub plans: Vec<Plan>,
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
    /// Opens the plans in `path`, or the `.bak` beside it. Never fails: a damaged file is kept as
    /// `.damaged`, with nothing to open there is one empty plan, and [`crate::PlanState::error`] says
    /// what happened. Unless `path` was good, it's written at once, but never over a file not kept.
    pub fn open(catalog: Arc<Catalog>, path: PathBuf, now_ms: u64) -> (PlanStore, Disk) {
        let Found {
            file,
            there,
            bad_backup,
            note,
        } = find(&path);
        let mut store = PlanStore::new(catalog, file, now_ms);
        if let Some(note) = note {
            store.recovered(note);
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
        if there == There::Spare {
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

/// `Ok(None)` when there's no such file.
fn read(path: &Path) -> Result<Option<PlansFile>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        // Unix says apart that a file stands where the folder goes.
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(None);
        }
        Err(e) => return Err(e.to_string()),
    };
    let file: PlansFile = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if file.format > PLANS_FORMAT {
        return Err(format!("format {} is from a newer TFT Buddy", file.format));
    }
    Ok(Some(file))
}

/// What there is to open.
struct Found {
    /// From `path`, or else the `.bak`.
    file: Option<PlansFile>,
    /// What's at `path`.
    there: There,
    /// The `.bak` was needed and couldn't be read.
    bad_backup: bool,
    /// What the player is told of it.
    note: Option<String>,
}

fn find(path: &Path) -> Found {
    let damage = match read(path) {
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
        Err(why) => Some(why),
    };
    let (there, kept) = match damage {
        None => (There::Spare, ""),
        Some(_) if keep(path, ".damaged").is_ok() => {
            (There::Spare, ". The old file is kept as plans.json.damaged")
        }
        Some(_) => (
            There::ToKeep(".damaged"),
            ". Nothing is saved until the old file can be kept as plans.json.damaged",
        ),
    };
    let plans = match &damage {
        None => "plans.json is missing".to_owned(),
        Some(why) => format!("plans.json was damaged ({why})"),
    };
    let backup = read(&sibling(path, ".bak"));
    let note = match &backup {
        Ok(_) if damage.is_none() => None,
        Ok(Some(_)) => Some(format!("{plans}; restored the last good copy{kept}")),
        Ok(None) => Some(format!(
            "{plans} and no good copy was found; started over{kept}"
        )),
        Err(why) => Some(format!(
            "{plans} and plans.json.bak was damaged ({why}); started over{kept}. \
             plans.json.bak is left as it is until the next start"
        )),
    };
    Found {
        there,
        bad_backup: backup.is_err(),
        file: backup.ok().flatten(),
        note,
    }
}
