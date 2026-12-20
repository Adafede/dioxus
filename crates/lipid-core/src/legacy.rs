// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! The evolved LMSD SMARTS rules, kept for comparison only.
//!
//! Until the curated rules replaced them, these genetic-algorithm SMARTS
//! assigned classes at runtime. Classification no longer uses them; the
//! `bench` crate runs them next to the curated rules so the two can be
//! compared on the same data.

use chematic::core::Molecule;

use crate::bitset::ClassMatchSet;
use crate::chemical_class::ChemicalClass;
use crate::chemical_class::lmsd::{lmsd_classes, lmsd_smarts_set};
use crate::parser::analysis;

/// Every enabled evolved rule that matches `molecule`.
#[must_use]
pub fn class_matches(molecule: &Molecule) -> ClassMatchSet {
    let mut matches = ClassMatchSet::empty();
    let (set, class_indices) = lmsd_smarts_set();
    set.for_each_match(molecule, |idx| {
        if let Some(&class_index) = class_indices.get(idx) {
            matches.insert(class_index);
        }
    });
    matches
}

/// The class the evolved rules would have shown for `molecule`.
#[must_use]
pub fn primary_class(molecule: &Molecule) -> Option<&'static ChemicalClass> {
    analysis::primary_class(lmsd_classes(), class_matches(molecule), None)
}
