//! Some tests read parts of real screenshots. Those show other players' names, so they aren't in
//! this repo, and without them the tests that need them pass without running.

use std::path::{Path, PathBuf};

/// The folder `name` of the screenshots: in `$TFT_BUDDY_CASES`, or in `tft-buddy-lab/tests` beside
/// this checkout. `None`, with a note in the test's output, when there are none.
pub fn dir(name: &str) -> Option<PathBuf> {
    let root = std::env::var_os("TFT_BUDDY_CASES").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tft-buddy-lab/tests"),
        PathBuf::from,
    );
    let dir = root.join(name);
    if !dir.is_dir() {
        eprintln!("skipped: no screenshots at {}", dir.display());
        return None;
    }
    Some(dir)
}
