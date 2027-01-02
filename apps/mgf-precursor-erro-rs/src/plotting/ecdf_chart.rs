// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Log-scale ECDF SVG renderer and shared mesh styling helpers.

use mgf_analysis_core::{ErrorUnit, usize_to_f64};
use plotters::chart::MeshStyle;
use plotters::prelude::*;

use super::svg_helpers::embed_svg_legend;
use super::{
    ACCENT_RGB, MESH_AXIS_RGB, MESH_BOLD_RGB, MESH_LIGHT_RGB, PLOT_LEGEND_MARGIN, PLOT_SIZE,
    format_threshold_value, tolerance_step_color, tolerance_step_rgb,
};
use crate::errors::PlotError;

const ECDF_COALESCE_THRESHOLD: usize = 2_048;
const ECDF_LOG_X_BUCKETS: f64 = 1_600.0;

pub(super) fn apply_mesh_theme<X: Ranged, Y: Ranged, DB: DrawingBackend>(
    mesh: &mut MeshStyle<'_, '_, X, Y, DB>,
    x_desc: &str,
    y_desc: &str,
) {
    mesh.axis_style(ShapeStyle::from(&MESH_AXIS_RGB))
        .light_line_style(ShapeStyle::from(&MESH_LIGHT_RGB))
        .bold_line_style(ShapeStyle::from(&MESH_BOLD_RGB))
        .x_desc(x_desc)
        .y_desc(y_desc)
        .x_label_style(("sans-serif", 11).into_font())
        .y_label_style(("sans-serif", 11).into_font());
}

pub(super) const fn fallback_y_limit(unit: ErrorUnit) -> f64 {
    match unit {
        ErrorUnit::Ppm => 10.0,
        ErrorUnit::Mda => 5.0,
    }
}

fn ecdf_polyline(values: &[f64], x_min: f64, x_max: f64) -> Vec<(f64, f64)> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return Vec::new();
    }
    sorted.sort_by(f64::total_cmp);

    let total = usize_to_f64(sorted.len());
    let coalesce = sorted.len() > ECDF_COALESCE_THRESHOLD && x_min > 0.0 && x_max > x_min;
    let log_min = x_min.ln();
    let inv_log_span = if coalesce {
        ECDF_LOG_X_BUCKETS / (x_max.ln() - log_min)
    } else {
        0.0
    };
    let cap = if coalesce {
        3_204
    } else {
        sorted.len().saturating_mul(2) + 2
    };
    let mut pts = Vec::with_capacity(cap);
    pts.push((x_min, 0.0));
    let mut i = 0usize;
    let mut prev_y = 0.0;
    let mut last_x = x_min;
    let mut active_bucket: Option<(u32, f64, f64, f64)> = None;
    let flush_bucket = |pts: &mut Vec<(f64, f64)>,
                        prev_y: &mut f64,
                        last_x: &mut f64,
                        bucket: (u32, f64, f64, f64)| {
        let (_, x_lo, x_hi, y_hi) = bucket;
        pts.push((x_lo, *prev_y));
        pts.push((x_hi, y_hi));
        *prev_y = y_hi;
        *last_x = x_hi;
    };

    while let Some(&v) = sorted.get(i) {
        if v > x_max {
            if let Some(bucket) = active_bucket.take() {
                flush_bucket(&mut pts, &mut prev_y, &mut last_x, bucket);
            }
            pts.push((x_max, prev_y));
            last_x = x_max;
            break;
        }
        let mut next = i + 1;
        while sorted.get(next).is_some_and(|&w| w.total_cmp(&v).is_eq()) {
            next += 1;
        }
        let y = usize_to_f64(next) / total;
        let x = v.max(x_min);
        if coalesce {
            let scaled = ((x.ln() - log_min) * inv_log_span).clamp(0.0, ECDF_LOG_X_BUCKETS);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "scaled is explicitly clamped to 0.0..=1600.0"
            )]
            let bucket_id = scaled as u32;
            match active_bucket {
                Some((id, x_lo, _, _)) if id == bucket_id => {
                    active_bucket = Some((id, x_lo, x, y));
                }
                Some(prev_bucket) => {
                    flush_bucket(&mut pts, &mut prev_y, &mut last_x, prev_bucket);
                    active_bucket = Some((bucket_id, x, x, y));
                }
                None => active_bucket = Some((bucket_id, x, x, y)),
            }
        } else {
            pts.push((x, prev_y));
            pts.push((x, y));
            prev_y = y;
            last_x = x;
        }
        i = next;
    }
    if let Some(bucket) = active_bucket.take() {
        flush_bucket(&mut pts, &mut prev_y, &mut last_x, bucket);
    }
    if last_x < x_max {
        pts.push((x_max, prev_y));
    }
    pts
}

fn ecdf_x_bounds(values: &[f64], thresholds: &[f64], unit: ErrorUnit) -> (f64, f64) {
    let mut obs_min = f64::INFINITY;
    let mut obs_max = 0.0_f64;
    for &v in values {
        if v.is_finite() {
            obs_min = obs_min.min(v);
            obs_max = obs_max.max(v);
        }
    }
    let x_min = if obs_min.is_finite() {
        obs_min.max(1e-6)
    } else {
        1e-6
    };
    let threshold_max = thresholds.iter().copied().fold(0.0, f64::max).max(1e-6);
    let x_max = (obs_max.max(threshold_max) * 1.03)
        .max(x_min + 1e-3)
        .max(fallback_y_limit(unit));
    (x_min, x_max)
}

pub(crate) fn render_ecdf_svg(
    values: &[f64],
    thresholds: &[f64],
    unit: ErrorUnit,
) -> Result<String, PlotError> {
    let unit_str = unit.as_str();
    let legend: Vec<_> = thresholds
        .iter()
        .enumerate()
        .map(|(i, &t)| {
            (
                format!("≤ {} {unit_str}", format_threshold_value(t)),
                tolerance_step_color(i, 5),
            )
        })
        .collect();
    let (x_min, x_max) = ecdf_x_bounds(values, thresholds, unit);
    let x_desc = match unit {
        ErrorUnit::Ppm => format!("Relative error ({unit_str})"),
        ErrorUnit::Mda => format!("Absolute error ({unit_str})"),
    };

    let mut svg = String::new();
    {
        let root = SVGBackend::with_string(&mut svg, PLOT_SIZE).into_drawing_area();
        root.fill(&WHITE)?;
        let mut chart = ChartBuilder::on(&root)
            .margin_top(12)
            .margin_right(32)
            .margin_bottom(PLOT_LEGEND_MARGIN)
            .margin_left(48)
            .set_label_area_size(LabelAreaPosition::Left, 72)
            .set_label_area_size(LabelAreaPosition::Bottom, 64)
            .build_cartesian_2d((x_min..x_max).log_scale(), 0.0..1.0)?;

        let mut mesh = chart.configure_mesh();
        apply_mesh_theme(&mut mesh, &x_desc, "Cumulative fraction");
        mesh.draw()?;

        chart.draw_series(LineSeries::new(
            [(x_min, 0.0), (x_max, 0.0)],
            ShapeStyle::from(&RGBColor(203, 213, 225)).stroke_width(1),
        ))?;

        let curve = ecdf_polyline(values, x_min, x_max);
        if !curve.is_empty() {
            chart.draw_series(LineSeries::new(
                curve,
                ShapeStyle::from(&ACCENT_RGB).stroke_width(2),
            ))?;
        }
        for (i, &threshold) in thresholds.iter().enumerate() {
            if (x_min..=x_max).contains(&threshold) {
                let rgb = tolerance_step_rgb(i, 5);
                chart.draw_series(LineSeries::new(
                    [(threshold, 0.0), (threshold, 1.0)],
                    ShapeStyle::from(&rgb).stroke_width(1),
                ))?;
            }
        }
        root.present()?;
    }
    Ok(embed_svg_legend(
        svg,
        &legend,
        "Thresholds",
        f64::from(PLOT_SIZE.0),
        f64::from(PLOT_SIZE.1),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_ecdf_svg_empty_values_returns_ok() {
        let result = render_ecdf_svg(&[], &[], ErrorUnit::Ppm);
        assert!(
            result.is_ok(),
            "empty ECDF input should be handled gracefully, got {result:?}"
        );
    }

    #[test]
    fn render_ecdf_svg_nan_and_inf_values_returns_ok() {
        let values = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
        let points = ecdf_polyline(&values, 1e-6, 10.0);
        assert_eq!(
            points,
            Vec::<(f64, f64)>::new(),
            "empty or all-non-finite values must not emit a fake diagonal"
        );
        let result = render_ecdf_svg(&values, &[1.0, 5.0, 10.0], ErrorUnit::Ppm);
        assert!(
            result.is_ok(),
            "NaN/inf values should be filtered, not panic, got {result:?}"
        );

        let small_a = 1e-20;
        let small_b = 1e-17;
        let small_pts = ecdf_polyline(&[small_a, small_b], 1e-22, 1.0);
        assert!(
            small_pts.len() >= 6,
            "distinct small log-scale values must not be merged by f64::EPSILON: {small_pts:?}"
        );
    }

    #[test]
    fn render_ecdf_svg_single_value_returns_ok() {
        let result = render_ecdf_svg(&[5.0], &[1.0, 5.0, 10.0], ErrorUnit::Ppm);
        assert!(result.is_ok(), "single ECDF value should not panic");
    }

    #[test]
    fn ecdf_helpers_fallback_limits_and_monotonic_large_series() {
        assert!(
            (fallback_y_limit(ErrorUnit::Ppm) - 10.0).abs() < 1e-12,
            "ppm fallback y_limit"
        );
        assert!(
            (fallback_y_limit(ErrorUnit::Mda) - 5.0).abs() < 1e-12,
            "mDa fallback y_limit"
        );

        let large_vals: Vec<f64> = (1..=60_000).map(|i| f64::from(i) * 0.001).collect();
        let ecdf = ecdf_polyline(&large_vals, 0.001, 50.0);
        assert!(ecdf.len() > 100, "ecdf emitted steps");
        assert!(
            ecdf.is_sorted_by(|a, b| a.0 <= b.0 && a.1 <= b.1),
            "ecdf must be non-decreasing in both axes"
        );
        let bounded: Vec<f64> = (1..=3_000).map(|i| f64::from(i) * 0.001).collect();
        let bounded_ecdf = ecdf_polyline(&bounded, 0.001, 10.0);
        assert!(
            bounded_ecdf
                .last()
                .is_some_and(|&(x, y)| x >= 10.0 && y >= 0.999),
            "coalesced ECDF must flush trailing bucket and reach x_max"
        );
    }
}
