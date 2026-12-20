// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Deterministic release-mode benchmark smoke harness for SVG plot renderers.

use std::hint::black_box;
use std::time::Instant;

use mgf_precursor_erro_rs::plotting::{
    render_fragment_error_histogram, render_fragment_error_vs_mz,
};

fn render_once(
    scatter_points: &[(f64, f64, f64)],
    before_ppm: &[f64],
    after_ppm: &[f64],
) -> Result<usize, Box<dyn std::error::Error>> {
    let p = render_fragment_error_vs_mz(scatter_points)?;
    let h = render_fragment_error_histogram(before_ppm, after_ppm, 24)?;
    assert!(
        !p.is_empty() && !h.is_empty(),
        "plot rendering produced empty SVG"
    );
    Ok(p.len() + h.len())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let before_ppm: Vec<f64> = (0..5_000)
        .map(|i| (f64::from(i % 100) - 50.0) * 0.2)
        .collect();
    let after_ppm: Vec<f64> = (0..5_000)
        .map(|i| (f64::from(i % 100) - 50.0) * 0.05)
        .collect();
    let scatter_points: Vec<(f64, f64, f64)> = before_ppm
        .iter()
        .zip(&after_ppm)
        .enumerate()
        .map(|(i, (&b, &a))| (f64::from(u32::try_from(i % 900).unwrap_or(0)) + 100.0, b, a))
        .collect();
    let _unused = black_box(render_once(&scatter_points, &before_ppm, &after_ppm)?);
    let mut times_ms = [0.0f64; 3];
    for slot in &mut times_ms {
        let start = Instant::now();
        let _unused = black_box(render_once(&scatter_points, &before_ppm, &after_ppm)?);
        *slot = start.elapsed().as_secs_f64() * 1000.0;
    }
    times_ms.sort_by(f64::total_cmp);
    println!(
        "{:<36} {:>9.3} ms",
        "mgf_plotting_diag_and_hist", times_ms[1]
    );
    Ok(())
}
