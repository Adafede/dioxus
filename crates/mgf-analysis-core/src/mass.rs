// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Cached monoisotopic neutral mass lookups from formulas and SMILES.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::str::FromStr;

use chematic::chem;
use chematic::core::Molecule;
use molecular_formulas::prelude::*;
use ms::{Element as MsElement, Formula as MsFormula};

/// Cached molecular properties derived from a single SMILES parse.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SmilesInfo {
    pub(crate) neutral_mass: Option<f64>,
    pub(crate) net_charge: i32,
    pub(crate) ms_formula: Option<MsFormula>,
}

fn lookup_cached<S: BuildHasher, T: Copy>(
    input: &str,
    memo: &mut HashMap<String, Option<T>, S>,
    resolve: fn(&str) -> Option<T>,
) -> Option<T> {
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

const fn ms_element_from_z(z: u8) -> Option<MsElement> {
    match z {
        6 => Some(MsElement::C),
        1 => Some(MsElement::H),
        5 => Some(MsElement::B),
        35 => Some(MsElement::Br),
        17 => Some(MsElement::Cl),
        9 => Some(MsElement::F),
        53 => Some(MsElement::I),
        19 => Some(MsElement::K),
        7 => Some(MsElement::N),
        11 => Some(MsElement::Na),
        8 => Some(MsElement::O),
        15 => Some(MsElement::P),
        16 => Some(MsElement::S),
        34 => Some(MsElement::Se),
        14 => Some(MsElement::Si),
        _ => None,
    }
}

/// Builds an [`ms::Formula`] directly from `mol`'s atoms and implicit
/// hydrogens, handling formally charged ions (e.g. quaternary ammoniums)
/// where text formulas append `+`/`-`.
fn molecule_to_ms_formula(mol: &Molecule) -> Option<MsFormula> {
    let mut formula = MsFormula::empty();
    for (idx, atom) in mol.atoms() {
        if atom.wildcard || atom.isotope.is_some() {
            return None;
        }
        let elem = ms_element_from_z(atom.element.atomic_number())?;
        let next = formula.count(elem).checked_add(1)?;
        formula.set(elem, next);
        let impl_h = u32::from(mol.implicit_hydrogen_count(idx));
        if impl_h > 0 {
            let next_h = formula.count(MsElement::H).checked_add(impl_h)?;
            formula.set(MsElement::H, next_h);
        }
    }
    (!formula.is_empty()).then_some(formula)
}

fn formula_neutral_mass(formula: &str) -> Option<f64> {
    let parsed = ChemicalFormula::<u32, i32>::from_str(formula).ok()?;
    let mass = parsed.isotopologue_mass();
    (mass.is_finite() && mass > 0.0).then_some(mass)
}

pub(crate) fn parse_smiles_info(smiles: &str) -> Option<SmilesInfo> {
    let mol = chem_depict::parse_smiles_safe(smiles).ok()?;
    let net_charge = mol.atoms().map(|(_, atom)| i32::from(atom.charge)).sum();
    let has_wildcard = mol.atoms().any(|(_, atom)| atom.wildcard);
    let neutral_mass = if has_wildcard {
        None
    } else {
        let formula = chem::calc_mol_formula_with_isotopes(&mol);
        formula_neutral_mass(&formula)
    };
    let ms_formula = if has_wildcard {
        None
    } else {
        molecule_to_ms_formula(&mol)
    };
    Some(SmilesInfo {
        neutral_mass,
        net_charge,
        ms_formula,
    })
}

pub(crate) fn smiles_info_cached<S: BuildHasher>(
    smiles: &str,
    memo: &mut HashMap<String, Option<SmilesInfo>, S>,
) -> Option<SmilesInfo> {
    lookup_cached(smiles, memo, parse_smiles_info)
}

#[cfg(test)]
pub(crate) fn exact_mass_from_smiles_cached<S: BuildHasher>(
    smiles: &str,
    memo: &mut HashMap<String, Option<f64>, S>,
) -> Option<f64> {
    lookup_cached(smiles, memo, |s| {
        parse_smiles_info(s).and_then(|i| i.neutral_mass)
    })
}

pub(crate) fn exact_mass_from_formula_cached<S: BuildHasher>(
    formula: &str,
    memo: &mut HashMap<String, Option<f64>, S>,
) -> Option<f64> {
    lookup_cached(formula, memo, formula_neutral_mass)
}
