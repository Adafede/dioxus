// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Interactive ECDF and signed mass-bias plot cards with SVG download controls.

use dioxus::prelude::*;
use mgf_analysis_core::{ErrorUnit, PrecursorStats, RecalibrationStats};
use ui::StyleBuilder;

use super::format_ui::{error_banner_style, heading_style};
use crate::plotting::bias_chart::render_absolute_mass_bias_plot;
use crate::plotting::ecdf_chart::render_ecdf_svg;
use crate::plotting::format_threshold_value;
use crate::plotting::svg_helpers::make_svg_responsive;

#[cfg(target_arch = "wasm32")]
use super::browser::download_svg;

struct PlotCardStyles {
    card: String,
    header: String,
    download: String,
    frame: String,
}

fn plot_card_styles() -> PlotCardStyles {
    PlotCardStyles {
        card: StyleBuilder::new()
            .padding("0.95rem")
            .border("1px solid #e2e8f0")
            .border_radius("18px")
            .property(
                "background",
                "linear-gradient(180deg, #ffffff 0%, #f8fafc 100%)",
            )
            .box_shadow("0 12px 24px rgba(15, 23, 42, 0.04)")
            .build(),
        header: StyleBuilder::new()
            .display("flex")
            .align_items("center")
            .justify_content("space-between")
            .gap("0.6rem")
            .property("margin-bottom", "0.65rem")
            .build(),
        download: StyleBuilder::new()
            .border("1px solid #cbd5e1")
            .border_radius("999px")
            .property("background", "white")
            .color("#334155")
            .font_size("0.76rem")
            .font_weight("700")
            .padding("0.35rem 0.65rem")
            .cursor("pointer")
            .build(),
        frame: StyleBuilder::new()
            .border_radius("16px")
            .property("overflow", "visible")
            .border("1px solid #e2e8f0")
            .property("background", "#fcfdff")
            .build(),
    }
}

fn plot_card(
    title: &'static str,
    subtitle: &'static str,
    outlier_note: Option<String>,
    svg_memo: Memo<Result<String, String>>,
    status: Signal<String>,
) -> Element {
    let styles = plot_card_styles();
    let (is_err, body) = {
        let guard = svg_memo.read();
        let content = match &*guard {
            Ok(svg) => rsx! { div { style: styles.frame, dangerous_inner_html: "{svg}" } },
            Err(err) => rsx! {
                div {
                    role: "alert",
                    style: error_banner_style(""),
                    "Unable to render plot: {err}"
                }
            },
        };
        (guard.is_err(), content)
    };

    rsx! {
        div {
            style: styles.card,
            div {
                style: styles.header,
                div {
                    style: StyleBuilder::new().flex("1").build(),
                    h4 { style: heading_style("0 0 0.2rem", "0.95rem", "#0f172a"), "{title}" }
                    p { style: heading_style("0", "0.84rem", "#64748b"), "{subtitle}" }
                    if let Some(note) = outlier_note {
                        p {
                            style: StyleBuilder::new()
                                .margin("0.3rem 0 0")
                                .color("#b45309")
                                .font_size("0.78rem")
                                .font_weight("600")
                                .build(),
                            "{note}"
                        }
                    }
                }
                button {
                    r#type: "button",
                    disabled: is_err,
                    style: styles.download,
                    onclick: move |_| {
                        if let Ok(svg) = &*svg_memo.read() {
                            #[cfg(target_arch = "wasm32")]
                            download_svg(svg, title, status);
                            #[cfg(not(target_arch = "wasm32"))]
                            {
                                let _ = (svg, status);
                            }
                        }
                    },
                    "Download"
                }
            }
            { body }
        }
    }
}

const fn ecdf_labels(
    default_title: &'static str,
    default_subtitle: &'static str,
    unit: ErrorUnit,
    recalibrated: bool,
) -> (&'static str, &'static str) {
    if !recalibrated {
        return (default_title, default_subtitle);
    }
    let heading = match unit {
        ErrorUnit::Mda => "Recalibrated MS2 precursor-peak error cumulative distribution (mDa)",
        ErrorUnit::Ppm => "Recalibrated MS2 precursor-peak error cumulative distribution (ppm)",
    };
    (
        heading,
        "Cumulative fraction after active MS2 recalibration (log10 scale)",
    )
}

#[component]
pub(super) fn EcdfPlot(
    title: &'static str,
    subtitle: &'static str,
    metrics: Signal<Option<PrecursorStats>>,
    diagnostics: Memo<Option<RecalibrationStats>>,
    unit: ErrorUnit,
    status: Signal<String>,
) -> Element {
    let thresholds = unit.plot_thresholds();
    let svg_memo = use_memo(move || {
        let recalibrated_vals = diagnostics.read().as_ref().map(|d| match unit {
            ErrorUnit::Mda => d
                .error_da_after
                .iter()
                .map(|v| v.abs() * 1000.0)
                .collect::<Vec<_>>(),
            ErrorUnit::Ppm => d.error_ppm_after.iter().copied().map(f64::abs).collect(),
        });
        if let Some(vals) = recalibrated_vals {
            let (heading, _) = ecdf_labels(title, subtitle, unit, true);
            return render_ecdf_svg(heading, &vals, thresholds, unit)
                .map(make_svg_responsive)
                .map_err(|e| e.to_string());
        }
        let (heading, _) = ecdf_labels(title, subtitle, unit, false);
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
                    render_ecdf_svg(heading, &vals, thresholds, unit)
                }
                ErrorUnit::Ppm => {
                    render_ecdf_svg(heading, &m.absolute_error_ppm_values, thresholds, unit)
                }
            }
        };
        svg.map(make_svg_responsive).map_err(|e| e.to_string())
    });

    let (eff_title, eff_sub) = ecdf_labels(title, subtitle, unit, diagnostics.read().is_some());
    plot_card(eff_title, eff_sub, None, svg_memo, status)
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
            render_absolute_mass_bias_plot(title, &m.plot_points, unit, ticks)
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

#[cfg(test)]
mod tests {
    use super::ecdf_labels;
    use mgf_analysis_core::ErrorUnit;

    #[test]
    fn ecdf_labels_for_recalibrated_use_ms2_precursor_heading() {
        let (recalibrated_title, _) = ecdf_labels("MS1", "MS1 sub", ErrorUnit::Ppm, true);
        assert!(
            recalibrated_title.contains("MS2 precursor-peak error")
                && !recalibrated_title.contains("fragment-error"),
            "unexpected recalibrated ECDF title: {recalibrated_title}"
        );
    }
}
