// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use super::assert_close;
use crate::recalibration::calibration::recalibrate_fragment_mz;
use crate::{CalibrationModel, Peak, ShrinkageLambda, recalibrate_fragments};

#[test]
fn calibration_model_and_shrinkage_lambda_validation() {
    assert!(!CalibrationModel::None.is_active());
    assert_eq!(CalibrationModel::None.lambda(), None);

    let orb = CalibrationModel::orbitrap(0.75);
    assert!(orb.is_active());
    assert_eq!(orb.lambda(), Some(0.75));

    let tof = CalibrationModel::tof(0.5);
    assert!(tof.is_active());
    assert_eq!(tof.lambda(), Some(0.5));
    assert_eq!(tof.with_lambda(ShrinkageLambda::FULL).lambda(), Some(1.0));

    assert_eq!(ShrinkageLambda::clamped(2.0).get(), 1.0);
    assert_eq!(ShrinkageLambda::clamped(-0.5).get(), 0.0);
    assert_eq!(ShrinkageLambda::clamped(f64::NAN).get(), 0.0);
}

#[test]
fn tof_and_orbitrap_fragment_corrections() {
    let mut tof_frags = vec![Peak::new(100.0, 1000.0), Peak::new(250.0, 500.0)];
    recalibrate_fragments(&mut tof_frags, 500.0, 500.012, CalibrationModel::tof(0.5));
    assert_close(tof_frags[0].mz, 99.994, 1e-10, "tof 0");
    assert_close(tof_frags[1].mz, 249.994, 1e-10, "tof 1");
    assert_close(tof_frags[0].intensity, 1000.0, 1e-12, "intensity kept");

    let mut orb_frags = vec![
        Peak::new(200.0, 1000.0),
        Peak::new(400.0, 500.0),
        Peak::new(500.005, 100.0),
    ];
    recalibrate_fragments(
        &mut orb_frags,
        500.0,
        500.005,
        CalibrationModel::orbitrap(1.0),
    );
    assert_close(orb_frags[0].mz, 200.0 / 1.000_01, 1e-12, "orbitrap 0");
    assert_close(orb_frags[1].mz, 400.0 / 1.000_01, 1e-12, "orbitrap 1");
    assert_close(orb_frags[2].mz, 500.0, 1e-12, "orbitrap precursor exact");
}

#[test]
fn edge_cases_non_finite_negligible_error_and_clamping() {
    let original = vec![Peak::new(100.0, 1000.0)];
    for (ms1, ms2, model) in [
        (500.0, 500.012, CalibrationModel::None),
        (500.0, 500.012, CalibrationModel::tof(0.0)),
        (f64::NAN, 500.0, CalibrationModel::tof(1.0)),
        (500.0, f64::NAN, CalibrationModel::tof(1.0)),
        (500.0, f64::INFINITY, CalibrationModel::tof(1.0)),
        (0.0, 500.0, CalibrationModel::tof(1.0)),
        (-500.0, 500.0, CalibrationModel::orbitrap(1.0)),
        (500.0, 500.0 + 1e-15, CalibrationModel::tof(1.0)),
        (500.0, 500.0 + 1e-14, CalibrationModel::orbitrap(1.0)),
    ] {
        let mut copy = original.clone();
        recalibrate_fragments(&mut copy, ms1, ms2, model);
        assert_eq!(copy, original);
    }

    let mut clamped = original.clone();
    recalibrate_fragments(&mut clamped, 500.0, 500.01, CalibrationModel::tof(2.0));
    let mut full = original;
    recalibrate_fragments(&mut full, 500.0, 500.01, CalibrationModel::tof(1.0));
    assert_eq!(clamped, full);

    assert_close(
        recalibrate_fragment_mz(250.5, f64::NAN, 500.0, CalibrationModel::tof(1.0)),
        250.5,
        1e-12,
        "nan delta",
    );
    assert_close(
        recalibrate_fragment_mz(250.5, 0.01, 500.0, CalibrationModel::orbitrap(f64::NAN)),
        250.5,
        1e-12,
        "nan lambda",
    );
    assert_close(
        recalibrate_fragment_mz(-10.0, 0.01, 500.0, CalibrationModel::tof(1.0)),
        -10.0,
        1e-12,
        "tof ignores non-positive mz",
    );
    assert_close(
        recalibrate_fragment_mz(10.0, 50.0, 500.0, CalibrationModel::tof(1.0)),
        10.0,
        1e-12,
        "tof refuses negative shifted mz",
    );
}

#[test]
fn lambda_monotonicity_and_orbitrap_self_calibration_invariant() {
    let ms1 = 500.0;
    let ms2 = 500.025;
    let mut prev_tof_shift = 0.0;
    let mut prev_orb_shift = 0.0;
    for lambda in [0.0, 0.25, 0.5, 0.75, 1.0] {
        for model in [
            CalibrationModel::tof(lambda),
            CalibrationModel::orbitrap(lambda),
        ] {
            let mut frags = vec![Peak::new(250.0, 100.0), Peak::new(ms2, 500.0)];
            recalibrate_fragments(&mut frags, ms1, ms2, model);
            let shift = (250.0 - frags[0].mz).abs();
            let prev = if matches!(model, CalibrationModel::TOFDa { .. }) {
                &mut prev_tof_shift
            } else {
                &mut prev_orb_shift
            };
            assert!(
                shift >= *prev - 1e-12 || lambda == 0.0,
                "shift must grow with lambda={lambda}"
            );
            *prev = shift;
            if (lambda - 1.0).abs() < 1e-12 {
                assert_close(
                    frags[1].mz,
                    ms1,
                    1e-12,
                    "exact self-calibration at lambda=1",
                );
            }
        }
    }
}

#[test]
fn shrinkage_closest_peak_and_edge_guards() {
    use crate::recalibration::calibration::recalibrate_fragment_mz;
    use crate::recalibration::parsing::closest_ms2_precursor_mz;

    assert_eq!(
        CalibrationModel::None.shrinkage(),
        None,
        "None model has no shrinkage"
    );
    assert_eq!(
        CalibrationModel::tof(0.4)
            .shrinkage()
            .map(ShrinkageLambda::get),
        Some(0.4),
        "TOF model exposes shrinkage lambda"
    );
    assert_eq!(
        CalibrationModel::orbitrap(0.8)
            .shrinkage()
            .map(ShrinkageLambda::get),
        Some(0.8),
        "Orbitrap model exposes shrinkage lambda"
    );

    assert_eq!(
        closest_ms2_precursor_mz([500.005], 0.0),
        None,
        "non-positive pepmass yields None"
    );
    assert_eq!(
        closest_ms2_precursor_mz([500.010, 500.002, 500.008], 500.0),
        Some(500.002),
        "selects strictly closest MS2 peak within tolerance"
    );
    assert_eq!(
        closest_ms2_precursor_mz([100.015], 100.0),
        None,
        "within 0.02 Da but > 100 ppm must be rejected"
    );

    let tof = CalibrationModel::tof(1.0);
    let orb = CalibrationModel::orbitrap(1.0);
    assert!(
        recalibrate_fragment_mz(f64::NAN, 0.01, 500.0, tof).is_nan(),
        "NaN mz returned unchanged"
    );
    assert_eq!(
        recalibrate_fragment_mz(100.0, f64::INFINITY, 500.0, tof),
        100.0,
        "non-finite delta leaves mz unchanged"
    );
    assert_eq!(
        recalibrate_fragment_mz(100.0, 0.01, 0.0, orb),
        100.0,
        "non-positive pepmass leaves Orbitrap mz unchanged"
    );
    assert_eq!(
        recalibrate_fragment_mz(0.001, 0.01, 500.0, tof),
        0.001,
        "correction yielding non-positive mz falls back to input"
    );
}
