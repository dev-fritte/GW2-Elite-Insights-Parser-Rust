//! The checkers of the finders that C# writes inline in the lists of the helpers. A finder with such
//! a checker is only run if a rule knows it; the rule evaluates all inline checkers of the finder
//! together. The rules are grouped like the helpers of C#.

mod elementalist;
mod engineer;
mod generic;
mod guardian;
mod mesmer;
mod necromancer;
mod ranger;
mod revenant;
mod thief;
mod warrior;
mod weaver;

use ei_data::instant_casts::InstantCastDef;

use super::Source;
use super::facts::Facts;

/// The inline checkers of one finder.
pub(super) type Rule = fn(&InstantCastDef, &Source, &Facts<'_>) -> bool;

/// The rule of the finder, if its inline checkers are ported.
fn rule(def: &InstantCastDef) -> Option<Rule> {
    let owner = def.list.split('.').next()?;
    match owner {
        "CatalystHelper" | "ElementalistHelper" => elementalist::rule(def),
        "EngineerHelper" | "MechanistHelper" => engineer::rule(def),
        "GuardianHelper" | "FirebrandHelper" => guardian::rule(def),
        "MesmerHelper" | "MirageHelper" | "VirtuosoHelper" => mesmer::rule(def),
        "NecromancerHelper" | "ReaperHelper" | "ScourgeHelper" => necromancer::rule(def),
        "RangerHelper" => ranger::rule(def),
        "ConduitHelper" | "RevenantHelper" => revenant::rule(def),
        "ThiefHelper" => thief::rule(def),
        "BerserkerHelper" | "BladeswornHelper" => warrior::rule(def),
        "ProfHelper" => generic::rule(def),
        "WeaverHelper" => weaver::rule(def),
        _ => None,
    }
}

/// Whether the inline checkers of the finder are ported.
pub(super) fn ported(def: &InstantCastDef) -> bool {
    rule(def).is_some()
}

/// The inline checkers of a finder (all of them together).
pub(super) fn check(def: &InstantCastDef, record: &Source, facts: &Facts<'_>) -> bool {
    rule(def).is_some_and(|r| r(def, record, facts))
}
