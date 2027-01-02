// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Cross-validated precursor recalibration: `ppm error = a + b * m/z`.
//!
//! The precursor error of each annotated spectrum is measured against the mass
//! computed from its structure and adduct, so it is anchored to a reference
//! and not to the data being corrected. A Theil–Sen line is fitted on all but
//! one fold of spectra and scored on the held-out fold, so the reported
//! "after" error is an estimate for spectra the fit has not seen.

use stats_core::{LineFit, RegressionWorkspace, theil_sen_with_workspace};

use crate::metrics::PlotPoint;

/// Smallest number of spectra per fold for a meaningful estimate.
const MIN_POINTS_PER_FOLD: usize = 5;

/// Result of [`cross_validated_precursor_fit`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrecursorRecalibration {
    /// Line fitted on every spectrum, to apply to new data.
    pub fit: LineFit,
    /// Spectra used.
    pub spectra: usize,
    /// Number of cross-validation folds.
    pub folds: usize,
    /// Median absolute ppm error before correction.
    pub before_median_abs_ppm: f64,
    /// Median absolute ppm error of held-out spectra after correction by a
    /// line fitted without them.
    pub held_out_median_abs_ppm: f64,
}

pub(crate) fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    match n {
        0 => f64::NAN,
        _ if n % 2 == 1 => values.get(n / 2).copied().unwrap_or(f64::NAN),
        _ => {
            let hi = values.get(n / 2).copied().unwrap_or(f64::NAN);
            values.get(n / 2 - 1).map_or(f64::NAN, |lo| lo.midpoint(hi))
        }
    }
}

/// Fits ppm error against precursor m/z with `folds`-fold cross-validation.
///
/// Folds are assigned by position (`i % folds`), so the result is
/// deterministic. Returns `None` with fewer than two folds, fewer than five
/// spectra per fold, or when a fold's training data has a single m/z value.
///
/// ```rust
/// use mgf_analysis_core::{AdductFamily, PlotPoint, cross_validated_precursor_fit};
///
/// // A 3 ppm offset growing by 1 ppm per 100 m/z.
/// let points: Vec<PlotPoint> = (0..40)
///     .map(|i| {
///         let mz = 200.0 + 20.0 * f64::from(i);
///         let ppm = 3.0 + mz / 100.0;
///         PlotPoint {
///             adduct_family: AdductFamily::Protonated,
///             pepmass_header: mz,
///             ms2_precursor_peak: None,
///             signed_error_da: ppm * mz * 1e-6,
///             signed_error_ppm: ppm,
///             expected_mass: None,
///         }
///     })
///     .collect();
/// let result = cross_validated_precursor_fit(&points, 5).expect("enough spectra");
/// assert!(result.before_median_abs_ppm > 5.0);
/// assert!(result.held_out_median_abs_ppm < 1e-6);
/// ```
#[must_use]
pub fn cross_validated_precursor_fit(
    points: &[PlotPoint],
    folds: usize,
) -> Option<PrecursorRecalibration> {
    precursor_fit_xy(&precursor_xy(points), folds)
}

/// `(observed m/z, signed ppm error)` of every finite point.
pub(crate) fn precursor_xy(points: &[PlotPoint]) -> Vec<(f64, f64)> {
    points
        .iter()
        .map(|p| (p.pepmass_header, p.signed_error_ppm))
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .collect()
}

/// [`cross_validated_precursor_fit`] over finite `(m/z, ppm)` pairs.
pub(crate) fn precursor_fit_xy(
    data: &[(f64, f64)],
    folds: usize,
) -> Option<PrecursorRecalibration> {
    if folds < 2 || data.len() < folds * MIN_POINTS_PER_FOLD {
        return None;
    }
    let mut ws = RegressionWorkspace::with_capacity(data.len());
    let mut train = Vec::with_capacity(data.len());
    let mut held_out = Vec::with_capacity(data.len());
    for fold in 0..folds {
        train.clear();
        train.extend(
            data.iter()
                .enumerate()
                .filter(|(i, _)| i % folds != fold)
                .map(|(_, p)| *p),
        );
        let line = theil_sen_with_workspace(&train, &mut ws)?;
        held_out.extend(
            data.iter()
                .enumerate()
                .filter(|(i, _)| i % folds == fold)
                .map(|(_, &(x, y))| (y - line.predict(x)).abs()),
        );
    }
    let mut before: Vec<f64> = data.iter().map(|(_, y)| y.abs()).collect();
    Some(PrecursorRecalibration {
        fit: theil_sen_with_workspace(data, &mut ws)?,
        spectra: data.len(),
        folds,
        before_median_abs_ppm: median(&mut before),
        held_out_median_abs_ppm: median(&mut held_out),
    })
}
