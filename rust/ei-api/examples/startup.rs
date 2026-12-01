//! Plan 4.5: how long does it take to have the skill and trait lists ready?
//!
//! `json` reads and parses the two files with `serde_json` into records with the same fields the
//! archive has (the least work a JSON start can do); `archive` opens the packed archive (checked,
//! then read in place); `lookup` is one skill lookup in the archive.
//!
//! Usage: `cargo run --release -p ei-api --example startup -- <Content directory> [runs]`

#![allow(missing_docs)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ei_api::Api;
use serde::Deserialize;

#[derive(Deserialize)]
#[allow(dead_code)]
struct Fact {
    text: Option<String>,
    target: Option<String>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct RawSkill {
    id: i64,
    name: String,
    icon: Option<String>,
    description: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    weapon_type: Option<String>,
    slot: Option<String>,
    professions: Option<Vec<String>>,
    flags: Option<Vec<String>>,
    dual_wield: Option<String>,
    bundle_skills: Option<Vec<i64>>,
    transform_skills: Option<Vec<i64>>,
    categories: Option<Vec<String>>,
    facts: Option<Vec<Fact>>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct RawTrait {
    id: i64,
    name: String,
    icon: Option<String>,
    specialization: i32,
    tier: i32,
    slot: Option<String>,
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("Content directory"));
    let runs: usize = args.next().map_or(15, |r| r.parse().expect("runs"));

    let mut json = Vec::new();
    let mut archive = Vec::new();
    for _ in 0..runs {
        let start = Instant::now();
        let skills: Vec<RawSkill> =
            serde_json::from_str(&std::fs::read_to_string(dir.join("SkillList.json")).unwrap())
                .unwrap();
        let traits: Vec<RawTrait> =
            serde_json::from_str(&std::fs::read_to_string(dir.join("TraitList.json")).unwrap())
                .unwrap();
        json.push(start.elapsed());
        assert!(skills.len() > 4000 && traits.len() > 900);

        let start = Instant::now();
        let api = Api::open().unwrap();
        archive.push(start.elapsed());
        assert_eq!(api.skill_count(), skills.len());
    }
    let api = Api::open().unwrap();
    let start = Instant::now();
    let found = (0..100_000_i64).filter(|&i| api.skill(i).is_some()).count();
    let lookup = start.elapsed();

    println!("runs: {runs}");
    println!("json parse of both lists, median: {:?}", median(json));
    println!("archive open (validated), median: {:?}", median(archive));
    println!("100000 lookups: {lookup:?} ({found} found)");
}
