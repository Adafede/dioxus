// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Interactive ECDF and signed mass-bias plot cards with SVG download controls.

use dioxus::prelude::*;
use mgf_analysis_core::{ErrorUnit, PrecursorStats};
use ui::{Button, ButtonVariant, ColorScheme, Spacing, StyleBuilder, Typography};

use super::format_ui::{banner_style, heading_style, surface_box};
use crate::plotting::bias_chart::render_absolute_mass_bias_plot;
use crate::plotting::ecdf_chart::render_ecdf_svg;
use crate::plotting::format_threshold_value;
use crate::plotting::svg_helpers::make_svg_responsive;

#[cfg(target_arch = "wasm32")]
use super::browser::download_svg;
#[cfg(target_arch = "wasm32")]
use crate::plotting::svg_helpers::with_export_title;

fn plot_card(
    title: &'static str,
    subtitle: &'static str,
    outlier_note: Option<String>,
    svg_memo: Memo<Result<String, String>>,
    status: Signal<String>,
) -> Element {
    let light = ColorScheme::LIGHT;
    let header = StyleBuilder::new()
        .display("flex")
        .align_items("flex-start")
        .justify_content("space-between")
        .gap(Spacing::LG)
        .property("margin-bottom", Spacing::MD)
        .build();
    let (is_err, body) = {
        let guard = svg_memo.read();
        let content = match &*guard {
            Ok(svg) => rsx! { div { dangerous_inner_html: "{svg}" } },
            Err(err) => rsx! {
                div {
                    role: "alert",
                    style: banner_style(light.red, "0"),
                    "Unable to render plot: {err}"
                }
            },
        };
        (guard.is_err(), content)
    };

    rsx! {
        div {
            style: surface_box().build(),
            div {
                style: header,
                div {
                    style: StyleBuilder::new().flex("1").property("min-width", "0").build(),
                    h3 { style: heading_style("0 0 4px", "1rem", light.text), "{title}" }
                    p { style: heading_style("0", Typography::UI, light.text3), "{subtitle}" }
                    if let Some(note) = outlier_note {
                        p { style: heading_style("4px 0 0", Typography::UI, light.yellow), "{note}" }
                    }
                }
                Button {
                    label: "Download",
                    variant: ButtonVariant::Secondary,
                    disabled: is_err,
                    onclick: move |_| {
                        if let Ok(svg) = &*svg_memo.read() {
                            #[cfg(target_arch = "wasm32")]
                            download_svg(&with_export_title(svg, title), title, status);
                            #[cfg(not(target_arch = "wasm32"))]
                            {
                                let _ = (svg, status);
                            }
                        }
                    },
                }
            }
            { body }
        }
    }
}

#[component]
pub(super) fn EcdfPlot(
    title: &'static str,
    subtitle: &'static str,
    metrics: Signal<Option<PrecursorStats>>,
    unit: ErrorUnit,
    status: Signal<String>,
) -> Element {
    let thresholds = unit.plot_thresholds();
    let svg_memo = use_memo(move || {
        let svg = {
            let m_guard = metrics.read();
            let Some(m) = m_guard.as_ref() else {
                return Ok(String::new());
            };
            match unit {
                ErrorUnit::Mda => {
                    let vals: Vec<f64> = m
                        .absolute_error_da_values
                        .iter()
                        .map(|v| v * 1000.0)
                        .collect();
                    render_ecdf_svg(&vals, thresholds, unit)
                }
                ErrorUnit::Ppm => render_ecdf_svg(&m.absolute_error_ppm_values, thresholds, unit),
            }
        };
        svg.map(make_svg_responsive).map_err(|e| e.to_string())
    });

    plot_card(title, subtitle, None, svg_memo, status)
}

#[component]
pub(super) fn AbsoluteMassBiasPlot(
    title: &'static str,
    subtitle: &'static str,
    metrics: Signal<Option<PrecursorStats>>,
    unit: ErrorUnit,
    status: Signal<String>,
) -> Element {
    let ticks = unit.plot_thresholds();
    let rendered = use_memo(move || {
        let res = {
            let m_guard = metrics.read();
            let Some(m) = m_guard.as_ref() else {
                return Ok((String::new(), 0usize, 0.0));
            };
            render_absolute_mass_bias_plot(&m.plot_points, unit, ticks)
        };
        res.map(|r| (make_svg_responsive(r.svg), r.out_of_range_count, r.y_limit))
            .map_err(|e| e.to_string())
    });
    let svg_memo = use_memo(move || match &*rendered.read() {
        Ok((svg, _, _)) => Ok(svg.clone()),
        Err(err) => Err(err.clone()),
    });
    let outlier_note = match &*rendered.read() {
        Ok((_, count, lim)) if *count > 0 => Some(format!(
            "{count} outlier(s) exceed ±{} {} and are clamped to the plot border",
            format_threshold_value(*lim),
            unit.as_str()
        )),
        _ => None,
    };
    plot_card(title, subtitle, outlier_note, svg_memo, status)
}
