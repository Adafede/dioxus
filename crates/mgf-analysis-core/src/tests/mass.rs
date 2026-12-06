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

    // Bracketed isotopes with explicit hydrogens and formal charges: `[13CH3]C(=O)[O-]`
    // (`C[13C]H3O2-`) and `[13CH3]C[NH3+]` (`[13C]CH8N+`) must return neutral isotopologue masses.
    let c13_acetate = exact_mass_from_smiles_cached("[13CH3]C(=O)[O-]", &mut smiles_cache)
        .ok_or("[13CH3]C(=O)[O-] neutral mass")?;
    assert!(
        (c13_acetate - 60.016_659).abs() < 1e-4,
        "[13CH3]C(=O)[O-] neutral mass expected ~60.016659, got {c13_acetate}"
    );
    let c13_ethylammonium = exact_mass_from_smiles_cached("[13CH3]C[NH3+]", &mut smiles_cache)
        .ok_or("[13CH3]C[NH3+] neutral mass")?;
    assert!(
        (c13_ethylammonium - 47.069_029).abs() < 1e-4,
        "[13CH3]C[NH3+] neutral mass expected ~47.069029, got {c13_ethylammonium}"
    );
    let oxalate_dianion = exact_mass_from_smiles_cached("[O-]C(=O)C(=O)[O-]", &mut smiles_cache)
        .ok_or("[O-]C(=O)C(=O)[O-] neutral mass")?;
    assert!(
        (oxalate_dianion - 87.979_658).abs() < 1e-4,
        "[O-]C(=O)C(=O)[O-] neutral mass expected ~87.979658, got {oxalate_dianion}"
    );
    let ethylenediammonium = exact_mass_from_smiles_cached("[NH3+]CC[NH3+]", &mut smiles_cache)
        .ok_or("[NH3+]CC[NH3+] neutral mass")?;
    assert!(
        (ethylenediammonium - 62.084_398).abs() < 1e-4,
        "[NH3+]CC[NH3+] neutral mass expected ~62.084398, got {ethylenediammonium}"
    );
    assert_eq!(
        exact_mass_from_smiles_cached("[99CH4]", &mut smiles_cache),
        None,
        "impossible isotope mass number must return None"
    );
    assert_eq!(
        exact_mass_from_formula_cached("H0", &mut formula_cache),
        None,
        "zero-atom formula H0 must not report non-positive mass"
    );
    Ok(())
}
