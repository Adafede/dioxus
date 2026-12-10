// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Preview recalibration diagnostics and diagnostic data structures.

pub(crate) mod stats;

use model::{RecalibrationMeasurement, RecalibrationStats};

use crate::metrics::stats::PrecursorStats;
use crate::numeric::da_to_ppm;
use crate::recalibration::calibration::recalibrate_fragment_mz;
use crate::recalibration::types::CalibrationModel;

/// Computes preview recalibration diagnostics from `metrics` and `model`; returns `None` when
/// inactive.
#[must_use]
pub fn compute_recalibration_diagnostics(
    metrics: &PrecursorStats,
    model: CalibrationModel,
) -> Option<RecalibrationStats> {
    if !model.is_active() {
        return None;
    }

    let mut out = RecalibrationStats::new();
    for pt in &metrics.plot_points {
        let (Some(theo), Some(ms2)) = (pt.expected_mass, pt.ms2_precursor_peak) else {
            continue;
        };
        let ms1 = pt.pepmass_header;
        if !(theo.is_finite() && theo > 0.0 && ms1.is_finite() && ms1 > 0.0 && ms2.is_finite()) {
            continue;
        }
        let da_ms1 = ms1 - theo;
        let da_before = ms2 - theo;
        let ms2_after = recalibrate_fragment_mz(ms2, ms2 - ms1, ms1, model);
        let da_after = ms2_after - theo;

        out.push_measurement(RecalibrationMeasurement {
            error_ppm_ms1: da_to_ppm(da_ms1, theo),
            error_ppm_before: da_to_ppm(da_before, theo),
            error_ppm_after: da_to_ppm(da_after, theo),
            error_da_ms1: da_ms1,
            error_da_before: da_before,
            error_da_after: da_after,
            adduct_family: Some(pt.adduct_family.as_str()),
            max_samples: 5000,
        });
    }
    out.compute_statistics();
    Some(out)
}

pub(crate) mod model {
    use std::collections::BTreeMap;

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub(super) struct MomentAcc {
        pub(super) n: usize,
        pub(super) sum: f64,
        pub(super) sum_abs: f64,
        pub(super) sum_sq: f64,
        pub(super) max_abs: f64,
    }

    #[derive(Clone, Copy, Debug)]
    pub(crate) struct RecalibrationMeasurement<'a> {
        pub(crate) error_ppm_ms1: f64,
        pub(crate) error_ppm_before: f64,
        pub(crate) error_ppm_after: f64,
        pub(crate) error_da_ms1: f64,
        pub(crate) error_da_before: f64,
        pub(crate) error_da_after: f64,
        pub(crate) adduct_family: Option<&'a str>,
        pub(crate) max_samples: usize,
    }

    /// Summary statistics and synchronized reservoirs before and after MS2 recalibration.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct RecalibrationStats {
        /// Sampled MS1 errors (ppm).
        pub error_ppm_ms1: Vec<f64>,
        /// Sampled MS2 errors before recalibration (ppm).
        pub error_ppm_before: Vec<f64>,
        /// Sampled MS2 errors after recalibration (ppm).
        pub error_ppm_after: Vec<f64>,
        /// Sampled MS1 errors (Da).
        pub error_da_ms1: Vec<f64>,
        /// Sampled MS2 errors before recalibration (Da).
        pub error_da_before: Vec<f64>,
        /// Sampled MS2 errors after recalibration (Da).
        pub error_da_after: Vec<f64>,
        /// Retained reservoir sample count.
        pub sample_count: usize,
        /// Total valid observations processed.
        pub total_count: usize,
        /// Mean signed error before recalibration (ppm).
        pub mean_error_ppm_before: f64,
        /// Mean signed error after recalibration (ppm).
        pub mean_error_ppm_after: f64,
        /// Mean absolute error before recalibration (ppm).
        pub mae_error_ppm_before: f64,
        /// Mean absolute error after recalibration (ppm).
        pub mae_error_ppm_after: f64,
        /// RMS error before recalibration (ppm).
        pub rms_error_ppm_before: f64,
        /// RMS error after recalibration (ppm).
        pub rms_error_ppm_after: f64,
        /// Maximum absolute error before recalibration (ppm).
        pub max_abs_error_ppm_before: f64,
        /// Maximum absolute error after recalibration (ppm).
        pub max_abs_error_ppm_after: f64,
        /// Pre-recalibration ppm errors grouped by adduct family.
        pub error_by_adduct_before: BTreeMap<String, Vec<f64>>,
        pub(super) before_acc: MomentAcc,
        pub(super) after_acc: MomentAcc,
    }
}
