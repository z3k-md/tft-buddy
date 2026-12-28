//! Real cuts and what they must read as, in `cases/<region>/` (`buddy_cases`): a `<t_ms>.png` and a
//! `<t_ms>.json` with the cut's `meta`, the values it must read as (`expect`, the shape of
//! `Reading::values`, compared as `bench::compare` does), whether it's `locked`, and for a board
//! the kind of round it was read in (`reading.round`), if that was saved.
//!
//! A locked case must read right: it's a read the pipeline already gets, kept from breaking. The
//! rest are targets, scored and printed but not enforced. `cases/locked.txt` lists each locked one
//! (`<region>/<t_ms>`), so a locked case that goes missing or loses its lock fails here, and
//! every region keeps one.
//!
//! Text recognition is the OS's own, so the reads run only on Windows and a Mac; the inventory runs
//! anywhere.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use buddy_gamestate::cut::{CutMeta, Region};
use buddy_gamestate::layout::Screen;

/// The region folders, sorted.
fn region_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<_> = std::fs::read_dir(root)
        .expect("the cases")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs
}

fn stems(dir: &Path, ext: &str) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .expect("a region's cases")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == ext))
        .map(|p| {
            p.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[test]
fn every_locked_case_is_whole_and_listed_and_every_region_has_one() {
    let Some(root) = buddy_cases::dir("cases") else {
        return;
    };
    let mut problems = Vec::new();
    let mut locked_here = BTreeSet::new();
    for dir in region_dirs(&root) {
        let region = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let (pngs, jsons) = (stems(&dir, "png"), stems(&dir, "json"));
        for s in pngs.difference(&jsons) {
            problems.push(format!("{region}/{s}.png has no .json"));
        }
        for s in jsons.difference(&pngs) {
            problems.push(format!("{region}/{s}.json has no .png"));
        }
        for s in &jsons {
            let text = std::fs::read_to_string(dir.join(format!("{s}.json"))).expect("a case");
            let json: serde_json::Value = serde_json::from_str(&text).expect("a case's json");
            if json["locked"] == true {
                locked_here.insert(format!("{region}/{s}"));
            }
        }
    }
    let listed: BTreeSet<String> = std::fs::read_to_string(root.join("locked.txt"))
        .expect("locked.txt")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect();
    for case in listed.difference(&locked_here) {
        problems.push(format!(
            "{case} is listed as locked but is missing or not locked"
        ));
    }
    for case in locked_here.difference(&listed) {
        problems.push(format!(
            "{case} is locked but not in locked.txt (promote --locked lists it)"
        ));
    }
    // The loading screen is nothing but eight people's names: its tests draw their own.
    let regions = Region::ALL.into_iter().filter(|&r| r != Region::Loading);
    for region in regions {
        let prefix = format!("{}/", region.name());
        if !listed.iter().any(|c| c.starts_with(&prefix)) {
            problems.push(format!("{} has no locked case", region.name()));
        }
    }
    assert!(problems.is_empty(), "cases:\n{}", problems.join("\n"));
}

/// The cases are crops already made, so reading them says nothing of where the ingress cuts today.
/// A region may grow past what an old case holds, but never leave any of it out.
#[test]
fn every_case_lies_inside_its_region() {
    let Some(root) = buddy_cases::dir("cases") else {
        return;
    };
    let mut problems = Vec::new();
    for dir in region_dirs(&root) {
        for stem in stems(&dir, "png") {
            let png = dir.join(format!("{stem}.png"));
            let text = std::fs::read_to_string(png.with_extension("json")).expect("a case");
            let json: serde_json::Value = serde_json::from_str(&text).expect("a case's json");
            let meta: CutMeta = serde_json::from_value(json["meta"].clone()).expect("its meta");
            let (w, h) = image::image_dimensions(&png).expect("its size");
            let screen = Screen::new(meta.frame_width, meta.frame_height).with_hud(meta.hud_dx);
            let r = meta.region.px(&screen);
            let inside = meta.x >= r.x
                && meta.y >= r.y
                && meta.x + w <= r.x + r.w
                && meta.y + h <= r.y + r.h;
            if !inside {
                let (x, y) = (meta.x, meta.y);
                problems.push(format!("{}: {w}x{h} at {x},{y} of {r:?}", png.display()));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "cut from outside their region:\n{}",
        problems.join("\n")
    );
}

/// What a case came to: whether it read right, whether it's locked, and what to say if it's wrong.
#[cfg(any(windows, target_os = "macos"))]
struct Outcome {
    region: &'static str,
    right: bool,
    locked: bool,
    misread: String,
}

/// Reads cases with a text reader of their own.
#[cfg(any(windows, target_os = "macos"))]
fn read_cases<'a>(pngs: impl Iterator<Item = (usize, &'a PathBuf)>) -> Vec<(usize, Outcome)> {
    use std::sync::Arc;

    use buddy_gamestate::{Cut, bench};

    let ocr = Arc::new(buddy_vision::ocr::OsOcr::new().expect("ocr"));
    // The cases are of many matches, so one's stage cuts say nothing of another's round.
    let reader = bench::CutReader::new(ocr, &[]);
    let read = |(i, png): (usize, &PathBuf)| {
        let (cut, json) = Cut::load(png).expect("load a case");
        let got = reader.read(png, &cut, &json).reading.values();
        let expect = &json["expect"];
        let outcome = Outcome {
            region: cut.region().name(),
            right: bench::compare(cut.region(), expect, &got).exact,
            locked: json["locked"] == true,
            misread: format!("{}: expected {expect}, read {got}", png.display()),
        };
        (i, outcome)
    };
    pngs.map(read).collect()
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn locked_cases_read_right() {
    let Some(root) = buddy_cases::dir("cases") else {
        return;
    };
    use std::collections::BTreeMap;

    const THREADS: usize = 8;

    let pngs: Vec<PathBuf> = region_dirs(&root)
        .iter()
        .flat_map(|dir| {
            let png = |stem| dir.join(format!("{stem}.png"));
            stems(dir, "png").into_iter().map(png)
        })
        .collect();
    // Every eighth case to a thread, as a region's take about as long each.
    let mut outcomes: Vec<(usize, Outcome)> = std::thread::scope(|scope| {
        let pngs = &pngs;
        let part = |n| move || read_cases(pngs.iter().enumerate().skip(n).step_by(THREADS));
        let threads: Vec<_> = (0..THREADS).map(|n| scope.spawn(part(n))).collect();
        let read = threads.into_iter().map(|t| t.join().expect("a reader"));
        read.flatten().collect()
    });
    outcomes.sort_by_key(|(i, _)| *i);
    assert_eq!(outcomes.len(), pngs.len());

    // region -> (cases, right, locked)
    let mut tally: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
    let mut failures = Vec::new();
    for (_, case) in outcomes {
        let of_region = tally.entry(case.region).or_default();
        of_region.0 += 1;
        of_region.1 += usize::from(case.right);
        of_region.2 += usize::from(case.locked);
        if case.locked && !case.right {
            failures.push(case.misread);
        }
    }
    for (region, (cases, right, locked)) in tally {
        println!("{region}: {right}/{cases} right, {locked} locked");
    }
    assert!(
        failures.is_empty(),
        "locked cases misread:\n{}",
        failures.join("\n")
    );
}
