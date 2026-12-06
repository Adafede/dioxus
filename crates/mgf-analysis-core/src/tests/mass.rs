// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use std::collections::HashMap;

use crate::mass::{exact_mass_from_formula_cached, exact_mass_from_smiles_cached};

#[test]
fn exact_mass_from_smiles_and_formula_pin_caffeine_blank_invalid_and_cache()
-> Result<(), Box<dyn std::error::Error>> {
    let mut smiles_cache = HashMap::new();
    let caffeine = "CN1C=NC2=C1C(=O)N(C(=O)N2C)C";
    let m1 = exact_mass_from_smiles_cached(&format!("  {caffeine}  "), &mut smiles_cache);
    let m2 = exact_mass_from_smiles_cached(caffeine, &mut smiles_cache);
    assert_eq!(m1, m2);
    let mass = m1.ok_or("caffeine exact mass")?;
    assert!((mass - 194.080_376).abs() < 1e-4, "got {mass}");

    assert_eq!(
        exact_mass_from_smiles_cached("   ", &mut smiles_cache),
        None
    );
    assert_eq!(
        exact_mass_from_smiles_cached("not_a_valid_smiles[", &mut smiles_cache),
        None
    );
    assert_eq!(
        exact_mass_from_smiles_cached("not_a_valid_smiles[", &mut smiles_cache),
        None
    );

    let mut formula_cache = HashMap::new();
    let f1 =
        exact_mass_from_formula_cached(" C8H10N4O2 ", &mut formula_cache).ok_or("formula mass")?;
    assert!((f1 - mass).abs() < 1e-6);
    assert_eq!(exact_mass_from_formula_cached("", &mut formula_cache), None);
    assert_eq!(
        exact_mass_from_formula_cached("Zz99", &mut formula_cache),
        None
    );

    let labeled_methane =
        exact_mass_from_smiles_cached("[13CH4]", &mut smiles_cache).ok_or("[13CH4] mass")?;
    assert!(
        (labeled_methane - 17.034_655).abs() < 1e-4,
        "[13CH4] expected ~17.034655, got {labeled_methane}"
    );
    let labeled_caffeine =
        exact_mass_from_smiles_cached("[13CH3]N1C=NC2=C1C(=O)N(C(=O)N2C)C", &mut smiles_cache)
            .ok_or("[13C]-caffeine mass")?;
    assert!(
        (labeled_caffeine - 195.083_730).abs() < 1e-4,
        "[13C]-caffeine expected ~195.083730, got {labeled_caffeine}"
    );
    let deuterated_water =
        exact_mass_from_smiles_cached("[2H]O[2H]", &mut smiles_cache).ok_or("D2O mass")?;
    assert!(
        (deuterated_water - 20.023_118).abs() < 1e-4,
        "D2O expected ~20.023118, got {deuterated_water}"
    );
    let deuterated_meoh = exact_mass_from_smiles_cached("C([2H])([2H])([2H])O", &mut smiles_cache)
        .ok_or("CD3OH mass")?;
    assert!(
        (deuterated_meoh - 35.045_045).abs() < 1e-4,
        "CD3OH expected ~35.045045, got {deuterated_meoh}"
    );
    assert_eq!(
        exact_mass_from_smiles_cached("*CC", &mut smiles_cache),
        None,
        "wildcard SMILES must not produce a fake mass"
    );
    Ok(())
}
