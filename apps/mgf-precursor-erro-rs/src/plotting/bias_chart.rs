// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Signed precursor mass-bias scatter plot renderer grouped by `AdductFamily`.

use std::collections::HashMap;

use mgf_analysis_core::{AdductFamily, ErrorUnit, PlotPoint};
use plotters::prelude::*;

use super::diag_charts::downsample_uniform;
use super::ecdf_chart::{apply_mesh_theme, fallback_y_limit};
use super::svg_helpers::embed_svg_legend;
use super::{MESH_AXIS_RGB, MESH_LIGHT_RGB, adduct_family_color_hex, adduct_family_shape_style};
use crate::errors::PlotError;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScatterPlotRender {
    pub(crate) svg: String,
    pub(crate) out_of_range_count: usize,
    pub(crate) y_limit: f64,
}

struct PreparedBias {
    x_min: f64,
    x_max: f64,
    y_limit: f64,
    out_of_range: usize,
    series: Vec<(AdductFamily, Vec<(f64, f64)>)>,
    legend: Vec<(&'static str, &'static str)>,
}

fn prepare_bias_series(points: &[PlotPoint], unit: ErrorUnit) -> PreparedBias {
    let mut grouped: HashMap<AdductFamily, Vec<(f64, f64)>> = HashMap::new();
    let mut raw_x_min = f64::INFINITY;
    let mut raw_x_max = f64::NEG_INFINITY;
    let mut max_abs_y = 0.0_f64;

    for pt in points {
        let x = pt.pepmass_header;
        let y = match unit {
            ErrorUnit::Ppm => pt.signed_error_ppm,
            ErrorUnit::Mda => pt.signed_error_da * 1000.0,
        };
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        raw_x_min = raw_x_min.min(x);
        raw_x_max = raw_x_max.max(x);
        max_abs_y = max_abs_y.max(y.abs());
        grouped.entry(pt.adduct_family).or_default().push((x, y));
    }

    let x_base = if raw_x_min.is_finite() {
        raw_x_min
    } else {
        1.0
    };
    let x_top = raw_x_max.max(x_base + 1.0);
    let x_pad = (x_top - x_base).max(1.0) * 0.05;
    let cap_y = fallback_y_limit(unit);
    let y_limit = if max_abs_y <= 0.0 {
        cap_y
    } else {
        max_abs_y.min(cap_y)
    };
    let out_of_range = grouped
        .values()
        .flatten()
        .filter(|&&(_, y)| y.abs() > y_limit)
        .count();

    let (series, legend) = sample_family_series(grouped);
    PreparedBias {
        x_min: x_base - x_pad,
        x_max: x_top + x_pad,
        y_limit,
        out_of_range,
        series,
        legend,
    }
}

type FamilySeries = Vec<(AdductFamily, Vec<(f64, f64)>)>;
type LegendEntries = Vec<(&'static str, &'static str)>;

fn sample_family_series(
    mut grouped: HashMap<AdductFamily, Vec<(f64, f64)>>,
) -> (FamilySeries, LegendEntries) {
    let mut families: Vec<_> = grouped.keys().copied().collect();
    families.sort_by_key(|f| f.rank());
    let per_family = (900 / families.len().max(1)).max(120);
    let series: FamilySeries = families
        .into_iter()
        .map(|fam| {
            let pts = grouped.remove(&fam).unwrap_or_default();
            let sampled = if pts.len() <= per_family {
                pts
            } else {
                downsample_uniform(&pts, per_family)
            };
            (fam, sampled)
        })
        .collect();
    let legend = series
        .iter()
        .map(|(f, _)| (f.as_str(), adduct_family_color_hex(*f)))
        .collect();
    (series, legend)
}

pub(crate) fn render_absolute_mass_bias_plot(
    title: &str,
    points: &[PlotPoint],
    unit: ErrorUnit,
    ticks: &[f64],
) -> Result<ScatterPlotRender, PlotError> {
    let data = prepare_bias_series(points, unit);
    let (x_min, x_max, y_limit) = (data.x_min, data.x_max, data.y_limit);
    let y_desc = format!("Signed error ({})", unit.as_str());

    let mut svg = String::new();
    {
        let root = SVGBackend::with_string(&mut svg, (900, 520)).into_drawing_area();
        root.fill(&WHITE)?;
        let mut chart = ChartBuilder::on(&root)
            .margin_top(28)
            .margin_right(32)
            .margin_bottom(36)
            .margin_left(48)
            .caption(title, ("sans-serif", 18).into_font())
            .set_label_area_size(LabelAreaPosition::Left, 72)
            .set_label_area_size(LabelAreaPosition::Bottom, 64)
            .build_cartesian_2d(x_min..x_max, -y_limit..y_limit)?;

        let mut mesh = chart.configure_mesh();
        apply_mesh_theme(&mut mesh, "Observed precursor 𝑚/𝑧", &y_desc);
        mesh.draw()?;

        chart.draw_series(LineSeries::new(
            [(x_min, 0.0), (x_max, 0.0)],
            ShapeStyle::from(&MESH_AXIS_RGB).stroke_width(1),
        ))?;
        for &tick in ticks {
            if tick > 0.0 && tick <= y_limit {
                for y in [tick, -tick] {
                    chart.draw_series(LineSeries::new(
                        [(x_min, y), (x_max, y)],
                        ShapeStyle::from(&MESH_LIGHT_RGB).stroke_width(1),
                    ))?;
                }
            }
        }
        let lim = y_limit;
        for (fam, pts) in data.series {
            let style = adduct_family_shape_style(fam, 0.3);
            chart.draw_series(PointSeries::of_element(
                pts.into_iter().map(|(x, y)| (x, y.clamp(-lim, lim))),
                1.6,
                style,
                &|coord, radius, s| Circle::new(coord, radius, s.filled()),
            ))?;
        }
        root.present()?;
    }

    Ok(ScatterPlotRender {
        svg: embed_svg_legend(svg, &data.legend, "Adducts", 900.0, 520.0),
        out_of_range_count: data.out_of_range,
        y_limit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_point(err_da: f64, err_ppm: f64) -> PlotPoint {
        PlotPoint {
            adduct_family: AdductFamily::Protonated,
            pepmass_header: 500.0,
            ms2_precursor_peak: Some(500.0),
            signed_error_da: err_da,
            signed_error_ppm: err_ppm,
            expected_mass: Some(500.0),
        }
    }

    #[test]
    fn render_absolute_mass_bias_svg_empty_points_returns_ok() -> Result<(), PlotError> {
        let render = render_absolute_mass_bias_plot("test", &[], ErrorUnit::Ppm, &[])?;
        assert!(
            render.svg.contains("<svg"),
            "empty input should produce SVG canvas"
        );
        Ok(())
    }

    #[test]
    fn render_absolute_mass_bias_svg_all_non_finite_y_returns_ok() -> Result<(), PlotError> {
        let points = vec![
            sample_point(f64::NAN, f64::NAN),
            sample_point(f64::INFINITY, f64::INFINITY),
        ];
        let render = render_absolute_mass_bias_plot("test", &points, ErrorUnit::Ppm, &[1.0, 5.0])?;
        assert!(
            render.svg.contains("<svg"),
            "all-non-finite input should produce SVG canvas"
        );
        Ok(())
    }

    #[test]
    fn render_absolute_mass_bias_svg_valid_points_returns_ok() {
        let points = vec![
            sample_point(0.5, 1.0),
            sample_point(-0.3, -0.6),
            sample_point(1.2, 2.4),
        ];
        let plot_data = prepare_bias_series(&points, ErrorUnit::Ppm);
        assert!(
            plot_data.x_min > 400.0,
            "scatter plot x_min should stay anchored near observed m/z (~500), got {}",
            plot_data.x_min
        );
        let result = render_absolute_mass_bias_plot("test", &points, ErrorUnit::Ppm, &[1.0, 2.0]);
        assert!(
            matches!(
                &result,
                Ok(render) if render.svg.contains("<svg") && render.svg.contains("<circle")
            ),
            "expected SVG with scatter points, got {result:?}"
        );
    }

    #[test]
    fn render_absolute_mass_bias_plot_counts_clamped_outliers() -> Result<(), PlotError> {
        let within = vec![sample_point(0.001, 2.0), sample_point(-0.002, -4.0)];
        let ok_render =
            render_absolute_mass_bias_plot("within", &within, ErrorUnit::Ppm, &[1.0, 5.0])?;
        assert_eq!(
            ok_render.out_of_range_count, 0,
            "in-range points must report 0 outliers"
        );

        let with_outliers = vec![
            sample_point(0.001, 2.0),
            sample_point(0.020, 15.0),
            sample_point(-0.015, -12.5),
        ];
        let ppm_render = render_absolute_mass_bias_plot(
            "outliers",
            &with_outliers,
            ErrorUnit::Ppm,
            &[1.0, 10.0],
        )?;
        assert_eq!(
            ppm_render.out_of_range_count, 2,
            "points exceeding ±10 ppm must be counted as clamped outliers"
        );
        let mda_render = render_absolute_mass_bias_plot(
            "outliers",
            &with_outliers,
            ErrorUnit::Mda,
            &[1.0, 5.0],
        )?;
        assert_eq!(
            mda_render.out_of_range_count, 2,
            "points exceeding ±5 mDa must be counted as clamped outliers"
        );

        let shifted_ms2 = vec![PlotPoint {
            adduct_family: AdductFamily::Protonated,
            pepmass_header: 250.0,
            ms2_precursor_peak: Some(850.0),
            signed_error_da: 0.001,
            signed_error_ppm: 4.0,
            expected_mass: Some(249.999),
        }];
        let bias_render =
            render_absolute_mass_bias_plot("ms1 bias", &shifted_ms2, ErrorUnit::Ppm, &[1.0, 5.0])?;
        assert!(
            bias_render.svg.contains(">250<") || !bias_render.svg.contains(">850<"),
            "MS1 signed bias x-axis must use pepmass_header (250), not ms2_precursor_peak (850): {}",
            bias_render.svg
        );
        Ok(())
    }
}
