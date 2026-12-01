//! `EngineerHelper` and `MechanistHelper`.

use ei_data::effect_guids;
use ei_data::instant_casts::{FinderKind, InstantCastDef};
use ei_data::skill_ids as skill;
use ei_data::species_ids::minion_id;

use super::super::Source;
use super::super::facts::{Facts, SERVER_DELAY};
use super::Rule;

fn jade_mech() -> u32 {
    u32::try_from(minion_id::JADE_MECH).unwrap_or(0)
}

/// Magnetic Inversion: the engineer around which the effect starts lost the Absorb buff.
fn magnetic_inversion(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.has_lost_buff(skill::ABSORB, record.key, record.time, SERVER_DELAY)
}

/// Exigency Protocol: the buff goes to a Jade Mech.
fn exigency_protocol(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.is_species(record.key, jade_mech())
}

/// Crisis Zone: the effect is around a Jade Mech.
fn crisis_zone(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    record
        .around
        .is_some_and(|a| facts.is_species(a, jade_mech()))
}

/// `MineDetonationInstantCastChecker`: whether a mine effect of the engineer (of one of the effects)
/// ended at the time of the explosion; `if_found` is the result if one did.
fn mine_detonation(record: &Source, facts: &Facts<'_>, guids: &[[u8; 16]], if_found: bool) -> bool {
    let ended = guids.iter().any(|g| {
        facts.effects.get(g).is_some_and(|l| {
            l.iter().any(|e| {
                e.1 == record.src
                    && e.4
                        .is_some_and(|end| (record.time - end).abs() < SERVER_DELAY)
            })
        })
    });
    if ended { if_found } else { !if_found }
}

/// Detonate Throw Mine or Mine Field: neither ended.
fn detonate_either(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    mine_detonation(
        record,
        facts,
        &[
            effect_guids::ENGINEER_MINE_FIELD,
            effect_guids::ENGINEER_THROW_MINE_INACTIVE1,
        ],
        false,
    )
}

/// Detonate Mine Field: a mine field ended.
fn detonate_mine_field(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    mine_detonation(record, facts, &[effect_guids::ENGINEER_MINE_FIELD], true)
}

/// Detonate Throw Mine: a thrown mine ended.
fn detonate_throw_mine(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    mine_detonation(
        record,
        facts,
        &[effect_guids::ENGINEER_THROW_MINE_INACTIVE1],
        true,
    )
}

/// Crash Down: the first position of the mech after its spawn is where the delayed impact effect
/// is (less than 10 units).
fn crash_down(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    let position = facts
        .positions
        .get(&record.key)
        .and_then(|l| l.iter().find(|p| p.0 + SERVER_DELAY >= record.time));
    let (Some(position), Some(effects)) = (
        position,
        facts
            .effects
            .get(&effect_guids::MECHANIST_CRASH_DOWN_IMPACT),
    ) else {
        return false;
    };
    effects.iter().any(|e| {
        (record.time + 800 - e.0).abs() < SERVER_DELAY
            && ((position.1[0] - e.3[0]).powi(2) + (position.1[1] - e.3[1]).powi(2)).sqrt() < 10.0
    })
}

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    match (def.kind, def.skill) {
        (FinderKind::EffectCastFinder, skill::DETONATE_THROW_MINE_OR_MINE_FIELD) => {
            Some(detonate_either)
        }
        (FinderKind::EffectCastFinder, skill::DETONATE_MINE_FIELD) => Some(detonate_mine_field),
        (FinderKind::EffectCastFinder, skill::DETONATE_THROW_MINE) => Some(detonate_throw_mine),
        (FinderKind::MinionSpawnCastFinder, skill::CRASH_DOWN) => Some(crash_down),
        (FinderKind::EffectCastFinderByDst, skill::MAGNETIC_INVERSION) => Some(magnetic_inversion),
        (FinderKind::BuffGainCastFinder, skill::EXIGENCY_PROTOCOL) => Some(exigency_protocol),
        (FinderKind::EffectCastFinderByDst, skill::CRISIS_ZONE) => Some(crisis_zone),
        _ => None,
    }
}
