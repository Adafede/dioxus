// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Summary table comparing precursor error metrics before and after recalibration.

use dioxus::prelude::*;
use mgf_analysis_core::RecalibrationStats;
use ui::StyleBuilder;

use super::format_ui::fmt_num;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct SummaryMetrics {
    mean_before: f64,
    mean_after: f64,
    mae_before: f64,
    mae_after: f64,
    mae_imp: f64,
    rms_before: f64,
    rms_after: f64,
    max_before: f64,
    max_after: f64,
}

impl From<&RecalibrationStats> for SummaryMetrics {
    fn from(s: &RecalibrationStats) -> Self {
        Self {
            mean_before: s.mean_error_ppm_before,
            mean_after: s.mean_error_ppm_after,
            mae_before: s.mae_error_ppm_before,
            mae_after: s.mae_error_ppm_after,
            mae_imp: s.mean_error_improvement_ppm(),
            rms_before: s.rms_error_ppm_before,
            rms_after: s.rms_error_ppm_after,
            max_before: s.max_abs_error_ppm_before,
            max_after: s.max_abs_error_ppm_after,
        }
    }
}

const fn delta_color(improvement: f64) -> &'static str {
    if !improvement.is_finite() || improvement < 0.0 {
        "red"
    } else if improvement > 0.0 {
        "green"
    } else {
        "#475569"
    }
}

#[component]
pub(super) fn RecalibrationSummaryTable(diag: SummaryMetrics) -> Element {
    let rows = [
        (
            "Mean Signed Bias (ppm)",
            diag.mean_before,
            diag.mean_after,
            diag.mean_before.abs() - diag.mean_after.abs(),
        ),
        ("MAE (ppm)", diag.mae_before, diag.mae_after, diag.mae_imp),
        (
            "RMS Error (ppm)",
            diag.rms_before,
            diag.rms_after,
            diag.rms_before - diag.rms_after,
        ),
        (
            "Max Error (ppm)",
            diag.max_before,
            diag.max_after,
            diag.max_before - diag.max_after,
        ),
    ];
    let wrap = StyleBuilder::new()
        .property("font-family", "monospace")
        .padding("20px")
        .property("background-color", "#f5f5f5")
        .border_radius("8px")
        .property("margin-bottom", "1.5rem")
        .build();
    let centered = StyleBuilder::new()
        .text_align("center")
        .padding("8px")
        .build();

    rsx! {
        div {
            style: wrap,
            h3 { "Recalibration Summary" }
            table {
                style: StyleBuilder::new()
                    .property("border-collapse", "collapse")
                    .width("100%")
                    .build(),
                tr {
                    style: StyleBuilder::new().border_bottom("1px solid #ccc").build(),
                    th { style: StyleBuilder::new().text_align("left").padding("8px").build(), "Metric" }
                    th { style: centered.clone(), "Before" }
                    th { style: centered.clone(), "After" }
                    th { style: centered, "Improvement" }
                }
                for (label, before, after, imp) in rows {
                    tr {
                        style: StyleBuilder::new().border_bottom("1px solid #ddd").build(),
                        td { style: StyleBuilder::new().padding("8px").build(), "{label}" }
                        td { style: centered.clone(), "{fmt_num(before)}" }
                        td { style: centered.clone(), "{fmt_num(after)}" }
                        td {
                            style: StyleBuilder::new()
                                .text_align("center")
                                .padding("8px")
                                .color(delta_color(imp))
                                .build(),
                            "{fmt_num(imp)}"
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::delta_color;

    #[test]
    fn delta_color_distinguishes_positive_neutral_regression_and_nan() {
        assert_eq!(delta_color(3.0), "green", "positive improvement is green");
        assert_eq!(delta_color(0.0), "#475569", "zero improvement is neutral");
        assert_eq!(delta_color(-3.0), "red", "regression is red");
        assert_eq!(delta_color(f64::NAN), "red", "NaN improvement is red");
    }
}
