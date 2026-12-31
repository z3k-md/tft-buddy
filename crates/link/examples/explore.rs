//! Answers Explorer from the ranked boards the app has on disk, with the time each took:
//!
//!   cargo run --release -p buddy-link --example explore -- <app data folder> < questions
//!
//! The folder holds `stats.json`, `boards/` and the catalog, `setpack.json`. Each line of stdin is
//! a question, a JSON list of terms: `[{"kind":"unit","id":"DA_Kayle19","star":2}]`, or that and
//! some final levels: `[[…], {"from":8,"to":8}]`. Filters ask for Explorer's table instead, each of
//! any of its choices: `{"filters":[{"any":[…]}],"levels":{"from":9,"to":9}}`, a choice being
//! terms that are all true, `{"all":[…]}`, each of which can have `"without":true`. Each answer is a
//! line of stdout.

mod common;

use std::io::BufRead;
use std::path::PathBuf;
use std::time::Instant;

use buddy_link::{Filter, Levels, Term};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(untagged)]
enum Question {
    Table {
        filters: Vec<Filter>,
        #[serde(default)]
        levels: Levels,
    },
    There(Vec<Term>, Levels),
    Anywhere(Vec<Term>),
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args().nth(1);
    let folder = PathBuf::from(folder.ok_or("usage: explore <app data folder> < questions")?);
    let started = Instant::now();
    let (_, boards, _) = common::load(&folder)?;
    eprintln!("{} boards loaded in {:?}", boards.len(), started.elapsed());
    for line in std::io::stdin().lock().lines() {
        let (terms, levels) = match serde_json::from_str(&line?)? {
            Question::There(terms, levels) => (terms, levels),
            Question::Anywhere(terms) => (terms, Levels::default()),
            Question::Table { filters, levels } => {
                let started = Instant::now();
                let table = boards.table(&filters, levels)?;
                eprintln!("{} boards in {:?}", table.total.boards, started.elapsed());
                println!("{}", serde_json::to_string(&table)?);
                continue;
            }
        };
        let started = Instant::now();
        let answer = boards.explore(&terms, levels)?;
        eprintln!("{} boards in {:?}", answer.boards, started.elapsed());
        println!("{}", serde_json::to_string(&answer)?);
    }
    Ok(())
}
