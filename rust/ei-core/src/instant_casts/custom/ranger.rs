//! `RangerHelper`: the signets and the Guard buff are told apart by the duration they are applied
//! for.

use ei_data::instant_casts::{FinderKind, InstantCastDef};
use ei_data::skill_ids as skill;

use super::super::Source;
use super::super::facts::{Facts, SERVER_DELAY};
use super::Rule;

fn duration_is(record: &Source, duration: i64) -> bool {
    (record.duration - duration).abs() < SERVER_DELAY
}

/// Signet of Stone: active for 6 seconds.
fn signet_of_stone(_: &InstantCastDef, record: &Source, _: &Facts<'_>) -> bool {
    duration_is(record, 6000)
}

/// Lesser Signet of Stone: active for 5 seconds.
fn lesser_signet_of_stone(_: &InstantCastDef, record: &Source, _: &Facts<'_>) -> bool {
    duration_is(record, 5000)
}

/// Guard: given for 6 seconds.
fn guard(_: &InstantCastDef, record: &Source, _: &Facts<'_>) -> bool {
    duration_is(record, 6000)
}

/// Lesser Guard: given for 4 seconds.
fn lesser_guard(_: &InstantCastDef, record: &Source, _: &Facts<'_>) -> bool {
    duration_is(record, 4000)
}

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    match (def.kind, def.skill) {
        (FinderKind::BuffGainCastFinder, skill::SIGNET_OF_STONE) => Some(signet_of_stone),
        (FinderKind::BuffGainCastFinder, skill::LESSER_SIGNET_OF_STONE) => {
            Some(lesser_signet_of_stone)
        }
        (FinderKind::BuffGiveCastFinder, skill::GUARD_SKILL) => Some(guard),
        (FinderKind::BuffGiveCastFinder, skill::LESSER_GUARD_SKILL) => Some(lesser_guard),
        _ => None,
    }
}
