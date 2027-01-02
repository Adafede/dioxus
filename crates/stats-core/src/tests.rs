// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

use crate::{QuantileSketch, Reservoir, RunningMoments, SplitMix64, huber_line, theil_sen};

mod validation;

fn uniform(rng: &mut SplitMix64) -> f64 {
    let bits = rng.next_u64() >> 11;
    f64::from(u32::try_from(bits >> 21).unwrap_or(0)) / f64::from(u32::MAX)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test positions are small non-negative integers after floor()"
)]
fn index_of(pos: f64) -> usize {
    pos.max(0.0) as usize
}

fn exact_quantile(sorted: &[f64], q: f64) -> f64 {
    let n = sorted.len();
    let pos = q * crate::usize_weight(n - 1);
    let lo = pos.floor();
    let frac = pos - lo;
    let lo_idx = index_of(lo);
    let a = sorted.get(lo_idx).copied().unwrap_or(f64::NAN);
    let b = sorted.get(lo_idx + 1).copied().unwrap_or(a);
    (b - a).mul_add(frac, a)
}

#[test]
fn moments_match_two_pass_formulas() {
    let data = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0];
    let mut m = RunningMoments::default();
    for &x in &data {
        m.push(x);
    }
    m.push(f64::NAN);
    assert_eq!(m.count(), 8, "NaN must be ignored");
    assert!((m.mean() - 5.0).abs() < 1e-12, "mean {}", m.mean());
    // Unbiased variance of the classic example: 32 / 7.
    assert!(
        (m.variance() - 32.0 / 7.0).abs() < 1e-12,
        "var {}",
        m.variance()
    );
    let rms = (data.iter().map(|x| x * x).sum::<f64>() / 8.0).sqrt();
    assert!((m.rms() - rms).abs() < 1e-12, "rms {}", m.rms());
    assert!(m.std_error() > 0.0, "standard error is positive");
}

#[test]
fn empty_moments_are_zero() {
    let m = RunningMoments::default();
    assert!(m.variance().abs() < f64::EPSILON, "empty variance is zero");
    assert!(
        m.std_error().abs() < f64::EPSILON,
        "empty std error is zero"
    );
}

#[test]
fn small_sketch_reproduces_sample_quantiles_exactly() {
    let mut sketch = QuantileSketch::new();
    let data = [9.0, 1.0, 5.0, 3.0, 7.0, 2.0];
    for &x in &data {
        sketch.push(x);
    }
    let mut sorted = data.to_vec();
    sorted.sort_by(f64::total_cmp);
    for q in [0.0, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0] {
        let got = sketch.quantile(q).unwrap_or(f64::NAN);
        let want = exact_quantile(&sorted, q);
        assert!((got - want).abs() < 1e-9, "q={q}: got {got}, want {want}");
    }
    assert_eq!(sketch.min(), Some(1.0), "exact min");
    assert_eq!(sketch.max(), Some(9.0), "exact max");
}

#[test]
fn large_sketch_stays_bounded_and_accurate() {
    let mut sketch = QuantileSketch::new();
    let mut rng = SplitMix64::new(7);
    let mut values = Vec::new();
    for _ in 0..200_000 {
        let v = uniform(&mut rng) * 100.0;
        sketch.push(v);
        values.push(v);
    }
    values.sort_by(f64::total_cmp);
    assert!(
        sketch.centroid_count() < 1_000,
        "centroids {}",
        sketch.centroid_count()
    );
    for q in [0.01, 0.25, 0.5, 0.75, 0.99] {
        let got = sketch.quantile(q).unwrap_or(f64::NAN);
        let want = exact_quantile(&values, q);
        assert!((got - want).abs() < 0.2, "q={q}: got {got}, want {want}");
    }
    let qs = sketch.quantiles(&[0.5, f64::NAN]);
    assert_eq!(qs.len(), 2, "one answer per request");
    assert!(
        qs.get(1).copied().flatten().is_none(),
        "NaN quantile is None"
    );
}

#[test]
fn empty_sketch_has_no_quantiles() {
    let sketch = QuantileSketch::default();
    assert!(sketch.median().is_none(), "empty sketch has no median");
    assert!(sketch.min().is_none(), "empty sketch has no min");
}

#[test]
fn reservoir_is_seeded_bounded_and_uniform() {
    let mut a = Reservoir::new(1_000, 3);
    let mut b = Reservoir::new(1_000, 3);
    for i in 0..100_000_u32 {
        a.push(i);
        b.push(i);
    }
    assert_eq!(a, b, "same seed, same sample");
    assert_eq!(a.items().len(), 1_000, "capacity respected");
    assert_eq!(a.seen(), 100_000, "seen counts every offer");
    let late = a.items().iter().filter(|&&i| i >= 50_000).count();
    assert!(
        (400..=600).contains(&late),
        "second half share {late} not uniform"
    );
}

#[test]
fn split_mix_below_handles_zero_bound() {
    let mut rng = SplitMix64::new(1);
    assert_eq!(rng.below(0), 0, "zero bound maps to zero");
    assert!(rng.below(10) < 10, "bounded draw");
}

#[test]
fn theil_sen_ignores_gross_outliers() -> Result<(), String> {
    let mut pts: Vec<(f64, f64)> = (0..50)
        .map(|i| {
            let x = f64::from(i) * 20.0 + 100.0;
            (x, 2.0e-3f64.mul_add(x, 1.5))
        })
        .collect();
    pts.push((300.0, 500.0));
    pts.push((700.0, -400.0));
    let fit = theil_sen(&pts).ok_or("fit exists for well-spread x")?;
    assert!((fit.slope - 2.0e-3).abs() < 1e-9, "slope {}", fit.slope);
    assert!(
        (fit.intercept - 1.5).abs() < 1e-6,
        "intercept {}",
        fit.intercept
    );
    assert!((fit.predict(1_000.0) - 3.5).abs() < 1e-6, "prediction");
    Ok(())
}

#[test]
fn huber_recovers_noisy_line() -> Result<(), String> {
    let mut rng = SplitMix64::new(11);
    let mut pts: Vec<(f64, f64)> = (0..400)
        .map(|i| {
            let x = f64::from(i) * 2.5 + 50.0;
            let noise = (uniform(&mut rng) - 0.5) * 0.4;
            (x, (-1.0e-3f64).mul_add(x, 3.0) + noise)
        })
        .collect();
    pts.extend((0..20).map(|i| (f64::from(i) * 40.0 + 60.0, 50.0)));
    let fit = huber_line(&pts, 50).ok_or("fit exists for well-spread x")?;
    assert!((fit.slope + 1.0e-3).abs() < 2e-4, "slope {}", fit.slope);
    assert!(
        (fit.intercept - 3.0).abs() < 0.1,
        "intercept {}",
        fit.intercept
    );
    assert_eq!(fit.n, 420, "all finite points used");
    Ok(())
}

#[test]
fn degenerate_fits_return_none() {
    assert!(theil_sen(&[(1.0, 1.0)]).is_none(), "one point has no slope");
    assert!(
        theil_sen(&[(1.0, 1.0), (1.0, 2.0)]).is_none(),
        "identical x has no slope"
    );
    assert!(huber_line(&[], 10).is_none(), "empty input");
}
