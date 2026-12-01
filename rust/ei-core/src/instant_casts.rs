//! Instant casts the C# parser derives from other records (`InstantCastFinder`): a buff that is
//! gained, a damage skill that hits or an effect that starts is taken as a cast of a skill that has
//! no animation.
//!
//! The finders come from `ei_data::instant_casts` (the declarative part, extracted from C#); the
//! checkers a helper method of C# creates are `Check` values, the ones written inline are in
//! [`custom`]. A finder whose rules are not all known is not run, and the skill it casts is not in
//! `InstantCasts::comparable`.

mod custom;
mod facts;
mod kits;

use std::collections::{HashMap, HashSet};

use ei_data::instant_casts::{
    Check, Enable, FinderKind, INSTANT_CASTS, InstantCastDef, Trigger, WeaponSwap,
};

use crate::buff_events::LogContext;
use crate::generated::state_change as sc;
use crate::mechanics::Effect;
use crate::players::Player;
use facts::{EffectRow, Facts, SERVER_DELAY};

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

/// Whether the rules of a finder are all known (see the module documentation).
fn supported(def: &InstantCastDef) -> bool {
    let kind_known = match def.kind {
        FinderKind::BuffGainCastFinder
        | FinderKind::BuffGiveCastFinder
        | FinderKind::BuffLossCastFinder => matches!(def.trigger, Trigger::Buff(_)),
        FinderKind::DamageCastFinder
        | FinderKind::BreakbarDamageCastFinder
        | FinderKind::EXTHealingCastFinder
        | FinderKind::EXTBarrierCastFinder => {
            matches!(def.trigger, Trigger::Damage(_))
        }
        FinderKind::EffectCastFinder
        | FinderKind::EffectCastFinderByDst
        | FinderKind::BandTogetherCastFinder => matches!(def.trigger, Trigger::Effect(_)),
        FinderKind::MinionCommandCastFinder => matches!(def.trigger, Trigger::BuffOfSpecies(..)),
        FinderKind::MinionSpawnCastFinder => {
            matches!(def.trigger, Trigger::Species(_) | Trigger::SpeciesList(_))
        }
        FinderKind::MinionCastCastFinder => matches!(def.trigger, Trigger::MinionSkill(_)),
        FinderKind::MissileCastFinder => matches!(def.trigger, Trigger::Missile(_)),
        FinderKind::EngineerKitFinder => true,
    };
    kind_known
        && def.species_redirect == 0
        && (!def.checks.contains(&Check::Other) || custom::ported(def))
}

/// What kinds of data the log has (`CombatData.HasEffectData`, `HasEXTHealing`, `HasEXTBarrier`).
#[derive(Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
struct Data {
    effects: bool,
    healing: bool,
    barrier: bool,
    /// `HasMissileData`.
    missiles: bool,
}

/// `InstantCastFinder.Available` and the enable conditions.
fn available(def: &InstantCastDef, gw2_build: u64, evtc_build: i32, data: Data) -> bool {
    let effect_kind = matches!(
        def.kind,
        FinderKind::EffectCastFinder
            | FinderKind::EffectCastFinderByDst
            | FinderKind::BandTogetherCastFinder
    );
    gw2_build < def.max_build
        && gw2_build >= def.min_build
        && evtc_build < def.max_evtc_build
        && evtc_build >= def.min_evtc_build
        && (!effect_kind || data.effects)
        && (def.kind != FinderKind::EXTHealingCastFinder || data.healing)
        && (def.kind != FinderKind::EXTBarrierCastFinder || data.barrier)
        && !(def.enables.contains(&Enable::NoEffects) && data.effects)
        && !(def.enables.contains(&Enable::NoMissiles) && data.missiles)
}

/// The finders of the log: the generic ones, those of the base professions and of the
/// specialisations of the players that are `Available`.
fn active_finders(
    players: &[Player],
    gw2_build: u64,
    evtc_build: i32,
    data: Data,
) -> Vec<&'static InstantCastDef> {
    let specs: HashSet<&str> = players.iter().map(|p| p.profession.as_str()).collect();
    let bases: HashSet<&str> = players
        .iter()
        .map(|p| base_profession(&p.profession))
        .collect();
    INSTANT_CASTS
        .iter()
        .filter(|d| available(d, gw2_build, evtc_build, data))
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

/// A record a finder looks at.
#[derive(Clone)]
pub(super) struct Source {
    time: i64,
    /// The agent the finder groups by (`GetKeyAgent`).
    key: u64,
    /// The agent that created an effect, or the buff or damage source.
    src: u64,
    /// The agent an effect is around.
    around: Option<u64>,
    position: [f32; 3],
    /// The other agent of a buff record (`GetOtherKeyAgent`).
    other: u64,
    /// `AppliedDuration` or `RemovedDuration`.
    duration: i64,
    /// `RemovedStacks`.
    stacks: i32,
    /// `BuffInstance`.
    instance: u32,
}

impl Source {
    fn new(time: i64, key: u64, src: u64) -> Self {
        Self {
            time,
            key,
            src,
            around: None,
            position: [0.0; 3],
            other: 0,
            duration: 0,
            stacks: 0,
            instance: 0,
        }
    }
}

impl Facts<'_> {
    fn caster(&self, def: &InstantCastDef, key: u64) -> u64 {
        if def.minions
            || matches!(
                def.kind,
                FinderKind::MinionSpawnCastFinder | FinderKind::MinionCastCastFinder
            )
        {
            self.final_master(key)
        } else {
            key
        }
    }

    /// The agent `GetAgent` of the finder gives for another effect.
    fn other_key(&self, def: &InstantCastDef, other: &EffectRow) -> Option<u64> {
        let key = if def.kind == FinderKind::EffectCastFinderByDst {
            other.2?
        } else {
            other.1
        };
        Some(self.caster(def, key))
    }

    /// The agent `GetOtherAgent` of the finder gives for another effect.
    fn other_agent(&self, def: &InstantCastDef, other: &EffectRow) -> Option<u64> {
        let key = if def.kind == FinderKind::EffectCastFinderByDst {
            other.1
        } else {
            other.2?
        };
        Some(self.caster(def, key))
    }

    fn check(&self, def: &InstantCastDef, check: &Check, record: &Source, index: usize) -> bool {
        let spec_is = |agent: u64, spec: &str| self.spec_of(agent) == spec;
        let base_is = |agent: u64, spec: &str| base_profession(self.spec_of(agent)) == spec;
        // the record itself is not another record (the same effect list, the same position)
        let is_self = |effect: [u8; 16], i: usize| {
            matches!(def.trigger, Trigger::Effect(own) if own == effect) && i == index
        };
        match *check {
            Check::SrcSpec(s) => spec_is(record.src, s),
            Check::SrcBaseSpec(s) => base_is(record.src, s),
            Check::SrcNotBaseSpec(s) => !base_is(record.src, s),
            Check::SrcSpecs(list) => list.contains(&self.spec_of(record.src)),
            Check::DstSpec(s) => record.around.is_some_and(|a| spec_is(a, s)),
            Check::DstBaseSpec(s) => record.around.is_some_and(|a| base_is(a, s)),
            Check::ToSpec(s) => spec_is(record.key, s),
            Check::ToNotSpec(s) => !spec_is(record.key, s),
            Check::IsAroundDst => record.around.is_some(),
            Check::NotIsAroundDst => record.around.is_none(),
            Check::SecondarySameSrc {
                effect,
                offset,
                epsilon,
            } => self.effects.get(&effect).is_some_and(|list| {
                let me = self.caster(def, record.key);
                list.iter().enumerate().any(|(i, other)| {
                    !is_self(effect, i)
                        && self.other_key(def, other) == Some(me)
                        && (record.time + offset - other.0).abs() < epsilon
                })
            }),
            Check::NoSecondarySameSrcSamePosition {
                effect,
                offset,
                epsilon,
            } => self.effects.get(&effect).is_none_or(|list| {
                let me = self.caster(def, record.key);
                !list.iter().enumerate().any(|(i, other)| {
                    !is_self(effect, i)
                        && self.other_key(def, other) == Some(me)
                        && (record.time + offset - other.0).abs() < epsilon
                        && other
                            .3
                            .iter()
                            .zip(&record.position)
                            .map(|(a, b)| (a - b) * (a - b))
                            .sum::<f32>()
                            < 1e-6
                })
            }),
            Check::SecondaryInvertedSrc {
                effect,
                offset,
                epsilon,
            } => self.effects.get(&effect).is_some_and(|list| {
                let me = self.caster(def, record.key);
                list.iter().enumerate().any(|(i, other)| {
                    !is_self(effect, i)
                        && self.other_agent(def, other) == Some(me)
                        && (record.time + offset - other.0).abs() < epsilon
                })
            }),
            Check::NoSecondarySameSrcInvertedType {
                effect,
                offset,
                epsilon,
            } => self.effects.get(&effect).is_none_or(|list| {
                let me = self.caster(def, record.key);
                !list.iter().enumerate().any(|(i, other)| {
                    !is_self(effect, i)
                        && record.around.is_some() != other.2.is_some()
                        && self.other_key(def, other) == Some(me)
                        && (record.time + offset - other.0).abs() < epsilon
                })
            }),
            Check::BuffDuration { duration, epsilon } => {
                (record.duration - duration).abs() < epsilon
            }
            Check::NoAnimatedCast {
                skill,
                offset,
                epsilon,
            } => !self.is_casting(skill, record.src, record.time + offset, epsilon),
            Check::Other => custom::check(def, record, self),
        }
    }

    /// `InstantCastFinder.GetTime`: the time of the cast, moved around a weapon swap of the agent.
    fn cast_time(&self, def: &InstantCastDef, agent: u64, time: i64) -> i64 {
        let time = time + def.time_offset;
        if def.swap == WeaponSwap::None {
            return time;
        }
        let swap = self
            .swaps
            .get(&agent)
            .and_then(|l| l.iter().find(|s| (time - s.0).abs() < SERVER_DELAY / 2));
        match (def.swap, swap) {
            (WeaponSwap::Before, Some(s)) => (s.0 - 1).min(time),
            (WeaponSwap::After, Some(s)) => (s.0 + 1).max(time),
            _ => time,
        }
    }
}

/// The records of a finder, with their index in the list of their kind (for the checkers that look
/// at the other effects).
#[allow(clippy::too_many_lines)]
fn records_of(def: &InstantCastDef, facts: &Facts<'_>) -> Vec<(usize, Source)> {
    match (def.kind, def.trigger) {
        (FinderKind::BuffGainCastFinder, Trigger::Buff(b)) => facts
            .gains
            .get(&b)
            .map(|l| {
                l.iter()
                    .enumerate()
                    .filter(|(_, g)| !g.initial)
                    .map(|(i, g)| {
                        let mut s = Source::new(g.time, g.to, g.by);
                        s.other = g.by;
                        s.duration = g.duration;
                        s.instance = g.instance;
                        (i, s)
                    })
                    .collect()
            })
            .unwrap_or_default(),
        (FinderKind::BuffGiveCastFinder, Trigger::Buff(b)) => facts
            .gains
            .get(&b)
            .map(|l| {
                l.iter()
                    .enumerate()
                    .filter(|(_, g)| !g.initial)
                    .map(|(i, g)| {
                        let mut s = Source::new(g.time, g.by, g.by);
                        s.other = g.to;
                        s.duration = g.duration;
                        s.instance = g.instance;
                        (i, s)
                    })
                    .collect()
            })
            .unwrap_or_default(),
        (FinderKind::BuffLossCastFinder, Trigger::Buff(b)) => facts
            .losses
            .get(&b)
            .map(|l| {
                l.iter()
                    .enumerate()
                    .map(|(i, g)| {
                        let mut s = Source::new(g.time, g.to, g.by);
                        s.other = g.by;
                        s.duration = g.duration;
                        s.instance = g.instance;
                        s.stacks = g.stacks;
                        (i, s)
                    })
                    .collect()
            })
            .unwrap_or_default(),
        (FinderKind::MinionCommandCastFinder, Trigger::BuffOfSpecies(b, species)) => facts
            .gains
            .get(&b)
            .map(|l| {
                l.iter()
                    .enumerate()
                    .filter(|(_, g)| {
                        !g.initial
                            && u32::try_from(species).is_ok_and(|s| facts.is_species(g.to, s))
                            && facts.masters.contains_key(&g.to)
                    })
                    .map(|(i, g)| {
                        let mut s = Source::new(g.time, g.to, g.by);
                        s.other = g.by;
                        s.duration = g.duration;
                        s.instance = g.instance;
                        (i, s)
                    })
                    .collect()
            })
            .unwrap_or_default(),
        (FinderKind::MissileCastFinder, Trigger::Missile(m)) => facts
            .missiles
            .get(&m)
            .map(|l| {
                l.iter()
                    .enumerate()
                    .map(|(i, r)| (i, Source::new(r.time, r.src, r.src)))
                    .collect()
            })
            .unwrap_or_default(),
        (
            FinderKind::EXTHealingCastFinder | FinderKind::EXTBarrierCastFinder,
            Trigger::Damage(d),
        ) => {
            // `HealingStatsExtensionHandler.SanitizeForSrc`: the casters that run the addon
            let source = if def.kind == FinderKind::EXTHealingCastFinder {
                &facts.heals
            } else {
                &facts.barriers
            };
            let list = source.get(&d).cloned().unwrap_or_default();
            let peers: HashSet<u64> = list
                .iter()
                .filter(|r| r.src_is_peer)
                .map(|r| r.from)
                .collect();
            list.iter()
                .enumerate()
                .filter(|(_, r)| r.src_is_peer && peers.contains(&r.from))
                .map(|(i, r)| (i, Source::new(r.time, r.from, r.from)))
                .collect()
        }
        (FinderKind::BreakbarDamageCastFinder, Trigger::Damage(d)) => facts
            .breakbar_hits
            .get(&d)
            .map(|l| {
                l.iter()
                    .enumerate()
                    .map(|(i, h)| (i, Source::new(h.time, h.from, h.from)))
                    .collect()
            })
            .unwrap_or_default(),
        (FinderKind::DamageCastFinder, Trigger::Damage(d)) => facts
            .hits
            .get(&d)
            .map(|l| {
                l.iter()
                    .enumerate()
                    .map(|(i, h)| (i, Source::new(h.time, h.from, h.from)))
                    .collect()
            })
            .unwrap_or_default(),
        (FinderKind::MinionSpawnCastFinder, Trigger::Species(_) | Trigger::SpeciesList(_)) => {
            let wanted: Vec<u32> = match def.trigger {
                Trigger::Species(id) => u32::try_from(id).into_iter().collect(),
                Trigger::SpeciesList(ids) => {
                    ids.iter().filter_map(|&i| u32::try_from(i).ok()).collect()
                }
                _ => Vec::new(),
            };
            // the minions in the order of their first appearance, then their spawns
            let mut first: HashMap<u64, i64> = HashMap::new();
            for &(agent, time) in &facts.spawns {
                if facts.masters.contains_key(&agent)
                    && facts
                        .species
                        .get(&agent)
                        .is_some_and(|s| wanted.contains(s))
                {
                    first
                        .entry(agent)
                        .and_modify(|t| *t = (*t).min(time))
                        .or_insert(time);
                }
            }
            let mut records: Vec<(i64, i64, u64)> = facts
                .spawns
                .iter()
                .filter(|(agent, _)| first.contains_key(agent))
                .map(|&(agent, time)| (first[&agent], time, agent))
                .collect();
            records.sort_by_key(|r| (r.0, r.2, r.1));
            records
                .into_iter()
                .enumerate()
                .map(|(i, (_, time, agent))| (i, Source::new(time, agent, agent)))
                .collect()
        }
        (FinderKind::MinionCastCastFinder, Trigger::MinionSkill(skill)) => facts
            .casts
            .get(&skill)
            .map(|l| {
                l.iter()
                    .enumerate()
                    .filter(|(_, c)| facts.masters.contains_key(&c.caster))
                    .map(|(i, c)| (i, Source::new(c.time, c.caster, c.caster)))
                    .collect()
            })
            .unwrap_or_default(),
        (
            FinderKind::EffectCastFinder
            | FinderKind::EffectCastFinderByDst
            | FinderKind::BandTogetherCastFinder,
            Trigger::Effect(guid),
        ) => facts
            .effects
            .get(&guid)
            .map(|list| {
                list.iter()
                    .enumerate()
                    .filter_map(|(i, o)| {
                        let key = if def.kind == FinderKind::EffectCastFinderByDst {
                            o.2?
                        } else {
                            o.1
                        };
                        let mut s = Source::new(o.0, key, o.1);
                        s.around = o.2;
                        s.position = o.3;
                        Some((i, s))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// The instant casts of the ported finders for the squad players.
#[must_use]
#[allow(clippy::too_many_lines)]
pub(crate) fn compute(
    ctx: &LogContext<'_>,
    players: &[Player],
    effects: &[Effect],
    species: &HashMap<u64, u32>,
) -> InstantCasts {
    let kept = ctx.kept;
    let has_ext = |barrier: bool| {
        kept.events.iter().any(|e| {
            matches!(e.state_change, sc::EXTENSION | sc::EXTENSION_COMBAT)
                && e.pad == 0x9c9b_3c99
                && e.src_agent != 0
                && (e.is_shields > 0) == barrier
                && ((e.is_buff == 0 && e.value < 0)
                    || (e.is_buff != 0 && e.value == 0 && e.buff_dmg < 0))
        })
    };
    let data = Data {
        effects: !effects.is_empty(),
        healing: has_ext(false),
        barrier: has_ext(true),
        missiles: kept
            .events
            .iter()
            .any(|e| e.state_change == sc::MISSILE_CREATE),
    };
    let finders = active_finders(players, ctx.gw2_build, kept.version.build, data);
    let player_addresses: HashSet<u64> = players.iter().map(|p| p.address).collect();
    let mut result = InstantCasts::default();
    // Weavers have their attunement buffs rewritten in the combat data
    // (`TransformWeaverAttunements`): their finders and those of the attunement buffs are not known
    let weaver = players.iter().any(|p| p.profession == "Weaver");
    let mut unknown: HashSet<i64> = HashSet::new();
    let mut ported: Vec<&InstantCastDef> = Vec::new();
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
    let facts = Facts::new(ctx, players, effects, species);
    let api = ei_api::Api::open().ok();
    let player_list: Vec<u64> = players.iter().map(|p| p.address).collect();
    for def in ported {
        if def.kind == FinderKind::EngineerKitFinder {
            let bundle: Vec<i64> = api
                .as_ref()
                .and_then(|a| a.skill(def.skill))
                .map(|s| s.bundle_skills.iter().map(|b| i64::from(*b)).collect())
                .unwrap_or_default();
            result
                .casts
                .extend(kits::kit_casts(def, &facts, &player_list, &bundle));
            continue;
        }
        // one group per caster, in the order of the records
        let mut last: HashMap<u64, i64> = HashMap::new();
        for (index, record) in records_of(def, &facts) {
            let caster = facts.caster(def, record.key);
            if caster == 0 || !player_addresses.contains(&caster) {
                continue;
            }
            if !def
                .checks
                .iter()
                .all(|c| facts.check(def, c, &record, index))
            {
                continue;
            }
            let previous = last.get(&caster).copied().unwrap_or(i64::from(i32::MIN));
            if record.time - previous < def.icd {
                last.insert(caster, record.time);
                continue;
            }
            // MinionCastCastFinder only remembers the time of the casts it skips
            if def.kind != FinderKind::MinionCastCastFinder {
                last.insert(caster, record.time);
            }
            result.casts.push(InstantCast {
                time: facts.cast_time(def, record.key, record.time),
                skill: def.skill,
                caster,
            });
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
    fn more_finders_are_ported_than_before() {
        let ported = INSTANT_CASTS.iter().filter(|d| supported(d)).count();
        assert!(ported > 300 && ported < INSTANT_CASTS.len());
    }
}
