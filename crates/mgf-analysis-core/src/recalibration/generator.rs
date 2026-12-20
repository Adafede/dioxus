// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Full-MGF rewriting with recalibrated fragment `m/z` values.

use std::fmt::Write as _;

use mgf::{is_ions_marker, parse_peak_line};

use crate::fragment_fit::FragmentRecalibration;

/// Rewrites MGF text with every fragment `m/z` corrected by `fit`.
///
/// Only peak lines inside `BEGIN IONS ... END IONS` change. Headers (including
/// `PEPMASS`), extra peak columns, lines outside blocks and unparsable lines
/// are kept as they are.
#[must_use]
pub fn generate_recalibrated_mgf(original_content: &str, fit: &FragmentRecalibration) -> String {
    let mut out = String::with_capacity(original_content.len());
    let mut in_block = false;
    for (i, line) in original_content.lines().enumerate() {
        let probe = if i == 0 {
            line.trim_start_matches('\u{feff}')
        } else {
            line
        };
        if is_ions_marker(probe, "BEGIN IONS") {
            in_block = true;
        } else if is_ions_marker(probe, "END IONS") {
            in_block = false;
        } else if in_block
            && !probe.contains('=')
            && let Some(peak) = parse_peak_line(probe)
            && let Some(intensity) = peak.intensity
        {
            let _ = write!(out, "{} {intensity}", fit.corrected_mz(peak.mz));
            for extra in probe.split_whitespace().skip(2) {
                out.push(' ');
                out.push_str(extra);
            }
            out.push('\n');
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}
