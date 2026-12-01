//! `NecromancerHelper`, `ReaperHelper` and `ScourgeHelper`.

use ei_data::instant_casts::{FinderKind, InstantCastDef};
use ei_data::skill_ids as skill;

use super::super::Source;
use super::super::facts::{Facts, SERVER_DELAY};
use super::Rule;

/// `Math.Abs(time - t) < epsilon` over the remove all records of a buff of any agent
/// (`FindRelatedEvents(combatData.GetBuffRemoveAllData(buff), time, epsilon)`).
fn any_loss(facts: &Facts<'_>, buff: i64, time: i64, epsilon: i64) -> bool {
    facts
        .losses
        .get(&buff)
        .is_some_and(|l| l.iter().any(|g| (time - g.time).abs() < epsilon))
}

/// Spiteful Spirit: no sandstorm shroud collision and not the hit of Unholy Burst itself.
fn spiteful_spirit(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    !any_loss(facts, skill::DESERT_SHROUD_BUFF, record.time, 50)
        && !facts.has_related_hit(skill::UNHOLY_BURST, record.src, record.time, SERVER_DELAY)
}

/// Spectral Recall: the Spectral Walk did not end shortly after.
fn spectral_recall(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    !any_loss(
        facts,
        skill::SPECTRAL_WALK_BUFF,
        record.time + 120,
        SERVER_DELAY,
    )
}

/// Distress: the Distress buff of someone was removed at the time of the effect.
fn distress(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    any_loss(facts, skill::DISTRESS_BUFF, record.time, SERVER_DELAY)
}

/// Rise: the master of the horror is a reaper.
fn rise(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.spec_of(facts.final_master(record.key)) == "Reaper"
}

/// Sadistic Searing: the sand shade hit while the buff lasted.
fn sadistic_searing(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    let duration = 10_000 - record.duration;
    facts
        .hits
        .get(&skill::MANIFEST_SAND_SHADE_SHADE_HIT)
        .is_some_and(|l| {
            l.iter().any(|h| {
                (h.from == record.key || facts.final_master(h.from) == record.key)
                    && h.time >= record.time - duration
                    && h.time <= record.time
            })
        })
}

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    match (def.kind, def.skill) {
        (FinderKind::EffectCastFinder, skill::SPITEFUL_SPIRIT) => Some(spiteful_spirit),
        (FinderKind::BuffLossCastFinder, skill::SPECTRAL_RECALL_SKILL) => Some(spectral_recall),
        (FinderKind::EffectCastFinder, skill::DISTRESS_SKILL) => Some(distress),
        (FinderKind::MinionSpawnCastFinder, skill::RISE) => Some(rise),
        (FinderKind::BuffLossCastFinder, skill::SADISTIC_SEARING_ACTIVATION) => {
            Some(sadistic_searing)
        }
        _ => None,
    }
}
