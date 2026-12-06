// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Broad lipid classification algorithm with precompiled SMARTS queries.

use std::collections::HashMap;
use std::sync::LazyLock;

use chematic::core::Molecule;
use chematic::smarts::{self, QueryMolecule};

use super::types::ElementCounts;
use crate::chemical_class::parse_static_smarts;
use crate::chemical_class::prefilter::MoleculeSummary;
use crate::family::LipidFamily;

macro_rules! lazy_smarts {
    ($name:ident, $pat:literal) => {
        static $name: LazyLock<QueryMolecule> = LazyLock::new(|| parse_static_smarts($pat));
    };
}

lazy_smarts!(Q_PHOSPHATE, "[PX4](=[OX1])([OX2])[OX2]");
lazy_smarts!(
    Q_GLYCEROPHOSPHATE,
    "[CX4][CHX4]([OX2])[CH2X4][OX2][PX4](=[OX1])([OX2])[OX2]"
);
lazy_smarts!(
    Q_TRIGLYCERIDE,
    "[CH2X4]([OX2][CX3](=[OX1])[#6])[CHX4]([OX2][CX3](=[OX1])[#6])[CH2X4][OX2][CX3](=[OX1])[#6]"
);
lazy_smarts!(
    Q_DIGLYCERIDE_12,
    "[CH2X4]([OX2][CX3](=[OX1])[#6])[CHX4]([OX2][CX3](=[OX1])[#6])[CH2X4][OX2H]"
);
lazy_smarts!(
    Q_DIGLYCERIDE_13,
    "[CH2X4]([OX2][CX3](=[OX1])[#6])[CHX4]([OX2H])[CH2X4][OX2][CX3](=[OX1])[#6]"
);
lazy_smarts!(
    Q_MONOGLYCERIDE_1,
    "[CH2X4]([OX2][CX3](=[OX1])[#6])[CHX4]([OX2H])[CH2X4][OX2H]"
);
lazy_smarts!(
    Q_MONOGLYCERIDE_2,
    "[CH2X4]([OX2H])[CHX4]([OX2][CX3](=[OX1])[#6])[CH2X4][OX2H]"
);
lazy_smarts!(
    Q_ALIPHATIC_CHAIN,
    "[#6;!a;!R]~[#6;!a;!R]~[#6;!a;!R]~[#6;!a;!R]~[#6;!a;!R]~[#6;!a;!R]~[#6;!a;!R]~[#6;!a;!R]"
);
lazy_smarts!(Q_SPHINGOID, "[CH2X4]([OX2])[CHX4]([NX3])[CX4]");
lazy_smarts!(Q_CARBOXYLIC_ACID, "[#6;!a;!R][CX3](=[OX1])[OX2H1,OX1-]");

fn has_query(molecule: &Molecule, query: &LazyLock<QueryMolecule>) -> bool {
    smarts::has_match_with_config(query, molecule, &smarts::MatchConfig::default())
}

/// Structural broad lipid classification for an already-confirmed acyclic molecule,
/// using `summary` element counts to short-circuit impossible SMARTS searches.
#[must_use]
pub(crate) fn classify_acyclic_molecule_with_summary(
    molecule: &Molecule,
    summary: &MoleculeSummary,
) -> Option<LipidFamily> {
    let c_count = summary.element_count(6);
    if c_count < 3 {
        return None;
    }
    let o_count = summary.element_count(8);
    let n_count = summary.element_count(7);
    let p_count = summary.element_count(15);

    let mut chain_cached: Option<bool> = None;
    let mut has_chain = || {
        *chain_cached.get_or_insert_with(|| c_count >= 8 && has_query(molecule, &Q_ALIPHATIC_CHAIN))
    };

    if p_count >= 1
        && o_count >= 4
        && has_query(molecule, &Q_PHOSPHATE)
        && has_query(molecule, &Q_GLYCEROPHOSPHATE)
        && has_chain()
    {
        return Some(LipidFamily::Glycerophospholipids);
    }
    if o_count >= 4
        && (has_query(molecule, &Q_TRIGLYCERIDE)
            || has_query(molecule, &Q_DIGLYCERIDE_12)
            || has_query(molecule, &Q_DIGLYCERIDE_13))
    {
        return Some(LipidFamily::Glycerolipids);
    }
    if o_count >= 4
        && has_chain()
        && (has_query(molecule, &Q_MONOGLYCERIDE_1) || has_query(molecule, &Q_MONOGLYCERIDE_2))
    {
        return Some(LipidFamily::Glycerolipids);
    }
    if n_count >= 1 && o_count >= 2 && has_chain() && has_query(molecule, &Q_SPHINGOID) {
        return Some(LipidFamily::Sphingolipids);
    }
    if o_count >= 2 && has_query(molecule, &Q_CARBOXYLIC_ACID) && has_chain() {
        return Some(LipidFamily::FattyAcyls);
    }
    None
}

fn classify_from_counts(counts: &ElementCounts) -> Option<LipidFamily> {
    let carbon = u64::from(counts.carbon);
    let hydrogen = u64::from(counts.hydrogen);
    let nitrogen = u64::from(counts.nitrogen);
    let phosphorus = u64::from(counts.phosphorus);
    let oxygen = u64::from(counts.oxygen);
    let sulfur = u64::from(counts.sulfur);
    let halogens = u64::from(counts.halogens);
    let db = counts.double_bond_equivalent();
    let heavy = carbon + nitrogen + oxygen + phosphorus + sulfur + halogens;

    if counts.other_elements > 0 || carbon == 0 || heavy < 4 {
        return None;
    }
    let h_within_bounds = hydrogen > carbon
        && hydrogen <= 2 * carbon + 2
        && hydrogen >= (2 * carbon).saturating_sub(28);
    if phosphorus == 0
        && nitrogen == 0
        && sulfur == 0
        && halogens == 0
        && oxygen == 2
        && (7..=40).contains(&carbon)
        && (1.0..=14.0).contains(&db)
        && h_within_bounds
    {
        return Some(LipidFamily::FattyAcyls);
    }
    if phosphorus == 0
        && nitrogen == 0
        && sulfur == 0
        && halogens == 0
        && (3..=6).contains(&oxygen)
        && carbon >= 8
        && f64::from(counts.oxygen) / f64::from(counts.carbon) <= 0.25
        && db >= 1.0
        && h_within_bounds
    {
        return Some(LipidFamily::Glycerolipids);
    }
    if phosphorus >= 1
        && sulfur == 0
        && halogens == 0
        && nitrogen <= 2
        && carbon >= 15
        && oxygen >= 6
        && f64::from(counts.oxygen) / f64::from(counts.carbon) <= 0.6
        && h_within_bounds
    {
        return Some(LipidFamily::Glycerophospholipids);
    }
    None
}

/// Conservative formula-only classifier from an already-parsed element count map.
#[must_use]
pub(crate) fn classify_formula_map(
    map: &HashMap<String, u32, impl std::hash::BuildHasher>,
) -> Option<LipidFamily> {
    let counts = formula_counts(map);
    classify_from_counts(&counts)
}

pub(crate) fn formula_counts(
    map: &HashMap<String, u32, impl std::hash::BuildHasher>,
) -> ElementCounts {
    let mut counts = ElementCounts::default();
    let mut halogens = 0u32;
    let mut other_elements = 0u32;
    for (symbol, value) in map {
        match symbol.as_str() {
            "C" => counts.carbon = *value,
            "H" => counts.hydrogen = *value,
            "N" => counts.nitrogen = *value,
            "O" => counts.oxygen = *value,
            "P" => counts.phosphorus = *value,
            "S" => counts.sulfur = *value,
            "F" | "Cl" | "Br" | "I" => halogens = halogens.saturating_add(*value),
            _ => other_elements = other_elements.saturating_add(*value),
        }
    }
    counts.halogens = halogens;
    counts.other_elements = other_elements;
    counts
}
