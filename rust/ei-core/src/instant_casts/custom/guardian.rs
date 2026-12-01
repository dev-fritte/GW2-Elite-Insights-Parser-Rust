//! `GuardianHelper` and `FirebrandHelper`.

use ei_data::effect_guids;
use ei_data::instant_casts::{FinderKind, InstantCastDef};
use ei_data::skill_ids as skill;

use super::super::Source;
use super::super::facts::{Facts, SERVER_DELAY};
use super::Rule;

/// Judge's Intervention: the guardian teleports (generic teleport effect around it shortly after).
fn judges_intervention(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.has_related_effect_dst(
        &effect_guids::GUARDIAN_GENERIC_TELEPORT2,
        record.key,
        record.time + 120,
        SERVER_DELAY,
    )
}

/// Merciful Intervention: the intervention effect around the guardian shortly after.
fn merciful_intervention(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.has_related_effect_dst(
        &effect_guids::GUARDIAN_MERCIFUL_INTERVENTION,
        record.key,
        record.time + 200,
        SERVER_DELAY,
    )
}

/// Advance: the guardian applied a 20 to 40 second Aegis to itself at the time of the shout.
fn advance(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.gains.get(&skill::AEGIS).is_some_and(|l| {
        l.iter().any(|g| {
            g.by == record.key
                && g.to == record.key
                && (record.time - g.time).abs() < SERVER_DELAY
                && g.duration + SERVER_DELAY >= 20_000
                && g.duration - SERVER_DELAY <= 40_000
        })
    })
}

/// Stand Your Ground: the guardian applied five or more Stability stacks to itself at the time.
fn stand_your_ground(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.gains.get(&skill::STABILITY).is_some_and(|l| {
        l.iter()
            .filter(|g| {
                g.by == record.key
                    && g.to == record.key
                    && (record.time - g.time).abs() < SERVER_DELAY
            })
            .count()
            >= 5
    })
}

/// The mantra symbol of the Firebrand came with a hit of the skill around the firebrand.
fn hit_of(skill: i64, record: &Source, facts: &Facts<'_>) -> bool {
    facts.has_related_hit(skill, record.key, record.time, SERVER_DELAY)
}

fn flame_rush(_: &InstantCastDef, r: &Source, f: &Facts<'_>) -> bool {
    hit_of(skill::FLAME_RUSH, r, f)
}

fn flame_surge(_: &InstantCastDef, r: &Source, f: &Facts<'_>) -> bool {
    hit_of(skill::FLAME_SURGE, r, f)
}

fn flame_either_unknown(_: &InstantCastDef, r: &Source, f: &Facts<'_>) -> bool {
    !hit_of(skill::FLAME_SURGE, r, f) && !hit_of(skill::FLAME_RUSH, r, f)
}

fn echo_of_truth(_: &InstantCastDef, r: &Source, f: &Facts<'_>) -> bool {
    hit_of(skill::ECHO_OF_TRUTH, r, f)
}

fn voice_of_truth(_: &InstantCastDef, r: &Source, f: &Facts<'_>) -> bool {
    hit_of(skill::VOICE_OF_TRUTH, r, f)
}

fn truth_either_unknown(_: &InstantCastDef, r: &Source, f: &Facts<'_>) -> bool {
    !hit_of(skill::VOICE_OF_TRUTH, r, f) && !hit_of(skill::ECHO_OF_TRUTH, r, f)
}

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    match (def.kind, def.skill) {
        (FinderKind::BuffGainCastFinder, skill::JUDGES_INTERVENTION) => Some(judges_intervention),
        (FinderKind::BuffGainCastFinder, skill::MERCIFUL_INTERVENTION_SKILL) => {
            Some(merciful_intervention)
        }
        (FinderKind::EffectCastFinderByDst, skill::ADVANCE) => Some(advance),
        (FinderKind::EffectCastFinderByDst, skill::STAND_YOUR_GROUND) => Some(stand_your_ground),
        (FinderKind::EffectCastFinderByDst, skill::FLAME_RUSH) => Some(flame_rush),
        (FinderKind::EffectCastFinderByDst, skill::FLAME_SURGE) => Some(flame_surge),
        (FinderKind::EffectCastFinderByDst, skill::FLAME_RUSH_OR_FLAME_SURGE) => {
            Some(flame_either_unknown)
        }
        (FinderKind::EffectCastFinderByDst, skill::ECHO_OF_TRUTH) => Some(echo_of_truth),
        (FinderKind::EffectCastFinderByDst, skill::VOICE_OF_TRUTH) => Some(voice_of_truth),
        (FinderKind::EffectCastFinderByDst, skill::ECHO_OF_TRUTH_OR_VOICE_OF_TRUTH) => {
            Some(truth_either_unknown)
        }
        _ => None,
    }
}
