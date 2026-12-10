// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Full-MGF recalibrated text rewriting and in-place fragment slice recalibration.

use std::fmt::Write as _;

use mgf::{extract_pepmass_from_line, is_ions_marker};

use super::calibration::recalibrate_fragment_mz;
use super::parsing::{closest_ms2_precursor_mz, parse_fragment_prefix};
use super::types::{CalibrationModel, Peak};
use crate::numeric::da_to_ppm;

fn emit_block_fragments(
    frags: &[(&str, f64, f64)],
    pepmass: Option<f64>,
    model: CalibrationModel,
    out: &mut String,
) {
    let matched = pepmass.and_then(|pm| {
        let ms2 = closest_ms2_precursor_mz(frags.iter().map(|&(_, mz, _)| mz), pm)?;
        Some((pm, ms2 - pm))
    });
    for &(raw, mz, intensity) in frags {
        if let Some((pm, delta)) = matched {
            let corrected = recalibrate_fragment_mz(mz, delta, pm, model);
            let _ = write!(out, "{corrected} {intensity}");
            for extra in raw.split_whitespace().skip(2) {
                out.push(' ');
                out.push_str(extra);
            }
        } else {
            out.push_str(raw);
        }
        out.push('\n');
    }
}

/// Rewrites MGF text with MS2 fragment `m/z` values recalibrated per spectrum block.
#[must_use]
pub fn generate_recalibrated_mgf(original_content: &str, model: CalibrationModel) -> String {
    if !model.is_active() {
        return original_content.to_owned();
    }

    let mut out = String::with_capacity(original_content.len());
    let mut frags: Vec<(&str, f64, f64)> = Vec::new();
    let mut iter = original_content.lines().peekable();
    let mut is_first = true;

    while let Some(line) = iter.next() {
        let probe = if is_first {
            is_first = false;
            line.trim_start_matches('\u{feff}')
        } else {
            line
        };
        out.push_str(line);
        out.push('\n');
        if !is_ions_marker(probe, "BEGIN IONS") {
            continue;
        }

        let mut pepmass = None;
        let mut end_marker = None;
        frags.clear();

        while iter
            .peek()
            .is_some_and(|next| !is_ions_marker(next, "BEGIN IONS"))
        {
            let Some(record_line) = iter.next() else {
                break;
            };
            if is_ions_marker(record_line, "END IONS") {
                end_marker = Some(record_line);
                break;
            }
            if let Some(pm) = extract_pepmass_from_line(record_line) {
                pepmass = Some(pm);
            } else if let Some((mz, intensity)) = parse_fragment_prefix(record_line) {
                frags.push((record_line, mz, intensity));
                continue;
            }
            out.push_str(record_line);
            out.push('\n');
        }

        emit_block_fragments(&frags, pepmass, model, &mut out);
        if let Some(end_line) = end_marker {
            out.push_str(end_line);
            out.push('\n');
        }
    }
    out
}

/// Recalibrates `fragments` in place using `precursor_ms1` and `precursor_ms2`.
pub fn recalibrate_fragments(
    fragments: &mut [Peak],
    precursor_ms1: f64,
    precursor_ms2: f64,
    model: CalibrationModel,
) {
    if !precursor_ms1.is_finite() || !precursor_ms2.is_finite() || precursor_ms1 <= 0.0 {
        return;
    }
    let delta = precursor_ms2 - precursor_ms1;
    let negligible = match model {
        CalibrationModel::None => true,
        CalibrationModel::OrbitrapPPM { .. } => da_to_ppm(delta, precursor_ms1).abs() < 1e-7,
        CalibrationModel::TOFDa { .. } => delta.abs() < 1e-14,
    };
    if negligible {
        return;
    }
    for peak in fragments {
        peak.mz = recalibrate_fragment_mz(peak.mz, delta, precursor_ms1, model);
    }
}
