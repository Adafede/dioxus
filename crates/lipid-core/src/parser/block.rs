// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Spectrum/SMILES record representation and single-pass SMARTS + formula classification.

use std::collections::HashMap;
use std::fmt;

use chematic::chem;
use chematic::core::{Element, Molecule};
use mgf::parse_leading_float;

use crate::bitset::ClassMatchSet;
use crate::chemical_class::ChemicalClass;
use crate::chemical_class::lmsd::lmsd_smarts_set;
use crate::chemical_class::prefilter::MoleculeSummary;
use crate::family::LipidFamily;
use crate::lipids::classify::{classify_acyclic_molecule_with_summary, classify_formula_map};
use crate::lipids::types::LipidClassification;

/// One `BEGIN IONS ... END IONS` MGF spectrum or SMILES row.
#[derive(Clone)]
pub struct SpectrumBlock {
    /// 1-based position within the uploaded file.
    pub index: usize,
    /// Spectrum or compound title (`TITLE=` / `NAME=` / `SCANS=` or SMILES label).
    pub title: Option<String>,
    /// Annotated SMILES string.
    pub psm_smiles: Option<String>,
    /// Annotated molecular formula (`FORMULA=`).
    pub formula: Option<String>,
    /// Annotated charge (`CHARGE=`).
    pub charge: Option<String>,
    /// Annotated adduct (`ADDUCT=`, e.g. `"[M+H]+"`).
    pub adduct: Option<String>,
    /// Normalized lowercase ion mode (`IONMODE=`).
    pub ion_mode: Option<String>,
    /// Observed precursor m/z from `PEPMASS=` or `PRECURSOR_MZ=`.
    pub precursor_mz: Option<f64>,
    /// Broad lipid classification assignment.
    pub classification: Option<LipidClassification>,
    /// Compact 128-bit bitset of matched LMSD class indices.
    pub gallery_item_matches: Option<ClassMatchSet>,
    /// Calculated monoisotopic mass (`0.0` when unavailable).
    pub exact_mass: f64,
    /// Verbatim text of the block (used for filtered MGF export).
    pub raw: String,
    pub(crate) parsed_molecule: Option<Molecule>,
    title_priority: u8,
}

impl fmt::Debug for SpectrumBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SpectrumBlock")
            .field("index", &self.index)
            .field("title", &self.title)
            .field("psm_smiles", &self.psm_smiles)
            .field("formula", &self.formula)
            .field("adduct", &self.adduct)
            .field("precursor_mz", &self.precursor_mz)
            .field("classification", &self.classification)
            .field("gallery_item_matches", &self.gallery_item_matches)
            .field("exact_mass", &self.exact_mass)
            .finish_non_exhaustive()
    }
}

impl SpectrumBlock {
    /// Construct an empty block with 1-based `index`.
    #[must_use]
    pub const fn new(index: usize) -> Self {
        Self {
            index,
            title: None,
            psm_smiles: None,
            formula: None,
            charge: None,
            adduct: None,
            ion_mode: None,
            precursor_mz: None,
            classification: None,
            gallery_item_matches: None,
            exact_mass: 0.0,
            raw: String::new(),
            parsed_molecule: None,
            title_priority: 0,
        }
    }

    /// Returns `true` when this spectrum's structure matched at least one LMSD class.
    ///
    /// A family guessed from `FORMULA` alone is not a structural assignment and
    /// does not count; see [`SpectrumBlock::is_formula_only_guess`].
    #[must_use]
    pub fn is_lipid(&self) -> bool {
        self.has_class_match() && self.classification.is_none_or(|c| c.derived_from_smiles)
    }

    /// Returns `true` when the only lipid evidence is a family guessed from `FORMULA`.
    #[must_use]
    pub fn is_formula_only_guess(&self) -> bool {
        self.has_class_match() && self.classification.is_some_and(|c| !c.derived_from_smiles)
    }

    /// Returns `true` when the block carries any class badge, structural or formula-only.
    ///
    /// Galleries and filters use this so formula-only guesses stay visible,
    /// labelled as such, while summary counts keep them apart.
    #[must_use]
    pub fn has_class_match(&self) -> bool {
        self.gallery_item_matches
            .is_some_and(|matches| !matches.is_empty())
    }

    /// Returns matched LMSD classes as a compact [`ClassMatchSet`].
    #[must_use]
    pub fn class_matches(&self) -> ClassMatchSet {
        self.gallery_item_matches.unwrap_or_default()
    }

    fn set_title_with_priority(&mut self, value: &str, priority: u8) {
        if !value.is_empty() && priority >= self.title_priority {
            self.title = Some(value.to_string());
            self.title_priority = priority;
        }
    }

    pub(super) fn consume_metadata(&mut self, line: &str) {
        let Some((key, value)) = line.trim().split_once('=') else {
            return;
        };
        let key = key.trim();
        let value = value.trim();
        if key.eq_ignore_ascii_case("SMILES") {
            if !value.is_empty() {
                self.psm_smiles = Some(value.to_string());
                self.parsed_molecule = None;
            }
        } else if key.eq_ignore_ascii_case("FORMULA") {
            if !value.is_empty() {
                self.formula = Some(value.to_string());
            }
        } else if key.eq_ignore_ascii_case("CHARGE") {
            self.charge = Some(value.to_string());
        } else if key.eq_ignore_ascii_case("ADDUCT") {
            self.adduct = Some(value.to_string());
        } else if key.eq_ignore_ascii_case("IONMODE") {
            self.ion_mode = Some(value.to_ascii_lowercase());
        } else if key.eq_ignore_ascii_case("PEPMASS") || key.eq_ignore_ascii_case("PRECURSOR_MZ") {
            if let Some(parsed) = parse_leading_float(value).filter(|v| v.is_finite() && *v > 0.0) {
                self.precursor_mz = Some(parsed);
            }
        } else if key.eq_ignore_ascii_case("TITLE") {
            self.set_title_with_priority(value, 3);
        } else if key.eq_ignore_ascii_case("NAME") {
            self.set_title_with_priority(value, 2);
        } else if key.eq_ignore_ascii_case("SCANS") {
            self.set_title_with_priority(value, 1);
        }
    }

    pub(super) fn consume_inline_header(&mut self, header: &str) {
        for token in header.split_whitespace() {
            if token.eq_ignore_ascii_case("BEGIN") || token.eq_ignore_ascii_case("IONS") {
                continue;
            }
            if token.contains('=') {
                self.consume_metadata(token);
            }
        }
    }

    /// Classify this block once and populate [`SpectrumBlock::gallery_item_matches`],
    /// reusing any already-parsed [`Molecule`] to avoid redundant SMILES parsing.
    pub fn classify_and_match(&mut self, classes: &[ChemicalClass]) {
        let mut smiles_classification = None;
        let mut matches = ClassMatchSet::empty();

        let mol_opt = self.parsed_molecule.take().or_else(|| {
            let smiles_str = self.psm_smiles.as_deref().map(str::trim)?;
            (!smiles_str.is_empty())
                .then(|| chem_depict::parse_smiles_safe(smiles_str).ok())
                .flatten()
        });

        if let Some(molecule) = mol_opt {
            self.exact_mass = chem::exact_mass(&molecule);
            let summary = MoleculeSummary::from_molecule(&molecule);
            if summary.is_acyclic() {
                smiles_classification = classify_acyclic_molecule_with_summary(&molecule, &summary)
                    .map(|family| LipidClassification {
                        family,
                        derived_from_smiles: true,
                    });
            }
            if std::ptr::eq(classes, crate::lmsd_classes()) {
                let (set, class_indices) = lmsd_smarts_set();
                set.for_each_match(&molecule, |idx| {
                    if let Some(&class_index) = class_indices.get(idx) {
                        matches.insert(class_index);
                    }
                });
            } else {
                for class in classes {
                    if class.matches_with_summary(&molecule, &summary) {
                        matches.insert(class.index);
                    }
                }
            }
            if smiles_classification.is_none()
                && !matches.is_empty()
                && let Some(primary) =
                    crate::parser::analysis::primary_class(classes, matches, None)
            {
                smiles_classification = Some(LipidClassification {
                    family: primary.family,
                    derived_from_smiles: true,
                });
            }
            if matches.is_empty() {
                self.raw = String::new();
            } else {
                self.parsed_molecule = Some(molecule);
            }
            self.classification = smiles_classification;
        } else {
            let parsed_formula = self
                .formula
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .and_then(|s| chem::parse_formula(s).ok());
            if let Some(counts) = parsed_formula.as_ref() {
                if self.exact_mass <= 0.0 {
                    self.exact_mass = formula_exact_mass(counts);
                }
                self.classification = classify_formula_map(counts).map(|family| {
                    if let Some(idx) = formula_fallback_class_index(classes, family) {
                        matches.insert(idx);
                    }
                    LipidClassification {
                        family,
                        derived_from_smiles: false,
                    }
                });
            } else {
                self.classification = None;
            }
            if matches.is_empty() {
                self.raw = String::new();
            }
        }
        self.gallery_item_matches = Some(matches);
    }
}

fn formula_exact_mass(counts: &HashMap<String, u32, impl std::hash::BuildHasher>) -> f64 {
    let mut terms: Vec<(&str, f64)> = counts
        .iter()
        .filter_map(|(symbol, &count)| {
            let element = Element::from_symbol(symbol)?;
            Some((symbol.as_str(), element.atomic_mass() * f64::from(count)))
        })
        .collect();
    terms.sort_unstable_by(|a, b| a.0.cmp(b.0));
    terms.into_iter().map(|(_, mass)| mass).sum()
}

fn formula_fallback_class_index(classes: &[ChemicalClass], family: LipidFamily) -> Option<usize> {
    let code = family.fallback_code();
    classes
        .iter()
        .find(|class| class.code == code)
        .or_else(|| classes.iter().find(|class| class.family == family))
        .map(|class| class.index)
}
