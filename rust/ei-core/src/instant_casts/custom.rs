//! The checkers of the finders that C# writes inline in the lists of the helpers. A finder with such
//! a checker is only run if [`ported`] knows it; [`check`] then evaluates the checker.

use ei_data::instant_casts::InstantCastDef;

use super::Source;
use super::facts::Facts;

/// Whether the inline checkers of the finder are ported.
pub(super) fn ported(_def: &InstantCastDef) -> bool {
    false
}

/// The inline checkers of a finder (all of them together).
pub(super) fn check(_def: &InstantCastDef, _record: &Source, _facts: &Facts<'_>) -> bool {
    false
}
