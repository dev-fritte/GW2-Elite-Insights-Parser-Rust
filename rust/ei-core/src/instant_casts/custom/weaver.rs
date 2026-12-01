//! `WeaverHelper`: the orb finders of the hammer. A weaver is in two attunements at once, which C#
//! rewrites in the combat data (`TransformWeaverAttunements`, see `Facts::rewrite_weaver`); the
//! finders look at the last attunement the weaver changed to shortly before the orb buff.

use ei_data::instant_casts::{InstantCastDef, Trigger};
use ei_data::skill_ids as id;

use super::super::Source;
use super::super::facts::{Facts, SERVER_DELAY};
use super::Rule;

/// `ExtraOrbHammerDelay`.
const EXTRA_ORB_HAMMER_DELAY: i64 = 520;

/// One finder: the skill, the orb buff, an orb buff that must not have been gained a bit earlier,
/// and the attunements the weaver may have changed to last.
struct Orb {
    skill: i64,
    buff: i64,
    not_gained: Option<i64>,
    last: &'static [i64],
}

const ORBS: [Orb; 16] = [
    Orb {
        skill: id::FLAME_WHEEL_SKILL,
        buff: id::FLAME_WHEEL_BUFF,
        not_gained: None,
        last: &[id::DUAL_FIRE_ATTUNEMENT],
    },
    Orb {
        skill: id::DUAL_ORBIT_FIRE_AND_WATER,
        buff: id::FLAME_WHEEL_BUFF,
        not_gained: None,
        last: &[id::FIRE_WATER_ATTUNEMENT, id::WATER_FIRE_ATTUNEMENT],
    },
    Orb {
        skill: id::DUAL_ORBIT_FIRE_AND_AIR,
        buff: id::FLAME_WHEEL_BUFF,
        not_gained: None,
        last: &[id::FIRE_AIR_ATTUNEMENT, id::AIR_FIRE_ATTUNEMENT],
    },
    Orb {
        skill: id::DUAL_ORBIT_FIRE_AND_EARTH,
        buff: id::FLAME_WHEEL_BUFF,
        not_gained: None,
        last: &[id::FIRE_EARTH_ATTUNEMENT, id::EARTH_FIRE_ATTUNEMENT],
    },
    Orb {
        skill: id::ICY_COIL_SKILL,
        buff: id::ICY_COIL_BUFF,
        not_gained: None,
        last: &[id::DUAL_WATER_ATTUNEMENT],
    },
    Orb {
        skill: id::DUAL_ORBIT_FIRE_AND_WATER,
        buff: id::ICY_COIL_BUFF,
        not_gained: Some(id::FLAME_WHEEL_BUFF),
        last: &[id::FIRE_WATER_ATTUNEMENT, id::WATER_FIRE_ATTUNEMENT],
    },
    Orb {
        skill: id::DUAL_ORBIT_WATER_AND_AIR,
        buff: id::ICY_COIL_BUFF,
        not_gained: None,
        last: &[id::WATER_AIR_ATTUNEMENT, id::AIR_WATER_ATTUNEMENT],
    },
    Orb {
        skill: id::DUAL_ORBIT_WATER_AND_EARTH,
        buff: id::ICY_COIL_BUFF,
        not_gained: None,
        last: &[id::WATER_EARTH_ATTUNEMENT, id::EARTH_WATER_ATTUNEMENT],
    },
    Orb {
        skill: id::CRESCENT_WIND_SKILL,
        buff: id::CRESCENT_WIND_BUFF,
        not_gained: None,
        last: &[id::DUAL_AIR_ATTUNEMENT],
    },
    Orb {
        skill: id::DUAL_ORBIT_FIRE_AND_AIR,
        buff: id::CRESCENT_WIND_BUFF,
        not_gained: Some(id::FLAME_WHEEL_BUFF),
        last: &[id::FIRE_AIR_ATTUNEMENT, id::AIR_FIRE_ATTUNEMENT],
    },
    Orb {
        skill: id::DUAL_ORBIT_WATER_AND_AIR,
        buff: id::CRESCENT_WIND_BUFF,
        not_gained: Some(id::ICY_COIL_BUFF),
        last: &[id::WATER_AIR_ATTUNEMENT, id::AIR_WATER_ATTUNEMENT],
    },
    Orb {
        skill: id::DUAL_ORBIT_AIR_AND_EARTH,
        buff: id::CRESCENT_WIND_BUFF,
        not_gained: None,
        last: &[id::AIR_EARTH_ATTUNEMENT, id::EARTH_AIR_ATTUNEMENT],
    },
    Orb {
        skill: id::ROCKY_LOOP_SKILL,
        buff: id::ROCKY_LOOP_BUFF,
        not_gained: None,
        last: &[id::DUAL_EARTH_ATTUNEMENT],
    },
    // the C# list has Earth and Water here instead of Earth and Fire, which is kept
    Orb {
        skill: id::DUAL_ORBIT_FIRE_AND_EARTH,
        buff: id::ROCKY_LOOP_BUFF,
        not_gained: Some(id::FLAME_WHEEL_BUFF),
        last: &[id::FIRE_EARTH_ATTUNEMENT, id::EARTH_WATER_ATTUNEMENT],
    },
    Orb {
        skill: id::DUAL_ORBIT_WATER_AND_EARTH,
        buff: id::ROCKY_LOOP_BUFF,
        not_gained: Some(id::ICY_COIL_BUFF),
        last: &[id::WATER_EARTH_ATTUNEMENT, id::EARTH_WATER_ATTUNEMENT],
    },
    Orb {
        skill: id::DUAL_ORBIT_AIR_AND_EARTH,
        buff: id::ROCKY_LOOP_BUFF,
        not_gained: Some(id::CRESCENT_WIND_BUFF),
        last: &[id::AIR_EARTH_ATTUNEMENT, id::EARTH_AIR_ATTUNEMENT],
    },
];

fn orb_of(def: &InstantCastDef) -> Option<&'static Orb> {
    let Trigger::Buff(buff) = def.trigger else {
        return None;
    };
    ORBS.iter().find(|o| o.skill == def.skill && o.buff == buff)
}

/// `GetLastAttunement`: the attunement of the weaver with the last apply up to the time.
fn last_attunement(facts: &Facts<'_>, agent: u64, time: i64) -> Option<i64> {
    let time = time.max(SERVER_DELAY);
    let mut best: Option<(i64, i64)> = None;
    for attunement in Facts::weaver_attunements() {
        for g in facts.gains.get(&attunement).into_iter().flatten() {
            if g.to == agent && g.time <= time + SERVER_DELAY && best.is_none_or(|b| g.time > b.0) {
                best = Some((g.time, attunement));
            }
        }
    }
    best.map(|b| b.1)
}

/// The orb finders: not while casting Grand Finale, the last attunement fits, and the other orb of
/// the pair was not gained just before.
fn orb(def: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    let Some(orb) = orb_of(def) else {
        return false;
    };
    !facts.is_casting(id::GRAND_FINALE, record.key, record.time, SERVER_DELAY)
        && orb.not_gained.is_none_or(|b| {
            !facts.has_gained_buff(
                b,
                record.key,
                record.time - EXTRA_ORB_HAMMER_DELAY,
                SERVER_DELAY,
            )
        })
        && last_attunement(facts, record.key, record.time - EXTRA_ORB_HAMMER_DELAY)
            .is_some_and(|last| orb.last.contains(&last))
}

pub(super) fn rule(def: &InstantCastDef) -> Option<Rule> {
    orb_of(def).map(|_| orb as Rule)
}
