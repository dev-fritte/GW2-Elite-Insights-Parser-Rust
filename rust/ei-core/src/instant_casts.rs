//! Instant casts the C# parser derives from other records (`InstantCastFinder`): a buff that is
//! gained, a damage skill that hits or an effect that starts is taken as a cast of a skill that has
//! no animation.
//!
//! Ported: `BuffGainCastFinder`, `DamageCastFinder` and `EffectCastFinder` whose rules are all in
//! the table of `ei_data::instant_casts` (no checker besides the default one, no minions, no
//! weapon swap correction). The other 450 or so finders need their delegates ported; the result
//! lists the skills for which every active finder is ported (`comparable`).

use std::collections::{HashMap, HashSet};

use ei_data::instant_casts::{FinderKind, INSTANT_CASTS, InstantCastDef, Trigger, WeaponSwap};

use crate::buff_events::LogContext;
use crate::generated::state_change as sc;
use crate::mechanics::Effect;
use crate::offense::classify;
use crate::players::Player;

/// An instant cast the finders found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstantCast {
    /// Time of the cast (the time offset of the encounter is applied).
    pub time: i64,
    /// The skill that is cast.
    pub skill: i64,
    /// The agent that casts.
    pub caster: u64,
}

/// The instant casts of a log.
#[derive(Debug, Clone, Default)]
pub struct InstantCasts {
    /// The casts of the ported finders.
    pub casts: Vec<InstantCast>,
    /// Skills whose casts are fully known: every finder that is active in the log and can cast
    /// them is ported.
    pub comparable: HashSet<i64>,
}

const BASE_PROFESSIONS: [&str; 9] = [
    "Elementalist",
    "Necromancer",
    "Mesmer",
    "Thief",
    "Engineer",
    "Ranger",
    "Revenant",
    "Guardian",
    "Warrior",
];

/// The base profession of a specialisation name.
fn base_profession(spec: &str) -> &str {
    let profession = match spec {
        "Galeshot" | "Untamed" | "Soulbeast" | "Druid" | "Ranger" => "Ranger",
        "Amalgam" | "Mechanist" | "Holosmith" | "Scrapper" | "Engineer" => "Engineer",
        "Antiquary" | "Specter" | "Deadeye" | "Daredevil" | "Thief" => "Thief",
        "Evoker" | "Catalyst" | "Weaver" | "Tempest" | "Elementalist" => "Elementalist",
        "Troubadour" | "Virtuoso" | "Mirage" | "Chronomancer" | "Mesmer" => "Mesmer",
        "Ritualist" | "Harbinger" | "Scourge" | "Reaper" | "Necromancer" => "Necromancer",
        "Paragon" | "Bladesworn" | "Spellbreaker" | "Berserker" | "Warrior" => "Warrior",
        "Luminary" | "Willbender" | "Firebrand" | "Dragonhunter" | "Guardian" => "Guardian",
        "Conduit" | "Vindicator" | "Renegade" | "Herald" | "Revenant" => "Revenant",
        _ => "",
    };
    BASE_PROFESSIONS
        .iter()
        .find(|p| **p == profession)
        .copied()
        .unwrap_or("")
}

/// Whether the rules of a finder are all in the table (see the module documentation).
fn supported(def: &InstantCastDef) -> bool {
    let (checkers, enable) = match def.kind {
        FinderKind::BuffGainCastFinder => (1, 0),
        FinderKind::DamageCastFinder => (0, 0),
        FinderKind::EffectCastFinder => (0, 1),
        _ => return false,
    };
    def.checkers == checkers
        && def.enable == enable
        && !def.minions
        && def.species_redirect == 0
        && def.swap == WeaponSwap::None
        && matches!(
            (def.kind, def.trigger),
            (FinderKind::BuffGainCastFinder, Trigger::Buff(_))
                | (FinderKind::DamageCastFinder, Trigger::Damage(_))
                | (FinderKind::EffectCastFinder, Trigger::Effect(_))
        )
}

/// The finders of the log: the generic ones, those of the base professions and of the
/// specialisations of the players, `Available` for the builds.
fn active_finders(
    players: &[Player],
    gw2_build: u64,
    evtc_build: i32,
) -> Vec<&'static InstantCastDef> {
    let specs: HashSet<&str> = players.iter().map(|p| p.profession.as_str()).collect();
    let bases: HashSet<&str> = players
        .iter()
        .map(|p| base_profession(&p.profession))
        .collect();
    INSTANT_CASTS
        .iter()
        .filter(|d| {
            gw2_build < d.max_build
                && gw2_build >= d.min_build
                && evtc_build < d.max_evtc_build
                && evtc_build >= d.min_evtc_build
        })
        .filter(|d| {
            let owner = d.list.split('.').next().unwrap_or("");
            match owner.strip_suffix("Helper") {
                Some("Prof") | None => true,
                Some(name) if BASE_PROFESSIONS.contains(&name) => bases.contains(name),
                Some(name) => specs.contains(name),
            }
        })
        .collect()
}

/// The instant casts of the ported finders for the squad players.
#[must_use]
#[allow(clippy::too_many_lines)]
pub(crate) fn compute(
    ctx: &LogContext<'_>,
    players: &[Player],
    effects: &[Effect],
) -> InstantCasts {
    let kept = ctx.kept;
    let finders = active_finders(players, ctx.gw2_build, kept.version.build);
    let has_effects = !effects.is_empty();
    let redirect = |a: u64| *kept.agent_redirection.get(&a).unwrap_or(&a);
    let player_addresses: HashSet<u64> = players.iter().map(|p| p.address).collect();
    let mut result = InstantCasts::default();
    // skills with a finder that is not ported are not known
    let mut unknown: HashSet<i64> = HashSet::new();
    let mut ported: Vec<&InstantCastDef> = Vec::new();
    // Weavers have their attunement buffs rewritten in the combat data (`TransformWeaverAttunements`)
    let weaver = players.iter().any(|p| p.profession == "Weaver");
    for def in &finders {
        let rewritten = def.list.starts_with("WeaverHelper")
            || (weaver && matches!(def.trigger, Trigger::Buff(5575 | 5580 | 5585 | 5586)));
        if supported(def) && !rewritten {
            ported.push(def);
        } else {
            unknown.insert(def.skill);
        }
    }
    result.comparable = ported
        .iter()
        .map(|d| d.skill)
        .filter(|s| !unknown.contains(s))
        .collect();
    // records by what the finders look at
    let mut buff_applies: HashMap<i64, Vec<(i64, u64)>> = HashMap::new();
    let mut damages: HashMap<i64, Vec<(i64, u64)>> = HashMap::new();
    let wanted_buffs: HashSet<i64> = ported
        .iter()
        .filter_map(|d| match d.trigger {
            Trigger::Buff(b) => Some(b),
            _ => None,
        })
        .collect();
    let wanted_damage: HashSet<i64> = ported
        .iter()
        .filter_map(|d| match d.trigger {
            Trigger::Damage(b) => Some(b),
            _ => None,
        })
        .collect();
    for e in &kept.events {
        let id = i64::from(e.skill_id);
        match e.state_change {
            sc::BUFF_APPLY if wanted_buffs.contains(&id) && e.dst_agent != 0 => {
                buff_applies
                    .entry(id)
                    .or_default()
                    .push((e.time - ctx.time_offset, redirect(e.dst_agent)));
            }
            sc::COMBAT
                if wanted_damage.contains(&id)
                    && e.src_agent != 0
                    && e.iff != 0
                    && classify(e).is_some_and(|ev| !ev.no_damage) =>
            {
                damages
                    .entry(id)
                    .or_default()
                    .push((e.time - ctx.time_offset, redirect(e.src_agent)));
            }
            _ => {}
        }
    }
    let mut emit = |def: &InstantCastDef, mut events: Vec<(i64, u64)>| {
        // the groups of the finder: one per caster, in the order of the records
        events.retain(|e| player_addresses.contains(&e.1));
        let mut last: HashMap<u64, i64> = HashMap::new();
        for (time, caster) in events {
            let previous = last.insert(caster, time).unwrap_or(i64::from(i32::MIN));
            if time - previous < def.icd {
                continue;
            }
            result.casts.push(InstantCast {
                time: time + def.time_offset,
                skill: def.skill,
                caster,
            });
        }
    };
    for def in ported {
        match def.trigger {
            Trigger::Buff(b) => {
                if let Some(list) = buff_applies.get(&b) {
                    emit(def, list.clone());
                }
            }
            Trigger::Damage(d) => {
                if let Some(list) = damages.get(&d) {
                    emit(def, list.clone());
                }
            }
            Trigger::Effect(guid) if has_effects => {
                let list: Vec<(i64, u64)> = effects
                    .iter()
                    .filter(|f| f.guid == guid && f.src != 0)
                    .map(|f| (f.time - ctx.time_offset, f.src))
                    .collect();
                emit(def, list);
            }
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specialisations_belong_to_their_base_profession() {
        assert_eq!(base_profession("Scourge"), "Necromancer");
        assert_eq!(base_profession("Firebrand"), "Guardian");
        assert_eq!(base_profession("Warrior"), "Warrior");
        assert_eq!(base_profession("unknown"), "");
    }

    #[test]
    fn only_the_ported_kinds_are_supported() {
        let ported = INSTANT_CASTS.iter().filter(|d| supported(d)).count();
        assert!(ported > 100 && ported < INSTANT_CASTS.len());
        assert!(
            INSTANT_CASTS
                .iter()
                .filter(|d| supported(d))
                .all(|d| d.checkers <= 1)
        );
    }
}
