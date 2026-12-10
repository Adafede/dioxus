// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Recalibration diagnostic charts panel with cumulative millidalton and ppm tabs.

use dioxus::prelude::*;
use mgf_analysis_core::{ErrorUnit, RecalibrationStats};
use ui::StyleBuilder;

use super::format_ui::{error_banner_style, heading_style, surface_box};
use super::recalibration_table::{RecalibrationSummaryTable, SummaryMetrics};
use crate::plotting::cumul_chart::render_cumulative_error_three_curves;
use crate::plotting::diag_charts::{
    render_recalibration_diagnostic_histogram, render_recalibration_diagnostic_ppm,
};
use crate::plotting::svg_helpers::make_svg_responsive;

fn white_chart_frame() -> String {
    StyleBuilder::new()
        .property("background", "white")
        .padding("1rem")
        .border("1px solid #e2e8f0")
        .border_radius("12px")
        .property("overflow-x", "auto")
        .build()
}

fn chart_error_alert(err: &str) -> Element {
    rsx! {
        div {
            role: "alert",
            style: error_banner_style(""),
            "Unable to render chart: {err}"
        }
    }
}

fn diag_chart_section(
    title: &str,
    legend: &str,
    svg_res: &Result<String, String>,
    bottom_gap: bool,
) -> Element {
    let wrap = if bottom_gap {
        StyleBuilder::new()
            .property("margin-bottom", "1.5rem")
            .build()
    } else {
        String::new()
    };
    rsx! {
        div { style: wrap,
            h5 { style: heading_style("0 0 0.5rem", "0.95rem", "#1e40af"), "{title}" }
            div {
                style: white_chart_frame(),
                p {
                    style: heading_style("0 0 0.8rem", "0.9rem", "#64748b"),
                    strong { "Legend: " }
                    "{legend}"
                }
                match svg_res {
                    Ok(svg) => rsx! { div { dangerous_inner_html: "{svg}" } },
                    Err(err) => chart_error_alert(err),
                }
            }
        }
    }
}

fn tab_button_style(active: bool) -> String {
    let base = StyleBuilder::new()
        .padding("0.5rem 1rem")
        .border_radius("6px")
        .cursor("pointer");
    let styled = if active {
        base.border("2px solid #1e40af")
            .property("background", "#1e40af")
            .color("white")
            .font_weight("600")
    } else {
        base.border("1px solid #e2e8f0")
            .property("background", "white")
            .color("#64748b")
    };
    styled.build()
}

fn cumulative_tab_section(
    mut cumulative_dist_tab: Signal<ErrorUnit>,
    svg_res: &Result<String, String>,
) -> Element {
    let tabs_bar = StyleBuilder::new()
        .display("flex")
        .gap("0.5rem")
        .property("margin-bottom", "0.8rem")
        .border_bottom("1px solid #e2e8f0")
        .property("padding-bottom", "0.5rem")
        .build();
    let active_tab = *cumulative_dist_tab.read();
    rsx! {
        div {
            style: StyleBuilder::new().property("margin-bottom", "1.5rem").build(),
            h5 { style: heading_style("0 0 0.5rem", "0.95rem", "#1e40af"), "Cumulative Error Distribution" }
            div {
                style: tabs_bar,
                for (tab, label) in [(ErrorUnit::Mda, "mDa (Absolute)"), (ErrorUnit::Ppm, "ppm (Relative)")] {
                    button {
                        key: "{label}",
                        style: tab_button_style(active_tab == tab),
                        onclick: move |_| cumulative_dist_tab.set(tab),
                        "{label}"
                    }
                }
            }
            div {
                style: white_chart_frame(),
                p {
                    style: heading_style("0 0 0.8rem", "0.9rem", "#64748b"),
                    strong { "Legend: " }
                    "Blue = MS1 precursor (PEPMASS) vs theoretical | Orange = MS2 precursor before correction vs theoretical | Green = MS2 precursor after recalibration vs theoretical"
                }
                match svg_res {
                    Ok(svg) => rsx! { div { dangerous_inner_html: "{svg}" } },
                    Err(err) => chart_error_alert(err),
                }
            }
        }
    }
}

#[component]
pub(super) fn DiagnosticsPanel(
    diagnostics: Memo<Option<RecalibrationStats>>,
    cumulative_dist_tab: Signal<ErrorUnit>,
) -> Element {
    let cumulative_svg = use_memo(move || {
        let unit = *cumulative_dist_tab.read();
        let raw = {
            let guard = diagnostics.read();
            let Some(diag) = guard.as_ref() else {
                return Ok(String::new());
            };
            match unit {
                ErrorUnit::Mda => {
                    let scale = |xs: &[f64]| xs.iter().map(|v| v * 1000.0).collect::<Vec<_>>();
                    render_cumulative_error_three_curves(
                        &scale(&diag.error_da_ms1),
                        &scale(&diag.error_da_before),
                        &scale(&diag.error_da_after),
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
            }
        };
        raw.map(make_svg_responsive).map_err(|e| e.to_string())
    });

    let scatter_svg = use_memo(move || {
        let raw = {
            let guard = diagnostics.read();
            let Some(diag) = guard.as_ref() else {
                return Ok(String::new());
            };
            render_recalibration_diagnostic_ppm(&diag.error_ppm_before, &diag.error_ppm_after)
        };
        raw.map(make_svg_responsive).map_err(|e| e.to_string())
    });

    let hist_svg = use_memo(move || {
        let raw = {
            let guard = diagnostics.read();
            let Some(diag) = guard.as_ref() else {
                return Ok(String::new());
            };
            render_recalibration_diagnostic_histogram(
                &diag.error_ppm_before,
                &diag.error_ppm_after,
                20,
            )
        };
        raw.map(make_svg_responsive).map_err(|e| e.to_string())
    });

    let Some(summary) = diagnostics.read().as_ref().map(SummaryMetrics::from) else {
        return rsx! {};
    };

    rsx! {
        div {
            style: surface_box("1.5rem", "1rem", "16px").build(),
            h4 { style: heading_style("0 0 1rem", "1rem", "#1e40af"), "Recalibration Diagnostics" }

            RecalibrationSummaryTable { diag: summary }
            { cumulative_tab_section(cumulative_dist_tab, &cumulative_svg.read()) }
            { diag_chart_section(
                "Precursor error across sampled spectra",
                "Orange = MS2 before correction | Green = MS2 after correction",
                &scatter_svg.read(),
                true,
            ) }
            { diag_chart_section(
                "Error distribution",
                "Orange = MS2 before correction | Green = MS2 after correction",
                &hist_svg.read(),
                false,
            ) }
        }
    }
}
