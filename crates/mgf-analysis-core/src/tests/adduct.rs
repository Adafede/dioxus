// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use std::str::FromStr;

use molecular_formulas::prelude::*;

use super::assert_close;
use crate::adduct::parse::{
    parse_adduct_mass_components, parse_adduct_mass_components_with_polarity,
    parse_adduct_term_mass, parse_charge_value, parse_polarity_tokens,
};

// Independent IUPAC (CIAAW 2021) / 2022 CODATA masses for test oracle checks.
const ORACLE_ELECTRON: f64 = 0.000_548_579_909_065;
const ORACLE_H1: f64 = 1.007_825_032_23;
const ORACLE_NA23: f64 = 22.989_769_282;
const ORACLE_K39: f64 = 38.963_706_486_4;
const ORACLE_NH4: f64 = 14.003_074_004_43 + 4.0 * ORACLE_H1;
use crate::adduct::{
    AdductFamily, Polarity, expected_precursor_mz, is_supported_adduct, normalize_adduct_label,
    parse_adduct_polarity,
};

#[test]
fn const_adduct_term_masses_match_molecular_formulas_exactly()
-> Result<(), Box<dyn std::error::Error>> {
    for (token, formula) in [
        ("FA", "CH2O2"),
        ("HCOO", "CHO2"),
        ("HCOONA", "CHNaO2"),
        ("HAC", "C2H4O2"),
        ("CH3COO", "C2H3O2"),
        ("ACN", "C2H3N"),
        ("DMSO", "C2H6OS"),
        ("ISOPROP", "C3H8O"),
        ("TFA", "C2HF3O2"),
        ("CF3COO", "C2F3O2"),
        ("MEOH", "CH4O"),
        ("H2O", "H2O"),
        ("NH3", "NH3"),
        ("CO", "CO"),
        ("CO2", "CO2"),
        ("O", "O"),
    ] {
        let actual = parse_adduct_term_mass(token)
            .ok_or_else(|| format!("missing term mass for {token}"))?;
        let expected = ChemicalFormula::<u32, i32>::from_str(formula)?.isotopologue_mass();
        assert_close(actual, expected, 1e-5, token);
    }
    Ok(())
}

#[test]
fn theoretical_precursor_mz_common_and_divalent_adducts() {
    let neutral = 500.0;
    assert_close(
        expected_precursor_mz(neutral, Some("[M+H]+"), None, None),
        neutral + ORACLE_H1 - ORACLE_ELECTRON,
        1e-5,
        "[M+H]+",
    );
    assert_close(
        expected_precursor_mz(neutral, Some("[M-H]-"), None, None),
        neutral - ORACLE_H1 + ORACLE_ELECTRON,
        1e-5,
        "[M-H]-",
    );
    assert_close(
        expected_precursor_mz(neutral, Some("[M+Na]+"), None, None),
        neutral + ORACLE_NA23 - ORACLE_ELECTRON,
        1e-5,
        "[M+Na]+",
    );
    assert_close(
        expected_precursor_mz(neutral, Some("[M+NH4]+"), None, None),
        neutral + 18.033_825_55,
        1e-5,
        "[M+NH4]+ exact IUPAC mass",
    );
    assert_close(
        expected_precursor_mz(neutral, Some("[M+Mg]2+"), None, None),
        (neutral + 23.985_041_7 - 2.0 * ORACLE_ELECTRON) / 2.0,
        1e-5,
        "[M+Mg]2+",
    );
    assert_close(
        expected_precursor_mz(neutral, Some("[M+Ca]2+"), None, None),
        (neutral + 39.962_590_98 - 2.0 * ORACLE_ELECTRON) / 2.0,
        1e-5,
        "[M+Ca]2+",
    );
    assert_close(
        expected_precursor_mz(neutral, Some("[2M+H]+"), None, None),
        2.0 * neutral + ORACLE_H1 - ORACLE_ELECTRON,
        1e-5,
        "[2M+H]+",
    );
}

#[test]
fn formate_acetate_and_acetonitrile_adducts_agree_across_notations() {
    let neutral = 400.0;
    let formate_mz = expected_precursor_mz(neutral, Some("[M+HCOO]-"), None, None);
    assert_close(
        formate_mz,
        expected_precursor_mz(neutral, Some("[M+FA-H]-"), None, None),
        1e-5,
        "[M+FA-H]- vs [M+HCOO]-",
    );
    assert_close(
        formate_mz,
        expected_precursor_mz(neutral, Some("[M+FA]-"), None, None),
        1e-5,
        "[M+FA]- vs [M+HCOO]-",
    );
    assert_close(
        formate_mz,
        neutral + 44.997_654_29 + ORACLE_ELECTRON,
        1e-5,
        "[M+FA-H]- theoretical",
    );

    let acetate_mz = expected_precursor_mz(neutral, Some("[M+Hac-H]-"), None, None);
    assert_close(
        acetate_mz,
        expected_precursor_mz(neutral, Some("[M+CH3COO]-"), None, None),
        1e-5,
        "[M+CH3COO]- vs [M+Hac-H]-",
    );
    assert_close(
        acetate_mz,
        expected_precursor_mz(neutral, Some("[M+Hac]-"), None, None),
        1e-5,
        "[M+Hac]- vs [M+Hac-H]-",
    );

    let acn_mz = expected_precursor_mz(neutral, Some("[M+ACN+H]+"), None, None);
    assert_close(
        acn_mz,
        neutral + 41.026_549_10 + ORACLE_H1 - ORACLE_ELECTRON,
        1e-5,
        "[M+ACN+H]+",
    );
}

#[test]
fn malformed_adducts_and_polarity_parse_as_expected() -> Result<(), Box<dyn std::error::Error>> {
    for bad in [
        "",
        "M+H]+",
        "[M+H",
        "[+H]+",
        "[M+H]+foo",
        "[M+Bogus]+",
        "[[M+H]]+",
    ] {
        assert!(!is_supported_adduct(bad), "should reject {bad:?}");
        assert_eq!(parse_adduct_mass_components(bad), None);
    }
    assert!(is_supported_adduct("[M+Mg]2+"));
    assert!(is_supported_adduct("[M+ACN+H]+"));

    let (multiplier, shift) =
        parse_adduct_mass_components("[2M+Na]+").ok_or("expected valid [2M+Na]+ components")?;
    assert_close(multiplier, 2.0, 1e-12, "multiplier");
    assert_close(shift, ORACLE_NA23, 1e-8, "shift");
    assert_eq!(
        parse_adduct_polarity(Some("[2M+Na]+")),
        Some(Polarity::Positive)
    );
    assert_eq!(parse_charge_value(None, Some("[2M+Na]+")), Some(1.0));

    assert_eq!(
        parse_polarity_tokens(Some("+"), None),
        Some(Polarity::Positive)
    );
    assert_eq!(
        parse_polarity_tokens(None, Some("negative")),
        Some(Polarity::Negative)
    );
    assert_eq!(parse_polarity_tokens(None, Some("neutral")), None);
    Ok(())
}

#[test]
fn multicharge_without_adduct_unbracketed_and_repeated_sign_charges() {
    for (neutral, adduct, charge, ion_mode, expected, label) in [
        (
            1000.0,
            None,
            Some("2+"),
            None,
            f64::midpoint(1000.0, 2.0 * (ORACLE_H1 - ORACLE_ELECTRON)),
            "CHARGE=2+ without ADDUCT",
        ),
        (
            1000.0,
            None,
            Some("2-"),
            Some("negative"),
            (1000.0 - 2.0 * (ORACLE_H1 - ORACLE_ELECTRON)) / 2.0,
            "CHARGE=2- negative without ADDUCT",
        ),
        (
            1000.0,
            None,
            Some("++"),
            None,
            f64::midpoint(1000.0, 2.0 * (ORACLE_H1 - ORACLE_ELECTRON)),
            "CHARGE=++ without ADDUCT",
        ),
        (
            1000.0,
            None,
            Some("2"),
            Some("positive"),
            f64::midpoint(1000.0, 2.0 * (ORACLE_H1 - ORACLE_ELECTRON)),
            "unsigned CHARGE=2 with IONMODE=positive",
        ),
        (
            1000.0,
            None,
            Some("2"),
            Some("negative"),
            (1000.0 - 2.0 * (ORACLE_H1 - ORACLE_ELECTRON)) / 2.0,
            "unsigned CHARGE=2 with IONMODE=negative",
        ),
        (
            500.0,
            Some("M+H"),
            None,
            None,
            500.0 + ORACLE_H1 - ORACLE_ELECTRON,
            "unbracketed M+H",
        ),
        (
            500.0,
            Some("M+Na"),
            None,
            None,
            500.0 + ORACLE_NA23 - ORACLE_ELECTRON,
            "unbracketed M+Na",
        ),
        (
            500.0,
            Some("M-H"),
            None,
            None,
            500.0 - ORACLE_H1 + ORACLE_ELECTRON,
            "unbracketed M-H",
        ),
        (
            500.0,
            Some("[M+Bogus]+"),
            Some("1+"),
            None,
            500.0 + ORACLE_H1 - ORACLE_ELECTRON,
            "unparsable adduct fallback applies single electron adjustment",
        ),
        (
            500.0,
            Some("[M-H]-"),
            None,
            Some("Positive"),
            500.0 - ORACLE_H1 + ORACLE_ELECTRON,
            "explicit ADDUCT sign overrides IONMODE",
        ),
        (
            400.0,
            Some("[M+FA]"),
            None,
            Some("Negative"),
            400.0 + 44.997_654_29 + ORACLE_ELECTRON,
            "[M+FA] with IONMODE=Negative resolves formate",
        ),
    ] {
        let actual = expected_precursor_mz(neutral, adduct, charge, ion_mode);
        assert_close(actual, expected, 1e-6, label);
    }
}

#[test]
fn normalize_adduct_label_and_term_masses() -> Result<(), Box<dyn std::error::Error>> {
    for (input, expected) in [
        ("", "unknown"),
        ("   ", "unknown"),
        ("[m]+", "[M]+"),
        ("[m]2+", "[M]2+"),
        ("[m]++", "[M]2+"),
        ("[m+h]", "[M+H]+"),
        ("[m+k]+", "[M+K]+"),
        ("[m+nh4]", "[M+NH4]+"),
        ("[m+na]", "[M+Na]+"),
        ("[m+2na]++", "[M+2Na]2+"),
        ("[m+2h]2+", "[M+2H]2+"),
        ("[m-h]1-", "[M-H]-"),
        ("[m-2h]--", "[M-2H]2-"),
        ("[4m-h]-", "[4M-H]-"),
        (" [M+ACN+H]+ ", "[M+ACN+H]+"),
        (" [ m + 2h ] 2+ ", "[M+2H]2+"),
        (" [ M + ACN + H ] + ", "[M+ACN+H]+"),
    ] {
        assert_eq!(normalize_adduct_label(input), expected, "input={input:?}");
    }

    assert_close(
        parse_adduct_term_mass("H").ok_or("H term mass")?,
        ORACLE_H1,
        1e-8,
        "H",
    );
    assert_close(
        parse_adduct_term_mass("2H").ok_or("2H term mass")?,
        2.0 * ORACLE_H1,
        1e-8,
        "2H",
    );
    assert_close(
        parse_adduct_term_mass("NA").ok_or("NA term mass")?,
        ORACLE_NA23,
        1e-8,
        "NA",
    );
    assert_close(
        parse_adduct_term_mass("K").ok_or("K term mass")?,
        ORACLE_K39,
        1e-8,
        "K",
    );
    assert_close(
        parse_adduct_term_mass("NH4").ok_or("NH4 term mass")?,
        ORACLE_NH4,
        1e-8,
        "NH4",
    );
    assert_eq!(parse_adduct_term_mass("0H"), None);
    assert_eq!(parse_adduct_term_mass("BogusTerm"), None);
    assert!(!is_supported_adduct("[M+M+H]+"));
    assert!(!is_supported_adduct("[M++H]+"));
    assert!(!is_supported_adduct("[0M+H]+"));
    assert!(!is_supported_adduct("[M+0H]+"));
    assert_eq!(parse_charge_value(Some("2+ and 3+"), None), Some(2.0));
    assert_eq!(parse_charge_value(Some("0"), None), None);
    assert_eq!(normalize_adduct_label("[M-H]--"), "[M-H]--");
    assert_eq!(normalize_adduct_label("[M+2H]+"), "[M+2H]+");
    assert_eq!(normalize_adduct_label("M+H]+"), "M+H]+");
    assert_eq!(normalize_adduct_label("xM+H]+"), "xM+H]+");
    assert_eq!(normalize_adduct_label("[M+H"), "[M+H");
    Ok(())
}

#[test]
fn polarity_shorthand_and_adduct_family_rank_hold() {
    assert_eq!(
        parse_polarity_tokens(None, Some("POS")),
        Some(Polarity::Positive)
    );
    assert_eq!(
        parse_polarity_tokens(None, Some("NEG")),
        Some(Polarity::Negative)
    );
    assert_eq!(
        parse_polarity_tokens(None, Some("+")),
        Some(Polarity::Positive)
    );
    assert_eq!(
        parse_polarity_tokens(None, Some("-")),
        Some(Polarity::Negative)
    );
    assert_eq!(parse_adduct_polarity(Some("M+H2O")), None);
    assert_eq!(parse_adduct_polarity(Some("M+HCOONa")), None);
    assert_eq!(
        parse_adduct_polarity(Some("M+H-H2O")),
        Some(Polarity::Positive)
    );
    assert_eq!(parse_adduct_polarity(Some("M+H")), Some(Polarity::Positive));
    assert_eq!(
        [
            AdductFamily::Protonated,
            AdductFamily::Deprotonated,
            AdductFamily::AlkaliAmmonium,
            AdductFamily::MetalComplex,
            AdductFamily::Halide,
            AdductFamily::Other,
        ]
        .map(AdductFamily::rank),
        [0, 1, 2, 3, 4, 5],
        "AdductFamily rank must preserve canonical legend ordering"
    );
    assert_eq!(
        parse_adduct_polarity(Some("M+FA")),
        Some(Polarity::Negative)
    );
}

#[test]
fn adduct_family_and_polarity_disambiguation_reject_ambiguous_or_malformed_labels()
-> Result<(), Box<dyn std::error::Error>> {
    // Neutral CH2O2 exact mass (46.0054793 Da) differs from formate anion (44.9982029 Da)
    // by ~1.007 Da; only negative mode without conflicting positive bracket selects formate.
    let fa_neutral_mass = ChemicalFormula::<u32, i32>::from_str("CH2O2")?.isotopologue_mass();
    for (adduct, ion_polarity, expected_shift, label) in [
        (
            "[M+FA]",
            None,
            fa_neutral_mass,
            "unpolarized [M+FA] uses neutral FA shift",
        ),
        (
            "[M+FA]",
            Some(Polarity::Positive),
            fa_neutral_mass,
            "positive ion polarity [M+FA] uses neutral FA shift",
        ),
        (
            "[M+FA]+",
            Some(Polarity::Negative),
            fa_neutral_mass,
            "explicit positive bracket overrides negative ion polarity",
        ),
        (
            "[M+FA]",
            Some(Polarity::Negative),
            44.997_654_29,
            "negative ion polarity disambiguates [M+FA] to formate",
        ),
    ] {
        let (mult, shift) = parse_adduct_mass_components_with_polarity(adduct, ion_polarity)
            .ok_or_else(|| format!("expected {label} to parse"))?;
        assert_close(mult, 1.0, 1e-12, label);
        assert_close(shift, expected_shift, 1e-5, label);
    }

    assert_eq!(
        AdductFamily::from_label("[2M+H]+"),
        AdductFamily::Protonated,
        "dimer protonated adduct should remain Protonated"
    );
    assert_eq!(
        AdductFamily::from_label("[M+H-NH3]+"),
        AdductFamily::Protonated,
        "recognized neutral loss -NH3 must preserve Protonated family"
    );
    for label in [
        "[M+H-FOO]+",
        "[X+H]+",
        "[2X+H]+",
        "[M+M+H]+",
        "[-M+H]+",
        "[M+H+Na]2+",
        "[M+H-H]+",
        "[M+Na-H]+",
    ] {
        assert_eq!(
            AdductFamily::from_label(label),
            AdductFamily::Other,
            "{label} should classify as Other"
        );
    }
    Ok(())
}
