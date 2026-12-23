// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use std::str::FromStr;

use molecular_formulas::prelude::*;

use super::assert_close;
use crate::adduct::parse::{
    parse_adduct_mass_components, parse_adduct_mass_components_with_polarity,
    parse_adduct_term_mass, parse_charge_value, parse_polarity_tokens,
};

// Independent AME2012 isotope masses and the CODATA 2018 electron mass for test oracle checks.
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
        Some(Polarity::Negative),
        "M+FA should infer negative polarity"
    );
    for (adduct, expected_polarity) in [
        ("2M+FA", Some(Polarity::Negative)),
        ("M+FA-CO", Some(Polarity::Negative)),
        ("M+2FA", Some(Polarity::Negative)),
        ("M+TFA", Some(Polarity::Negative)),
        ("M-H-H2O", Some(Polarity::Negative)),
        ("M+Na-2H", Some(Polarity::Negative)),
        ("M+Mg-H", Some(Polarity::Positive)),
    ] {
        assert_eq!(
            parse_adduct_polarity(Some(adduct)),
            expected_polarity,
            "unbracketed polarity for {adduct}"
        );
    }
}

#[test]
fn composite_negative_acid_shorthand_adducts_deprotonate_by_charge_balance()
-> Result<(), Box<dyn std::error::Error>> {
    let formula_mass = |f: &str| -> Result<f64, Box<dyn std::error::Error>> {
        Ok(ChemicalFormula::<u32, i32>::from_str(f)?.isotopologue_mass())
    };
    let fa_mass = formula_mass("CH2O2")?;
    let hcoo_mass = formula_mass("CHO2")?;
    let acetate_mass = formula_mass("C2H3O2")?;
    let tfa_anion_mass = formula_mass("C2F3O2")?;
    let monoxide_mass = formula_mass("CO")?;
    let dioxide_mass = formula_mass("CO2")?;
    let water_mass = formula_mass("H2O")?;
    let ethylene_mass = formula_mass("C2H4")?;
    let ammonia_mass = formula_mass("NH3")?;
    let methanol_mass = formula_mass("CH4O")?;
    let oxygen_mass = formula_mass("O")?;
    let neutral = 300.0;
    let e = ORACLE_ELECTRON;

    for (adduct, expected_mz) in [
        ("[2M+FA]-", 2.0 * neutral + hcoo_mass + e),
        ("[M+FA-CO]-", neutral + hcoo_mass - monoxide_mass + e),
        ("[M+FA-CO2]-", neutral + hcoo_mass - dioxide_mass + e),
        ("[M+FA+O]-", neutral + hcoo_mass + oxygen_mass + e),
        ("[2M+FA+O]-", 2.0 * neutral + hcoo_mass + oxygen_mass + e),
        ("[M+FA-H2O]-", neutral + hcoo_mass - water_mass + e),
        (
            "[2M+FA-2H2O]-",
            2.0 * neutral + hcoo_mass - 2.0 * water_mass + e,
        ),
        ("[M+FA-3H2O]-", neutral + hcoo_mass - 3.0 * water_mass + e),
        ("[M+FA-4H2O]-", neutral + hcoo_mass - 4.0 * water_mass + e),
        ("[M+FA-C2H4]-", neutral + hcoo_mass - ethylene_mass + e),
        ("[M+FA-NH3]-", neutral + hcoo_mass - ammonia_mass + e),
        ("[M+FA+MeOH]-", neutral + hcoo_mass + methanol_mass + e),
        (
            "[2M+FA+MeOH]-",
            2.0 * neutral + hcoo_mass + methanol_mass + e,
        ),
        ("[2M+FA-CO]-", 2.0 * neutral + hcoo_mass - monoxide_mass + e),
        ("[2M+FA-CO2]-", 2.0 * neutral + hcoo_mass - dioxide_mass + e),
        ("[M+2FA]-", neutral + fa_mass + hcoo_mass + e),
        (
            "[M+2FA]2-",
            f64::midpoint(neutral + 2.0 * hcoo_mass, 2.0 * e),
        ),
        ("[M+Hac-H2O]-", neutral + acetate_mass - water_mass + e),
        ("[2M+Hac]-", 2.0 * neutral + acetate_mass + e),
        (
            "[M+2Hac]-",
            neutral + formula_mass("C2H4O2")? + acetate_mass + e,
        ),
        ("[M+TFA]-", neutral + tfa_anion_mass + e),
        ("[2M+TFA]-", 2.0 * neutral + tfa_anion_mass + e),
        ("[M+HCOOH-CO]-", neutral + hcoo_mass - monoxide_mass + e),
        ("[M+CH3COOH-H2O]-", neutral + acetate_mass - water_mass + e),
    ] {
        let actual = expected_precursor_mz(neutral, Some(adduct), None, None);
        assert_close(actual, expected_mz, 1e-5, adduct);
    }
    Ok(())
}

#[test]
fn acid_shorthand_charge_context_and_guardrails() -> Result<(), Box<dyn std::error::Error>> {
    let formula_mass = |f: &str| -> Result<f64, Box<dyn std::error::Error>> {
        Ok(ChemicalFormula::<u32, i32>::from_str(f)?.isotopologue_mass())
    };
    let fa_mass = formula_mass("CH2O2")?;
    let hcoo_mass = formula_mass("CHO2")?;
    let tfa_anion_mass = formula_mass("C2F3O2")?;
    let sodium_mass = formula_mass("Na")?;
    let chloride_mass = formula_mass("Cl")?;
    let neutral = 300.0;
    let e = ORACLE_ELECTRON;

    for (adduct, charge, ion_mode, expected_mz) in [
        (
            "[M+2FA]",
            Some("1-"),
            Some("Negative"),
            neutral + fa_mass + hcoo_mass + e,
        ),
        (
            "[M+2FA]",
            Some("2-"),
            Some("Negative"),
            f64::midpoint(neutral + 2.0 * hcoo_mass, 2.0 * e),
        ),
        ("[M+FA-H]-", None, None, neutral + hcoo_mass + e),
        ("[2M+FA-H]-", None, None, 2.0 * neutral + hcoo_mass + e),
        ("[M+2FA-H]-", None, None, neutral + fa_mass + hcoo_mass + e),
        (
            "[M+FA+Cl]-",
            None,
            None,
            neutral + fa_mass + chloride_mass + e,
        ),
        (
            "[M+FA+HCOO]-",
            None,
            None,
            neutral + fa_mass + hcoo_mass + e,
        ),
        (
            "[M+FA+Na-2H]-",
            None,
            None,
            neutral + fa_mass + sodium_mass - 2.0 * ORACLE_H1 + e,
        ),
        (
            "[M+FA-2H]2-",
            None,
            None,
            f64::midpoint(neutral + fa_mass - 2.0 * ORACLE_H1, 2.0 * e),
        ),
        ("[M+TFA-H]-", None, None, neutral + tfa_anion_mass + e),
        ("[M+FA]+", None, Some("Negative"), neutral + fa_mass - e),
        ("[M+FA]", None, None, neutral + fa_mass),
    ] {
        let actual = expected_precursor_mz(neutral, Some(adduct), charge, ion_mode);
        assert_close(actual, expected_mz, 1e-5, adduct);
    }
    Ok(())
}

#[test]
fn single_magnesium_adducts_match_exact_iupac_mz() -> Result<(), Box<dyn std::error::Error>> {
    let mg_mass = 23.985_041_7_f64;
    let fa_mass = ChemicalFormula::<u32, i32>::from_str("CH2O2")?.isotopologue_mass();
    let meoh_mass = ChemicalFormula::<u32, i32>::from_str("CH4O")?.isotopologue_mass();
    let c2h4_mass = ChemicalFormula::<u32, i32>::from_str("C2H4")?.isotopologue_mass();
    let h2o_mass = ChemicalFormula::<u32, i32>::from_str("H2O")?.isotopologue_mass();
    let co_mass = ChemicalFormula::<u32, i32>::from_str("CO")?.isotopologue_mass();
    let o_mass = ChemicalFormula::<u32, i32>::from_str("O")?.isotopologue_mass();

    for (formula, adduct, expected_mz) in [
        (
            "C8H12N4O4",
            "[2M+Mg+MeOH-H]+",
            2.0 * ChemicalFormula::<u32, i32>::from_str("C8H12N4O4")?.isotopologue_mass()
                + mg_mass
                + meoh_mass
                - ORACLE_H1
                - ORACLE_ELECTRON,
        ),
        (
            "C18H20N2O3S",
            "[M+Mg+FA-H]+",
            ChemicalFormula::<u32, i32>::from_str("C18H20N2O3S")?.isotopologue_mass()
                + mg_mass
                + fa_mass
                - ORACLE_H1
                - ORACLE_ELECTRON,
        ),
        (
            "C19H21NO5",
            "[M-C2H4+Mg-H]+",
            ChemicalFormula::<u32, i32>::from_str("C19H21NO5")?.isotopologue_mass() - c2h4_mass
                + mg_mass
                - ORACLE_H1
                - ORACLE_ELECTRON,
        ),
        (
            "C26H31N3O5",
            "[M-2H2O+Mg-H]+",
            ChemicalFormula::<u32, i32>::from_str("C26H31N3O5")?.isotopologue_mass()
                - 2.0 * h2o_mass
                + mg_mass
                - ORACLE_H1
                - ORACLE_ELECTRON,
        ),
        (
            "C23H25ClN2O",
            "[M-CO+Mg-H]+",
            ChemicalFormula::<u32, i32>::from_str("C23H25ClN2O")?.isotopologue_mass() - co_mass
                + mg_mass
                - ORACLE_H1
                - ORACLE_ELECTRON,
        ),
        (
            "C18H16N2S",
            "[2M+Mg+O]2+",
            (2.0 * ChemicalFormula::<u32, i32>::from_str("C18H16N2S")?.isotopologue_mass()
                + mg_mass
                + o_mass
                - 2.0 * ORACLE_ELECTRON)
                / 2.0,
        ),
        (
            "C15H8BrClO2",
            "[M+Mg+O]2+",
            (ChemicalFormula::<u32, i32>::from_str("C15H8BrClO2")?.isotopologue_mass()
                + mg_mass
                + o_mass
                - 2.0 * ORACLE_ELECTRON)
                / 2.0,
        ),
    ] {
        let neutral = ChemicalFormula::<u32, i32>::from_str(formula)?.isotopologue_mass();
        let actual = expected_precursor_mz(neutral, Some(adduct), None, None);
        assert_close(actual, expected_mz, 1e-5, adduct);
    }
    Ok(())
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

    // Metal/halide/hydroxide terms and negative-mode shorthand acid + anion combinations.
    assert_eq!(
        AdductFamily::from_label("[M+Fe]2+"),
        AdductFamily::MetalComplex,
        "iron adduct classifies as MetalComplex"
    );
    assert_eq!(
        AdductFamily::from_label("[M+Br]-"),
        AdductFamily::Halide,
        "bromide adduct classifies as Halide"
    );
    assert_eq!(
        AdductFamily::from_label("[M-Na]+"),
        AdductFamily::Other,
        "loss of Na must not classify as AlkaliAmmonium"
    );
    assert_eq!(
        AdductFamily::from_label("[M+H+H2O]+"),
        AdductFamily::Other,
        "addition of H2O must not be ignored as a neutral loss"
    );
    for (adduct, pol, expected_shift) in [
        ("[M+Fe]2+", Some(Polarity::Positive), 55.934_937_5),
        ("[M+Br]-", Some(Polarity::Negative), 78.918_337_1),
        ("[M+OH]-", Some(Polarity::Negative), 17.002_739_65),
        (
            "[M+FA+Br]-",
            Some(Polarity::Negative),
            fa_neutral_mass + 78.918_337_1,
        ),
        (
            "[M+FA+OH]-",
            Some(Polarity::Negative),
            fa_neutral_mass + 17.002_739_65,
        ),
    ] {
        let (_, shift) = parse_adduct_mass_components_with_polarity(adduct, pol)
            .ok_or_else(|| format!("expected {adduct} to parse"))?;
        assert_close(shift, expected_shift, 1e-4, adduct);
    }
    Ok(())
}

#[test]
fn zero_digit_charge_tokens_defer_to_adduct_and_bare_m_preserves_polarity() {
    assert_eq!(
        parse_charge_value(Some("0+"), Some("[M+2H]2+")),
        Some(2.0),
        "CHARGE=0+ must fall back to explicit [M+2H]2+ charge"
    );
    assert_eq!(
        parse_charge_value(Some("0-"), None),
        None,
        "CHARGE=0- without adduct charge must remain None"
    );
    assert_close(
        expected_precursor_mz(500.0, Some("[M+2H]2+"), Some("0+"), None),
        expected_precursor_mz(500.0, Some("[M+2H]2+"), Some("2+"), None),
        1e-9,
        "CHARGE=0+ [M+2H]2+ matches CHARGE=2+",
    );
    assert_close(
        expected_precursor_mz(500.0, Some("[M+2FA]2-"), Some("0-"), None),
        expected_precursor_mz(500.0, Some("[M+2FA]2-"), Some("2-"), None),
        1e-9,
        "CHARGE=0- [M+2FA]2- matches CHARGE=2-",
    );
    assert_eq!(normalize_adduct_label("[m]-"), "[M]-");
    assert_eq!(normalize_adduct_label("[M]"), "[M]");
    assert_eq!(normalize_adduct_label("M"), "M");
}
