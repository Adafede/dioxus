// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Three-curve cumulative error distribution SVG renderer for MS1 and MS2 diagnostics.

use std::fmt::Write as _;

use mgf_analysis_core::{ErrorUnit, usize_to_f64};
use plotters::prelude::*;

use super::svg_helpers::inject_before_closing_svg;
use super::{AFTER_RGB, MS1_BEFORE_RGB, MS2_BEFORE_RGB, tolerance_step_rgb};
use crate::errors::PlotError;

fn cumulative_abs_curve(values: &[f64]) -> Vec<(f64, f64)> {
    let mut vals: Vec<f64> = values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .map(f64::abs)
        .collect();
    if vals.is_empty() {
        return Vec::new();
    }
    vals.sort_unstable_by(f64::total_cmp);
    let total = usize_to_f64(vals.len());
    let mut out = Vec::with_capacity(vals.len());
    let mut i = 0usize;
    while let Some(&v) = vals.get(i) {
        let mut next = i + 1;
        while vals.get(next).is_some_and(|&w| w.total_cmp(&v).is_eq()) {
            next += 1;
        }
        out.push((v, usize_to_f64(next) / total * 100.0));
        i = next;
    }
    out
}

fn step_polyline(pts: &[(f64, f64)], x_min: f64, x_max: f64) -> Vec<(f64, f64)> {
    let mut stepped = Vec::with_capacity(pts.len().saturating_mul(2) + 2);
    stepped.push((x_min, 0.0));
    let mut prev_y = 0.0;
    for &(x, y) in pts {
        stepped.push((x, prev_y));
        stepped.push((x, y));
        prev_y = y;
    }
    stepped.push((x_max, prev_y));
    stepped
}

fn append_three_curve_legend(svg: String) -> String {
    inject_before_closing_svg(svg, |out| {
        let entries = [
            ("MS1 Precursor (PEPMASS)", MS1_BEFORE_RGB),
            ("MS2 Before Correction", MS2_BEFORE_RGB),
            ("MS2 After Correction", AFTER_RGB),
        ];
        out.push_str(
            r##"<g id="legend" font-size="12" font-family="sans-serif"><rect x="972" y="14" width="218" height="68" rx="4" fill="white" fill-opacity="0.9" stroke="#cbd5e1" stroke-width="1"/>"##,
        );
        for (i, (label, rgb)) in entries.iter().enumerate() {
            let y = 30 + i * 20;
            let _ = write!(
                out,
                r#"<rect x="980" y="{}" width="15" height="15" fill="rgb({},{},{})" stroke="none"/><text x="1000" y="{y}" fill="black" font-size="12">{label}</text>"#,
                y - 10,
                rgb.0,
                rgb.1,
                rgb.2
            );
        }
        out.push_str("</g>");
    })
}

fn curves_x_bounds(min_err: f64, max_err: f64) -> (f64, f64) {
    let half_span = max_err / 2.0 - min_err / 2.0;
    let pad = if half_span > 0.0 {
        (half_span * 2.0) * 0.08
    } else {
        (max_err.abs() * 0.1).max(1e-3)
    };
    ((min_err - pad).max(0.0), max_err + pad)
}

pub(crate) fn render_cumulative_error_three_curves(
    error_ms1: &[f64],
    error_before: &[f64],
    error_after: &[f64],
    unit: ErrorUnit,
    thresholds: &[f64],
) -> Result<String, PlotError> {
    let inputs = [
        (error_ms1, MS1_BEFORE_RGB),
        (error_before, MS2_BEFORE_RGB),
        (error_after, AFTER_RGB),
    ];
    let mut curves = Vec::with_capacity(3);
    let mut min_err = f64::INFINITY;
    let mut max_err = f64::NEG_INFINITY;
    for (vals, rgb) in inputs {
        let pts = cumulative_abs_curve(vals);
        if let (Some(&(lo, _)), Some(&(hi, _))) = (pts.first(), pts.last()) {
            min_err = min_err.min(lo);
            max_err = max_err.max(hi);
            curves.push((pts, rgb));
        }
    }
    if curves.is_empty() {
        return Ok(String::new());
    }

    let (x_min, x_max) = curves_x_bounds(min_err, max_err);
    let unit_str = unit.as_str();

    let mut svg = String::new();
    {
        let root = SVGBackend::with_string(&mut svg, (1200, 600)).into_drawing_area();
        root.fill(&WHITE)?;
        let mut chart = ChartBuilder::on(&root)
            .caption(
                format!("Cumulative Error Distribution ({unit_str})"),
                ("sans-serif", 18),
            )
            .margin(15)
            .x_label_area_size(60)
            .y_label_area_size(70)
            .build_cartesian_2d(x_min..x_max, 0.0..100.0)?;
        chart
            .configure_mesh()
            .x_desc(format!("Absolute Error ({unit_str})"))
            .y_desc("Cumulative Percentage (%)")
            .draw()?;

        for (i, &threshold) in thresholds.iter().enumerate() {
            if (x_min..=x_max).contains(&threshold) {
                let rgb = tolerance_step_rgb(i, 5);
                chart.draw_series(LineSeries::new(
                    [(threshold, 0.0), (threshold, 100.0)],
                    ShapeStyle::from(&rgb).stroke_width(1),
                ))?;
            }
        }
        for (pts, rgb) in curves {
            chart.draw_series(LineSeries::new(
                step_polyline(&pts, x_min, x_max),
                ShapeStyle::from(&rgb).stroke_width(1),
            ))?;
        }
        root.present()?;
    }
    Ok(append_three_curve_legend(svg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgf_analysis_core::ErrorUnit;

    #[test]
    fn render_cumulative_error_three_curves_empty_arrays_returns_ok_empty() -> Result<(), PlotError>
    {
        let svg = render_cumulative_error_three_curves(&[], &[], &[], ErrorUnit::Ppm, &[])?;
        assert_eq!(svg, "", "empty input should produce empty SVG string");
        Ok(())
    }

    #[test]
    fn render_cumulative_error_three_curves_all_nan_returns_ok_empty() -> Result<(), PlotError> {
        let svg = render_cumulative_error_three_curves(
            &[f64::NAN],
            &[f64::NAN],
            &[f64::NAN],
            ErrorUnit::Ppm,
            &[],
        )?;
        assert_eq!(svg, "", "all-NaN input should produce empty SVG string");
        Ok(())
    }

    #[test]
    fn render_cumulative_error_three_curves_single_point_returns_ok_with_svg()
    -> Result<(), PlotError> {
        let svg =
            render_cumulative_error_three_curves(&[1.0], &[2.0], &[0.5], ErrorUnit::Ppm, &[5.0])?;
        assert!(svg.contains("<svg"), "expected SVG root element");
        assert!(
            svg.contains("<polyline") || svg.contains("<path"),
            "expected curve geometry"
        );
        Ok(())
    }

    #[test]
    fn cumulative_points_empty_returns_empty_vec() {
        let result = cumulative_abs_curve(&[]);
        assert_eq!(
            result,
            Vec::new(),
            "empty input yields no cumulative points"
        );
    }

    #[test]
    fn cumulative_points_filters_non_finite_and_coalesces_ties() {
        let result = cumulative_abs_curve(&[-2.0, f64::NAN, 1.0, 1.0, f64::INFINITY]);
        assert_eq!(
            result,
            vec![(1.0, 2.0 / 3.0 * 100.0), (2.0, 100.0)],
            "ties should coalesce and non-finite entries should be dropped"
        );
        let stepped = step_polyline(&[(1.0, 100.0)], 0.0, 2.0);
        assert_eq!(
            stepped,
            vec![(0.0, 0.0), (1.0, 0.0), (1.0, 100.0), (2.0, 100.0)],
            "single point must produce vertical step from 0 to 100%"
        );
    }

    #[test]
    fn append_cumulative_legend_no_svg_tag_is_noop() {
        let input = "no svg here";
        let result = append_three_curve_legend(input.to_string());
        assert_eq!(result, input, "legend injection without </svg> is a no-op");
    }

    #[test]
    fn cumulative_legend_text_starts_inside_1200px_canvas() -> Result<(), PlotError> {
        let svg =
            render_cumulative_error_three_curves(&[1.0], &[2.0], &[0.5], ErrorUnit::Ppm, &[5.0])?;
        assert!(
            svg.contains(r#"x="990""#) || svg.contains(r#"x="980""#),
            "legend rect must leave enough horizontal room for label inside 1200px canvas: {svg}"
        );
        assert!(
            svg.contains(r#"id="legend""#) && svg.contains(r##"stroke="#cbd5e1""##),
            "legend group must include a framed background box: {svg}"
        );
        let tight_svg = render_cumulative_error_three_curves(
            &[0.001, 0.002],
            &[0.003],
            &[0.001],
            ErrorUnit::Mda,
            &[],
        )?;
        assert!(
            !tight_svg.contains(">0.10"),
            "tight sub-mDa axis should use proportional margin instead of hard 0.1 floor: {tight_svg}"
        );
        Ok(())
    }
}
