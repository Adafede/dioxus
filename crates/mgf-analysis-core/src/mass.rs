// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Cached monoisotopic neutral mass lookups from formulas and SMILES.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::str::FromStr;

use chematic::chem;
use molecular_formulas::prelude::*;

fn lookup_cached<S: BuildHasher>(
    input: &str,
    memo: &mut HashMap<String, Option<f64>, S>,
    resolve: fn(&str) -> Option<f64>,
) -> Option<f64> {
    let key = input.trim();
    if key.is_empty() {
        return None;
    }
    if let Some(&cached) = memo.get(key) {
        return cached;
    }
    let computed = resolve(key);
    memo.insert(key.to_owned(), computed);
    computed
}

fn formula_neutral_mass(formula: &str) -> Option<f64> {
    let parsed = ChemicalFormula::<u32, i32>::from_str(formula).ok()?;
    let mass = parsed.isotopologue_mass();
    (mass.is_finite() && mass > 0.0).then_some(mass)
}

fn smiles_neutral_mass(smiles: &str) -> Option<f64> {
    let mol = chem_depict::parse_smiles_safe(smiles).ok()?;
    if mol.atoms().any(|(_, atom)| atom.wildcard) {
        return None;
    }
    let formula = chem::calc_mol_formula_with_isotopes(&mol);
    formula_neutral_mass(&formula)
}

/// Net formal charge of the structure `smiles` draws.
pub(crate) fn smiles_net_charge(smiles: &str) -> Option<i32> {
    let mol = chem_depict::parse_smiles_safe(smiles.trim()).ok()?;
    Some(mol.atoms().map(|(_, atom)| i32::from(atom.charge)).sum())
}

pub(crate) fn exact_mass_from_smiles_cached<S: BuildHasher>(
    smiles: &str,
    memo: &mut HashMap<String, Option<f64>, S>,
) -> Option<f64> {
    lookup_cached(smiles, memo, smiles_neutral_mass)
}

pub(crate) fn exact_mass_from_formula_cached<S: BuildHasher>(
    formula: &str,
    memo: &mut HashMap<String, Option<f64>, S>,
) -> Option<f64> {
    lookup_cached(formula, memo, formula_neutral_mass)
}
