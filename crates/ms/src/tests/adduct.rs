// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

use crate::{Adduct, Formula};

fn ion(adduct: &str, neutral: &str) -> (String, i32) {
    let a: Adduct = adduct
        .parse()
        .unwrap_or_else(|err| unreachable!("{adduct}: {err}"));
    let m: Formula = neutral
        .parse()
        .unwrap_or_else(|err| unreachable!("{neutral}: {err}"));
    let formula = a
        .ion_formula(&m)
        .map_or_else(|| "none".to_string(), |f| f.to_string());
    (formula, a.charge)
}

#[test]
fn builds_common_ion_formulas() {
    for (adduct, ion_formula, charge) in [
        ("[M+H]+", "C8H11N4O2", 1),
        ("[M-H]-", "C8H9N4O2", -1),
        ("[M+Na]+", "C8H10N4NaO2", 1),
        ("[M+NH4]+", "C8H14N5O2", 1),
        ("[M+H-H2O]+", "C8H9N4O", 1),
        ("[2M+H]+", "C16H21N8O4", 1),
        ("[M+2H]2+", "C8H12N4O2", 2),
        ("[M]+", "C8H10N4O2", 1),
        ("M+H", "none", 0),
        ("M+H+", "C8H11N4O2", 1),
        ("[M+2H]++", "C8H12N4O2", 2),
    ] {
        if charge == 0 {
            assert!(adduct.parse::<Adduct>().is_err(), "{adduct}");
            continue;
        }
        assert_eq!(
            ion(adduct, "C8H10N4O2"),
            (ion_formula.to_string(), charge),
            "{adduct}"
        );
    }
}

#[test]
fn rejects_malformed_adducts_and_missing_atoms() {
    for bad in ["", "[M+H]", "[X+H]+", "[0M+H]+", "[M+Q]+", "[M+H+"] {
        assert!(bad.parse::<Adduct>().is_err(), "{bad}");
    }
    assert_eq!(ion("[M-H2O+H]+", "CH4"), ("none".to_string(), 1));
}
