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

#[test]
fn ion_mz_accounts_for_charge_and_electron_mass() {
    let caffeine: Formula = "C8H10N4O2"
        .parse()
        .unwrap_or_else(|err| unreachable!("{err}"));
    for (adduct, expected) in [
        ("[M+H]+", 195.08765),
        ("[M-H]-", 193.07310),
        ("[M+Na]+", 217.06960),
        ("[M+2H]2+", 98.04746),
        ("[2M+H]+", 389.16803),
    ] {
        let parsed: Adduct = adduct
            .parse()
            .unwrap_or_else(|err| unreachable!("{adduct}: {err}"));
        let mz = parsed.ion_mz(&caffeine);
        assert!(
            mz.is_some_and(|mz| (mz - expected).abs() < 2e-5),
            "{adduct}: {mz:?}"
        );
    }
}
