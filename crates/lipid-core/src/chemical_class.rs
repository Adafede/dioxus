// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Precompiled LMSD chemical class SMARTS definitions.

pub(crate) mod lmsd;
mod lmsd_part1;
mod lmsd_part2;
pub(crate) mod prefilter;

use chematic::core::Molecule;
use chematic::smarts;

use self::prefilter::{MoleculeSummary, QueryPrefilter};
use crate::family::LipidFamily;

/// A chemical class defined by an indexed LMSD name, precompiled SMARTS pattern,
/// display color, and parent [`LipidFamily`].
#[derive(Clone, Debug)]
pub struct ChemicalClass {
    /// Deterministic bit index in [`lmsd::lmsd_classes`] (`0..86`).
    pub index: usize,
    /// LMSD subclass identifier (e.g. `"FA01"`).
    pub(crate) code: &'static str,
    /// Display name (e.g. `"Fatty Acids and Conjugates [FA01]"`).
    pub name: String,
    /// Raw SMARTS pattern string.
    pub smarts: &'static str,
    /// Microshades hex color code for UI badges and cards.
    pub color: &'static str,
    /// Canonical LIPID MAPS parent family.
    pub family: LipidFamily,
    compiled: Option<smarts::QueryMolecule>,
    prefilter: QueryPrefilter,
}

impl ChemicalClass {
    /// Construct and precompile a [`ChemicalClass`] entry.
    #[must_use]
    pub(crate) fn new(
        index: usize,
        code: &'static str,
        name: impl Into<String>,
        smarts: &'static str,
        color: &'static str,
        family: LipidFamily,
    ) -> Self {
        let compiled = smarts::parse_smarts(smarts).ok();
        let prefilter = compiled
            .as_ref()
            .map_or_else(QueryPrefilter::default, QueryPrefilter::from_query);
        Self {
            index,
            code,
            name: name.into(),
            smarts,
            color,
            family,
            compiled,
            prefilter,
        }
    }

    /// Returns `true` when the SMARTS string compiled into a valid query.
    #[cfg(test)]
    #[must_use]
    pub(crate) const fn is_compiled(&self) -> bool {
        self.compiled.is_some()
    }

    /// Returns `true` if `molecule` matches this class's precompiled SMARTS query,
    /// bypassing the [`QueryPrefilter`] screen (used in tests for parity verification).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn raw_matches(&self, molecule: &Molecule) -> bool {
        let Some(query) = &self.compiled else {
            return false;
        };
        smarts::has_match_with_config(query, molecule, &smarts::MatchConfig::default())
    }

    /// Returns `true` if `molecule` matches this class's precompiled SMARTS query,
    /// using `summary` to short-circuit impossible rules in `O(1)`.
    #[must_use]
    pub(crate) fn matches_with_summary(
        &self,
        molecule: &Molecule,
        summary: &MoleculeSummary,
    ) -> bool {
        if !self.prefilter.may_match(summary) {
            return false;
        }
        let Some(query) = &self.compiled else {
            return false;
        };
        smarts::has_match_with_config(query, molecule, &smarts::MatchConfig::default())
    }

    /// Returns `true` if `molecule` matches this class's precompiled SMARTS query.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn matches(&self, molecule: &Molecule) -> bool {
        let summary = MoleculeSummary::from_molecule(molecule);
        self.matches_with_summary(molecule, &summary)
    }
}
