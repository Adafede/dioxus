// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use super::*;
use mgf_analysis_core::ErrorUnit;

#[test]
fn render_cumulative_error_three_curves_empty_arrays_returns_ok_empty() -> Result<(), PlotError> {
    let svg = render_cumulative_error_three_curves(&[], &[], &[], ErrorUnit::Ppm, &[])?;
    assert_eq!(svg, "");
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
    assert_eq!(svg, "");
    Ok(())
}

#[test]
fn render_cumulative_error_three_curves_single_point_returns_ok_with_svg() -> Result<(), PlotError>
{
    let svg = render_cumulative_error_three_curves(&[1.0], &[2.0], &[0.5], ErrorUnit::Ppm, &[5.0])?;
    assert!(svg.contains("<svg"), "expected SVG root element");
    assert!(
        svg.contains("<polyline") || svg.contains("<path"),
        "expected curve geometry"
    );
    Ok(())
}

// ── internal helpers ─────────────────────────────────────────────

#[test]
fn cumulative_points_empty_returns_empty_vec() {
    let result = cumulative_points(&[]);
    assert_eq!(result, Vec::new());
}

#[test]
fn cumulative_points_filters_non_finite_and_coalesces_ties() {
    let result = cumulative_points(&[-2.0, f64::NAN, 1.0, 1.0, f64::INFINITY]);
    assert_eq!(result, vec![(1.0, 2.0 / 3.0 * 100.0), (2.0, 100.0)]);
    let stepped = step_series(&[(1.0, 100.0)], 0.0, 2.0);
    assert_eq!(
        stepped,
        vec![(0.0, 0.0), (1.0, 0.0), (1.0, 100.0), (2.0, 100.0)],
        "single point must produce vertical step from 0 to 100%"
    );
}

#[test]
fn append_cumulative_legend_no_svg_tag_is_noop() {
    let input = "no svg here";
    let result = append_cumulative_legend(input.to_string());
    assert_eq!(result, input);
}

#[test]
fn cumulative_legend_text_starts_inside_1200px_canvas() -> Result<(), PlotError> {
    let svg = render_cumulative_error_three_curves(&[1.0], &[2.0], &[0.5], ErrorUnit::Ppm, &[5.0])?;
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
