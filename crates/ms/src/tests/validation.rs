// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Exhaustive Cartesian-product oracle equivalence, conservation, and adduct grammar tests.

use crate::{Adduct, Element, Formula, Tolerance, annotate_spectrum};

fn parse_formula(text: &str) -> Result<Formula, String> {
    text.parse().map_err(|err| format!("{text}: {err}"))
}

fn enumerate_brute_force(precursor: &Formula, charge: i32, mz: f64, tol: Tolerance) -> Vec<String> {
    let window = tol.at(mz);
    let elems = [Element::C, Element::H, Element::N, Element::O, Element::S];
    let [c_max, h_max, n_max, o_max, s_max] = elems.map(|e| precursor.count(e));
    let mut out = Vec::new();
    for c in 0..=c_max {
        for h in 0..=h_max {
            for n in 0..=n_max {
                for o in 0..=o_max {
                    for s in 0..=s_max {
                        let mut f = Formula::empty();
                        f.set(Element::C, c);
                        f.set(Element::H, h);
                        f.set(Element::N, n);
                        f.set(Element::O, o);
                        f.set(Element::S, s);
                        if f.is_empty() || f.twice_rdbe() < -1 {
                            continue;
                        }
                        if let Some(cand_mz) = f.ion_mz(charge)
                            && (cand_mz - mz).abs() <= window
                        {
                            out.push(f.to_string());
                        }
                    }
                }
            }
        }
    }
    out.sort_unstable();
    out
}

#[test]
fn pruned_annotate_spectrum_matches_exhaustive_cartesian_oracle() -> Result<(), String> {
    let precursor = parse_formula("C6H11N2O2S")?;
    let tol = Tolerance {
        ppm: 25.0,
        da: 0.01,
    };
    let peaks = [
        (175.0536, 100.0),
        (130.0485, 80.0),
        (114.0550, 60.0),
        (84.0444, 40.0),
        (56.0495, 25.0),
    ];
    let annotated = annotate_spectrum(&precursor, 1, &peaks, tol);
    for (peak, &(mz, _)) in annotated.peaks.iter().zip(&peaks) {
        let mut got: Vec<String> = peak
            .candidates
            .iter()
            .map(|c| c.formula.to_string())
            .collect();
        got.sort_unstable();
        let want = enumerate_brute_force(&precursor, 1, mz, tol);
        assert_eq!(
            got, want,
            "pruned candidates diverged from exhaustive oracle at m/z={mz}"
        );
    }
    Ok(())
}

#[test]
fn adduct_mass_conservation_and_integer_twice_rdbe_hold() -> Result<(), String> {
    let caffeine = parse_formula("C8H10N4O2")?;
    assert_eq!(
        caffeine.twice_rdbe(),
        12,
        "neutral caffeine has RDBE = 6 (twice_rdbe = 12, even)"
    );
    let pos_adduct: Adduct = "[M+H]+".parse()?;
    let pos_ion = pos_adduct
        .ion_formula(&caffeine)
        .ok_or("[M+H]+ ion missing")?;
    assert_eq!(
        pos_ion.twice_rdbe(),
        11,
        "protonated even-electron caffeine ion has odd twice_rdbe = 11"
    );
    let expected_mz = pos_ion.monoisotopic_mass() - crate::ELECTRON_MASS;
    let got_mz = pos_adduct.ion_mz(&caffeine).ok_or("ion m/z missing")?;
    assert!(
        (got_mz - expected_mz).abs() < 1e-12,
        "ion mass conservation violated: got={got_mz} expected={expected_mz}"
    );
    Ok(())
}

#[test]
fn adduct_parser_rejects_mixed_sign_charge_suffixes() -> Result<(), String> {
    for bad in ["[M+H]-+", "[M+H]+-", "[M+H]2+-", "[M+H]++-"] {
        assert!(
            bad.parse::<Adduct>().is_err(),
            "mixed-sign adduct `{bad}` must be rejected"
        );
    }
    let doubled: Adduct = "[M+H]--".parse()?;
    assert_eq!(doubled.charge, -2, "uniform `--` suffix denotes charge -2");
    Ok(())
}

#[test]
fn formula_covers_all_elements_whitespace_overflow_and_large_rdbe() -> Result<(), String> {
    // All 15 supported elements plus ASCII and Unicode whitespace.
    let all: Formula = "\u{00A0} C2 H4 B Br Cl F I K N Na O P S Se Si \u{00A0}"
        .parse()
        .map_err(|e| format!("{e}"))?;
    assert_eq!(all.count(Element::B), 1, "B count");
    assert_eq!(all.count(Element::Br), 1, "Br count");
    assert_eq!(all.count(Element::Cl), 1, "Cl count");
    assert_eq!(all.count(Element::F), 1, "F count");
    assert_eq!(all.count(Element::I), 1, "I count");
    assert_eq!(all.count(Element::K), 1, "K count");
    assert_eq!(all.count(Element::Na), 1, "Na count");
    assert_eq!(all.count(Element::P), 1, "P count");
    assert_eq!(all.count(Element::Se), 1, "Se count");
    assert_eq!(all.count(Element::Si), 1, "Si count");

    // Digit overflow and repeated-element sum overflow.
    assert!(
        "C99999999999999999999".parse::<Formula>().is_err(),
        "digit overflow must fail"
    );
    assert!(
        "C2147483648C2147483648".parse::<Formula>().is_err(),
        "sum overflow must fail"
    );

    // Trigger i64_to_f64_exact large-magnitude branch (|twice_rdbe| > i32::MAX).
    let mut huge = Formula::empty();
    huge.set(Element::C, 2_000_000_000);
    assert!(huge.rdbe() > 1e9, "huge carbon formula RDBE must be > 1e9");
    let mut huge_h = Formula::empty();
    huge_h.set(Element::H, 3_000_000_000);
    assert!(
        huge_h.rdbe() < -1e9,
        "huge hydrogen formula RDBE must be < -1e9"
    );
    Ok(())
}

#[test]
fn annotate_and_adduct_edge_paths() -> Result<(), String> {
    let tol = Tolerance {
        ppm: 25.0,
        da: 0.01,
    };
    let empty = Formula::empty();
    assert!(
        annotate_spectrum(&empty, 1, &[(100.0, 10.0)], tol)
            .peaks
            .iter()
            .all(|p| p.candidates.is_empty()),
        "empty precursor yields no candidates"
    );
    let caffeine = parse_formula("C8H10N4O2")?;
    assert!(
        annotate_spectrum(&caffeine, 0, &[(100.0, 10.0)], tol)
            .peaks
            .iter()
            .all(|p| p.candidates.is_empty()),
        "zero charge yields no candidates"
    );
    assert!(
        annotate_spectrum(&caffeine, 1, &[], tol).peaks.is_empty(),
        "empty peaks yield empty annotation"
    );
    let neg_ann = annotate_spectrum(
        &parse_formula("C2H4O2")?,
        -1,
        &[(-1.0, 1.0), (f64::NAN, 1.0), (59.0138, 100.0)],
        tol,
    );
    assert_eq!(
        neg_ann.peaks.len(),
        3,
        "non-positive/NaN peaks still tracked"
    );

    // Ambiguous peak matching multiple sub-formulas exercises Slot::Many.
    let ambig = parse_formula("C6H12N2O2")?;
    let wide = Tolerance {
        ppm: 500.0,
        da: 0.05,
    };
    let unique = crate::unique_even_electron_peaks(&ambig, 1, &[84.05, 500.0], wide);
    assert!(
        unique.len() <= 2,
        "unique_even_electron_peaks must stay bounded"
    );
    assert!(
        crate::unique_even_electron_peaks(&ambig, 0, &[84.05], wide).is_empty(),
        "charge=0 yields no unique peaks"
    );
    assert!(
        crate::unique_even_electron_peaks(&ambig, 1, &[f64::NAN], wide).is_empty(),
        "non-finite peak m/z yields no windows"
    );
    let nan_int = annotate_spectrum(&ambig, 1, &[(f64::NAN, f64::NAN)], wide);
    assert_eq!(
        nan_int.peaks.first().map(|p| p.intensity.to_bits()),
        Some(0.0_f64.to_bits()),
        "non-finite intensity must normalize to 0.0"
    );

    // Zero multimer and missing-atom adduct edge cases.
    assert!("0M+H".parse::<Adduct>().is_err(), "0M+H must be rejected");
    let water_loss: Adduct = "[M-H2O]+".parse()?;
    assert!(
        water_loss.ion_formula(&parse_formula("C2H4")?).is_none(),
        "losing missing O must return None"
    );
    Ok(())
}
