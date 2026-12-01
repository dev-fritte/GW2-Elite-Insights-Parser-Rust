//! `BerserkerHelper` and `BladeswornHelper`.

use ei_data::instant_casts::{FinderKind, InstantCastDef};
use ei_data::skill_ids as skill;

use super::super::Source;
use super::super::facts::{Facts, SERVER_DELAY};
use super::Rule;

/// King of Fires: the effect also occurs without detonation, so the caster must have lost its
/// Fire Aura.
fn king_of_fires(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.has_lost_buff(skill::FIRE_AURA, record.src, record.time, SERVER_DELAY)
}

/// Flow Stabilizer: exactly two eight second Positive Flow applications to itself at the time.
fn flow_stabilizer(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.gains.get(&skill::POSITIVE_FLOW).is_some_and(|l| {
        l.iter()
            .filter(|g| {
                g.to == record.key
                    && (record.time - g.time).abs() < SERVER_DELAY
                    && g.by == record.key
                    && (g.duration - 8000).abs() < SERVER_DELAY
            })
            .count()
            == 2
    })
}

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    match (def.kind, def.skill) {
        (FinderKind::EffectCastFinder, skill::KING_OF_FIRES) => Some(king_of_fires),
        (FinderKind::BuffGainCastFinder, skill::FLOW_STABILIZER) => Some(flow_stabilizer),
        _ => None,
    }
}
