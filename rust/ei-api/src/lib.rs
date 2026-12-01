//! The skill and trait lists of the GW2 API, packed when the crate is built (`build.rs`) from the
//! JSON files of the C# parser, so a start reads an archive instead of parsing 13 MB of JSON.
//!
//! Only the fields the parser reads are kept (`model::Skill`, `model::Trait`). The archive is
//! validated once by [`Api::open`] and then read in place, without copying.

#[allow(missing_docs)]
mod model;

pub use model::{ArchivedPack, ArchivedSkill, ArchivedTrait, Pack, Skill, Trait};

use rkyv::rancor::Error;

/// Bytes with the alignment `rkyv` needs for the archive.
#[repr(C, align(16))]
struct Aligned<const N: usize>([u8; N]);

static PACK_BYTES: &Aligned<{ include_bytes!(concat!(env!("OUT_DIR"), "/api.rkyv")).len() }> =
    &Aligned(*include_bytes!(concat!(env!("OUT_DIR"), "/api.rkyv")));

/// The packed API data, read in place.
#[derive(Clone, Copy)]
pub struct Api {
    pack: &'static ArchivedPack,
}

impl Api {
    /// Checks the archive and opens it.
    ///
    /// # Errors
    /// If the archive is not valid; only possible if the build produced a broken file.
    pub fn open() -> Result<Self, Error> {
        Ok(Self {
            pack: rkyv::access::<ArchivedPack, Error>(&PACK_BYTES.0)?,
        })
    }

    /// The skill with the id (`GW2APIController.GetAPISkill`).
    #[must_use]
    pub fn skill(&self, id: i64) -> Option<&'static ArchivedSkill> {
        let skills = &self.pack.skills;
        skills
            .binary_search_by_key(&id, |s| s.id.into())
            .ok()
            .map(|i| &skills[i])
    }

    /// The trait with the id.
    #[must_use]
    pub fn trait_by_id(&self, id: i64) -> Option<&'static ArchivedTrait> {
        let traits = &self.pack.traits;
        traits
            .binary_search_by_key(&id, |t| t.id.into())
            .ok()
            .map(|i| &traits[i])
    }

    /// Number of skills.
    #[must_use]
    pub fn skill_count(&self) -> usize {
        self.pack.skills.len()
    }

    /// Number of traits.
    #[must_use]
    pub fn trait_count(&self) -> usize {
        self.pack.traits.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_archive_is_valid_and_complete() {
        let api = Api::open().unwrap();
        assert_eq!(api.skill_count(), 4772);
        assert_eq!(api.trait_count(), 999);
    }

    #[test]
    fn skills_are_found_by_id() {
        let api = Api::open().unwrap();
        let skill = api.skill(5794).unwrap();
        assert_eq!(skill.name.as_str(), "Flame Burst");
        assert!(api.skill(-1).is_none());
        assert!(api.trait_by_id(i64::MAX).is_none());
    }
}
