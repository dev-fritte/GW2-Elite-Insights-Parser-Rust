//! The packed records. This file is shared by `build.rs` (which writes the archive) and the library.

use rkyv::{Archive, Deserialize, Serialize};

/// The fields of an API skill the parser reads (`SkillItem`, `WeaponDescriptor`, `EngineerHelper`).
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub id: i64,
    pub name: String,
    pub icon: String,
    /// `type`, e.g. `Weapon`; empty if the API has none.
    pub kind: String,
    pub weapon_type: String,
    pub slot: String,
    pub professions: Vec<String>,
    pub flags: Vec<String>,
    pub dual_wield: String,
    pub bundle_skills: Vec<i64>,
    pub transform_skills: Vec<i64>,
    /// A fact heals (`SkillItem.CanHeal`).
    pub can_heal: bool,
    /// Category `StealthAttack` or `Ambush`, or an ambush, artifact or backfire description: not an
    /// auto attack even in the first slot (`SkillItem.AA`).
    pub not_auto_attack: bool,
    /// A fact mentions `Tethered Ally`: the specter shroud, not a weapon skill.
    pub tethered_ally: bool,
}

/// The fields of an API trait the parser reads.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Trait {
    pub id: i64,
    pub name: String,
    pub icon: String,
    pub specialization: i32,
    pub tier: i32,
    pub slot: String,
    pub skills: Vec<i64>,
}

/// Everything in the archive; both lists are sorted by id.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    pub skills: Vec<Skill>,
    pub traits: Vec<Trait>,
}
