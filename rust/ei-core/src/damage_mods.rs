//! Outgoing damage modifiers (`DamageModifierDescriptor` of the C# parser): how much more damage a
//! buff on the actor or on the foe made each hit.
//!
//! Ported: `BuffOnActorDamageModifier` and `BuffOnFoeDamageModifier` of the actor itself (no
//! minions) whose rules are all in the data table of `ei_data::damage_modifiers`: no damage
//! checker, no early exit, no gain adjuster. The rest of the table needs its delegates ported and
//! is reported as unsupported, not computed.
//!
//! Assumptions: the log is an instanced `PvE` log of a known encounter (`Keep` with a parse mode
//! other than open world or unknown); the buff graph is read like `BuffGraph.GetBuffStatus` (the
//! binary search of `Segment.BinarySearchSegments`, closed segments).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ei_data::damage_modifiers::{
    DAMAGE_MODIFIERS, DamageModifierDef, DamageSource, DamageType, Gain, ModKind, ModSource, Mode,
};

use crate::buff_events::LogContext;
use crate::offense::classify;
use crate::players::Player;

/// The stack count graphs of one agent: buff id to the value changes `(time, stacks)` over the log.
pub type BuffStates = HashMap<i64, Vec<(i64, u32)>>;

/// `BuffGraph.MergePresenceInto`: the number of the graphs that are above zero, as value changes.
/// No graph gives an empty graph (the `NumberOfBoons` graph of an agent without boons).
#[must_use]
pub fn presence_graph(graphs: &[&[(i64, u32)]]) -> Vec<(i64, u32)> {
    let mut times: Vec<i64> = graphs.iter().flat_map(|g| g.iter().map(|s| s.0)).collect();
    times.sort_unstable();
    times.dedup();
    let mut out: Vec<(i64, u32)> = Vec::new();
    for t in times {
        let count = graphs
            .iter()
            .filter(|g| {
                g.iter()
                    .take_while(|s| s.0 <= t)
                    .last()
                    .is_some_and(|s| s.1 > 0)
            })
            .count();
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        if out.last().is_none_or(|l| l.1 != count) {
            out.push((t, count));
        }
    }
    out
}

/// The statistics of one modifier (`DamageModifierStat`).
#[derive(Debug, Clone, PartialEq)]
pub struct ModStat {
    /// Id of the modifier in the table (`DamageModifierDescriptor.ID`).
    pub id: i32,
    /// Index of the descriptor in `DAMAGE_MODIFIERS`.
    pub index: usize,
    /// Hits the modifier made a difference to.
    pub hits: i64,
    /// Hits of the type the modifier applies to.
    pub total_hits: i64,
    /// Damage gained, rounded to three digits.
    pub gain: f64,
    /// Damage of the type the gain is compared against.
    pub total_damage: i64,
}

/// The modifiers of one player: over all foes and for each target.
#[derive(Debug, Clone, Default)]
pub struct PlayerMods {
    /// The whole fight, all foes.
    pub all: Vec<ModStat>,
    /// The whole fight against each target, in the order of the targets given.
    pub per_target: Vec<Vec<ModStat>>,
    /// Indices of the modifiers of the player that are not computed (they need delegates).
    pub unsupported: HashSet<usize>,
    /// Ids of the modifiers that were computed, also those without any effect on a hit.
    pub computed: HashSet<i32>,
}

/// The sources whose modifiers a player of the specialisation gets (`SpecToSources`).
fn spec_sources(spec: &str) -> Vec<ModSource> {
    use ModSource as S;
    let (profession, elite): (S, Option<S>) = match spec {
        "Galeshot" => (S::Ranger, Some(S::Galeshot)),
        "Untamed" => (S::Ranger, Some(S::Untamed)),
        "Soulbeast" => (S::Ranger, Some(S::Soulbeast)),
        "Druid" => (S::Ranger, Some(S::Druid)),
        "Ranger" => (S::Ranger, None),
        "Amalgam" => (S::Engineer, Some(S::Amalgam)),
        "Mechanist" => (S::Engineer, Some(S::Mechanist)),
        "Holosmith" => (S::Engineer, Some(S::Holosmith)),
        "Scrapper" => (S::Engineer, Some(S::Scrapper)),
        "Engineer" => (S::Engineer, None),
        "Antiquary" => (S::Thief, Some(S::Antiquary)),
        "Specter" => (S::Thief, Some(S::Specter)),
        "Deadeye" => (S::Thief, Some(S::Deadeye)),
        "Daredevil" => (S::Thief, Some(S::Daredevil)),
        "Thief" => (S::Thief, None),
        "Evoker" => (S::Elementalist, Some(S::Evoker)),
        "Catalyst" => (S::Elementalist, Some(S::Catalyst)),
        "Weaver" => (S::Elementalist, Some(S::Weaver)),
        "Tempest" => (S::Elementalist, Some(S::Tempest)),
        "Elementalist" => (S::Elementalist, Some(S::BaseElementalistOnly)),
        "Troubadour" => (S::Mesmer, Some(S::Troubadour)),
        "Virtuoso" => (S::Mesmer, Some(S::Virtuoso)),
        "Mirage" => (S::Mesmer, Some(S::Mirage)),
        "Chronomancer" => (S::Mesmer, Some(S::Chronomancer)),
        "Mesmer" => (S::Mesmer, None),
        "Ritualist" => (S::Necromancer, Some(S::Ritualist)),
        "Harbinger" => (S::Necromancer, Some(S::Harbinger)),
        "Reaper" => (S::Necromancer, Some(S::Reaper)),
        // there are no modifiers of its own for the Scourge
        "Scourge" | "Necromancer" => (S::Necromancer, None),
        "Paragon" => (S::Warrior, Some(S::Paragon)),
        "Bladesworn" => (S::Warrior, Some(S::Bladesworn)),
        "Spellbreaker" => (S::Warrior, Some(S::Spellbreaker)),
        "Berserker" => (S::Warrior, Some(S::Berserker)),
        "Warrior" => (S::Warrior, None),
        "Luminary" => (S::Guardian, Some(S::Luminary)),
        "Willbender" => (S::Guardian, Some(S::Willbender)),
        "Dragonhunter" => (S::Guardian, Some(S::Dragonhunter)),
        "Firebrand" | "Guardian" => (S::Guardian, None),
        "Conduit" => (S::Revenant, Some(S::Conduit)),
        "Vindicator" => (S::Revenant, Some(S::Vindicator)),
        "Renegade" => (S::Revenant, Some(S::Renegade)),
        "Herald" => (S::Revenant, Some(S::Herald)),
        "Revenant" => (S::Revenant, Some(S::BaseRevenantOnly)),
        _ => return Vec::new(),
    };
    let mut out = vec![profession];
    out.extend(elite);
    out
}

/// `DamageModifierDescriptor.Available` and `Keep` for an instanced `PvE` log.
fn kept(def: &DamageModifierDef, gw2_build: u64, evtc_build: i32) -> bool {
    let available = gw2_build < def.max_build
        && gw2_build >= def.min_build
        && evtc_build < def.max_evtc_build
        && evtc_build >= def.min_evtc_build;
    available
        && matches!(
            def.mode,
            Mode::All | Mode::PvE | Mode::PvEInstanceOnly | Mode::PvEWvW | Mode::PvESPvp
        )
}

/// Whether the rules of the modifier are all in the table, see the module documentation.
fn supported(def: &DamageModifierDef) -> bool {
    matches!(
        def.kind,
        ModKind::BuffOnActorDamageModifier | ModKind::BuffOnFoeDamageModifier
    ) && def.damage_source == DamageSource::NoPets
        && def.checkers == 0
        && def.early_exit == 0
        && !def.adjuster
        && !def.absorbed
        && !def.from_dst
        && !def.from_src
        && !def.counter
        && !def.actor_always_master
        && !def.foe_always_master
        && !matches!(def.gain, Gain::GainComputerByMultiplyingStack)
        && !def.buffs.is_empty()
}

/// The modifiers of the actor: the shared lists and those of the specialisation.
fn modifier_indices(spec: &str, gw2_build: u64, evtc_build: i32) -> Vec<usize> {
    let mut sources = vec![
        ModSource::Item,
        ModSource::Gear,
        ModSource::Common,
        ModSource::EncounterSpecific,
    ];
    sources.extend(spec_sources(spec));
    let mut out = Vec::new();
    for source in sources {
        for (index, def) in DAMAGE_MODIFIERS.iter().enumerate() {
            if def.damage_source == DamageSource::Incoming || !kept(def, gw2_build, evtc_build) {
                continue;
            }
            let listed = if def.spec_specific_shared {
                source == ModSource::Common
            } else {
                def.sources.contains(&source)
            };
            if listed {
                out.push(index);
            }
        }
    }
    out
}

/// A hit of the actor.
#[allow(clippy::struct_excessive_bools, clippy::struct_field_names)]
struct Hit {
    time: i64,
    dst: u64,
    health: i64,
    direct: bool,
    condition: bool,
    leech: bool,
    has_hit: bool,
}

/// `Segment.BinarySearchSegments` plus `ContainsPoint` over the graph `(start, value)` segments
/// that end where the next one starts (the last one at `end`).
fn status_value(states: &[(i64, u32)], end: i64, time: i64) -> u32 {
    fn segment(states: &[(i64, u32)], end: i64, i: usize) -> (i64, i64) {
        (states[i].0, states.get(i + 1).map_or(end, |n| n.0))
    }
    // `(min + max) / 2` as in C#, which truncates towards zero
    #[allow(clippy::manual_midpoint)]
    fn search(states: &[(i64, u32)], end: i64, time: i64, min: i64, max: i64) -> i64 {
        // indices are signed because the C# search recurses to `mid - 1`
        let (lo, hi) = (min.max(0), max);
        if states.is_empty() {
            return -1;
        }
        let min_start = segment(states, end, usize::try_from(lo).unwrap_or(0)).0;
        if min_start > time {
            return min;
        }
        let max_index = usize::try_from(hi.max(0))
            .unwrap_or(0)
            .min(states.len() - 1);
        if segment(states, end, max_index).0 < time {
            return hi;
        }
        if min > max {
            return min;
        }
        let mid = (min + max) / 2;
        let (s, e) = segment(states, end, usize::try_from(mid).unwrap_or(0));
        if s <= time && time <= e {
            mid
        } else if time < s {
            search(states, end, time, min, mid - 1)
        } else {
            search(states, end, time, mid + 1, max)
        }
    }
    if states.is_empty() {
        return 0;
    }
    let found = search(
        states,
        end,
        time,
        0,
        i64::try_from(states.len() - 1).unwrap_or(0),
    );
    let Ok(i) = usize::try_from(found) else {
        return 0;
    };
    if i < states.len() {
        let (s, e) = segment(states, end, i);
        if s <= time && time <= e {
            return states[i].1;
        }
    }
    0
}

/// The stack count the tracker of the modifier sees (`BuffsTrackerSingle` / `BuffsTrackerMulti`).
fn tracker_stack(buffs: &[i64], multi: bool, graphs: &BuffStates, end: i64, time: i64) -> i32 {
    let value = |id: &i64| graphs.get(id).map_or(0, |g| status_value(g, end, time));
    if multi {
        i32::try_from(buffs.iter().filter(|b| value(b) > 0).count()).unwrap_or(i32::MAX)
    } else {
        i32::try_from(buffs.first().map_or(0, value)).unwrap_or(i32::MAX)
    }
}

/// `BuffGraph.IsEmpty` for all buffs: no value above zero ever.
fn tracker_empty(buffs: &[i64], graphs: &BuffStates) -> bool {
    buffs
        .iter()
        .all(|b| graphs.get(b).is_none_or(|g| g.iter().all(|s| s.1 == 0)))
}

/// `BuffGraph.IsFull` for all buffs: a value above zero at all times.
fn tracker_full(buffs: &[i64], graphs: &BuffStates) -> bool {
    buffs.iter().all(|b| {
        graphs
            .get(b)
            .is_some_and(|g| !g.is_empty() && g.iter().all(|s| s.1 > 0))
    })
}

/// `GainComputer.ComputeGain`.
fn compute_gain(def: &DamageModifierDef, stack: i32) -> f64 {
    let per = def.gain_per_stack;
    let param = def.gain_param;
    let binary = |valid: bool| if valid { per / (100.0 + per) } else { 0.0 };
    let linear = |gain: f64| gain / (100.0 + gain);
    let stacks = f64::from(stack);
    match def.gain {
        Gain::GainComputerByPresence | Gain::GainComputerByAtLeastNStacksPresent => {
            binary(i64::from(stack) >= param)
        }
        Gain::GainComputerByAbsence | Gain::GainComputerByExactlyNStacksPresent => {
            binary(i64::from(stack) == param)
        }
        Gain::GainComputerByAtMostNStacksPresent => binary(i64::from(stack) <= param),
        Gain::GainComputerByStack | Gain::GainComputerByMultiPresence => linear(per * stacks),
        #[allow(clippy::cast_precision_loss)]
        Gain::GainComputerByStackCapped => linear(per * stacks.min(param as f64)),
        #[allow(clippy::cast_precision_loss)]
        Gain::GainComputerByStackPlusConstant => linear(per * stacks + param as f64),
        Gain::GainComputerBySkill | Gain::GainComputerByMultiplyingStack => 0.0,
    }
}

/// `FilterDamageEvents`: whether a hit has the damage type.
fn has_type(hit: &Hit, kind: DamageType) -> bool {
    match kind {
        DamageType::All => true,
        DamageType::Power => !hit.condition,
        DamageType::Strike => hit.direct,
        DamageType::Condition => hit.condition,
        DamageType::StrikeAndCondition => hit.direct || hit.condition,
        DamageType::ConditionAndLifeLeech => hit.condition || hit.leech,
        DamageType::StrikeAndConditionAndLifeLeech => hit.direct || hit.condition || hit.leech,
    }
}

/// `OutgoingDamageModifier.GetTotalDamage` without minions, from the damage of the events.
fn total_damage(hits: &[&Hit], kind: DamageType) -> i64 {
    let sum =
        |f: &dyn Fn(&Hit) -> bool| hits.iter().filter(|h| f(h)).map(|h| h.health).sum::<i64>();
    let strike = sum(&|h| h.direct);
    let condition = sum(&|h| h.condition);
    let leech = sum(&|h| h.leech);
    match kind {
        DamageType::All => sum(&|_| true),
        DamageType::Power => sum(&|h| !h.condition),
        DamageType::Condition => condition,
        DamageType::Strike => strike,
        DamageType::StrikeAndCondition => strike + condition,
        DamageType::ConditionAndLifeLeech => condition + leech,
        DamageType::StrikeAndConditionAndLifeLeech => strike + condition + leech,
    }
}

#[allow(clippy::cast_precision_loss)]
fn round3(x: f64) -> f64 {
    (x * 1000.0).round_ties_even() / 1000.0
}

/// The outgoing damage modifiers of a player over the whole fight.
///
/// `graphs` returns the stack counts of an agent (the player or a foe); `targets` are the address
/// sets of the encounter targets.
///
/// # Errors
/// [`crate::damage::UnsupportedBuild`] for logs older than the result enum rework.
#[allow(clippy::too_many_lines, clippy::implicit_hasher)]
pub fn outgoing(
    ctx: &LogContext<'_>,
    player: &Player,
    dealt: &[&evtc_ingest::CombatRecord],
    barrier_negated: &HashSet<u64>,
    targets: &[HashSet<u64>],
    graphs: &dyn Fn(u64) -> Rc<BuffStates>,
) -> Result<PlayerMods, crate::damage::UnsupportedBuild> {
    let kept_records = ctx.kept;
    if kept_records.version.build < 20_260_501 {
        return Err(crate::damage::UnsupportedBuild(kept_records.version.build));
    }
    let conditions = crate::damage::condition_ids(ctx);
    let redirect = |a: u64| *kept_records.agent_redirection.get(&a).unwrap_or(&a);
    let mut hits: Vec<Hit> = Vec::new();
    for e in dealt {
        if e.state_change != crate::generated::state_change::COMBAT {
            continue;
        }
        let time = e.time - ctx.time_offset;
        if time < ctx.log_start || time > ctx.log_end || e.iff == 0 || e.src_agent == 0 {
            continue;
        }
        if redirect(e.src_agent) != player.address {
            continue;
        }
        let Some(mut ev) = classify(e) else {
            continue;
        };
        if ev.no_damage {
            continue;
        }
        let dst = redirect(e.dst_agent);
        if barrier_negated.contains(&dst) && ev.shield > 0 {
            ev.health = (ev.health - ev.shield).max(0);
        }
        hits.push(Hit {
            time,
            dst,
            health: ev.health,
            direct: ev.direct,
            condition: !ev.direct && conditions.contains(&i64::from(e.skill_id)),
            leech: ev.leech,
            has_hit: ev.has_hit,
        });
    }
    let indices = modifier_indices(
        &player.profession,
        ctx.gw2_build,
        kept_records.version.build,
    );
    let own = graphs(player.address);
    let end = ctx.log_end;
    let mut result = PlayerMods {
        per_target: vec![Vec::new(); targets.len()],
        ..PlayerMods::default()
    };
    let all_hits: Vec<&Hit> = hits.iter().collect();
    let per_target_hits: Vec<Vec<&Hit>> = targets
        .iter()
        .map(|t| hits.iter().filter(|h| t.contains(&h.dst)).collect())
        .collect();
    for index in indices {
        let def = &DAMAGE_MODIFIERS[index];
        if !supported(def) {
            result.unsupported.insert(index);
            continue;
        }
        result.computed.insert(def.id);
        let is_foe = def.kind == ModKind::BuffOnFoeDamageModifier;
        let absence = def.gain == Gain::GainComputerByAbsence;
        let skip = |graph: &BuffStates| {
            if absence {
                tracker_full(def.buffs, graph)
            } else {
                tracker_empty(def.buffs, graph)
            }
        };
        // `Skip` of the source tracker and the early return when the actor never has the buff
        if !def.source_buffs.is_empty() {
            let skip_source = if def.source_absence {
                tracker_full(def.source_buffs, &own)
            } else {
                tracker_empty(def.source_buffs, &own)
            };
            if skip_source {
                continue;
            }
        }
        if !is_foe && skip(&own) {
            continue;
        }
        // (index into hits, gain of the event)
        let mut events: Vec<(usize, f64)> = Vec::new();
        for (i, hit) in hits.iter().enumerate() {
            if !hit.has_hit || !has_type(hit, def.src_type) {
                continue;
            }
            let stack = if is_foe {
                let foe = graphs(hit.dst);
                if skip(&foe) {
                    continue;
                }
                if !def.source_buffs.is_empty() {
                    let present = tracker_stack(def.source_buffs, true, &own, end, hit.time) > 0;
                    if present == def.source_absence {
                        continue;
                    }
                }
                tracker_stack(def.buffs, def.multi, &foe, end, hit.time)
            } else {
                tracker_stack(def.buffs, def.multi, &own, end, hit.time)
            };
            let gain = compute_gain(def, stack);
            if gain != 0.0 {
                #[allow(clippy::cast_precision_loss)]
                events.push((i, gain * hits[i].health as f64));
            }
        }
        let stat = |selected: &[&Hit], events: &[(usize, f64)]| -> Option<ModStat> {
            let _ = selected;
            if events.is_empty() {
                return None;
            }
            Some(ModStat {
                id: def.id,
                index,
                hits: i64::try_from(events.len()).unwrap_or(i64::MAX),
                total_hits: 0,
                gain: 0.0,
                total_damage: 0,
            })
        };
        let finish = |scope: &[&Hit], in_scope: &dyn Fn(usize) -> bool| -> Option<ModStat> {
            let scoped: Vec<(usize, f64)> =
                events.iter().copied().filter(|e| in_scope(e.0)).collect();
            let mut s = stat(scope, &scoped)?;
            s.total_hits = i64::try_from(
                scope
                    .iter()
                    .filter(|h| h.has_hit && has_type(h, def.src_type))
                    .count(),
            )
            .unwrap_or(i64::MAX);
            s.gain = round3(scoped.iter().map(|e| e.1).sum());
            s.total_damage = total_damage(scope, def.compare_type);
            Some(s)
        };
        if let Some(s) = finish(&all_hits, &|_| true) {
            result.all.push(s);
        }
        for (t, scope) in per_target_hits.iter().enumerate() {
            let addresses = &targets[t];
            if let Some(s) = finish(scope, &|i| addresses.contains(&hits[i].dst)) {
                result.per_target[t].push(s);
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buff_graph_is_read_like_the_segment_search() {
        // 0..100: 0 stacks, 100..200: 3 stacks, 200..300: 0
        let states = [(0, 0), (100, 3), (200, 0)];
        assert_eq!(status_value(&states, 300, 50), 0);
        assert_eq!(status_value(&states, 300, 150), 3);
        assert_eq!(status_value(&states, 300, 250), 0);
        assert_eq!(status_value(&states, 300, -5), 0);
        assert_eq!(status_value(&[], 300, 5), 0);
    }

    #[test]
    fn presence_counts_the_graphs_above_zero() {
        let a = [(0, 0), (10, 2), (20, 0)];
        let b = [(0, 1), (15, 0)];
        assert_eq!(
            presence_graph(&[&a, &b]),
            vec![(0, 1), (10, 2), (15, 1), (20, 0)]
        );
        assert!(presence_graph(&[]).is_empty());
    }

    #[test]
    fn gains_are_percent_of_the_boosted_damage() {
        let def = DAMAGE_MODIFIERS
            .iter()
            .find(|m| m.name == "Willing Host")
            .unwrap();
        // 15 % more damage: 15 / 115 of the damage is the gain
        assert!((compute_gain(def, 1) - 15.0 / 115.0).abs() < 1e-12);
        assert!(compute_gain(def, 0).abs() < f64::EPSILON);
    }

    #[test]
    fn specialisations_get_their_profession_and_elite_sources() {
        assert_eq!(
            spec_sources("Reaper"),
            vec![ModSource::Necromancer, ModSource::Reaper]
        );
        assert_eq!(spec_sources("Guardian"), vec![ModSource::Guardian]);
        assert!(spec_sources("unknown").is_empty());
    }
}
