// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

// Standalone demonstration of TOF/Orbitrap fragment recalibration and diagnostic SVG rendering.

use std::error::Error;

use mgf_analysis_core::{CalibrationModel, Peak, RecalibrationStats, recalibrate_fragments};
use mgf_precursor_erro_rs::plotting::{
    render_recalibration_diagnostic_histogram, render_recalibration_diagnostic_ppm,
};

fn show_peaks(header: &str, peaks: &[Peak], with_intensity: bool) {
    println!("{header}");
    for (idx, p) in peaks.iter().enumerate() {
        let (mz, intensity) = (p.mz, p.intensity);
        if with_intensity {
            println!("  Fragment {idx}: m/z = {mz:.6}, intensity = {intensity}");
        } else {
            println!("  Fragment {idx}: m/z = {mz:.6}");
        }
    }
}

fn demo_unchanged(banner: &str, note: &str, ms1: f64, ms2: f64, model: CalibrationModel) {
    println!("\n{banner}");
    let mut peaks = [Peak::new(100.0, 5000.0)];
    let before = peaks.first().map_or(f64::NAN, |p| p.mz);
    recalibrate_fragments(&mut peaks, ms1, ms2, model);
    let after = peaks.first().map_or(f64::NAN, |p| p.mz);
    println!("{note}");
    println!("  Before: {before:.6}");
    println!("  After:  {after:.6}");
    println!("  Equal: {}", (before - after).abs() < 1e-10);
}

fn demo_recalibration(ms1: f64, ms2: f64) {
    let base_tof = [
        Peak::new(100.0, 5000.0),
        Peak::new(250.0, 3000.0),
        Peak::new(400.0, 1000.0),
    ];

    println!("\n=== Example 1: TOF Recalibration (Full Correction) ===");
    let mut tof_full = base_tof;
    show_peaks("Before recalibration:", &tof_full, true);
    recalibrate_fragments(&mut tof_full, ms1, ms2, CalibrationModel::tof(1.0));
    show_peaks("\nAfter recalibration (λ = 1.0):", &tof_full, true);

    println!("\n=== Example 2: TOF Recalibration (Partial Correction) ===");
    let mut tof_half = base_tof;
    recalibrate_fragments(&mut tof_half, ms1, ms2, CalibrationModel::tof(0.5));
    show_peaks("After recalibration (λ = 0.5):", &tof_half, true);

    println!("\n=== Example 3: Orbitrap Recalibration (ppm-based) ===");
    let mut orbitrap_peaks = [Peak::new(200.0, 5000.0), Peak::new(400.0, 3000.0)];
    println!("Precursor error: ~10 ppm");
    show_peaks("Before recalibration:", &orbitrap_peaks, false);
    recalibrate_fragments(
        &mut orbitrap_peaks,
        500.0,
        500.005,
        CalibrationModel::orbitrap(1.0),
    );
    show_peaks("\nAfter recalibration (λ = 1.0):", &orbitrap_peaks, false);
}

fn demo_diagnostics() -> RecalibrationStats {
    println!("\n=== Example 4: Diagnostic Metrics Tracking ===");
    let mut stats = RecalibrationStats::new();
    let samples = [
        (10.5, 5.0, 0.005_25, 0.002_50, "protonated"),
        (12.0, 6.0, 0.006_00, 0.003_00, "protonated"),
        (-8.5, -4.0, -0.004_25, -0.002_00, "deprotonated"),
        (9.5, 4.5, 0.004_75, 0.002_25, "protonated"),
        (11.0, 5.5, 0.005_50, 0.002_75, "deprotonated"),
    ];
    for (pre_ppm, post_ppm, pre_da, post_da, fam) in samples {
        stats.push_error(pre_ppm, post_ppm, pre_da, post_da, Some(fam), 10_000);
    }
    stats.compute_statistics();

    println!("Diagnostic Summary:");
    println!("  Total scans: {}", stats.total_count);
    println!("  Sampled: {}", stats.sample_count);
    println!("\n  Error (ppm):");
    println!(
        "    Before: mean = {:.4}, mae = {:.4}, rms = {:.4}, max = {:.4}",
        stats.mean_error_ppm_before,
        stats.mae_error_ppm_before,
        stats.rms_error_ppm_before,
        stats.max_abs_error_ppm_before,
    );
    println!(
        "    After:  mean = {:.4}, mae = {:.4}, rms = {:.4}, max = {:.4}",
        stats.mean_error_ppm_after,
        stats.mae_error_ppm_after,
        stats.rms_error_ppm_after,
        stats.max_abs_error_ppm_after,
    );
    println!(
        "    Improvement: {:.4} ppm (MAE), {:.4} ppm (RMS)",
        stats.mean_error_improvement_ppm(),
        stats.rms_error_improvement_ppm(),
    );
    println!("\n  By adduct family:");
    for (fam, vals) in &stats.error_by_adduct_before {
        println!("    {fam}: {} scans", vals.len());
    }
    stats
}

fn demo_plots(stats: &RecalibrationStats) -> Result<(), Box<dyn Error>> {
    println!("\n=== Example 5: Diagnostic Visualization ===");
    let scatter =
        render_recalibration_diagnostic_ppm(&stats.error_ppm_before, &stats.error_ppm_after)?;
    println!("Generated scatter plot: {} bytes SVG", scatter.len());
    let hist = render_recalibration_diagnostic_histogram(
        &stats.error_ppm_before,
        &stats.error_ppm_after,
        10,
    )?;
    println!("Generated histogram: {} bytes SVG", hist.len());
    println!(
        "MAE improvement: {:.4} ppm",
        stats.mean_error_improvement_ppm()
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let ms1 = 500.0;
    let ms2 = 500.012;

    demo_recalibration(ms1, ms2);
    let stats = demo_diagnostics();
    demo_plots(&stats)?;
    demo_unchanged(
        "=== Example 6: No Correction (λ = 0) ===",
        "With λ = 0.0, fragment m/z should be unchanged:",
        ms1,
        ms2,
        CalibrationModel::tof(0.0),
    );
    demo_unchanged(
        "=== Example 7: Disabled Recalibration ===",
        "With CalibrationModel::None, fragment m/z is unchanged:",
        ms1,
        ms2,
        CalibrationModel::None,
    );

    println!("\n=== All Examples Complete ===");
    Ok(())
}
