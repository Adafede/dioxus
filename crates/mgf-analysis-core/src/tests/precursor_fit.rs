// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use super::assert_close;
use crate::{AdductFamily, PlotPoint, cross_validated_precursor_fit};

fn point(mz: f64, ppm: f64) -> PlotPoint {
    PlotPoint {
        adduct_family: AdductFamily::Protonated,
        pepmass_header: mz,
        ms2_precursor_peak: None,
        signed_error_da: ppm * mz * 1e-6,
        signed_error_ppm: ppm,
        expected_mass: None,
    }
}

#[test]
fn too_few_spectra_or_folds_give_no_estimate() {
    let points: Vec<PlotPoint> = (0..9).map(|i| point(100.0 + f64::from(i), 1.0)).collect();
    assert!(
        cross_validated_precursor_fit(&points, 2).is_none(),
        "9 < 2 * 5"
    );
    assert!(
        cross_validated_precursor_fit(&points, 1).is_none(),
        "one fold"
    );
    let flat: Vec<PlotPoint> = (0..20).map(|_| point(300.0, 2.0)).collect();
    assert!(
        cross_validated_precursor_fit(&flat, 2).is_none(),
        "a single m/z value cannot fix a slope"
    );
}

#[test]
fn outliers_do_not_move_the_held_out_error() {
    // Constant +4 ppm bias with every tenth spectrum misassigned by 200 ppm.
    let points: Vec<PlotPoint> = (0..100)
        .map(|i| {
            let ppm = if i % 10 == 3 { 200.0 } else { 4.0 };
            point(150.0 + 9.0 * f64::from(i), ppm)
        })
        .collect();
    let Some(result) = cross_validated_precursor_fit(&points, 5) else {
        unreachable!("100 spectra in 5 folds");
    };
    assert_eq!((result.spectra, result.folds), (100, 5));
    assert_close(result.before_median_abs_ppm, 4.0, 1e-9, "before");
    assert_close(result.held_out_median_abs_ppm, 0.0, 1e-9, "held-out");
    assert_close(result.fit.predict(500.0), 4.0, 1e-9, "fit");
}

#[test]
fn pure_noise_is_not_improved_on_held_out_spectra() {
    // Alternating ±1 ppm with no trend: a fitted line cannot beat 1 ppm.
    let points: Vec<PlotPoint> = (0..60)
        .map(|i| point(200.0 + f64::from(i), if i % 2 == 0 { 1.0 } else { -1.0 }))
        .collect();
    let Some(result) = cross_validated_precursor_fit(&points, 3) else {
        unreachable!("60 spectra in 3 folds");
    };
    assert!(
        result.held_out_median_abs_ppm >= result.before_median_abs_ppm - 1e-9,
        "held-out {result:?}"
    );
}
