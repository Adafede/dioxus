// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Resistant straight-line fits: Theil–Sen and Huber M-estimation.

/// Pairwise-slope budget for [`theil_sen`]; larger inputs are subsampled.
const MAX_THEIL_SEN_POINTS: usize = 2_000;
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

fn finite_points(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    points
        .iter()
        .copied()
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .collect()
}

fn median_in_place(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    let upper = *values.get(mid)?;
    if values.len() % 2 == 1 {
        Some(upper)
    } else {
        Some(values.get(mid - 1)?.midpoint(upper))
    }
}

fn residual_scale(points: &[(f64, f64)], slope: f64, intercept: f64) -> f64 {
    let mut abs_res: Vec<f64> = points
        .iter()
        .map(|&(x, y)| (y - slope.mul_add(x, intercept)).abs())
        .collect();
    median_in_place(&mut abs_res).unwrap_or(0.0) * MAD_TO_SIGMA
}

fn subsample(points: Vec<(f64, f64)>, cap: usize, seed: u64) -> Vec<(f64, f64)> {
    if points.len() <= cap {
        return points;
    }
    let mut reservoir = crate::Reservoir::new(cap, seed);
    for p in points {
        reservoir.push(p);
    }
    reservoir.into_items()
}

/// Theil–Sen estimator: median of pairwise slopes, median intercept.
///
/// Breakdown point about 29%. Inputs above 2 000 points are subsampled with a
/// seeded reservoir, so the result is deterministic. Returns `None` with fewer
/// than two distinct `x` values.
#[must_use]
pub fn theil_sen(points: &[(f64, f64)]) -> Option<LineFit> {
    let pts = subsample(finite_points(points), MAX_THEIL_SEN_POINTS, 0x7e11_5e17);
    let mut slopes = Vec::with_capacity(pts.len().saturating_mul(pts.len()) / 2);
    for (i, &(x1, y1)) in pts.iter().enumerate() {
        for &(x2, y2) in pts.iter().skip(i + 1) {
            let dx = x2 - x1;
            if dx.abs() > f64::EPSILON * x1.abs().max(x2.abs()).max(1.0) {
                slopes.push((y2 - y1) / dx);
            }
        }
    }
    let slope = median_in_place(&mut slopes)?;
    let mut intercepts: Vec<f64> = pts.iter().map(|&(x, y)| slope.mul_add(-x, y)).collect();
    let intercept = median_in_place(&mut intercepts)?;
    Some(LineFit {
        slope,
        intercept,
        residual_scale: residual_scale(&pts, slope, intercept),
        n: pts.len(),
    })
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
    let pts = finite_points(points);
    let start = theil_sen(&pts)?;
    let (mut slope, mut intercept) = (start.slope, start.intercept);
    let mut weights = vec![1.0; pts.len()];
    for _ in 0..max_iter.max(1) {
        let scale = residual_scale(&pts, slope, intercept);
        if scale <= 0.0 {
            break;
        }
        for (w, &(x, y)) in weights.iter_mut().zip(&pts) {
            let r = ((y - slope.mul_add(x, intercept)) / scale).abs();
            *w = if r <= HUBER_TUNING {
                1.0
            } else {
                HUBER_TUNING / r
            };
        }
        let Some((next_slope, next_intercept)) = weighted_least_squares(&pts, &weights) else {
            break;
        };
        let converged = (next_slope - slope).abs() <= 1e-12 * slope.abs().max(1e-12)
            && (next_intercept - intercept).abs() <= 1e-12 * intercept.abs().max(1e-12);
        slope = next_slope;
        intercept = next_intercept;
        if converged {
            break;
        }
    }
    Some(LineFit {
        slope,
        intercept,
        residual_scale: residual_scale(&pts, slope, intercept),
        n: pts.len(),
    })
}
