// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use super::assert_close;
use crate::diagnostics::model::RecalibrationMeasurement;
use crate::metrics::{ErrorMeasurement, PlotPoint};
use crate::{
    AdductFamily, CalibrationModel, PrecursorStats, RecalibrationStats,
    compute_recalibration_diagnostics,
};

#[test]
fn diagnostics_accumulator_mean_rms_max_and_improvements() {
    let mut diag = RecalibrationStats::new();
    assert_eq!(diag.sample_count, 0);
    assert_eq!(diag.total_count, 0);

    diag.push_error(10.0, 5.0, 0.05, 0.025, Some("protonated"), 100);
    diag.push_error(-20.0, -10.0, -0.1, -0.05, Some("deprotonated"), 100);
    // Non-finite errors must be ignored without incrementing total_count or vectors.
    diag.push_error(f64::NAN, 1.0, 0.0, 0.0, Some("protonated"), 100);
    diag.push_error(1.0, f64::INFINITY, 0.0, 0.0, Some("protonated"), 100);
    diag.compute_statistics();

    assert_eq!(diag.total_count, 2);
    assert_eq!(diag.sample_count, 2);
    assert_close(diag.mean_error_ppm_before, -5.0, 1e-6, "mean before");
    assert_close(diag.mean_error_ppm_after, -2.5, 1e-6, "mean after");
    assert_close(diag.mae_error_ppm_before, 15.0, 1e-6, "mae before");
    assert_close(diag.mae_error_ppm_after, 7.5, 1e-6, "mae after");
    assert_close(
        diag.rms_error_ppm_before,
        (250.0_f64).sqrt(),
        1e-6,
        "rms before",
    );
    assert_close(
        diag.rms_error_ppm_after,
        (62.5_f64).sqrt(),
        1e-6,
        "rms after",
    );
    assert_close(diag.max_abs_error_ppm_before, 20.0, 1e-6, "max before");
    assert_close(diag.max_abs_error_ppm_after, 10.0, 1e-6, "max after");
    assert!(diag.mean_error_improvement_ppm() > 0.0);
    assert_eq!(diag.error_by_adduct_before.len(), 2);
}

#[test]
fn push_measurement_keeps_parallel_series_synchronized_and_tracks_stream_max() {
    let mut diag = RecalibrationStats::new();
    for i in 1..=25u32 {
        let v = f64::from(i);
        diag.push_measurement(RecalibrationMeasurement {
            error_ppm_ms1: v,
            error_ppm_before: if i == 1 { 250.0 } else { v * 3.0 },
            error_ppm_after: v * 4.0,
            error_da_ms1: v * 5.0,
            error_da_before: v * 7.0,
            error_da_after: v * 8.0,
            adduct_family: Some("protonated"),
            max_samples: 5,
        });
    }
    diag.compute_statistics();
    assert_eq!(diag.sample_count, 5);
    assert_eq!(diag.total_count, 25);
    assert_close(diag.max_abs_error_ppm_before, 250.0, 1e-9, "stream max");
    for idx in 0..diag.sample_count {
        let base = diag.error_ppm_ms1[idx];
        assert_close(diag.error_da_ms1[idx], base * 5.0, 1e-9, "da_ms1");
        assert_close(diag.error_da_before[idx], base * 7.0, 1e-9, "da_before");
        assert_close(diag.error_da_after[idx], base * 8.0, 1e-9, "da_after");
    }
}

fn sample_measurement(
    pepmass_header: f64,
    ms2_precursor_peak: Option<f64>,
    calculated_mass: Option<f64>,
    expected_mass: Option<f64>,
) -> ErrorMeasurement<'static> {
    ErrorMeasurement {
        abs_error_da: 0.01,
        abs_ppm: 20.0,
        adduct_family: AdductFamily::Protonated,
        ppm_error: 20.0,
        signed_error_da: 0.01,
        pepmass_header,
        ms2_precursor_peak,
        smiles: None,
        calculated_mass,
        expected_mass,
        adduct: None,
        formula: None,
    }
}

#[test]
fn compute_recalibration_diagnostics_pins_none_and_tof_improvement()
-> Result<(), Box<dyn std::error::Error>> {
    let mut metrics = PrecursorStats::default();
    metrics.record_error(sample_measurement(
        500.0,
        Some(500.01),
        Some(500.0),
        Some(500.0),
    ));
    metrics.record_error(sample_measurement(600.0, Some(600.01), None, None));

    assert!(compute_recalibration_diagnostics(&metrics, CalibrationModel::None).is_none());

    let diag = compute_recalibration_diagnostics(&metrics, CalibrationModel::tof(1.0))
        .ok_or("expected TOF diagnostics")?;
    assert_eq!(diag.total_count, 1);
    assert_eq!(
        diag.error_by_adduct_before.get("Protonated").map(Vec::len),
        Some(1)
    );
    assert_close(diag.mae_error_ppm_before, 20.0, 1e-6, "mae before");
    assert_close(diag.mae_error_ppm_after, 0.0, 1e-9, "mae after");
    assert_close(diag.mean_error_improvement_ppm(), 20.0, 1e-6, "improvement");
    assert_eq!(diag.error_da_ms1, vec![0.0]);
    assert_eq!(diag.error_ppm_ms1, vec![0.0]);

    let mut ms1_shifted = PrecursorStats::default();
    ms1_shifted.record_error(sample_measurement(
        500.01,
        Some(500.02),
        Some(500.0),
        Some(500.0),
    ));
    let diag_ms1 = compute_recalibration_diagnostics(&ms1_shifted, CalibrationModel::tof(1.0))
        .ok_or("expected diagnostics for shifted MS1")?;
    assert_close(diag_ms1.error_da_ms1[0], 0.01, 1e-9, "ms1 delta Da");
    assert_close(diag_ms1.error_ppm_ms1[0], 20.0, 1e-6, "ms1 delta ppm");

    // Non-finite or non-positive PlotPoint fields must each skip diagnostics individually.
    for bad_point in [
        PlotPoint {
            adduct_family: AdductFamily::Protonated,
            pepmass_header: 500.0,
            ms2_precursor_peak: Some(500.0),
            signed_error_da: 0.0,
            signed_error_ppm: 0.0,
            expected_mass: Some(f64::NAN),
        },
        PlotPoint {
            adduct_family: AdductFamily::Protonated,
            pepmass_header: 500.0,
            ms2_precursor_peak: Some(500.0),
            signed_error_da: 0.0,
            signed_error_ppm: 0.0,
            expected_mass: Some(0.0),
        },
        PlotPoint {
            adduct_family: AdductFamily::Protonated,
            pepmass_header: f64::NAN,
            ms2_precursor_peak: Some(500.0),
            signed_error_da: 0.0,
            signed_error_ppm: 0.0,
            expected_mass: Some(500.0),
        },
        PlotPoint {
            adduct_family: AdductFamily::Protonated,
            pepmass_header: 0.0,
            ms2_precursor_peak: Some(500.0),
            signed_error_da: 0.0,
            signed_error_ppm: 0.0,
            expected_mass: Some(500.0),
        },
        PlotPoint {
            adduct_family: AdductFamily::Protonated,
            pepmass_header: 500.0,
            ms2_precursor_peak: Some(f64::INFINITY),
            signed_error_da: 0.0,
            signed_error_ppm: 0.0,
            expected_mass: Some(500.0),
        },
    ] {
        let mut invalid = PrecursorStats::default();
        invalid.plot_points.push(bad_point);
        let d = compute_recalibration_diagnostics(&invalid, CalibrationModel::tof(1.0))
            .ok_or("expected empty diagnostics for invalid point")?;
        assert_eq!(d.total_count, 0, "invalid plot point must be skipped");
    }

    let mut no_ms2 = PrecursorStats::default();
    no_ms2.record_error(sample_measurement(500.0, None, Some(500.0), Some(500.0)));
    let diag_no_ms2 = compute_recalibration_diagnostics(&no_ms2, CalibrationModel::tof(1.0))
        .ok_or("expected diagnostics for no_ms2")?;
    assert_eq!(
        diag_no_ms2.total_count, 0,
        "spectra without MS2 precursor peak must not fabricate zero delta"
    );
    Ok(())
}

#[test]
fn push_error_and_measurement_reject_any_single_non_finite_field() {
    let mut bad_da_after = RecalibrationStats::new();
    bad_da_after.push_error(1.0, 1.0, 1.0, f64::NAN, Some("Protonated"), 16);
    assert_eq!(
        bad_da_after.total_count, 0,
        "NaN error_da_after must reject push_error sample"
    );

    let cases = [
        ("error_ppm_ms1", [f64::NAN, 1.0, 1.0, 1.0, 1.0, 1.0]),
        ("error_ppm_before", [1.0, f64::NAN, 1.0, 1.0, 1.0, 1.0]),
        ("error_ppm_after", [1.0, 1.0, f64::NAN, 1.0, 1.0, 1.0]),
        ("error_da_ms1", [1.0, 1.0, 1.0, f64::NAN, 1.0, 1.0]),
        ("error_da_before", [1.0, 1.0, 1.0, 1.0, f64::NAN, 1.0]),
        ("error_da_after", [1.0, 1.0, 1.0, 1.0, 1.0, f64::NAN]),
    ];
    for (field, vals) in cases {
        let mut stats = RecalibrationStats::new();
        stats.push_measurement(RecalibrationMeasurement {
            error_ppm_ms1: vals[0],
            error_ppm_before: vals[1],
            error_ppm_after: vals[2],
            error_da_ms1: vals[3],
            error_da_before: vals[4],
            error_da_after: vals[5],
            adduct_family: Some("Protonated"),
            max_samples: 16,
        });
        assert_eq!(
            stats.total_count, 0,
            "NaN {field} must reject push_measurement sample"
        );
    }
}
