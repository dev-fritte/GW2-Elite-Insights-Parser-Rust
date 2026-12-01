//! `ThiefHelper`.

use ei_data::instant_casts::{FinderKind, InstantCastDef};
use ei_data::skill_ids as skill;

use super::super::Source;
use super::super::facts::{Facts, SERVER_DELAY};
use super::Rule;

/// Shadow Return: more than a server delay of Infiltration was removed.
fn shadow_return(_: &InstantCastDef, record: &Source, _: &Facts<'_>) -> bool {
    record.duration > SERVER_DELAY
}

/// Spider Venom: given to someone else, or to itself for 24 seconds.
fn spider_venom(_: &InstantCastDef, record: &Source, _: &Facts<'_>) -> bool {
    record.other != record.key || (record.duration - 24_000).abs() < SERVER_DELAY
}

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    match (def.kind, def.skill) {
        (FinderKind::BuffLossCastFinder, skill::SHADOW_RETURN) => Some(shadow_return),
        (FinderKind::BuffGiveCastFinder, skill::SPIDER_VENOM_SKILL) => Some(spider_venom),
        _ => None,
    }
}
