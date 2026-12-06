// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Precompiled LMSD chemical class SMARTS definitions.

pub(crate) mod lmsd;
mod lmsd_part1;
mod lmsd_part2;
pub(crate) mod prefilter;

use std::sync::OnceLock;

use chematic::core::Molecule;
use chematic::smarts;

use self::prefilter::{MoleculeSummary, QueryPrefilter};
use crate::family::LipidFamily;

#[expect(
    clippy::expect_used,
    reason = "built-in chemical class SMARTS patterns are static literals validated by tests"
)]
pub(crate) fn parse_static_smarts(pat: &'static str) -> smarts::QueryMolecule {
    smarts::parse_smarts(pat).expect("built-in chemical class SMARTS pattern must compile")
}

#[derive(Clone, Debug)]
struct CompiledClass {
    query: smarts::QueryMolecule,
    prefilter: QueryPrefilter,
}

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
    compiled: OnceLock<CompiledClass>,
}

impl ChemicalClass {
    /// Construct a [`ChemicalClass`] entry whose standalone fallback query compiles on demand.
    #[must_use]
    pub(crate) const fn new(
        index: usize,
        code: &'static str,
        name: String,
        smarts: &'static str,
        color: &'static str,
        family: LipidFamily,
    ) -> Self {
        Self {
            index,
            code,
            name,
            smarts,
            color,
            family,
            compiled: OnceLock::new(),
        }
    }

    fn compiled(&self) -> &CompiledClass {
        self.compiled.get_or_init(|| {
            let query = parse_static_smarts(self.smarts);
            let prefilter = QueryPrefilter::from_query(&query);
            CompiledClass { query, prefilter }
        })
    }

    /// Returns `true` when the SMARTS string compiles into a valid query.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn is_compiled(&self) -> bool {
        let _ = self.compiled();
        true
    }

    /// Returns `true` if `molecule` matches this class's precompiled SMARTS query,
    /// bypassing the [`QueryPrefilter`] screen (used in tests for parity verification).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn raw_matches(&self, molecule: &Molecule) -> bool {
        smarts::has_match_with_config(
            &self.compiled().query,
            molecule,
            &smarts::MatchConfig::default(),
        )
    }

    /// Returns `true` if `molecule` matches this class's precompiled SMARTS query,
    /// using `summary` to short-circuit impossible rules in `O(1)`.
    #[must_use]
    pub(crate) fn matches_with_summary(
        &self,
        molecule: &Molecule,
        summary: &MoleculeSummary,
    ) -> bool {
        let compiled = self.compiled();
        compiled.prefilter.may_match(summary)
            && smarts::has_match_with_config(
                &compiled.query,
                molecule,
                &smarts::MatchConfig::default(),
            )
    }

    /// Returns `true` if `molecule` matches this class's precompiled SMARTS query.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn matches(&self, molecule: &Molecule) -> bool {
        let summary = MoleculeSummary::from_molecule(molecule);
        self.matches_with_summary(molecule, &summary)
    }
}
