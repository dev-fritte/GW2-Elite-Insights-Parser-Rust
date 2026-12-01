//! `ProfHelper`: the finders of relics.

use ei_data::instant_casts::{FinderKind, InstantCastDef};
use ei_data::skill_ids as skill;

use super::super::Source;
use super::super::facts::{Facts, SERVER_DELAY};
use super::Rule;

/// Relic of the Claw: no other stack of the buff ended right after this one began.
fn relic_of_the_claw(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    !facts
        .single_losses
        .get(&skill::RELIC_OF_THE_CLAW)
        .is_some_and(|l| {
            l.iter().any(|x| {
                x.to == record.key
                    && x.time >= record.time
                    && x.time - record.time < SERVER_DELAY
                    && x.instance != record.instance
            })
        })
}

/// Relic of the Last Tyrant: Tyrant's Fury ended with five stacks at the time of the hit.
fn relic_of_the_last_tyrant(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts
        .losses
        .get(&skill::TYRANTS_FURY_BUFF)
        .is_some_and(|l| {
            l.iter()
                .any(|x| (record.time - x.time).abs() < SERVER_DELAY && x.stacks == 5)
        })
}

/// Relic of the Stormsinger: the caster lost the buff.
fn relic_of_the_stormsinger(_: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    facts.has_lost_buff(
        skill::RELIC_OF_THE_STORMSINGER_BUFF,
        record.src,
        record.time,
        SERVER_DELAY,
    )
}

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    match (def.kind, def.skill) {
        (FinderKind::BuffGainCastFinder, skill::RELIC_OF_THE_CLAW) => Some(relic_of_the_claw),
        (FinderKind::DamageCastFinder, skill::RELIC_OF_THE_LAST_TYRANT_DAMAGE) => {
            Some(relic_of_the_last_tyrant)
        }
        (FinderKind::EffectCastFinder, skill::RELIC_OF_THE_STORMSINGER_CHAIN) => {
            Some(relic_of_the_stormsinger)
        }
        _ => None,
    }
}
