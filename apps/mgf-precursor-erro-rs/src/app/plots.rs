// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Reactive ECDF and scatter-plot Dioxus components plus numeric formatting helpers.

use dioxus::prelude::*;
use mgf_analysis_core::{ErrorBucket, ErrorUnit, PrecursorStats, RecalibrationStats, usize_to_f64};
use ui::StyleBuilder;

use crate::plotting::color::tolerance_step_color;
use crate::plotting::data::format_threshold_value;
use crate::plotting::scatter::{render_absolute_mass_bias_plot, render_ecdf_svg};
use crate::plotting::svg::make_svg_responsive;

#[cfg(target_arch = "wasm32")]
use super::browser::download_svg;

pub(super) fn format_value(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.4}")
    } else {
        "n/a".to_string()
    }
}

pub(super) fn format_count_with_percentage(count: usize, total: usize) -> String {
    if total == 0 {
        format!("{count} (0.0%)")
    } else {
        let pct = (usize_to_f64(count) / usize_to_f64(total)) * 100.0;
        format!("{count} ({pct:.1}%)")
    }
}

pub(super) fn format_cumulative_bucket_count(
    metrics: &PrecursorStats,
    bucket: ErrorBucket,
    total: usize,
) -> String {
    format_count_with_percentage(metrics.cumulative_bucket_count(bucket), total)
}

pub(super) fn tolerance_card_style(index: usize) -> String {
    let color = tolerance_step_color(index, 5);
    StyleBuilder::new()
        .padding("0.6rem 0.7rem")
        .border_radius("12px")
        .property_fmt("border", format_args!("1px solid {color}"))
        .property("background", "#f8fafc")
        .color(&color)
        .build()
}

pub(super) fn tolerance_compliance_grid(
    title: &str,
    subtitle: &str,
    mut count_for: impl FnMut(ErrorBucket) -> String,
) -> Element {
    rsx! {
        div {
            style: StyleBuilder::new().property("margin-top", "1rem").padding("0.95rem 1rem").border("1px solid #e2e8f0").border_radius("16px").property("background", "linear-gradient(180deg, #ffffff 0%, #f8fafc 100%)").box_shadow("0 10px 24px rgba(15, 23, 42, 0.06)").build(),
            h4 { style: StyleBuilder::new().margin("0 0 0.25rem").font_size("0.95rem").color("#0f172a").build(), "{title}" }
            p { style: StyleBuilder::new().margin("0 0 0.7rem").color("#64748b").font_size("0.84rem").build(), "{subtitle}" }
            div { style: StyleBuilder::new().display("grid").property("grid-template-columns", "repeat(auto-fit, minmax(150px, 1fr))").gap("0.6rem").build(),
                for bucket in ErrorBucket::ALL {
                    div { key: "{bucket.label()}", style: tolerance_card_style(bucket.severity_level()),
                        strong { style: StyleBuilder::new().display("block").font_size("0.8rem").property("margin-bottom", "0.25rem").build(), "{bucket.label()}" }
                        span { style: StyleBuilder::new().font_size("0.88rem").font_weight("700").build(), "{count_for(bucket)}" }
                    }
                }
            }
        }
    }
}

fn format_threshold_compliance(errors: &[f64], threshold: f64, above: bool) -> String {
    let mut total = 0usize;
    let mut count = 0usize;
    for &e in errors {
        if !e.is_finite() {
            continue;
        }
        total += 1;
        let abs = e.abs();
        if (above && abs > threshold) || (!above && abs <= threshold) {
            count += 1;
        }
    }
    format_count_with_percentage(count, total)
}

pub(super) fn format_recalibrated_compliance(
    diag: &RecalibrationStats,
    bucket: ErrorBucket,
) -> String {
    match bucket {
        ErrorBucket::Within0_1Mda => {
            format_threshold_compliance(&diag.error_da_after, 0.1 / 1000.0, false)
        }
        ErrorBucket::Within0_5Mda => {
            format_threshold_compliance(&diag.error_da_after, 0.5 / 1000.0, false)
        }
        ErrorBucket::Within1Mda => {
            format_threshold_compliance(&diag.error_da_after, 1.0 / 1000.0, false)
        }
        ErrorBucket::Within5Mda => {
            format_threshold_compliance(&diag.error_da_after, 5.0 / 1000.0, false)
        }
        ErrorBucket::Above5Mda => {
            format_threshold_compliance(&diag.error_da_after, 5.0 / 1000.0, true)
        }
        ErrorBucket::Within0_5Ppm => format_threshold_compliance(&diag.error_ppm_after, 0.5, false),
        ErrorBucket::Within1Ppm => format_threshold_compliance(&diag.error_ppm_after, 1.0, false),
        ErrorBucket::Within5Ppm => format_threshold_compliance(&diag.error_ppm_after, 5.0, false),
        ErrorBucket::Within10Ppm => format_threshold_compliance(&diag.error_ppm_after, 10.0, false),
        ErrorBucket::Above10Ppm => format_threshold_compliance(&diag.error_ppm_after, 10.0, true),
    }
}

pub(super) const fn effective_ecdf_labels(
    title: &'static str,
    subtitle: &'static str,
    unit: ErrorUnit,
    has_diagnostics: bool,
) -> (&'static str, &'static str) {
    if !has_diagnostics {
        return (title, subtitle);
    }
    (
        match unit {
            ErrorUnit::Mda => "Recalibrated MS2 precursor-peak error cumulative distribution (mDa)",
            ErrorUnit::Ppm => "Recalibrated MS2 precursor-peak error cumulative distribution (ppm)",
        },
        "Cumulative fraction after active MS2 recalibration (log10 scale)",
    )
}

fn plot_shell(
    title: &'static str,
    subtitle: &'static str,
    outlier_note: Option<String>,
    svg_memo: Memo<Result<String, String>>,
    status: Signal<String>,
) -> Element {
    let guard = svg_memo.read();
    let download_disabled = guard.is_err();
    rsx! {
        div {
            style: StyleBuilder::new().padding("0.95rem").border("1px solid #e2e8f0").border_radius("18px").property("background", "linear-gradient(180deg, #ffffff 0%, #f8fafc 100%)").box_shadow("0 12px 24px rgba(15, 23, 42, 0.04)").build(),
            div { style: StyleBuilder::new().display("flex").align_items("center").justify_content("space-between").gap("0.6rem").property("margin-bottom", "0.65rem").build(),
                div { style: StyleBuilder::new().flex("1").build(),
                    h4 { style: StyleBuilder::new().margin("0 0 0.2rem").font_size("0.95rem").color("#0f172a").build(), "{title}" }
                    p { style: StyleBuilder::new().margin("0").color("#64748b").font_size("0.84rem").build(), "{subtitle}" }
                    if let Some(note) = outlier_note {
                        p { style: StyleBuilder::new().margin("0.3rem 0 0").color("#b45309").font_size("0.78rem").font_weight("600").build(), "{note}" }
                    }
                }
                button {
                    r#type: "button",
                    disabled: download_disabled,
                    style: StyleBuilder::new().border("1px solid #cbd5e1").border_radius("999px").property("background", "white").color("#334155").font_size("0.76rem").font_weight("700").padding("0.35rem 0.65rem").cursor("pointer").build(),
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
            match &*guard {
                Ok(svg) => rsx! {
                    div { style: StyleBuilder::new().border_radius("16px").property("overflow", "visible").border("1px solid #e2e8f0").property("background", "#fcfdff").build(),
                        dangerous_inner_html: "{svg}"
                    }
                },
                Err(err) => rsx! {
                    div {
                        role: "alert",
                        style: StyleBuilder::new().padding("0.75rem 0.9rem").border("1px solid #fecaca").border_radius("10px").property("background", "#fef2f2").color("#991b1b").font_size("0.88rem").build(),
                        "Unable to render plot: {err}"
                    }
                },
            }
        }
    }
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
    let rendered = use_memo(move || {
        let diag_guard = diagnostics.read();
        let has_diag = diag_guard.is_some();
        let (active_title, _) = effective_ecdf_labels(title, subtitle, unit, has_diag);
        if let Some(diag) = diag_guard.as_ref() {
            let values: Vec<f64> = match unit {
                ErrorUnit::Mda => diag
                    .error_da_after
                    .iter()
                    .map(|v| v.abs() * 1000.0)
                    .collect(),
                ErrorUnit::Ppm => diag.error_ppm_after.iter().map(|v| v.abs()).collect(),
            };
            return render_ecdf_svg(active_title, &values, thresholds, unit)
                .map(make_svg_responsive)
                .map_err(|e| e.to_string());
        }
        let metrics_guard = metrics.read();
        let Some(m) = metrics_guard.as_ref() else {
            return Ok(String::new());
        };
        let rendered_svg = match unit {
            ErrorUnit::Mda => {
                let values: Vec<f64> = m
                    .absolute_error_da_values
                    .iter()
                    .map(|v| v * 1000.0)
                    .collect();
                render_ecdf_svg(active_title, &values, thresholds, unit)
            }
            ErrorUnit::Ppm => {
                render_ecdf_svg(active_title, &m.absolute_error_ppm_values, thresholds, unit)
            }
        };
        rendered_svg
            .map(make_svg_responsive)
            .map_err(|e| e.to_string())
    });
    let (effective_title, effective_subtitle) =
        effective_ecdf_labels(title, subtitle, unit, diagnostics.read().is_some());
    plot_shell(effective_title, effective_subtitle, None, rendered, status)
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
        let metrics_guard = metrics.read();
        let Some(m) = metrics_guard.as_ref() else {
            return Ok((String::new(), 0usize, 0.0));
        };
        render_absolute_mass_bias_plot(title, &m.plot_points, unit, ticks)
            .map(|r| (make_svg_responsive(r.svg), r.out_of_range_count, r.y_limit))
            .map_err(|e| e.to_string())
    });
    let svg_memo = use_memo(move || match &*rendered.read() {
        Ok((svg, _, _)) => Ok(svg.clone()),
        Err(err) => Err(err.clone()),
    });
    let outlier_note = match &*rendered.read() {
        Ok((_, count, y_limit)) if *count > 0 => Some(format!(
            "{count} outlier(s) exceed ±{} {} and are clamped to the plot border",
            format_threshold_value(*y_limit),
            unit.as_str()
        )),
        _ => None,
    };
    plot_shell(title, subtitle, outlier_note, svg_memo, status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_and_compliance_helpers_match_expected_labels() {
        assert_eq!(format_value(1.23456), "1.2346");
        assert_eq!(format_value(f64::NAN), "n/a");
        assert_eq!(format_count_with_percentage(0, 0), "0 (0.0%)");
        assert_eq!(format_count_with_percentage(1, 4), "1 (25.0%)");
        #[cfg(target_pointer_width = "64")]
        assert_eq!(
            format_count_with_percentage(usize::MAX, usize::MAX),
            format!("{} (100.0%)", usize::MAX)
        );
        let (recalibrated_title, _) = effective_ecdf_labels("MS1", "MS1 sub", ErrorUnit::Ppm, true);
        assert!(
            recalibrated_title.contains("MS2 precursor-peak error")
                && !recalibrated_title.contains("fragment-error"),
            "unexpected recalibrated ECDF title: {recalibrated_title}"
        );

        let mut stats = PrecursorStats::default();
        stats.within_0_1_mda = 2;
        stats.within_0_5_mda = 3;
        stats.within_1_mda = 1;
        stats.within_5_mda = 2;
        stats.above_5_mda = 2;
        stats.within_0_5_ppm = 1;
        stats.within_1_ppm = 2;
        stats.within_5_ppm = 3;
        stats.within_10_ppm = 2;
        stats.above_10_ppm = 2;
        assert_eq!(
            format_cumulative_bucket_count(&stats, ErrorBucket::Within0_5Mda, 10),
            "5 (50.0%)"
        );
        assert_eq!(
            format_cumulative_bucket_count(&stats, ErrorBucket::Within10Ppm, 10),
            "8 (80.0%)"
        );
        assert_eq!(
            format_cumulative_bucket_count(&stats, ErrorBucket::Above10Ppm, 10),
            "2 (20.0%)"
        );

        let mut diag = RecalibrationStats::default();
        diag.error_da_after = vec![0.0005, 0.002];
        diag.error_ppm_after = vec![4.0, 12.0];
        assert_eq!(
            format_recalibrated_compliance(&diag, ErrorBucket::Within1Mda),
            "1 (50.0%)"
        );
        assert_eq!(
            format_recalibrated_compliance(&diag, ErrorBucket::Above10Ppm),
            "1 (50.0%)"
        );
        assert!(tolerance_card_style(0).contains("border: 1px solid #"));
    }
}
