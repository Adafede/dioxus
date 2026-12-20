// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Precompiled LMSD chemical class SMARTS definitions.

pub(crate) mod curated;
pub(crate) mod lmsd;
mod lmsd_part1;
mod lmsd_part2;
pub(crate) mod prefilter;

use std::sync::OnceLock;

use chematic::core::Molecule;
use chematic::smarts;

use crate::family::LipidFamily;

#[expect(
    clippy::expect_used,
    reason = "built-in chemical class SMARTS patterns are static literals validated by tests"
)]
pub(crate) fn parse_static_smarts(pat: &'static str) -> smarts::QueryMolecule {
    smarts::parse_smarts(pat).expect("built-in chemical class SMARTS pattern must compile")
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
    /// `true` when the SMARTS is a degenerate evolved rule that must never
    /// assign its class (see [`lmsd::DISABLED_CLASS_CODES`]). The class can
    /// still be assigned by the formula-only `XX00` fallback.
    disabled: bool,
    compiled: OnceLock<smarts::QueryMolecule>,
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
        disabled: bool,
    ) -> Self {
        Self {
            index,
            code,
            name,
            smarts,
            color,
            family,
            disabled,
            compiled: OnceLock::new(),
        }
    }

    /// LMSD main-class code (e.g. `"FA01"`).
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }

    /// Returns `true` when this class's SMARTS rule is disabled because it is
    /// degenerate; its SMARTS then never matches any molecule.
    #[must_use]
    pub const fn is_disabled(&self) -> bool {
        self.disabled
    }

    fn compiled(&self) -> &smarts::QueryMolecule {
        self.compiled
            .get_or_init(|| parse_static_smarts(self.smarts))
    }

    /// Returns `true` when the SMARTS string compiles into a valid query.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn is_compiled(&self) -> bool {
        let _ = self.compiled();
        true
    }

    /// Returns `true` if `molecule` matches this class's precompiled SMARTS query.
    #[must_use]
    pub(crate) fn matches(&self, molecule: &Molecule) -> bool {
        !self.disabled
            && smarts::has_match_with_config(
                self.compiled(),
                molecule,
                &smarts::MatchConfig::default(),
            )
    }
}
