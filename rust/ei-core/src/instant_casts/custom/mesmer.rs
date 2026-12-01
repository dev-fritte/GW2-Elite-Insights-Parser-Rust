//! `MesmerHelper`, `MirageHelper` and `VirtuosoHelper`.

use ei_data::effect_guids;
use ei_data::instant_casts::{FinderKind, InstantCastDef};
use ei_data::skill_ids as skill;
use ei_data::species_ids::minion_id;

use super::super::Source;
use super::super::facts::{Facts, SERVER_DELAY};
use super::Rule;

/// `Math.Abs(x.Time - evt.Time) < 2000`: the window of the Mind Wrack hits.
const MIND_WRACK_WINDOW: i64 = 2000;

/// Signet of Midnight: the mesmer gained a two second Hide in Shadows from itself.
fn signet_of_midnight(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.has_gained_buff_for_from(
        skill::HIDE_IN_SHADOWS,
        record.key,
        record.time,
        2000,
        record.key,
        SERVER_DELAY,
    )
}

fn leap_lost(record: &Source, facts: &Facts<'_>) -> bool {
    facts.has_lost_buff_stack(skill::ILLUSIONARY_LEAP_BUFF, record.key, record.time, 30)
}

fn staff_clone_spawned(record: &Source, facts: &Facts<'_>) -> bool {
    u32::try_from(minion_id::CLONE_STAFF)
        .is_ok_and(|s| facts.has_spawned_minion(s, record.key, record.time, 30))
}

/// Swap: the mesmer teleports because of the leap buff.
fn swap(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    leap_lost(record, facts)
}

/// Phase Retreat: no leap, but a staff clone spawns.
fn phase_retreat(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    !leap_lost(record, facts) && staff_clone_spawned(record, facts)
}

/// Blink or Phase Retreat: no leap and no staff clone.
fn blink_or_phase_retreat(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    !leap_lost(record, facts) && !staff_clone_spawned(record, facts)
}

fn distortion_gained(record: &Source, facts: &Facts<'_>) -> bool {
    facts.has_gained_buff(
        skill::DISTORTION_BUFF,
        record.src,
        record.time,
        SERVER_DELAY,
    )
}

fn mind_wrack_hit(record: &Source, facts: &Facts<'_>, skill: i64) -> bool {
    facts.has_related_hit(skill, record.src, record.time, MIND_WRACK_WINDOW)
}

/// Mind Wrack or Mind Wrack Ammo: no way to tell them apart (both or neither hit).
fn mind_wrack_either(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    let normal = mind_wrack_hit(record, facts, skill::MIND_WRACK);
    let ammo = mind_wrack_hit(record, facts, skill::MIND_WRACK_AMMO);
    !distortion_gained(record, facts) && ((!normal && !ammo) || (normal && ammo))
}

fn mind_wrack(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    !distortion_gained(record, facts)
        && mind_wrack_hit(record, facts, skill::MIND_WRACK)
        && !mind_wrack_hit(record, facts, skill::MIND_WRACK_AMMO)
}

fn mind_wrack_ammo(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    !distortion_gained(record, facts)
        && mind_wrack_hit(record, facts, skill::MIND_WRACK_AMMO)
        && !mind_wrack_hit(record, facts, skill::MIND_WRACK)
}

/// Distortion: the mesmer gained the Distortion buff.
fn distortion(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    distortion_gained(record, facts)
}

/// Mirage Cloak dodge: not the cloak of a Mirror shatter.
fn mirage_cloak_dodge(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    !facts.has_related_effect(
        &effect_guids::MIRAGE_MIRROR_SHATTER,
        record.key,
        record.time,
        SERVER_DELAY,
    )
}

/// Mirror shatter: the mirage gained the Mirage Cloak.
fn mirage_mirror_shatter(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.has_gained_buff(skill::MIRAGE_CLOAK, record.src, record.time, SERVER_DELAY)
}

/// Bladesong Distortion: a virtuoso gained Distortion and is not casting Blade Renewal.
fn bladesong_distortion(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.spec_of(record.src) == "Virtuoso"
        && facts.gains.get(&skill::DISTORTION_BUFF).is_some_and(|l| {
            l.iter()
                .any(|g| g.to == record.src && (record.time - g.time).abs() < SERVER_DELAY)
        })
        && !facts.is_casting(skill::BLADE_RENEWAL, record.src, record.time, 0)
}

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    match (def.kind, def.skill) {
        (FinderKind::BuffLossCastFinder, skill::SIGNET_OF_MIDNIGHT_SKILL) => {
            Some(signet_of_midnight)
        }
        (FinderKind::EffectCastFinderByDst, skill::SWAP) => Some(swap),
        (FinderKind::EffectCastFinderByDst, skill::PHASE_RETREAT) => Some(phase_retreat),
        (FinderKind::EffectCastFinderByDst, skill::BLINK_OR_PHASE_RETREAT) => {
            Some(blink_or_phase_retreat)
        }
        (FinderKind::EffectCastFinder, skill::MIND_WRACK_OR_MIND_WRACK_AMMO) => {
            Some(mind_wrack_either)
        }
        (FinderKind::EffectCastFinder, skill::MIND_WRACK) => Some(mind_wrack),
        (FinderKind::EffectCastFinder, skill::MIND_WRACK_AMMO) => Some(mind_wrack_ammo),
        (FinderKind::EffectCastFinder, skill::DISTORTION_SKILL) => Some(distortion),
        (FinderKind::BuffGainCastFinder, skill::MIRAGE_CLOAK_DODGE) => Some(mirage_cloak_dodge),
        (FinderKind::EffectCastFinder, skill::MIRAGE_MIRROR_SHATTER) => Some(mirage_mirror_shatter),
        (FinderKind::EffectCastFinder, skill::BLADESONG_DISTORTION) => Some(bladesong_distortion),
        _ => None,
    }
}
