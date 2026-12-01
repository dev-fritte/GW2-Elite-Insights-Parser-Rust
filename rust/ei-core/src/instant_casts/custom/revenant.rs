//! `ConduitHelper` and `RevenantHelper`.
//!
//! Not ported: the finders of the Ventari tablet (`MinionID.VentariTablet` is an id C# gives to a
//! gadget, which the species of the agent table does not tell).

use ei_data::instant_casts::{FinderKind, InstantCastDef};
use ei_data::skill_ids as skill;

use super::super::Source;
use super::super::facts::Facts;
use super::Rule;

/// Cosmic Wisdom: applied for exactly 7 seconds.
fn cosmic_wisdom(_: &InstantCastDef, record: &Source, _: &Facts<'_>) -> bool {
    record.duration == 7000
}

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    match (def.kind, def.skill) {
        (FinderKind::BuffGainCastFinder, skill::COSMIC_WISDOM_SKILL) => Some(cosmic_wisdom),
        _ => None,
    }
}
