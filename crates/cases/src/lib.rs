//! Some tests read parts of real screenshots. Those show other players' names, so they aren't in
//! this repo, and without them the tests that need them pass without running.

use std::path::{Path, PathBuf};

/// The folder `name` of the screenshots: in `$TFT_BUDDY_CASES`, or in `tft-buddy-lab/tests` beside
/// this checkout. `None`, with a note in the test's output, when neither is there; one that is has
/// to have the folder.
pub fn dir(name: &str) -> Option<PathBuf> {
    let asked = std::env::var_os("TFT_BUDDY_CASES").map(PathBuf::from);
    let lab = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tft-buddy-lab");
    find(asked, &lab, name)
}

fn find(asked: Option<PathBuf>, lab: &Path, name: &str) -> Option<PathBuf> {
    if asked.is_none() && !lab.is_dir() {
        eprintln!("skipped: no {name}, as there is no {}", lab.display());
        return None;
    }
    let dir = asked.unwrap_or_else(|| lab.join("tests")).join(name);
    assert!(dir.is_dir(), "no screenshots at {}", dir.display());
    Some(dir)
}

#[cfg(test)]
mod tests {
    use std::panic::catch_unwind;

    use super::*;

    #[test]
    fn only_a_missing_lab_is_skipped() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let absent = here.join("absent");
        assert_eq!(find(None, &absent, "shop"), None);
        assert!(catch_unwind(|| find(None, here, "shop")).is_err());
        assert!(catch_unwind(|| find(Some(absent.clone()), &absent, "shop")).is_err());
        assert_eq!(
            find(Some(here.into()), &absent, "src"),
            Some(here.join("src"))
        );
    }
}
