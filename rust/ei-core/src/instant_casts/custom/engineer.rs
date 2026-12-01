//! `EngineerHelper` and `MechanistHelper`.
//!
//! Not ported: the three mine detonation finders (they look for the dynamic end time of the mine
//! effect, which the effect records of the core do not have) and `CrashDown` of the Mechanist
//! (it compares the first position of the spawned mech with the impact effect).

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

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    match (def.kind, def.skill) {
        (FinderKind::EffectCastFinderByDst, skill::MAGNETIC_INVERSION) => Some(magnetic_inversion),
        (FinderKind::BuffGainCastFinder, skill::EXIGENCY_PROTOCOL) => Some(exigency_protocol),
        (FinderKind::EffectCastFinderByDst, skill::CRISIS_ZONE) => Some(crisis_zone),
        _ => None,
    }
}
