//! What the instant cast finders and their checkers look at: the records of the log by kind, in
//! the order of the log, with the time offset of the encounter applied. These are the lookups
//! `CombatData` offers (`HasGainedBuff`, `HasLostBuff`, `HasRelatedHit`, `IsCasting`, ...).

use std::collections::HashMap;

use crate::buff_events::LogContext;
use crate::generated::state_change as sc;
use crate::mechanics::Effect;
use crate::offense::classify;
use crate::players::Player;

/// `ServerDelayConstant`.
pub(super) const SERVER_DELAY: i64 = 10;
/// `is_buffremove` of a manual remove (`BuffRemove.Manual`).
const BUFF_REMOVE_MANUAL: u8 = 3;

/// An effect: time, creator, agent it is around, position and the time it ends (if an end record
/// says so).
pub(super) type EffectRow = (i64, u64, Option<u64>, [f32; 3], Option<i64>);

/// A buff apply or remove record.
#[derive(Debug, Clone, Copy)]
pub(super) struct BuffRec {
    pub time: i64,
    /// The agent that caused the apply or remove.
    pub by: u64,
    /// The agent that gains or loses the buff.
    pub to: u64,
    /// `AppliedDuration` of an apply, `RemovedDuration` of a remove.
    pub duration: i64,
    /// `RemovedStacks` of a remove all.
    pub stacks: i32,
    /// An apply of the initial buffs at the start of the log.
    pub initial: bool,
    /// The instance of the stack (`BuffInstance`).
    pub instance: u32,
}

/// A damage record that has a health value.
#[derive(Debug, Clone, Copy)]
pub(super) struct HitRec {
    pub time: i64,
    pub from: u64,
}

/// An animated cast (`AnimatedCastEvent`): start and end.
#[derive(Debug, Clone, Copy)]
pub(super) struct CastRec {
    pub time: i64,
    pub end: i64,
    pub caster: u64,
}

/// A missile that was created.
#[derive(Debug, Clone, Copy)]
pub(super) struct MissileRec {
    pub time: i64,
    pub src: u64,
}

/// A record of the healing extension: a heal or a barrier.
#[derive(Debug, Clone, Copy)]
pub(super) struct ExtRec {
    pub time: i64,
    pub from: u64,
    /// `SrcIsPeer`: the source runs the addon.
    pub src_is_peer: bool,
}

/// The signature of the healing stats extension.
const EXT_HEALING_STATS: u32 = 0x9c9b_3c99;

/// The records of the log the finders look at.
pub(super) struct Facts<'a> {
    pub specs: HashMap<u64, &'a str>,
    pub masters: &'a HashMap<u64, u64>,
    pub species: &'a HashMap<u64, u32>,
    /// The spawns of agents (agent, time), in the order of the log.
    pub spawns: Vec<(u64, i64)>,
    pub effects: HashMap<[u8; 16], Vec<EffectRow>>,
    /// Buff applies by buff id (without extensions).
    pub gains: HashMap<i64, Vec<BuffRec>>,
    /// Remove all records by buff id.
    pub losses: HashMap<i64, Vec<BuffRec>>,
    /// Remove single records by buff id.
    pub single_losses: HashMap<i64, Vec<BuffRec>>,
    /// Remove all and remove single records by buff id.
    pub stack_losses: HashMap<i64, Vec<BuffRec>>,
    pub hits: HashMap<i64, Vec<HitRec>>,
    pub breakbar_hits: HashMap<i64, Vec<HitRec>>,
    pub casts: HashMap<i64, Vec<CastRec>>,
    pub missiles: HashMap<i64, Vec<MissileRec>>,
    /// The healing records of the extension by skill.
    pub heals: HashMap<i64, Vec<ExtRec>>,
    /// The barrier records of the extension by skill.
    pub barriers: HashMap<i64, Vec<ExtRec>>,
    /// The positions of minions (x and y) in the order of the log.
    pub positions: HashMap<u64, Vec<(i64, [f32; 2])>>,
    /// The weapon swaps of an agent: time and the set swapped to.
    pub swaps: HashMap<u64, Vec<(i64, i32)>>,
    /// The animated casts of an agent in the order of time: time and skill.
    pub casts_by_agent: HashMap<u64, Vec<(i64, i64)>>,
    /// The Ventari tablets: C# gives them the species `MinionID.VentariTablet` after the effects
    /// they create or that are around them (`RevenantHelper.ProcessGadgets`).
    pub tablets: std::collections::HashSet<u64>,
    /// The first record of each minion (`AgentItem.FirstAware`).
    pub first_aware: HashMap<u64, i64>,
    /// Where each minion stands in the agent list of the C# parser: sorted stably by
    /// `AgentItem.FirstAware` (the first record that names it), so ties keep the table order.
    pub agent_order: HashMap<u64, (i64, usize)>,
}

impl<'a> Facts<'a> {
    #[allow(clippy::too_many_lines)]
    pub(super) fn new(
        ctx: &LogContext<'a>,
        players: &'a [Player],
        effects: &[Effect],
        species: &'a HashMap<u64, u32>,
    ) -> Self {
        let kept = ctx.kept;
        let redirect = |a: u64| *kept.agent_redirection.get(&a).unwrap_or(&a);
        let offset = ctx.time_offset;
        let mut effect_map: HashMap<[u8; 16], Vec<EffectRow>> = HashMap::new();
        for f in effects {
            effect_map.entry(f.guid).or_default().push((
                f.time - offset,
                f.src,
                f.dst,
                f.position.unwrap_or([0.0; 3]),
                f.end.map(|t| t - offset),
            ));
        }
        let mut facts = Self {
            specs: players
                .iter()
                .map(|p| (p.address, p.profession.as_str()))
                .collect(),
            masters: &kept.minions,
            species,
            spawns: Vec::new(),
            effects: effect_map,
            gains: HashMap::new(),
            losses: HashMap::new(),
            stack_losses: HashMap::new(),
            single_losses: HashMap::new(),
            first_aware: HashMap::new(),
            agent_order: HashMap::new(),
            tablets: std::collections::HashSet::new(),
            hits: HashMap::new(),
            breakbar_hits: HashMap::new(),
            casts: HashMap::new(),
            missiles: HashMap::new(),
            heals: HashMap::new(),
            barriers: HashMap::new(),
            swaps: HashMap::new(),
            positions: HashMap::new(),
            casts_by_agent: HashMap::new(),
        };
        let mut table_index: HashMap<u64, usize> = HashMap::new();
        for (index, agent) in ctx.agents.iter().enumerate() {
            table_index.entry(agent.address()).or_insert(index);
        }
        for e in &kept.events {
            let named = [
                (crate::rules::src_is_agent(e.state_change), e.src_agent),
                (crate::rules::dst_is_agent(e.state_change), e.dst_agent),
            ];
            for (is_agent, address) in named {
                if is_agent && address != 0 && facts.masters.contains_key(&redirect(address)) {
                    let first = e.time - offset;
                    let index = table_index.get(&address).copied().unwrap_or(usize::MAX);
                    facts
                        .agent_order
                        .entry(redirect(address))
                        .and_modify(|o| *o = (*o).min((first, index)))
                        .or_insert((first, index));
                }
            }
            let id = i64::from(e.skill_id);
            let time = e.time - offset;
            let src = if e.src_agent == 0 {
                0
            } else {
                redirect(e.src_agent)
            };
            let dst = if e.dst_agent == 0 {
                0
            } else {
                redirect(e.dst_agent)
            };
            if e.src_agent != 0 && facts.masters.contains_key(&src) {
                facts.first_aware.entry(src).or_insert(time);
            }
            match e.state_change {
                sc::SPAWN if e.src_agent != 0 => facts.spawns.push((src, time)),
                // `HealingStatsExtensionHandler.InsertEIExtensionEvent`
                sc::EXTENSION | sc::EXTENSION_COMBAT
                    if e.pad == EXT_HEALING_STATS && e.src_agent != 0 && e.is_shields == 0 =>
                {
                    let heal = (e.is_buff == 0 && e.value < 0)
                        || (e.is_buff != 0 && e.value == 0 && e.buff_dmg < 0);
                    if heal {
                        facts
                            .heals
                            .entry(id)
                            .or_default()
                            .push(ext_rec(e, time, src));
                    }
                }
                sc::EXTENSION | sc::EXTENSION_COMBAT
                    if e.pad == EXT_HEALING_STATS && e.src_agent != 0 && e.is_shields > 0 =>
                {
                    let barrier = (e.is_buff == 0 && e.value < 0)
                        || (e.is_buff != 0 && e.value == 0 && e.buff_dmg < 0);
                    if barrier {
                        facts
                            .barriers
                            .entry(id)
                            .or_default()
                            .push(ext_rec(e, time, src));
                    }
                }
                sc::POSITION if e.src_agent != 0 && facts.masters.contains_key(&src) => {
                    // x and y are the two floats of the destination field
                    let x = f32::from_bits((e.dst_agent & 0xFFFF_FFFF) as u32);
                    let y = f32::from_bits((e.dst_agent >> 32) as u32);
                    facts.positions.entry(src).or_default().push((time, [x, y]));
                }
                sc::MISSILE_CREATE if e.src_agent != 0 => {
                    facts
                        .missiles
                        .entry(id)
                        .or_default()
                        .push(MissileRec { time, src });
                }
                sc::WEAPON_SWAP if e.src_agent != 0 => {
                    facts
                        .swaps
                        .entry(src)
                        .or_default()
                        .push((time, i32::try_from(e.dst_agent).unwrap_or(-1)));
                }
                sc::BUFF_APPLY | sc::BUFF_INITIAL if e.dst_agent != 0 => {
                    facts.gains.entry(id).or_default().push(BuffRec {
                        time,
                        by: src,
                        to: dst,
                        duration: i64::from(e.value),
                        stacks: 0,
                        initial: e.state_change == sc::BUFF_INITIAL,
                        instance: e.pad,
                    });
                }
                // a remove has the agent that loses the buff as its source
                // manual removes (`BuffRemove.Manual`) are their own event in C#
                sc::BUFF_REMOVE_ALL | sc::BUFF_REMOVE_SINGLE
                    if e.src_agent != 0
                        && !(e.state_change == sc::BUFF_REMOVE_SINGLE
                            && e.is_buff_remove == BUFF_REMOVE_MANUAL) =>
                {
                    let rec = BuffRec {
                        time,
                        by: dst,
                        to: src,
                        duration: i64::from(e.value),
                        stacks: i32::from(e.result),
                        initial: false,
                        instance: e.pad,
                    };
                    facts.stack_losses.entry(id).or_default().push(rec);
                    if e.state_change == sc::BUFF_REMOVE_SINGLE {
                        facts.single_losses.entry(id).or_default().push(rec);
                    }
                    if e.state_change == sc::BUFF_REMOVE_ALL {
                        facts.losses.entry(id).or_default().push(rec);
                    }
                }
                sc::COMBAT if e.src_agent != 0 => {
                    if e.result == 10 {
                        facts
                            .breakbar_hits
                            .entry(id)
                            .or_default()
                            .push(HitRec { time, from: src });
                    } else if classify(e).is_some() {
                        // interrupts, killing blows and downs are damage events without damage
                        // in C#, so the damage finders see them too
                        facts
                            .hits
                            .entry(id)
                            .or_default()
                            .push(HitRec { time, from: src });
                    }
                }
                _ => {}
            }
        }
        if let Some(l) = facts
            .effects
            .get(&ei_data::effect_guids::REVENANT_TABLET_AUTO_HEAL)
        {
            facts.tablets.extend(l.iter().map(|e| e.1));
        }
        for guid in [
            &ei_data::effect_guids::REVENANT_TABLET_VENTARIS_WILL,
            &ei_data::effect_guids::REVENANT_PROTECTIVE_SOLACE,
        ] {
            if let Some(l) = facts.effects.get(guid) {
                facts.tablets.extend(l.iter().filter_map(|e| e.2));
            }
        }
        facts.rewrite_weaver(ctx, players);
        facts.casts = animated_casts(ctx, players);
        for (skill, list) in &facts.casts {
            for c in list {
                facts
                    .casts_by_agent
                    .entry(c.caster)
                    .or_default()
                    .push((c.time, *skill));
            }
        }
        for list in facts.casts_by_agent.values_mut() {
            list.sort_by_key(|c| c.0);
        }
        facts
    }

    /// The attunement buffs a weaver changes between (`WeaverHelper._weaverAttunements`).
    pub(super) fn weaver_attunements() -> [i64; 16] {
        use ei_data::skill_ids as id;
        [
            id::DUAL_FIRE_ATTUNEMENT,
            id::FIRE_WATER_ATTUNEMENT,
            id::FIRE_AIR_ATTUNEMENT,
            id::FIRE_EARTH_ATTUNEMENT,
            id::WATER_FIRE_ATTUNEMENT,
            id::DUAL_WATER_ATTUNEMENT,
            id::WATER_AIR_ATTUNEMENT,
            id::WATER_EARTH_ATTUNEMENT,
            id::AIR_FIRE_ATTUNEMENT,
            id::AIR_WATER_ATTUNEMENT,
            id::DUAL_AIR_ATTUNEMENT,
            id::AIR_EARTH_ATTUNEMENT,
            id::EARTH_FIRE_ATTUNEMENT,
            id::EARTH_WATER_ATTUNEMENT,
            id::EARTH_AIR_ATTUNEMENT,
            id::DUAL_EARTH_ATTUNEMENT,
        ]
    }

    /// `WeaverHelper.TransformWeaverAttunements`: the attunement records of a weaver are replaced by
    /// one apply per change to the attunement pair, which the buff simulation of the weaver knows.
    fn rewrite_weaver(&mut self, ctx: &LogContext<'_>, players: &[Player]) {
        let translated = Self::weaver_attunements();
        // `ElementalistHelper.RemoveDualBuffs`: the other elementalists lose the dual attunements
        let duals = [
            ei_data::skill_ids::DUAL_FIRE_ATTUNEMENT,
            ei_data::skill_ids::DUAL_WATER_ATTUNEMENT,
            ei_data::skill_ids::DUAL_AIR_ATTUNEMENT,
            ei_data::skill_ids::DUAL_EARTH_ATTUNEMENT,
        ];
        for player in players.iter().filter(|p| {
            matches!(
                p.profession.as_str(),
                "Elementalist" | "Tempest" | "Catalyst" | "Evoker"
            )
        }) {
            let address = player.address;
            for list in [
                &mut self.gains,
                &mut self.losses,
                &mut self.stack_losses,
                &mut self.single_losses,
            ] {
                for dual in duals {
                    if let Some(records) = list.get_mut(&dual) {
                        records.retain(|r| r.to != address);
                    }
                }
            }
        }
        for player in players.iter().filter(|p| p.profession == "Weaver") {
            let address = player.address;
            for list in [
                &mut self.gains,
                &mut self.losses,
                &mut self.stack_losses,
                &mut self.single_losses,
            ] {
                for (buff, records) in list.iter_mut() {
                    if crate::buff_events::weaver::is_attunement(*buff) || translated.contains(buff)
                    {
                        records.retain(|r| r.to != address);
                    }
                }
            }
            let results = crate::buff_events::simulate_agent(
                ctx,
                address,
                crate::buff_events::ElementalistKind::Weaver,
            )
            .unwrap_or_default();
            for result in results {
                if !translated.contains(&result.buff.id) {
                    continue;
                }
                for item in result.items.iter().filter(|i| i.active_stacks > 0) {
                    self.gains.entry(result.buff.id).or_default().push(BuffRec {
                        time: item.start,
                        by: address,
                        to: address,
                        duration: i64::from(i32::MAX),
                        stacks: 0,
                        initial: false,
                        instance: 0,
                    });
                }
            }
            for records in self.gains.values_mut() {
                records.sort_by_key(|r| r.time);
            }
        }
    }

    pub(super) fn spec_of(&self, agent: u64) -> &str {
        self.specs.get(&agent).copied().unwrap_or("")
    }

    /// `AgentItem.GetFinalMaster`.
    pub(super) fn final_master(&self, mut agent: u64) -> u64 {
        // minions of minions end at the player; the loop guards against cycles
        for _ in 0..8 {
            match self.masters.get(&agent) {
                Some(&master) if master != agent => agent = master,
                _ => break,
            }
        }
        agent
    }

    /// `AgentItem.IsSpecies`.
    pub(super) fn is_species(&self, agent: u64, species: u32) -> bool {
        self.species.get(&agent) == Some(&species)
    }

    /// `CombatData.HasGainedBuff`.
    pub(super) fn has_gained_buff(&self, buff: i64, agent: u64, time: i64, epsilon: i64) -> bool {
        self.gains.get(&buff).is_some_and(|l| {
            l.iter()
                .any(|g| g.to == agent && (time - g.time).abs() < epsilon)
        })
    }

    /// `CombatData.HasLostBuff` (remove all).
    pub(super) fn has_lost_buff(&self, buff: i64, agent: u64, time: i64, epsilon: i64) -> bool {
        self.losses.get(&buff).is_some_and(|l| {
            l.iter()
                .any(|g| g.to == agent && (time - g.time).abs() < epsilon)
        })
    }

    /// `CombatData.HasLostBuffStack` (remove single or all).
    pub(super) fn has_lost_buff_stack(
        &self,
        buff: i64,
        agent: u64,
        time: i64,
        epsilon: i64,
    ) -> bool {
        self.stack_losses.get(&buff).is_some_and(|l| {
            l.iter()
                .any(|g| g.to == agent && (time - g.time).abs() < epsilon)
        })
    }

    /// `CombatData.HasRelatedHit`.
    pub(super) fn has_related_hit(&self, skill: i64, agent: u64, time: i64, epsilon: i64) -> bool {
        self.hits.get(&skill).is_some_and(|l| {
            l.iter().any(|h| {
                (h.from == agent || self.final_master(h.from) == agent)
                    && (time - h.time).abs() < epsilon
            })
        })
    }

    /// `AgentData.HasSpawnedMinion`.
    pub(super) fn has_spawned_minion(
        &self,
        species: u32,
        master: u64,
        time: i64,
        epsilon: i64,
    ) -> bool {
        self.first_aware.iter().any(|(&agent, &first)| {
            self.species.get(&agent) == Some(&species)
                && self.masters.get(&agent) == Some(&master)
                && (first - time).abs() < epsilon
        })
    }

    /// `HasGainedBuff` with a duration and a source.
    pub(super) fn has_gained_buff_for_from(
        &self,
        buff: i64,
        agent: u64,
        time: i64,
        duration: i64,
        source: u64,
        epsilon: i64,
    ) -> bool {
        self.gains.get(&buff).is_some_and(|l| {
            l.iter().any(|g| {
                g.to == agent
                    && g.by == source
                    && (time - g.time).abs() < epsilon
                    && (g.duration - duration).abs() < epsilon
            })
        })
    }

    /// `CombatData.IsCasting`.
    pub(super) fn is_casting(&self, skill: i64, agent: u64, time: i64, epsilon: i64) -> bool {
        self.casts.get(&skill).is_some_and(|l| {
            l.iter()
                .any(|c| c.caster == agent && time >= c.time - epsilon && c.end + epsilon >= time)
        })
    }

    /// `CombatData.HasRelatedEffect`: an effect of the agent.
    pub(super) fn has_related_effect(
        &self,
        guid: &[u8; 16],
        agent: u64,
        time: i64,
        epsilon: i64,
    ) -> bool {
        self.effects.get(guid).is_some_and(|l| {
            l.iter()
                .any(|e| e.1 == agent && (time - e.0).abs() < epsilon)
        })
    }

    /// `CombatData.HasRelatedEffectDst`: an effect around the agent.
    pub(super) fn has_related_effect_dst(
        &self,
        guid: &[u8; 16],
        agent: u64,
        time: i64,
        epsilon: i64,
    ) -> bool {
        self.effects.get(guid).is_some_and(|l| {
            l.iter()
                .any(|e| e.2 == Some(agent) && (time - e.0).abs() < epsilon)
        })
    }
}

/// `CombatEventFactory.CreateCastEvents`: the animated casts of the log by skill. The start and
/// end records of an agent and a skill are paired in the order of the log. A start without an end
/// lasts as long as expected and is cut at the end of the log and at the next cast of the agent;
/// an end without a start (an animation from before the log) is not ported. Casts of players of
/// one millisecond or less are dropped.
fn animated_casts(ctx: &LogContext<'_>, players: &[Player]) -> HashMap<i64, Vec<CastRec>> {
    type Records<'r> = Vec<&'r evtc_ingest::CombatRecord>;
    let kept = ctx.kept;
    let redirect = |a: u64| *kept.agent_redirection.get(&a).unwrap_or(&a);
    let offset = ctx.time_offset;
    let log_end = kept.events.iter().map(|e| e.time).max().unwrap_or(0) - offset;
    let is_player: std::collections::HashSet<u64> = players.iter().map(|p| p.address).collect();
    let mut by_agent: HashMap<u64, HashMap<u32, Records<'_>>> = HashMap::new();
    for e in &kept.events {
        if matches!(e.state_change, sc::ANIMATION_START | sc::ANIMATION_STOP) && e.src_agent != 0 {
            by_agent
                .entry(redirect(e.src_agent))
                .or_default()
                .entry(e.skill_id)
                .or_default()
                .push(e);
        }
    }
    let mut result: HashMap<i64, Vec<CastRec>> = HashMap::new();
    for (agent, skills) in by_agent {
        // (skill, cast, whether the end is known)
        let mut casts: Vec<(i64, CastRec, bool)> = Vec::new();
        for (skill, records) in skills {
            let skill = i64::from(skill);
            let open = |s: &evtc_ingest::CombatRecord| {
                let time = s.time - offset;
                let cast = CastRec {
                    time,
                    end: (time + i64::from(s.buff_dmg)).min(log_end),
                    caster: agent,
                };
                (skill, cast, false)
            };
            let mut start: Option<&evtc_ingest::CombatRecord> = None;
            for r in records {
                if r.state_change == sc::ANIMATION_START {
                    if let Some(s) = start {
                        casts.push(open(s));
                    }
                    start = Some(r);
                } else if let Some(s) = start.take() {
                    // the actual duration of the end record, unless it is far from the time
                    // between the records
                    let mut duration = i64::from(r.value);
                    let between = r.time - s.time;
                    if (duration - between).abs() > SERVER_DELAY {
                        duration = between;
                    }
                    let time = s.time - offset;
                    let cast = CastRec {
                        time,
                        end: time + duration,
                        caster: agent,
                    };
                    casts.push((skill, cast, true));
                } else {
                    // an end without a start counts only if the animation began before the log
                    let duration = i64::from(r.value);
                    if r.time - duration < 0 {
                        let time = r.time - duration - offset;
                        let cast = CastRec {
                            time,
                            end: time + duration,
                            caster: agent,
                        };
                        casts.push((skill, cast, true));
                    }
                }
            }
            if let Some(s) = start {
                casts.push(open(s));
            }
        }
        if is_player.contains(&agent) {
            casts.retain(|(_, c, _)| c.end - c.time > 1);
        }
        casts.sort_by_key(|(_, c, _)| c.time);
        for i in 0..casts.len().saturating_sub(1) {
            let next = casts[i + 1].1.time + SERVER_DELAY;
            if !casts[i].2 && casts[i].1.end > next {
                casts[i].1.end = next;
            }
        }
        for (skill, cast, _) in casts {
            result.entry(skill).or_default().push(cast);
        }
    }
    for list in result.values_mut() {
        list.sort_by_key(|c| c.time);
    }
    result
}

/// An extension record with the flags of the healing extension (`EXTHealingExtensionEvent`).
fn ext_record_flags(e: &evtc_ingest::CombatRecord) -> bool {
    // bit 7: the source is a peer, bit 6: the destination is; with neither the source is
    let src = e.is_offcycle & 0x80 > 0;
    let dst = e.is_offcycle & 0x40 > 0;
    src || !dst
}

fn ext_rec(e: &evtc_ingest::CombatRecord, time: i64, from: u64) -> ExtRec {
    ExtRec {
        time,
        from,
        src_is_peer: ext_record_flags(e),
    }
}
