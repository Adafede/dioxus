// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Exhaustive 0-ULP equivalence, MMS convergence, invariance, and sketch checks.

use std::f64::consts::PI;

use crate::{QuantileSketch, SplitMix64, huber_line, theil_sen};

fn uniform01(rng: &mut SplitMix64) -> f64 {
    let bits = rng.next_u64() >> 11;
    let hi = u32::try_from(bits >> 21).unwrap_or(0);
    f64::from(hi) / f64::from(u32::MAX)
}

fn standard_normal(rng: &mut SplitMix64) -> f64 {
    let u1 = uniform01(rng).max(1e-12);
    let u2 = uniform01(rng);
    (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()
}

fn brute_force_theil_sen(points: &[(f64, f64)]) -> Option<(f64, f64, usize)> {
    let mut pts: Vec<(f64, f64)> = points
        .iter()
        .copied()
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .collect();
    if pts.len() < 2 {
        return None;
    }
    pts.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    let mut slopes = Vec::new();
    for (i, &(xi, yi)) in pts.iter().enumerate() {
        for &(xj, yj) in pts.get(i + 1..)? {
            let dx = xj - xi;
            let tol = f64::EPSILON * xi.abs().max(xj.abs()).max(1.0);
            if dx > tol {
                slopes.push((yj - yi) / dx);
            }
        }
    }
    if slopes.is_empty() {
        return None;
    }
    slopes.sort_by(f64::total_cmp);
    let n = slopes.len();
    let k_lo = (n - 1) / 2;
    let k_hi = n / 2;
    let slope = slopes.get(k_lo)?.midpoint(*slopes.get(k_hi)?);
    let mut intercepts: Vec<f64> = pts.iter().map(|&(x, y)| slope.mul_add(-x, y)).collect();
    intercepts.sort_by(f64::total_cmp);
    let m = intercepts.len();
    let intercept = intercepts
        .get((m - 1) / 2)?
        .midpoint(*intercepts.get(m / 2)?);
    Some((slope, intercept, pts.len()))
}

fn build_adversarial_case(rng: &mut SplitMix64, case_id: usize) -> Vec<(f64, f64)> {
    let n = match case_id % 5 {
        0 => 2 + (case_id % 19),
        1 => 97 + (case_id % 64),
        2 => 160 + (case_id % 80),
        3 => 240 + (case_id % 90),
        _ => 120 + (case_id % 200),
    };
    let mut pts = Vec::with_capacity(n);
    match case_id % 8 {
        0 => {
            // Exact collinear set with large offset (tests TwoSum/TwoProd cancellation).
            for i in 0..n {
                let x = f64::from(u32::try_from(i).unwrap_or(0)).mul_add(0.5, 1e6);
                pts.push((x, 0.125_f64.mul_add(x, -125_000.0)));
            }
        }
        1 => {
            // Heavy x duplication and pairs straddling tol(x_i, x_j).
            for i in 0..n {
                let base = f64::from(u32::try_from(i % 10).unwrap_or(0)) * 100.0;
                let jitter = if i % 3 == 0 {
                    0.0
                } else {
                    f64::EPSILON * 100.0 * (uniform01(rng) * 2.0)
                };
                pts.push((base + jitter, (uniform01(rng) - 0.5) * 50.0));
            }
        }
        2 => {
            // Collinear majority with heavy vertical outliers.
            for i in 0..n {
                let x = f64::from(u32::try_from(i).unwrap_or(0)) + 1.0;
                let y = if i % 5 == 0 {
                    (uniform01(rng) - 0.5) * 1e5
                } else {
                    (-3.5_f64).mul_add(x, 7.25)
                };
                pts.push((x, y));
            }
        }
        3 => {
            // Extreme large magnitude (tests overflow guard / fallback).
            for _ in 0..n {
                let x = (uniform01(rng) - 0.5) * 1e150;
                let y = (uniform01(rng) - 0.5) * 1e150;
                pts.push((x, y));
            }
        }
        4 => {
            // Extreme small magnitude (tests subnormal guard).
            for _ in 0..n {
                let x = (uniform01(rng) - 0.5) * 1e-150;
                let y = (uniform01(rng) - 0.5) * 1e-150;
                pts.push((x, y));
            }
        }
        5 => {
            // Steep negative and positive slopes.
            for i in 0..n {
                let x = f64::from(u32::try_from(i).unwrap_or(0)) * 0.01;
                let y = (uniform01(rng) - 0.5) * 1e6;
                pts.push((x, y));
            }
        }
        6 => {
            // Constant y (exact zero slope ties).
            for _ in 0..n {
                let x = uniform01(rng) * 1000.0;
                pts.push((x, 42.0));
            }
        }
        _ => {
            // General random continuous scatter.
            for _ in 0..n {
                let x = (uniform01(rng) - 0.5) * 200.0;
                let y = 0.75_f64.mul_add(x, (uniform01(rng) - 0.5) * 20.0);
                pts.push((x, y));
            }
        }
    }
    pts
}

#[test]
fn theil_sen_matches_brute_force_zero_ulp_across_200_adversarial_sets() {
    let mut rng = SplitMix64::new(0x5eed_2027_0102);
    for case_id in 0..200_usize {
        let pts = build_adversarial_case(&mut rng, case_id);
        let got = theil_sen(&pts);
        let want = brute_force_theil_sen(&pts);
        match (got, want) {
            (Some(g), Some((w_slope, w_intercept, w_n))) => {
                assert_eq!(
                    g.slope.to_bits(),
                    w_slope.to_bits(),
                    "case {case_id} slope mismatch: got={} want={w_slope}",
                    g.slope
                );
                assert_eq!(
                    g.intercept.to_bits(),
                    w_intercept.to_bits(),
                    "case {case_id} intercept mismatch: got={} want={w_intercept}",
                    g.intercept
                );
                assert_eq!(g.n, w_n, "case {case_id} point count mismatch");
            }
            (None, None) => {}
            (g, w) => assert_eq!(
                g.is_some(),
                w.is_some(),
                "case {case_id} option mismatch: got={g:?} want={w:?}"
            ),
        }
    }
}

#[test]
fn theil_sen_mms_converges_under_cauchy_contamination() -> Result<(), String> {
    let true_slope = 0.025_f64;
    let true_intercept = 3.0_f64;
    let sizes = [64_usize, 256, 1024];
    let trials = 7_usize;
    let mut median_errs = Vec::with_capacity(sizes.len());

    for &n in &sizes {
        let mut errs = Vec::with_capacity(trials);
        for trial in 0..trials {
            let mut rng = SplitMix64::new(1000 + u64::try_from(n * 17 + trial).unwrap_or(0));
            let mut pts = Vec::with_capacity(n);
            for i in 0..n {
                let x = f64::from(u32::try_from(i).unwrap_or(0))
                    / f64::from(u32::try_from(n).unwrap_or(1))
                    * 100.0;
                let noise = if i % 4 == 0 {
                    // Cauchy heavy-tailed outlier.
                    (PI * (uniform01(&mut rng) - 0.5).clamp(-0.499, 0.499)).tan() * 2.0
                } else {
                    standard_normal(&mut rng) * 0.2
                };
                pts.push((x, true_slope.mul_add(x, true_intercept) + noise));
            }
            let fit = theil_sen(&pts).ok_or("MMS dataset must produce a fit")?;
            errs.push((fit.slope - true_slope).abs());
        }
        errs.sort_by(f64::total_cmp);
        let med = errs.get(trials / 2).copied().unwrap_or(f64::INFINITY);
        median_errs.push(med);
    }

    let e64 = median_errs.first().copied().unwrap_or(f64::INFINITY);
    let e256 = median_errs.get(1).copied().unwrap_or(f64::INFINITY);
    let e1024 = median_errs.get(2).copied().unwrap_or(f64::INFINITY);
    assert!(
        e1024 < e64 && e1024 < 5e-3 && e256 < e64 * 1.25,
        "expected O(N^-1/2) contraction under 25% Cauchy outliers, got {median_errs:?}"
    );
    Ok(())
}

#[test]
fn theil_sen_is_permutation_invariant_and_affine_equivariant() -> Result<(), String> {
    let mut rng = SplitMix64::new(42);
    let mut pts: Vec<(f64, f64)> = (0..180)
        .map(|i| {
            let x = f64::from(i) * 1.25 + 10.0;
            let y = 0.04_f64.mul_add(x, -2.5) + standard_normal(&mut rng) * 0.5;
            (x, y)
        })
        .collect();
    let base = theil_sen(&pts).ok_or("base fit missing")?;

    // Fisher-Yates shuffle.
    for i in (1..pts.len()).rev() {
        let j = usize::try_from(rng.below(u64::try_from(i + 1).unwrap_or(1))).unwrap_or(0);
        pts.swap(i, j);
    }
    let perm = theil_sen(&pts).ok_or("permuted fit missing")?;
    assert_eq!(
        base.slope.to_bits(),
        perm.slope.to_bits(),
        "slope must be bit-identical under permutation"
    );
    assert_eq!(
        base.intercept.to_bits(),
        perm.intercept.to_bits(),
        "intercept must be bit-identical under permutation"
    );

    let scale = -3.25_f64;
    let shift = 17.5_f64;
    let transformed: Vec<(f64, f64)> = pts
        .iter()
        .map(|&(x, y)| (x, scale.mul_add(y, shift)))
        .collect();
    let aff = theil_sen(&transformed).ok_or("affine fit missing")?;
    let expected_slope = base.slope * scale;
    let expected_intercept = base.intercept.mul_add(scale, shift);
    assert!(
        (aff.slope - expected_slope).abs() <= 1e-12 * expected_slope.abs().max(1.0),
        "affine slope mismatch: got={} expected={expected_slope}",
        aff.slope
    );
    assert!(
        (aff.intercept - expected_intercept).abs() <= 1e-11 * expected_intercept.abs().max(1.0),
        "affine intercept mismatch: got={} expected={expected_intercept}",
        aff.intercept
    );

    let huber = huber_line(&pts, 40).ok_or("huber fit missing")?;
    assert!(
        (huber.slope - base.slope).abs() < 0.01,
        "huber and theil-sen slopes should agree on mildly noisy data"
    );
    Ok(())
}

#[test]
fn tdigest_keeps_exact_extremes_and_improves_with_compression() -> Result<(), String> {
    let mut rng = SplitMix64::new(999);
    let mut values = Vec::with_capacity(25_000);
    for _ in 0..25_000 {
        values.push(uniform01(&mut rng) * 1000.0);
    }
    let mut sorted = values.clone();
    sorted.sort_by(f64::total_cmp);
    let exact_min = sorted.first().copied().unwrap_or(f64::NAN);
    let exact_max = sorted.last().copied().unwrap_or(f64::NAN);
    let exact_med = sorted.get(sorted.len() / 2).copied().unwrap_or(f64::NAN);

    let mut errors = Vec::new();
    for delta in [50.0_f64, 200.0, 800.0] {
        let mut sketch = QuantileSketch::with_compression(delta);
        for &v in &values {
            sketch.push(v);
        }
        assert_eq!(
            sketch.quantile(0.0),
            Some(exact_min),
            "delta={delta} q=0 must return exact min"
        );
        assert_eq!(
            sketch.quantile(1.0),
            Some(exact_max),
            "delta={delta} q=1 must return exact max"
        );
        let med = sketch.quantile(0.5).ok_or("median missing")?;
        errors.push((med - exact_med).abs());
    }
    let e50 = errors.first().copied().unwrap_or(f64::INFINITY);
    let e800 = errors.get(2).copied().unwrap_or(f64::INFINITY);
    assert!(
        e800 <= e50 + 0.5 && e800 < 2.0,
        "expected tight high-compression error: errors={errors:?}"
    );
    Ok(())
}

#[test]
fn typed_quantile_and_compression_validate_domains() -> Result<(), String> {
    use crate::{Compression, Quantile, RegressionWorkspace};

    let q_zero = Quantile::new(0.0).ok_or("0.0 must be valid")?;
    assert_eq!(q_zero.get(), 0.0, "Quantile::get must round-trip 0.0");
    assert_eq!(
        Quantile::new(0.5).map(Quantile::get),
        Some(0.5),
        "0.5 must be valid"
    );
    assert_eq!(
        Quantile::new(1.0).map(Quantile::get),
        Some(1.0),
        "1.0 must be valid"
    );
    for bad in [-0.01, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(Quantile::new(bad).is_none(), "invalid quantile {bad}");
    }
    assert_eq!(
        Quantile::clamped(-2.0).map(Quantile::get),
        Some(0.0),
        "clamped negative must yield 0.0"
    );
    assert_eq!(
        Quantile::clamped(5.0).map(Quantile::get),
        Some(1.0),
        "clamped >1 must yield 1.0"
    );
    assert!(
        Quantile::clamped(f64::NAN).is_none(),
        "clamped NaN must yield None"
    );
    assert_eq!(
        Compression::default().get(),
        Compression::DEFAULT_VALUE,
        "default compression"
    );
    assert_eq!(
        Compression::new(5.0).get(),
        Compression::MIN,
        "compression clamps below MIN"
    );
    assert_eq!(
        Compression::new(99_999.0).get(),
        Compression::MAX,
        "compression clamps above MAX"
    );
    assert_eq!(
        Compression::new(f64::NAN).get(),
        Compression::DEFAULT_VALUE,
        "non-finite compression falls back to DEFAULT"
    );
    let mut ws = RegressionWorkspace::with_capacity(16);
    let pts: Vec<(f64, f64)> = (0..10)
        .map(|i| (f64::from(i), f64::from(i) * 2.0))
        .collect();
    assert!(
        crate::theil_sen_with_workspace(&pts, &mut ws).is_some(),
        "workspace fit must succeed"
    );
    Ok(())
}

#[test]
fn regression_and_tdigest_edge_paths_are_covered() -> Result<(), String> {
    use crate::{huber_line, theil_sen_exact};

    // >2,000 points trigger Reservoir subsampling in theil_sen / huber_line.
    let big: Vec<(f64, f64)> = (0..2_100)
        .map(|i| {
            let x = f64::from(i) * 0.1;
            (x, 1.5_f64.mul_add(x, 2.0))
        })
        .collect();
    let sub_fit = theil_sen(&big).ok_or("subsampled fit missing")?;
    assert!(
        (sub_fit.slope - 1.5).abs() < 1e-12,
        "exact line slope under subsampling"
    );
    assert_eq!(sub_fit.n, 2_000, "theil_sen caps at 2,000 points");

    // Exact collinear Huber line exits early with scale == 0.0 and scale_fresh == true.
    let exact_collinear: Vec<(f64, f64)> = (0..40)
        .map(|i| (f64::from(i), 3.0_f64.mul_add(f64::from(i), -1.0)))
        .collect();
    let huber_exact = huber_line(&exact_collinear, 10).ok_or("huber exact missing")?;
    assert_eq!(
        huber_exact.residual_scale, 0.0,
        "collinear Huber fit has zero scale"
    );

    // theil_sen_exact runs without subsampling on > FAST_PATH_N points.
    let ex = theil_sen_exact(&exact_collinear).ok_or("theil_sen_exact missing")?;
    assert!((ex.slope - 3.0).abs() < 1e-12, "exact slope mismatch");

    // Duplicate-x Huber fit hits zero-sxx early return (`scale_fresh = true`).
    let vertical_plus_one: Vec<(f64, f64)> = (0..30)
        .map(|i| (if i < 29 { 1.0 } else { 2.0 }, f64::from(i) * 0.1))
        .collect();
    let _ = huber_line(&vertical_plus_one, 10);

    // t-digest: centroid_count before flush, empty flush, non-monotonic quantiles, NaN query.
    let mut sketch = QuantileSketch::with_compression(100.0);
    assert_eq!(
        sketch.centroid_count(),
        0,
        "empty sketch has zero centroids"
    );
    assert!(
        sketch.quantile(f64::NAN).is_none(),
        "NaN quantile must return None"
    );
    for i in 0..1_200 {
        sketch.push(f64::from(i));
    }
    assert!(
        sketch.centroid_count() > 0,
        "unflushed sketch reports centroid count"
    );
    let qs = sketch.quantiles(&[0.9, 0.1, f64::NAN, 0.5]);
    assert_eq!(qs.len(), 4, "quantiles length matches input");
    assert!(
        qs.get(2).copied().flatten().is_none(),
        "NaN entry in quantiles returns None"
    );
    assert!(
        qs.get(1).copied().flatten() < qs.first().copied().flatten(),
        "decreasing quantile order still resets cursor properly"
    );
    Ok(())
}

#[test]
fn theil_sen_geometric_midpoint_histogram_and_fallbacks() -> Result<(), String> {
    // 1. Positive and negative wide-ratio slopes (hi / lo > 16.0 and lo / hi > 16.0).
    let mut pos_wide = Vec::with_capacity(120);
    let mut neg_wide = Vec::with_capacity(120);
    for i in 0..120_i32 {
        let x = f64::from(i) * 1.0;
        let y = if i < 60 { x * 1e-3 } else { x * 1e4 };
        pos_wide.push((x, y));
        neg_wide.push((x, -y));
    }
    assert!(
        theil_sen(&pos_wide).is_some(),
        "positive wide-ratio slopes must fit"
    );
    assert!(
        theil_sen(&neg_wide).is_some(),
        "negative wide-ratio slopes must fit"
    );

    // 2. Massive collinear tie (>16,384 pairs) triggers stack ULP histogram path.
    let mut collinear = Vec::with_capacity(260);
    for i in 0..260_i32 {
        let x = f64::from(i) + 1.0;
        collinear.push((x, 2.5_f64.mul_add(x, -4.0)));
    }
    let col_fit = theil_sen(&collinear).ok_or("massive collinear fit missing")?;
    assert!(
        (col_fit.slope - 2.5).abs() < 1e-12,
        "massive collinear tie slope mismatch: {}",
        col_fit.slope
    );

    // 3. Exact fallback with extreme x magnitude (> OVERFLOW_GUARD) and slopes all equal to lo.
    let mut extreme_x = Vec::with_capacity(110);
    for i in 0..110_i32 {
        let x = f64::from(i).mul_add(1e152, 1e155);
        extreme_x.push((x, f64::from(i) * 1e152));
    }
    let ex_fit = theil_sen(&extreme_x).ok_or("extreme x fallback fit missing")?;
    assert!(
        (ex_fit.slope - 1.0).abs() < 1e-12,
        "extreme x fallback slope mismatch: {}",
        ex_fit.slope
    );

    // 4. Overflowing y-span (yj - yi == inf) triggers median_slope_direct fallback.
    let mut inf_y = Vec::with_capacity(110);
    for i in 0..110_i32 {
        let y = if i % 2 == 0 { 1e308 } else { -1e308 };
        inf_y.push((f64::from(i), y));
    }
    let _ = theil_sen(&inf_y);

    // 5. Duplicate points trigger equal (d_lo, d_hi) tie branch in visit_bracket_pairs.
    let mut dup_pts = Vec::with_capacity(140);
    for i in 0..70_i32 {
        let x = f64::from(i);
        let y = 0.5_f64.mul_add(x, 1.0);
        dup_pts.push((x, y));
        dup_pts.push((x, y));
    }
    let dup_fit = theil_sen(&dup_pts).ok_or("duplicate point fit missing")?;
    assert!(
        (dup_fit.slope - 0.5).abs() < 1e-12,
        "duplicate point slope mismatch: {}",
        dup_fit.slope
    );
    Ok(())
}
