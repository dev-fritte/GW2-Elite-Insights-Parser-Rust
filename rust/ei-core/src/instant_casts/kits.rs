//! `EngineerHelper.EngineerKitFinder`: a swap to the kit weapon set (set 2) is a cast of the kit
//! skill if the engineer casts one of the bundle skills of the kit before the next swap.
//!
//! The finder keeps state per caster (how far in the swaps and casts it has looked), like the
//! instance C# creates for each finder and log.

use std::collections::HashMap;

use ei_data::instant_casts::InstantCastDef;

use super::InstantCast;
use super::facts::{Facts, SERVER_DELAY};

/// `WeaponSetIDs.KitSet`.
const KIT_SET: i32 = 2;
/// `WeaponSwapDelayConstant`.
const WEAPON_SWAP_DELAY: i64 = 75;

/// The casts of one kit finder for the players.
pub(super) fn kit_casts(
    def: &InstantCastDef,
    facts: &Facts<'_>,
    players: &[u64],
    bundle_skills: &[i64],
) -> Vec<InstantCast> {
    let mut result = Vec::new();
    // per caster: (index in the swaps, index in the casts)
    let mut state: HashMap<u64, (usize, usize)> = HashMap::new();
    let none: Vec<(i64, i32)> = Vec::new();
    let no_casts: Vec<(i64, i64)> = Vec::new();
    for &player in players {
        let swaps = facts.swaps.get(&player).unwrap_or(&none);
        let casts = facts.casts_by_agent.get(&player).unwrap_or(&no_casts);
        let mut last = i64::from(i32::MIN);
        for &(time, swapped_to) in swaps {
            if swapped_to != KIT_SET || bundle_skills.is_empty() {
                continue;
            }
            // the first swap after this one
            let (mut swap_index, mut cast_index) = state.get(&player).copied().unwrap_or((0, 0));
            let mut next_swap_time = i64::MAX;
            for (i, s) in swaps.iter().enumerate().skip(swap_index) {
                if s.0 > time + SERVER_DELAY {
                    swap_index = i;
                    next_swap_time = s.0;
                    break;
                }
            }
            let mut found = false;
            let mut at_least_one = false;
            for (i, cast) in casts.iter().enumerate().skip(cast_index) {
                if cast.0 >= time + WEAPON_SWAP_DELAY {
                    if cast.0 >= next_swap_time {
                        if at_least_one {
                            cast_index = i.saturating_sub(1);
                        }
                        break;
                    }
                    at_least_one = true;
                    if bundle_skills.contains(&cast.1) {
                        cast_index = i + 1;
                        found = true;
                        break;
                    }
                }
            }
            state.insert(player, (swap_index, cast_index));
            if !found {
                continue;
            }
            if time - last < def.icd {
                last = time;
                continue;
            }
            last = time;
            result.push(InstantCast {
                time: facts.cast_time(def, player, time),
                skill: def.skill,
                caster: player,
            });
        }
    }
    result
}
