// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

use crate::{Element, Formula, FormulaError};

fn f(text: &str) -> Formula {
    text.parse()
        .unwrap_or_else(|err| unreachable!("{text} must parse: {err}"))
}

#[test]
fn parses_and_prints_hill_notation() {
    assert_eq!(f("C8H10N4O2").to_string(), "C8H10N4O2");
    assert_eq!(f("CH3COOH").to_string(), "C2H4O2");
    assert_eq!(f("O2NClC6H4").to_string(), "C6H4ClNO2");
    assert_eq!(f("NaCl").to_string(), "ClNa");
    assert_eq!(f("C 6 H 6").count(Element::C), 6);
}

#[test]
fn rejects_unknown_elements_and_noise() {
    assert_eq!(
        "C6H5Xe".parse::<Formula>(),
        Err(FormulaError::UnknownElement("Xe".to_string()))
    );
    assert!(matches!(
        "".parse::<Formula>(),
        Err(FormulaError::Syntax(_))
    ));
    assert!(matches!(
        "c6h6".parse::<Formula>(),
        Err(FormulaError::Syntax(_))
    ));
    assert!(matches!(
        "C(H3)2".parse::<Formula>(),
        Err(FormulaError::Syntax(_))
    ));
    assert_eq!(
        "C99999999999".parse::<Formula>(),
        Err(FormulaError::Overflow)
    );
}

#[test]
fn monoisotopic_masses_match_reference_values() {
    // NIST WebBook / PubChem monoisotopic masses.
    for (formula, mass) in [
        ("C8H10N4O2", 194.080_376),
        ("C6H12O6", 180.063_388),
        ("C27H46O", 386.354_866),
        ("C6H5Cl", 112.007_978),
        ("H2O", 18.010_565),
    ] {
        let got = f(formula).monoisotopic_mass();
        assert!((got - mass).abs() < 2e-6, "{formula}: {got} vs {mass}");
    }
}

#[test]
fn ion_mz_removes_or_adds_electrons() {
    let ion = f("C8H11N4O2");
    let protonated = ion.ion_mz(1).unwrap_or(f64::NAN);
    assert!((protonated - 195.087_652).abs() < 2e-6, "{protonated}");
    assert_eq!(ion.ion_mz(0), None);
    let doubly = f("C8H12N4O2").ion_mz(2).unwrap_or(f64::NAN);
    assert!((doubly - 98.047_464).abs() < 2e-6, "{doubly}");
}

#[test]
fn rdbe_counts_rings_and_double_bonds() {
    assert!((f("C6H6").rdbe() - 4.0).abs() < 1e-12);
    assert!((f("C8H10N4O2").rdbe() - 6.0).abs() < 1e-12);
    assert!((f("C6H8N3O").rdbe() - 4.5).abs() < 1e-12);
    assert!((f("CH4").rdbe()).abs() < 1e-12);
}

#[test]
fn algebra_is_checked() {
    let water = f("H2O");
    let glucose = f("C6H12O6");
    assert_eq!(glucose.checked_sub(&water), Some(f("C6H10O5")));
    assert_eq!(water.checked_sub(&glucose), None);
    assert_eq!(water.checked_mul(3), Some(f("H6O3")));
    assert_eq!(water.checked_add(&water), Some(f("H4O2")));
    assert!(water.is_subformula_of(&glucose));
    assert!(!f("N").is_subformula_of(&glucose));
    assert!(Formula::empty().is_empty());
}
