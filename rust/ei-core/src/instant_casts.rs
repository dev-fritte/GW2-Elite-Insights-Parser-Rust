//! Instant casts the C# parser derives from other records (`InstantCastFinder`): a buff that is
//! gained, a damage skill that hits or an effect that starts is taken as a cast of a skill that has
//! no animation.
//!
//! Ported: `BuffGainCastFinder`, `DamageCastFinder`, `EffectCastFinder`, `EffectCastFinderByDst`,
//! `MinionCommandCastFinder` and `MinionSpawnCastFinder` whose checkers are all ones a helper method of C# creates and the table
//! knows (`ei_data::instant_casts::Check`: specialisation of the agents, a second effect of the
//! same caster, effect around an agent), with or without minions. Finders with a delegate written
//! inline, and the other kinds, are not ported; the result lists the skills for which every active
//! finder is ported (`comparable`).

use std::collections::{HashMap, HashSet};

use ei_data::instant_casts::{
    Check, Enable, FinderKind, INSTANT_CASTS, InstantCastDef, Trigger, WeaponSwap,
};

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
    matches!(
        (def.kind, def.trigger),
        (FinderKind::BuffGainCastFinder, Trigger::Buff(_))
            | (FinderKind::DamageCastFinder, Trigger::Damage(_))
            | (
                FinderKind::EffectCastFinder | FinderKind::EffectCastFinderByDst,
                Trigger::Effect(_)
            )
            | (
                FinderKind::MinionCommandCastFinder,
                Trigger::BuffOfSpecies(..)
            )
            | (
                FinderKind::MinionSpawnCastFinder,
                Trigger::Species(_) | Trigger::SpeciesList(_)
            )
    ) && def.species_redirect == 0
        && def.swap == WeaponSwap::None
        && !def.checks.contains(&Check::Other)
        && !def.enables.contains(&Enable::NoMissiles)
}

/// `InstantCastFinder.Available` and the enable conditions.
fn available(def: &InstantCastDef, gw2_build: u64, evtc_build: i32, has_effects: bool) -> bool {
    let effect_kind = matches!(
        def.kind,
        FinderKind::EffectCastFinder | FinderKind::EffectCastFinderByDst
    );
    gw2_build < def.max_build
        && gw2_build >= def.min_build
        && evtc_build < def.max_evtc_build
        && evtc_build >= def.min_evtc_build
        && (!effect_kind || has_effects)
        && !(def.enables.contains(&Enable::NoEffects) && has_effects)
}

/// The finders of the log: the generic ones, those of the base professions and of the
/// specialisations of the players that are `Available`.
fn active_finders(
    players: &[Player],
    gw2_build: u64,
    evtc_build: i32,
    has_effects: bool,
) -> Vec<&'static InstantCastDef> {
    let specs: HashSet<&str> = players.iter().map(|p| p.profession.as_str()).collect();
    let bases: HashSet<&str> = players
        .iter()
        .map(|p| base_profession(&p.profession))
        .collect();
    INSTANT_CASTS
        .iter()
        .filter(|d| available(d, gw2_build, evtc_build, has_effects))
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
struct Source {
    time: i64,
    /// The agent the finder groups by (`GetKeyAgent`).
    key: u64,
    /// The agent that created an effect, or the buff or damage source.
    src: u64,
    /// The agent an effect is around.
    around: Option<u64>,
    position: [f32; 3],
}

/// An effect: time, creator, agent it is around and position.
type EffectRow = (i64, u64, Option<u64>, [f32; 3]);

/// The context the checkers need.
struct Context<'a> {
    specs: HashMap<u64, &'a str>,
    masters: &'a HashMap<u64, u64>,
    /// The species of the agents.
    species: &'a HashMap<u64, u32>,
    /// The spawns of minions (agent, time), in the order of the log.
    spawns: Vec<(u64, i64)>,
    effects: HashMap<[u8; 16], Vec<EffectRow>>,
}

impl Context<'_> {
    fn spec_of(&self, agent: u64) -> &str {
        self.specs.get(&agent).copied().unwrap_or("")
    }

    fn final_master(&self, mut agent: u64) -> u64 {
        // minions of minions end at the player; the loop guards against cycles
        for _ in 0..8 {
            match self.masters.get(&agent) {
                Some(&master) if master != agent => agent = master,
                _ => break,
            }
        }
        agent
    }

    fn caster(&self, def: &InstantCastDef, key: u64) -> u64 {
        if def.minions || def.kind == FinderKind::MinionSpawnCastFinder {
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
            Check::Other => false,
        }
    }
}

/// The records of a finder, with their index in the list of their kind (for the checkers that look
/// at the other effects).
#[allow(clippy::too_many_lines)]
fn records_of(
    def: &InstantCastDef,
    context: &Context<'_>,
    buffs: &HashMap<i64, Vec<Source>>,
    damages: &HashMap<i64, Vec<Source>>,
) -> Vec<(usize, Source)> {
    let copy = |s: &Source| Source {
        time: s.time,
        key: s.key,
        src: s.src,
        around: s.around,
        position: s.position,
    };
    match def.trigger {
        Trigger::Buff(b) => buffs
            .get(&b)
            .map(|l| l.iter().enumerate().map(|(i, s)| (i, copy(s))).collect())
            .unwrap_or_default(),
        Trigger::Damage(d) => damages
            .get(&d)
            .map(|l| l.iter().enumerate().map(|(i, s)| (i, copy(s))).collect())
            .unwrap_or_default(),
        Trigger::BuffOfSpecies(b, species) => buffs
            .get(&b)
            .map(|l| {
                l.iter()
                    .enumerate()
                    .filter(|(_, s)| {
                        context.species.get(&s.key) == u32::try_from(species).ok().as_ref()
                            && context.masters.contains_key(&s.key)
                    })
                    .map(|(i, s)| (i, copy(s)))
                    .collect()
            })
            .unwrap_or_default(),
        Trigger::Species(_) | Trigger::SpeciesList(_) => {
            let wanted: Vec<u32> = match def.trigger {
                Trigger::Species(id) => u32::try_from(id).into_iter().collect(),
                Trigger::SpeciesList(ids) => {
                    ids.iter().filter_map(|&i| u32::try_from(i).ok()).collect()
                }
                _ => Vec::new(),
            };
            // the minions in the order of their first appearance, then their spawns
            let mut first: HashMap<u64, i64> = HashMap::new();
            for &(agent, time) in &context.spawns {
                if context.masters.contains_key(&agent)
                    && context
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
            let mut records: Vec<(i64, i64, i64)> = context
                .spawns
                .iter()
                .filter(|(agent, _)| first.contains_key(agent))
                .map(|&(agent, time)| (first[&agent], time, i64::try_from(agent).unwrap_or(0)))
                .collect();
            records.sort_by_key(|r| (r.0, r.2, r.1));
            records
                .into_iter()
                .enumerate()
                .map(|(i, (_, time, agent))| {
                    (
                        i,
                        Source {
                            time,
                            key: u64::try_from(agent).unwrap_or(0),
                            src: u64::try_from(agent).unwrap_or(0),
                            around: None,
                            position: [0.0; 3],
                        },
                    )
                })
                .collect()
        }
        Trigger::Effect(guid) => context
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
                        Some((
                            i,
                            Source {
                                time: o.0,
                                key,
                                src: o.1,
                                around: o.2,
                                position: o.3,
                            },
                        ))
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
    let has_effects = !effects.is_empty();
    let finders = active_finders(players, ctx.gw2_build, kept.version.build, has_effects);
    let redirect = |a: u64| *kept.agent_redirection.get(&a).unwrap_or(&a);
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
    // the finders of the extensions (healing, barrier) are switched by data this module does not
    // read: the skills they cast are not known
    for def in active_finders(players, ctx.gw2_build, kept.version.build, false) {
        if matches!(
            def.kind,
            FinderKind::EXTBarrierCastFinder | FinderKind::EXTHealingCastFinder
        ) {
            unknown.insert(def.skill);
        }
    }
    result.comparable = ported
        .iter()
        .map(|d| d.skill)
        .filter(|s| !unknown.contains(s))
        .collect();
    let mut effect_map: HashMap<[u8; 16], Vec<EffectRow>> = HashMap::new();
    for f in effects {
        effect_map.entry(f.guid).or_default().push((
            f.time - ctx.time_offset,
            f.src,
            f.dst,
            f.position.unwrap_or([0.0; 3]),
        ));
    }
    let context = Context {
        specs: players
            .iter()
            .map(|p| (p.address, p.profession.as_str()))
            .collect(),
        masters: &kept.minions,
        species,
        spawns: kept
            .events
            .iter()
            .filter(|e| e.state_change == sc::SPAWN && e.src_agent != 0)
            .map(|e| (redirect(e.src_agent), e.time - ctx.time_offset))
            .collect(),
        effects: effect_map,
    };
    // records by what the finders look at
    let wanted_buffs: HashSet<i64> = ported
        .iter()
        .filter_map(|d| match d.trigger {
            Trigger::Buff(b) | Trigger::BuffOfSpecies(b, _) => Some(b),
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
    let mut buff_applies: HashMap<i64, Vec<Source>> = HashMap::new();
    let mut damages: HashMap<i64, Vec<Source>> = HashMap::new();
    for e in &kept.events {
        let id = i64::from(e.skill_id);
        let time = e.time - ctx.time_offset;
        match e.state_change {
            sc::BUFF_APPLY if wanted_buffs.contains(&id) && e.dst_agent != 0 => {
                buff_applies.entry(id).or_default().push(Source {
                    time,
                    key: redirect(e.dst_agent),
                    src: if e.src_agent == 0 {
                        0
                    } else {
                        redirect(e.src_agent)
                    },
                    around: None,
                    position: [0.0; 3],
                });
            }
            sc::COMBAT
                if wanted_damage.contains(&id)
                    && e.src_agent != 0
                    && e.iff != 0
                    && classify(e).is_some_and(|ev| !ev.no_damage) =>
            {
                damages.entry(id).or_default().push(Source {
                    time,
                    key: redirect(e.src_agent),
                    src: redirect(e.src_agent),
                    around: None,
                    position: [0.0; 3],
                });
            }
            _ => {}
        }
    }
    for def in ported {
        // one group per caster, in the order of the records
        let mut last: HashMap<u64, i64> = HashMap::new();
        for (index, record) in records_of(def, &context, &buff_applies, &damages) {
            let caster = context.caster(def, record.key);
            if caster == 0 || !player_addresses.contains(&caster) {
                continue;
            }
            if !def
                .checks
                .iter()
                .all(|c| context.check(def, c, &record, index))
            {
                continue;
            }
            let previous = last
                .insert(caster, record.time)
                .unwrap_or(i64::from(i32::MIN));
            if record.time - previous < def.icd {
                continue;
            }
            result.casts.push(InstantCast {
                time: record.time + def.time_offset,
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
