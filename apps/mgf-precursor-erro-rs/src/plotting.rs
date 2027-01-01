// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! SVG plotting palettes, threshold formatting, and diagnostic chart renderers.

use mgf_analysis_core::AdductFamily;
use plotters::style::{RGBAColor, RGBColor, ShapeStyle};
use prismatica::crameri::BATLOW;

pub(crate) mod bias_chart;
pub(crate) mod diag_charts;
pub(crate) mod ecdf_chart;
pub(crate) mod svg_helpers;

pub use diag_charts::{render_fragment_error_histogram, render_fragment_error_vs_mz};

pub(crate) const MESH_AXIS_RGB: RGBColor = RGBColor(148, 163, 184);
pub(crate) const MESH_LIGHT_RGB: RGBColor = RGBColor(241, 245, 249);
pub(crate) const MESH_BOLD_RGB: RGBColor = RGBColor(216, 224, 233);
pub(crate) const MS2_BEFORE_RGB: RGBColor = RGBColor(255, 140, 0);
pub(crate) const AFTER_RGB: RGBColor = RGBColor(34, 136, 51);
pub(crate) const ACCENT_RGB: RGBColor = RGBColor(11, 92, 171);
/// Canvas of the titled plots; the bottom margin holds the embedded legend.
pub(crate) const PLOT_SIZE: (u32, u32) = (900, 560);
pub(crate) const PLOT_LEGEND_MARGIN: u32 = 80;

const fn tol_color(rank: usize) -> (&'static str, (u8, u8, u8)) {
    match rank % 8 {
        0 => ("#4477AA", (0x44, 0x77, 0xAA)),
        1 => ("#66CCEE", (0x66, 0xCC, 0xEE)),
        2 => ("#228833", (0x22, 0x88, 0x33)),
        3 => ("#CCBB44", (0xCC, 0xBB, 0x44)),
        4 => ("#EE6677", (0xEE, 0x66, 0x77)),
        5 => ("#AA3377", (0xAA, 0x33, 0x77)),
        6 => ("#BBBBBB", (0xBB, 0xBB, 0xBB)),
        _ => ("#004488", (0x00, 0x44, 0x88)),
    }
}

pub(crate) fn filled_rgba(rgb: RGBColor, alpha: f64) -> ShapeStyle {
    ShapeStyle::from(&RGBAColor(rgb.0, rgb.1, rgb.2, alpha)).filled()
}

#[must_use]
pub(crate) const fn adduct_family_color_hex(family: AdductFamily) -> &'static str {
    tol_color(family.rank()).0
}

#[must_use]
pub(crate) fn adduct_family_shape_style(family: AdductFamily, alpha: f32) -> ShapeStyle {
    let (_, (r, g, b)) = tol_color(family.rank());
    let clamped = f64::from(alpha.clamp(0.0, 1.0));
    ShapeStyle::from(&RGBAColor(r, g, b, clamped)).filled()
}

fn batlow_rgb(step: usize, total_steps: usize) -> [u8; 3] {
    let n = total_steps.max(2);
    let idx = step.min(n.saturating_sub(1));
    let lut_pos = if n <= 4 {
        match idx {
            0 => 200,
            1 => 150,
            2 => 100,
            _ => 50,
        }
    } else {
        let span = n.saturating_sub(1);
        let denom = u64::try_from(span).unwrap_or(u64::MAX).max(1);
        let num = u64::try_from(idx).unwrap_or(u64::MAX).saturating_mul(255);
        let pos = 255_u64.saturating_sub(num / denom);
        usize::try_from(pos).unwrap_or(usize::MAX)
    };
    BATLOW.lut.get(lut_pos).copied().unwrap_or([0, 0, 0])
}

#[must_use]
pub(crate) fn tolerance_step_color(step: usize, total_steps: usize) -> String {
    let [r, g, b] = batlow_rgb(step, total_steps);
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[must_use]
pub(crate) fn tolerance_step_rgb(step: usize, total_steps: usize) -> RGBColor {
    let [r, g, b] = batlow_rgb(step, total_steps);
    RGBColor(r, g, b)
}

#[must_use]
pub(crate) fn format_threshold_value(value: f64) -> String {
    let raw = format!("{value:.6}");
    let trimmed = raw.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerance_step_color_handles_endpoints_and_large_step_counts_without_overflow() {
        for total in [2usize, 4, 10, 100_000_000] {
            let first = tolerance_step_color(0, total);
            let mid = tolerance_step_color(total / 2, total);
            let last = tolerance_step_color(total - 1, total);
            assert!(
                first.starts_with('#') && first.len() == 7,
                "first hex color malformed: {first}"
            );
            assert!(
                mid.starts_with('#') && mid.len() == 7,
                "mid hex color malformed: {mid}"
            );
            assert!(
                last.starts_with('#') && last.len() == 7,
                "last hex color malformed: {last}"
            );
            assert_ne!(
                first, last,
                "endpoints must map to distinct palette colors for total={total}"
            );
        }
    }

    #[test]
    fn format_threshold_value_trims_trailing_zeros() {
        assert_eq!(format_threshold_value(0.5), "0.5", "trim trailing zeros");
        assert_eq!(format_threshold_value(10.0), "10", "integer formatting");
    }
}
