// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Memoized diagnostic SVGs and summary table for active recalibration previews.

use dioxus::prelude::*;
use mgf_analysis_core::{ErrorUnit, RecalibrationStats};
use ui::StyleBuilder;

use super::recalibration_panel::{RecalibrationSummaryTable, SummaryMetrics};
use crate::plotting::cumulative::render_cumulative_error_three_curves;
use crate::plotting::diagnostics::render_recalibration_diagnostic_ppm;
use crate::plotting::histogram::render_recalibration_diagnostic_histogram;
use crate::plotting::svg::make_svg_responsive;

fn plot_error_banner(error: &str) -> Element {
    rsx! {
        div {
            role: "alert",
            style: StyleBuilder::new()
                .padding("0.75rem 0.9rem")
                .border("1px solid #fecaca")
                .border_radius("10px")
                .property("background", "#fef2f2")
                .color("#991b1b")
                .font_size("0.88rem")
                .build(),
            "Unable to render chart: {error}"
        }
    }
}

fn diagnostic_chart_box(
    title: &str,
    legend: Option<&str>,
    svg_result: &Result<String, String>,
    bottom_margin: bool,
) -> Element {
    let outer_style = if bottom_margin {
        StyleBuilder::new()
            .property("margin-bottom", "1.5rem")
            .build()
    } else {
        String::new()
    };
    rsx! {
        div { style: outer_style,
            h5 { style: StyleBuilder::new().margin("0 0 0.5rem").font_size("0.95rem").color("#1e40af").build(), "{title}" }
            div {
                style: StyleBuilder::new().property("background", "white").padding("1rem").border("1px solid #e2e8f0").border_radius("12px").property("overflow-x", "auto").build(),
                if let Some(legend_text) = legend {
                    p {
                        style: StyleBuilder::new().margin("0 0 0.8rem").font_size("0.9rem").color("#64748b").build(),
                        strong { "Legend: " }
                        "{legend_text}"
                    }
                }
                match svg_result {
                    Ok(svg) => rsx! { div { dangerous_inner_html: "{svg}" } },
                    Err(err) => plot_error_banner(err),
                }
            }
        }
    }
}

/// Renders memoized diagnostic SVGs (cumulative curves, sampled-spectrum error, histogram) and summary table.
#[component]
pub(super) fn DiagnosticsPanel(
    diagnostics: Memo<Option<RecalibrationStats>>,
    cumulative_dist_tab: Signal<ErrorUnit>,
) -> Element {
    let cumulative_svg = use_memo(move || {
        let unit = *cumulative_dist_tab.read();
        let guard = diagnostics.read();
        let Some(diag) = guard.as_ref() else {
            return Ok(String::new());
        };
        let rendered = match unit {
            ErrorUnit::Mda => {
                let ms1: Vec<f64> = diag.error_da_ms1.iter().map(|v| v * 1000.0).collect();
                let before: Vec<f64> = diag.error_da_before.iter().map(|v| v * 1000.0).collect();
                let after: Vec<f64> = diag.error_da_after.iter().map(|v| v * 1000.0).collect();
                render_cumulative_error_three_curves(
                    &ms1,
                    &before,
                    &after,
                    unit,
                    unit.plot_thresholds(),
                )
            }
            ErrorUnit::Ppm => render_cumulative_error_three_curves(
                &diag.error_ppm_ms1,
                &diag.error_ppm_before,
                &diag.error_ppm_after,
                unit,
                unit.plot_thresholds(),
            ),
        };
        rendered.map(make_svg_responsive).map_err(|e| e.to_string())
    });

    let time_series_svg = use_memo(move || {
        let guard = diagnostics.read();
        let Some(diag) = guard.as_ref() else {
            return Ok(String::new());
        };
        render_recalibration_diagnostic_ppm(&diag.error_ppm_before, &diag.error_ppm_after)
            .map(make_svg_responsive)
            .map_err(|e| e.to_string())
    });

    let histogram_svg = use_memo(move || {
        let guard = diagnostics.read();
        let Some(diag) = guard.as_ref() else {
            return Ok(String::new());
        };
        render_recalibration_diagnostic_histogram(&diag.error_ppm_before, &diag.error_ppm_after, 20)
            .map(make_svg_responsive)
            .map_err(|e| e.to_string())
    });

    let guard = diagnostics.read();
    let Some(diag) = guard.as_ref() else {
        return rsx! {};
    };

    rsx! {
        div {
            style: StyleBuilder::new().property("margin-top", "1.5rem").padding("1rem").border("1px solid #e2e8f0").border_radius("16px").property("background", "linear-gradient(180deg, #ffffff 0%, #f8fafc 100%)").build(),
            h4 { style: StyleBuilder::new().margin("0 0 1rem").font_size("1rem").color("#1e40af").build(), "Recalibration Diagnostics" }

            RecalibrationSummaryTable { diag: SummaryMetrics::from(diag) }

            div {
                style: StyleBuilder::new().property("margin-bottom", "1.5rem").build(),
                h5 { style: StyleBuilder::new().margin("0 0 0.5rem").font_size("0.95rem").color("#1e40af").build(), "Cumulative Error Distribution" }
                div {
                    style: StyleBuilder::new().display("flex").gap("0.5rem").property("margin-bottom", "0.8rem").border_bottom("1px solid #e2e8f0").property("padding-bottom", "0.5rem").build(),
                    for (tab, label) in [(ErrorUnit::Mda, "mDa (Absolute)"), (ErrorUnit::Ppm, "ppm (Relative)")] {
                        button {
                            key: "{label}",
                            style: if *cumulative_dist_tab.read() == tab {
                                StyleBuilder::new().padding("0.5rem 1rem").border("2px solid #1e40af").property("background", "#1e40af").color("white").border_radius("6px").font_weight("600").cursor("pointer").build()
                            } else {
                                StyleBuilder::new().padding("0.5rem 1rem").border("1px solid #e2e8f0").property("background", "white").color("#64748b").border_radius("6px").cursor("pointer").build()
                            },
                            onclick: move |_| cumulative_dist_tab.set(tab),
                            "{label}"
                        }
                    }
                }
                div {
                    style: StyleBuilder::new().property("background", "white").padding("1rem").border("1px solid #e2e8f0").border_radius("12px").property("overflow-x", "auto").build(),
                    p {
                        style: StyleBuilder::new().margin("0 0 0.8rem").font_size("0.9rem").color("#64748b").build(),
                        strong { "Legend: " }
                        "Blue = MS1 precursor (PEPMASS) vs theoretical | "
                        "Orange = MS2 precursor before correction vs theoretical | "
                        "Green = MS2 precursor after recalibration vs theoretical"
                    }
                    match &*cumulative_svg.read() {
                        Ok(svg) => rsx! { div { dangerous_inner_html: "{svg}" } },
                        Err(err) => plot_error_banner(err),
                    }
                }
            }

            { diagnostic_chart_box(
                "Precursor error across sampled spectra",
                Some("Orange = MS2 before correction | Green = MS2 after correction"),
                &time_series_svg.read(),
                true,
            ) }

            { diagnostic_chart_box(
                "Error distribution",
                Some("Orange = MS2 before correction | Green = MS2 after correction"),
                &histogram_svg.read(),
                false,
            ) }
        }
    }
}
