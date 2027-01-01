// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Fragment-recalibration scatter (ppm against m/z) and paired histogram SVG renderers.

use mgf_analysis_core::{floor_to_usize, usize_to_f64};
use plotters::prelude::*;

use super::ecdf_chart::apply_mesh_theme;
use super::{AFTER_RGB, MS2_BEFORE_RGB, filled_rgba};
use crate::PlotError;

const MAX_DIAGNOSTIC_POINTS: usize = 1_500;

pub(super) fn downsample_uniform<T: Copy>(items: &[T], cap: usize) -> Vec<T> {
    let limit = cap.max(1);
    if items.len() <= limit {
        return items.to_vec();
    }
    if limit == 1 {
        return items.first().copied().into_iter().collect();
    }
    let last_src = u64::try_from(items.len() - 1).unwrap_or(u64::MAX);
    let last_dst = u64::try_from(limit - 1).unwrap_or(1);
    (0..limit)
        .filter_map(|k| {
            let pos = u64::try_from(k).unwrap_or(0).saturating_mul(last_src) / last_dst;
            let idx = usize::try_from(pos).unwrap_or(usize::MAX);
            items.get(idx).copied()
        })
        .collect()
}

fn finite_bounds(first: &[f64], second: &[f64]) -> Option<(f64, f64)> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &v in first.iter().chain(second) {
        if v.is_finite() {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    lo.is_finite().then_some((lo, hi))
}

fn sample_points(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let pts: Vec<_> = points
        .iter()
        .copied()
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .collect();
    if pts.len() <= MAX_DIAGNOSTIC_POINTS {
        pts
    } else {
        downsample_uniform(&pts, MAX_DIAGNOSTIC_POINTS)
    }
}

/// Renders fragment ppm errors against fragment *m/z*, before correction and
/// after the held-out correction, as a downsampled scatter plot.
///
/// Each tuple is `(m/z, error before, held-out error after)` in ppm.
///
/// # Errors
///
/// Returns [`PlotError`] when the SVG drawing backend fails.
pub fn render_fragment_error_vs_mz(points: &[(f64, f64, f64)]) -> Result<String, PlotError> {
    let before: Vec<(f64, f64)> = points.iter().map(|&(mz, b, _)| (mz, b)).collect();
    let after: Vec<(f64, f64)> = points.iter().map(|&(mz, _, a)| (mz, a)).collect();
    let ys = |pts: &[(f64, f64)]| pts.iter().map(|p| p.1).collect::<Vec<_>>();
    let xs: Vec<f64> = before
        .iter()
        .filter(|p| p.1.is_finite())
        .map(|p| p.0)
        .collect();
    let (Some((lo, hi)), Some((x_lo, x_hi))) = (
        finite_bounds(&ys(&before), &ys(&after)),
        finite_bounds(&xs, &[]),
    ) else {
        return Ok(String::new());
    };
    let span = ((hi / 2.0 - lo / 2.0) * 2.0).max(1.0);
    let y_lo = span.mul_add(-0.1, lo);
    let y_hi = span.mul_add(0.1, hi);
    let x_pad = ((x_hi / 2.0 - x_lo / 2.0) * 0.1).max(1.0);
    let before_pts = sample_points(&before);
    let after_pts = sample_points(&after);

    let mut svg = String::new();
    {
        let root = SVGBackend::with_string(&mut svg, (1200, 400)).into_drawing_area();
        root.fill(&WHITE)?;
        let mut chart = ChartBuilder::on(&root)
            .caption("Fragment error (ppm) against m/z", ("sans-serif", 20))
            .margin(15)
            .x_label_area_size(40)
            .y_label_area_size(50)
            .build_cartesian_2d((x_lo - x_pad)..(x_hi + x_pad), y_lo..y_hi)?;
        let mut mesh = chart.configure_mesh();
        apply_mesh_theme(&mut mesh, "Fragment m/z", "Error (ppm)");
        mesh.draw()?;

        let pre = filled_rgba(MS2_BEFORE_RGB, 0.4);
        chart
            .draw_series(before_pts.into_iter().map(|p| Circle::new(p, 3, pre)))?
            .label("Before")
            .legend(move |(x, y)| Circle::new((x + 8, y), 4, pre));
        let post = filled_rgba(AFTER_RGB, 0.6);
        chart
            .draw_series(after_pts.into_iter().map(|p| Circle::new(p, 2, post)))?
            .label("Held-out after")
            .legend(move |(x, y)| Circle::new((x + 8, y), 4, post));

        chart
            .configure_series_labels()
            .background_style(WHITE.mix(0.8))
            .draw()?;
        root.present()?;
    }
    Ok(svg)
}

fn bin_values(values: &[f64], lo: f64, hi: f64, bins: usize) -> Vec<usize> {
    let mut counts = vec![0usize; bins];
    let half_span = hi / 2.0 - lo / 2.0;
    let bins_f = usize_to_f64(bins);
    for &v in values {
        if !v.is_finite() {
            continue;
        }
        let idx = if !half_span.is_finite() || half_span <= 0.0 {
            0
        } else {
            let norm = ((v / 2.0 - lo / 2.0) / half_span).clamp(0.0, 1.0);
            floor_to_usize((norm * bins_f).floor()).min(bins - 1)
        };
        if let Some(cell) = counts.get_mut(idx) {
            *cell += 1;
        }
    }
    counts
}

struct HistData {
    lo: f64,
    hi: f64,
    before: Vec<usize>,
    after: Vec<usize>,
    y_max: usize,
}

fn build_hist_data(
    errors_before: &[f64],
    errors_after: &[f64],
    bin_count: usize,
) -> Option<HistData> {
    let (raw_lo, raw_hi) = finite_bounds(errors_before, errors_after)?;
    let (lo, hi) = if (raw_hi / 2.0 - raw_lo / 2.0).abs() <= f64::EPSILON {
        (raw_lo - 0.5, raw_hi + 0.5)
    } else {
        (raw_lo, raw_hi)
    };
    let before = bin_values(errors_before, lo, hi, bin_count);
    let after = bin_values(errors_after, lo, hi, bin_count);
    let before_max = before.iter().copied().max().unwrap_or(1);
    let after_max = after.iter().copied().max().unwrap_or(1);
    let peak = before_max.max(after_max).max(1);
    let y_max = peak.saturating_add(peak.div_ceil(10));
    Some(HistData {
        lo,
        hi,
        before,
        after,
        y_max,
    })
}

/// Renders a paired histogram of fragment ppm errors before correction and
/// after the held-out correction.
///
/// # Errors
///
/// Returns [`PlotError`] when the SVG drawing backend fails.
pub fn render_fragment_error_histogram(
    errors_before: &[f64],
    errors_after: &[f64],
    bin_count: usize,
) -> Result<String, PlotError> {
    if bin_count == 0 {
        return Ok(String::new());
    }
    let Some(hist) = build_hist_data(errors_before, errors_after, bin_count) else {
        return Ok(String::new());
    };
    let bin_w = ((hist.hi / 2.0 - hist.lo / 2.0) / usize_to_f64(bin_count)) * 2.0;

    let mut svg = String::new();
    {
        let root = SVGBackend::with_string(&mut svg, (1200, 400)).into_drawing_area();
        root.fill(&WHITE)?;
        let mut chart = ChartBuilder::on(&root)
            .caption(
                "Fragment error distribution: before vs held-out after",
                ("sans-serif", 20),
            )
            .margin(15)
            .x_label_area_size(40)
            .y_label_area_size(50)
            .build_cartesian_2d(hist.lo..hist.hi, 0usize..hist.y_max)?;
        let mut mesh = chart.configure_mesh();
        apply_mesh_theme(&mut mesh, "Error (ppm)", "Count");
        mesh.draw()?;

        let before_style = filled_rgba(MS2_BEFORE_RGB, 0.5);
        chart
            .draw_series(hist.before.iter().enumerate().map(|(i, &c)| {
                let x = usize_to_f64(i).mul_add(bin_w, hist.lo);
                Rectangle::new([(x, 0), (bin_w.mul_add(0.45, x), c)], before_style)
            }))?
            .label("Before")
            .legend(move |(x, y)| Rectangle::new([(x, y - 5), (x + 12, y + 5)], before_style));

        let after_style = filled_rgba(AFTER_RGB, 0.6);
        chart
            .draw_series(hist.after.iter().enumerate().map(|(i, &c)| {
                let x = bin_w.mul_add(0.45, usize_to_f64(i).mul_add(bin_w, hist.lo));
                Rectangle::new([(x, 0), (bin_w.mul_add(0.45, x), c)], after_style)
            }))?
            .label("Held-out after")
            .legend(move |(x, y)| Rectangle::new([(x, y - 5), (x + 12, y + 5)], after_style));

        chart
            .configure_series_labels()
            .position(SeriesLabelPosition::UpperRight)
            .background_style(WHITE.mix(0.85))
            .border_style(BLACK.mix(0.2))
            .draw()?;
        root.present()?;
    }
    Ok(svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsample_uniform_preserves_endpoints() {
        let raw: Vec<(f64, f64)> = (0..100).map(|i| (f64::from(i), f64::from(i))).collect();
        let down = downsample_uniform(&raw, 10);
        assert_eq!(down.len(), 10, "downsampled len");
        assert_eq!(down.first().copied(), Some((0.0, 0.0)), "first kept");
        assert_eq!(down.last().copied(), Some((99.0, 99.0)), "last kept");
    }

    #[test]
    fn render_ppm_empty_arrays_returns_ok_empty() -> Result<(), PlotError> {
        let svg = render_fragment_error_vs_mz(&[])?;
        assert_eq!(svg, "", "empty arrays should return empty SVG");
        Ok(())
    }

    #[test]
    fn render_ppm_all_nan_returns_ok_empty() -> Result<(), PlotError> {
        let svg = render_fragment_error_vs_mz(&[(100.0, f64::NAN, f64::NAN)])?;
        assert_eq!(svg, "", "all-NaN arrays should return empty SVG");
        Ok(())
    }

    #[test]
    fn render_ppm_valid_values_returns_ok_with_svg() -> Result<(), PlotError> {
        let svg = render_fragment_error_vs_mz(&[
            (100.0, 1.0, 0.5),
            (150.0, -2.0, -0.3),
            (200.0, 3.0, f64::NAN),
        ])?;
        assert!(svg.contains("<svg"), "expected SVG root element");
        assert!(
            svg.contains("<polyline") || svg.contains("<path") || svg.contains("<circle"),
            "expected drawn plot geometry"
        );
        Ok(())
    }

    #[test]
    fn render_ppm_inf_values_filtered_returns_ok_with_svg() {
        let result = render_fragment_error_vs_mz(&[
            (100.0, 1.0, 0.5),
            (150.0, f64::INFINITY, f64::NEG_INFINITY),
            (f64::INFINITY, 3.0, -0.3),
        ]);
        assert!(
            result.is_ok(),
            "inf values should be filtered, not panic, got {result:?}"
        );
    }

    #[test]
    fn render_histogram_empty_arrays_returns_ok_empty() -> Result<(), PlotError> {
        let svg = render_fragment_error_histogram(&[], &[], 10)?;
        assert_eq!(svg, "", "empty arrays should return empty histogram SVG");
        Ok(())
    }

    #[test]
    fn render_histogram_zero_bin_count_returns_ok_empty() -> Result<(), PlotError> {
        let svg = render_fragment_error_histogram(&[1.0, 2.0], &[3.0], 0)?;
        assert_eq!(svg, "", "zero bin count should return empty SVG");
        Ok(())
    }

    #[test]
    fn render_histogram_all_nan_returns_ok_empty() -> Result<(), PlotError> {
        let svg = render_fragment_error_histogram(&[f64::NAN], &[f64::NAN], 5)?;
        assert_eq!(svg, "", "all-NaN histogram input should return empty SVG");
        Ok(())
    }

    #[test]
    fn render_histogram_single_bin_single_value_returns_ok() -> Result<(), PlotError> {
        let svg = render_fragment_error_histogram(&[1.0], &[], 1)?;
        assert!(svg.contains("<svg"), "expected SVG root element");
        assert!(svg.contains("<rect"), "expected histogram bar <rect>");
        Ok(())
    }

    #[test]
    fn bin_values_populates_first_middle_and_final_bins() {
        let bins = bin_values(&[0.0, 1.0, 2.5, 3.0, 4.0], 0.0, 4.0, 4);
        assert_eq!(
            bins,
            vec![1, 1, 1, 2],
            "all four bins including max endpoint must be populated"
        );
    }

    #[test]
    fn render_histogram_uniform_dataset_produces_non_degenerate_bars() -> Result<(), PlotError> {
        let svg = render_fragment_error_histogram(&[5.0, 5.0, 5.0], &[5.0], 10)?;
        assert!(svg.contains("<svg"), "expected SVG root element");
        assert!(
            svg.contains("<rect"),
            "uniform error values must render histogram bars without collapsing to 0 span"
        );
        assert!(
            !svg.contains(r#"width="0""#),
            "uniform histogram bars must have non-zero width: {svg}"
        );
        assert!(!svg.contains("NaN"), "histogram SVG must not contain NaN");
        Ok(())
    }

    #[test]
    fn render_histogram_embeds_before_and_after_series_legend() -> Result<(), PlotError> {
        let ppm_svg = render_fragment_error_vs_mz(&[
            (100.0, -5.0, -0.5),
            (150.0, 2.0, 0.2),
            (200.0, 4.0, 0.4),
        ])?;
        assert!(
            ppm_svg.contains("rgb(255,140,0)") || ppm_svg.contains("#FF8C00"),
            "diagnostic scatter must use MS2_BEFORE_RGB (orange): {ppm_svg}"
        );
        let svg = render_fragment_error_histogram(&[-5.0, 2.0, 4.0], &[-0.5, 0.2, 0.4], 10)?;
        assert!(
            svg.contains("rgb(255,140,0)") || svg.contains("#FF8C00"),
            "histogram must use MS2_BEFORE_RGB (orange): {svg}"
        );
        assert!(
            svg.contains("Before"),
            "expected Before legend label in SVG"
        );
        assert!(
            svg.contains("Held-out after"),
            "expected held-out legend label in SVG"
        );
        Ok(())
    }
}
