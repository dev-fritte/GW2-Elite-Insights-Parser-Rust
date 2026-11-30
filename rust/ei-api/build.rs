//! Packs `SkillList.json` and `TraitList.json` of the C# parser into an rkyv archive.

use std::path::PathBuf;

use serde::Deserialize;

#[path = "src/model.rs"]
#[allow(missing_docs)]
mod model;

use model::{Pack, Skill, Trait};

#[derive(Deserialize)]
struct Fact {
    text: Option<String>,
    target: Option<String>,
}

#[derive(Deserialize)]
struct RawSkill {
    id: i64,
    name: String,
    icon: Option<String>,
    description: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    weapon_type: Option<String>,
    slot: Option<String>,
    professions: Option<Vec<String>>,
    flags: Option<Vec<String>>,
    dual_wield: Option<String>,
    bundle_skills: Option<Vec<i64>>,
    transform_skills: Option<Vec<i64>>,
    categories: Option<Vec<String>>,
    facts: Option<Vec<Fact>>,
}

#[derive(Deserialize)]
struct TraitSkill {
    id: i64,
}

#[derive(Deserialize)]
struct RawTrait {
    id: i64,
    name: String,
    icon: Option<String>,
    specialization: i32,
    tier: i32,
    slot: Option<String>,
    skills: Option<Vec<TraitSkill>>,
}

fn skill(raw: RawSkill) -> Skill {
    let first_slot = matches!(raw.slot.as_deref(), Some("Weapon_1" | "Downed_1"));
    let categories = raw.categories.unwrap_or_default();
    let description = raw.description.unwrap_or_default();
    let facts = raw.facts.unwrap_or_default();
    Skill {
        id: raw.id,
        name: raw.name,
        icon: raw.icon.unwrap_or_default(),
        kind: raw.kind.unwrap_or_default(),
        weapon_type: raw.weapon_type.unwrap_or_default(),
        slot: raw.slot.unwrap_or_default(),
        professions: raw.professions.unwrap_or_default(),
        flags: raw.flags.unwrap_or_default(),
        dual_wield: raw.dual_wield.unwrap_or_default(),
        bundle_skills: raw.bundle_skills.unwrap_or_default(),
        transform_skills: raw.transform_skills.unwrap_or_default(),
        can_heal: facts.iter().any(|f| f.target.as_deref() == Some("Healing")),
        not_auto_attack: first_slot
            && (categories
                .iter()
                .any(|c| c == "StealthAttack" || c == "Ambush")
                || ["Ambush.", "Artifact.", "Backfire."]
                    .iter()
                    .any(|t| description.contains(t))),
        tethered_ally: facts.iter().any(|f| {
            f.text
                .as_deref()
                .is_some_and(|t| t.contains("Tethered Ally"))
        }),
    }
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let content = manifest.join("../../GW2EI.Library/GW2EI.Services/GW2EIParserCommons/Content");
    let skills_path = content.join("SkillList.json");
    let traits_path = content.join("TraitList.json");
    println!("cargo::rerun-if-changed={}", skills_path.display());
    println!("cargo::rerun-if-changed={}", traits_path.display());
    println!("cargo::rerun-if-changed=src/model.rs");

    let raw_skills: Vec<RawSkill> =
        serde_json::from_str(&std::fs::read_to_string(&skills_path).expect("SkillList.json"))
            .expect("SkillList.json is valid");
    let raw_traits: Vec<RawTrait> =
        serde_json::from_str(&std::fs::read_to_string(&traits_path).expect("TraitList.json"))
            .expect("TraitList.json is valid");
    let mut skills: Vec<Skill> = raw_skills.into_iter().map(skill).collect();
    skills.sort_by_key(|s| s.id);
    let mut traits: Vec<Trait> = raw_traits
        .into_iter()
        .map(|t| Trait {
            id: t.id,
            name: t.name,
            icon: t.icon.unwrap_or_default(),
            specialization: t.specialization,
            tier: t.tier,
            slot: t.slot.unwrap_or_default(),
            skills: t
                .skills
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.id)
                .collect(),
        })
        .collect();
    traits.sort_by_key(|t| t.id);

    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&Pack { skills, traits }).expect("pack");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("out dir")).join("api.rkyv");
    std::fs::write(out, &bytes).expect("write archive");
}
