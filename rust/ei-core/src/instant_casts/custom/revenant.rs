//! `ConduitHelper` and `RevenantHelper`.
//!
//! The Ventari tablet is an agent C# gives the species `MinionID.VentariTablet` after the effects
//! it creates or that are around it (`Facts::tablets`).

use ei_data::instant_casts::{FinderKind, InstantCastDef};
use ei_data::skill_ids as skill;

use super::super::Source;
use super::super::facts::Facts;
use super::Rule;

/// Cosmic Wisdom: applied for exactly 7 seconds.
fn cosmic_wisdom(_: &InstantCastDef, record: &Source, _: &Facts<'_>) -> bool {
    record.duration == 7000
}

/// The effect is created by a tablet.
fn from_tablet(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.tablets.contains(&record.src)
}

/// The effect is around a tablet.
fn around_tablet(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    record.around.is_some_and(|a| facts.tablets.contains(&a))
}

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    match (def.kind, def.skill) {
        (
            FinderKind::EffectCastFinder,
            skill::PROJECT_TRANQUILITY
            | skill::NATURAL_HARMONY
            | skill::PURIFYING_ESSENCE
            | skill::ENERGY_EXPULSION,
        ) => Some(from_tablet),
        (FinderKind::EffectCastFinderByDst, skill::VENTARIS_WILL | skill::NATURAL_HARMONY)
        | (FinderKind::EffectCastFinder, skill::PROTECTIVE_SOLACE_SKILL) => Some(around_tablet),
        (FinderKind::BuffGainCastFinder, skill::COSMIC_WISDOM_SKILL) => Some(cosmic_wisdom),
        _ => None,
    }
}
