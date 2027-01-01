//! Some tests read parts of real screenshots. Those show other players' names, so they aren't in
//! this repo, and without them the tests that need them pass without running.

use std::path::{Path, PathBuf};

/// The folder `name` of the screenshots: in `$TFT_BUDDY_CASES`, where it has to be, or in
/// `tft-buddy-lab/tests` beside this checkout. `None`, with a note in the test's output, when it
/// isn't there.
pub fn dir(name: &str) -> Option<PathBuf> {
    if let Some(root) = std::env::var_os("TFT_BUDDY_CASES") {
        let dir = PathBuf::from(root).join(name);
        assert!(dir.is_dir(), "TFT_BUDDY_CASES: no {}", dir.display());
        return Some(dir);
    }
    let beside = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tft-buddy-lab/tests");
    let dir = beside.join(name);
    if !dir.is_dir() {
        eprintln!("skipped: no screenshots at {}", dir.display());
        return None;
    }
    Some(dir)
}
