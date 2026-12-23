// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use stats_core::LineFit;

use crate::{FragmentRecalibration, generate_recalibrated_mgf};

/// A constant +10 ppm error.
fn ten_ppm() -> FragmentRecalibration {
    FragmentRecalibration {
        fit: LineFit {
            intercept: 10.0,
            slope: 0.0,
            residual_scale: 0.0,
            n: 0,
        },
        points: 0,
        spectra: 0,
        folds: 5,
        before_median_abs_ppm: 10.0,
        held_out_median_abs_ppm: 0.0,
        residuals_ppm: Vec::new(),
    }
}

fn mz_of(line: &str) -> f64 {
    line.split_whitespace()
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(f64::NAN)
}

#[test]
fn fragments_are_corrected_and_everything_else_is_kept() {
    let input = "\u{feff}BEGIN IONS\nTITLE=test\nPEPMASS=500.005 10\n100.001 50 a1\n500.005 200\nEND IONS\n# trailer";
    let out = generate_recalibrated_mgf(input, &ten_ppm());
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 7, "{out}");
    assert_eq!(lines.first(), Some(&"\u{feff}BEGIN IONS"));
    assert_eq!(lines.get(2), Some(&"PEPMASS=500.005 10"));
    let first = lines.get(3).copied().unwrap_or("");
    assert!((mz_of(first) - 100.001 / 1.000_01).abs() < 1e-9, "{first}");
    assert!(first.ends_with(" 50 a1"), "{first}");
    assert!((mz_of(lines.get(4).copied().unwrap_or("")) - 500.0).abs() < 1e-4);
    assert_eq!(lines.get(6), Some(&"# trailer"));
}

#[test]
fn lines_outside_blocks_and_unparsable_peaks_are_untouched() {
    let input = "100.0 5\nBEGIN IONS\n-5 3\nnan 2\nEND IONS\n";
    let out = generate_recalibrated_mgf(input, &ten_ppm());
    assert_eq!(out, input);
}

#[test]
fn peaks_without_intensity_are_corrected() {
    let out = generate_recalibrated_mgf("BEGIN IONS\n100.001\nEND IONS\n", &ten_ppm());
    let peak = out.lines().nth(1).unwrap_or("");
    assert!((mz_of(peak) - 100.001 / 1.000_01).abs() < 1e-9, "{peak}");
    assert_eq!(peak.split_whitespace().count(), 1, "{peak}");
}

#[test]
fn corrected_mz_falls_back_on_absurd_fits() {
    let absurd = FragmentRecalibration {
        fit: LineFit {
            intercept: -2.0e6,
            slope: 0.0,
            residual_scale: 0.0,
            n: 0,
        },
        ..ten_ppm()
    };
    assert!((absurd.corrected_mz(150.0) - 150.0).abs() < f64::EPSILON);
}
