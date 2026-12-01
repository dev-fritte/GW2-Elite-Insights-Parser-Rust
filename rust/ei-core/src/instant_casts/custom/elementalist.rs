//! `ElementalistHelper` and `CatalystHelper`: the orb finders of the Catalyst are not a cast of the
//! orb skills while the Catalyst casts Grand Finale. (The Weaver has its own finders, which depend
//! on the attunements C# rewrites in the combat data and are not ported.)

use ei_data::instant_casts::InstantCastDef;
use ei_data::skill_ids as skill;

use super::super::Source;
use super::super::facts::{Facts, SERVER_DELAY};
use super::Rule;

/// `!combatData.IsCasting(GrandFinale, ba.To, ba.Time)`.
fn not_grand_finale(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    !facts.is_casting(skill::GRAND_FINALE, record.key, record.time, SERVER_DELAY)
}

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    match def.skill {
        skill::FLAME_WHEEL_SKILL
        | skill::ICY_COIL_SKILL
        | skill::CRESCENT_WIND_SKILL
        | skill::ROCKY_LOOP_SKILL => Some(not_grand_finale),
        _ => None,
    }
}
