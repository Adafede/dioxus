// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Resistant straight-line fits: Theil–Sen and Huber M-estimation.

use crate::types::RegressionWorkspace;

/// Subsampling cap for [`theil_sen`] and [`theil_sen_with_workspace`].
const MAX_THEIL_SEN_POINTS: usize = 2_000;
const THEIL_SEN_SEED: u64 = 0x7e11_5e17;
const HUBER_TUNING: f64 = 1.345;
const MAD_TO_SIGMA: f64 = 1.482_602_218_505_602;

/// Fitted line `y = intercept + slope * x` with a residual scale estimate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineFit {
    /// Slope (`dy/dx`).
    pub slope: f64,
    /// Intercept at `x = 0`.
    pub intercept: f64,
    /// Residual scale (normalised median absolute deviation of residuals).
    pub residual_scale: f64,
    /// Number of points used.
    pub n: usize,
}

impl LineFit {
    /// Predicted `y` at `x`.
    #[must_use]
    pub const fn predict(&self, x: f64) -> f64 {
        self.slope.mul_add(x, self.intercept)
    }
}

fn collect_finite_into(points: &[(f64, f64)], out: &mut Vec<(f64, f64)>) {
    out.clear();
    out.extend(
        points
            .iter()
            .copied()
            .filter(|(x, y)| x.is_finite() && y.is_finite()),
    );
}

fn median_in_place(values: &mut [f64]) -> Option<f64> {
    let n = values.len();
    if n == 0 {
        return None;
    }
    let mid = n / 2;
    let (_, upper_ref, _) = values.select_nth_unstable_by(mid, f64::total_cmp);
    let upper = *upper_ref;
    if n % 2 == 1 {
        Some(upper)
    } else {
        let lower = values.get(..mid)?.iter().copied().max_by(f64::total_cmp)?;
        Some(lower.midpoint(upper))
    }
}

fn fill_abs_residuals(
    points: &[(f64, f64)],
    slope: f64,
    intercept: f64,
    abs_res: &mut Vec<f64>,
    scratch: &mut Vec<f64>,
) -> f64 {
    abs_res.clear();
    abs_res.extend(
        points
            .iter()
            .map(|&(x, y)| (y - slope.mul_add(x, intercept)).abs()),
    );
    scratch.clear();
    scratch.extend_from_slice(abs_res);
    median_in_place(scratch).unwrap_or(0.0) * MAD_TO_SIGMA
}

fn subsample_into(points: &[(f64, f64)], cap: usize, seed: u64, out: &mut Vec<(f64, f64)>) {
    out.clear();
    if points.len() <= cap {
        out.extend_from_slice(points);
        return;
    }
    let mut reservoir = crate::Reservoir::new(cap, seed);
    for &p in points {
        reservoir.push(p);
    }
    out.extend(reservoir.into_items());
}

fn fit_prepared_theil_sen(ws: &mut RegressionWorkspace) -> Option<LineFit> {
    ws.ts_pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let slope = crate::theil_sen::exact_median_slope(ws)?;
    ws.scalars.clear();
    ws.scalars
        .extend(ws.ts_pts.iter().map(|&(x, y)| slope.mul_add(-x, y)));
    let intercept = median_in_place(&mut ws.scalars)?;
    ws.scalars.clear();
    ws.scalars.extend(
        ws.ts_pts
            .iter()
            .map(|&(x, y)| (y - slope.mul_add(x, intercept)).abs()),
    );
    let scale = median_in_place(&mut ws.scalars).unwrap_or(0.0) * MAD_TO_SIGMA;
    Some(LineFit {
        slope,
        intercept,
        residual_scale: scale,
        n: ws.ts_pts.len(),
    })
}

/// Theil–Sen estimator: median of pairwise slopes, median intercept.
///
/// Breakdown point about 29%. Inputs above 2 000 points are subsampled with a
/// seeded reservoir (`0x7e11_5e17`), preserving deterministic equivalence with
/// the reference estimator while running in `O(n log^2 n)` time and `O(n)`
/// space. Returns `None` with fewer than two distinct `x` values.
#[must_use]
pub fn theil_sen(points: &[(f64, f64)]) -> Option<LineFit> {
    let mut ws = RegressionWorkspace::new();
    theil_sen_with_workspace(points, &mut ws)
}

/// Workspace-reusing variant of [`theil_sen`] with identical numerical output.
#[must_use]
pub fn theil_sen_with_workspace(
    points: &[(f64, f64)],
    ws: &mut RegressionWorkspace,
) -> Option<LineFit> {
    collect_finite_into(points, &mut ws.fit_pts);
    subsample_into(
        &ws.fit_pts,
        MAX_THEIL_SEN_POINTS,
        THEIL_SEN_SEED,
        &mut ws.ts_pts,
    );
    fit_prepared_theil_sen(ws)
}

/// Exact Theil–Sen estimator over all finite input points without subsampling.
///
/// Uses the same `O(n log^2 n)`-time, `O(n)`-space dual-line inversion search
/// as [`theil_sen`], producing 0-ULP agreement with exhaustive pairwise sorting.
#[must_use]
pub fn theil_sen_exact(points: &[(f64, f64)]) -> Option<LineFit> {
    let mut ws = RegressionWorkspace::new();
    collect_finite_into(points, &mut ws.ts_pts);
    fit_prepared_theil_sen(&mut ws)
}

fn weighted_least_squares(points: &[(f64, f64)], weights: &[f64]) -> Option<(f64, f64)> {
    let (mut sw, mut sx, mut sy) = (0.0, 0.0, 0.0);
    for (&(x, y), &w) in points.iter().zip(weights) {
        sw += w;
        sx = w.mul_add(x, sx);
        sy = w.mul_add(y, sy);
    }
    if sw <= 0.0 {
        return None;
    }
    let (mx, my) = (sx / sw, sy / sw);
    let (mut sxx, mut sxy) = (0.0, 0.0);
    for (&(x, y), &w) in points.iter().zip(weights) {
        sxx = (w * (x - mx)).mul_add(x - mx, sxx);
        sxy = (w * (x - mx)).mul_add(y - my, sxy);
    }
    if sxx <= f64::EPSILON * sw * mx.abs().max(1.0).powi(2) {
        return None;
    }
    let slope = sxy / sxx;
    Some((slope, slope.mul_add(-mx, my)))
}

/// Huber M-estimator line via iteratively reweighted least squares.
///
/// Starts from [`theil_sen`], rescales residuals by their normalised MAD each
/// iteration, and down-weights residuals beyond `1.345` scale units (95%
/// efficiency under Gaussian errors). Returns `None` when the fit is
/// degenerate.
#[must_use]
pub fn huber_line(points: &[(f64, f64)], max_iter: usize) -> Option<LineFit> {
    let mut ws = RegressionWorkspace::new();
    huber_line_with_workspace(points, max_iter, &mut ws)
}

/// Workspace-reusing variant of [`huber_line`] with single-pass residual scaling.
#[must_use]
pub fn huber_line_with_workspace(
    points: &[(f64, f64)],
    max_iter: usize,
    ws: &mut RegressionWorkspace,
) -> Option<LineFit> {
    collect_finite_into(points, &mut ws.fit_pts);
    subsample_into(
        &ws.fit_pts,
        MAX_THEIL_SEN_POINTS,
        THEIL_SEN_SEED,
        &mut ws.ts_pts,
    );
    let start = fit_prepared_theil_sen(ws)?;
    let (mut slope, mut intercept) = (start.slope, start.intercept);
    let n = ws.fit_pts.len();
    ws.weights.clear();
    ws.weights.resize(n, 1.0);
    let mut scale = fill_abs_residuals(
        &ws.fit_pts,
        slope,
        intercept,
        &mut ws.abs_res,
        &mut ws.scalars,
    );
    let mut scale_fresh = true;

    for _ in 0..max_iter.max(1) {
        if !scale_fresh {
            scale = fill_abs_residuals(
                &ws.fit_pts,
                slope,
                intercept,
                &mut ws.abs_res,
                &mut ws.scalars,
            );
        }
        if scale <= 0.0 {
            scale_fresh = true;
            break;
        }
        for (w, &abs_r) in ws.weights.iter_mut().zip(&ws.abs_res) {
            let r = abs_r / scale;
            *w = if r <= HUBER_TUNING {
                1.0
            } else {
                HUBER_TUNING / r
            };
        }
        let Some((next_slope, next_intercept)) = weighted_least_squares(&ws.fit_pts, &ws.weights)
        else {
            scale_fresh = true;
            break;
        };
        let converged = (next_slope - slope).abs() <= 1e-12 * slope.abs().max(1e-12)
            && (next_intercept - intercept).abs() <= 1e-12 * intercept.abs().max(1e-12);
        slope = next_slope;
        intercept = next_intercept;
        scale_fresh = false;
        if converged {
            break;
        }
    }
    let final_scale = if scale_fresh {
        scale
    } else {
        fill_abs_residuals(
            &ws.fit_pts,
            slope,
            intercept,
            &mut ws.abs_res,
            &mut ws.scalars,
        )
    };
    Some(LineFit {
        slope,
        intercept,
        residual_scale: final_scale,
        n,
    })
}
