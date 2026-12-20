// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Summary distribution cards and main results dashboard orchestration.

use dioxus::prelude::*;
use mgf_analysis_core::{
    CalibrationModel, ErrorUnit, PrecursorRecalibration, PrecursorStats, ShrinkageLambda,
    compute_recalibration_diagnostics, cross_validated_precursor_fit,
};
use ui::StyleBuilder;

use super::UploadSignals;
use super::diag_ui::DiagnosticsPanel;
use super::format_ui::{compliance_grid, fmt_bucket_cumul, fmt_num, heading_style, surface_box};
use super::plot_ui::{AbsoluteMassBiasPlot, EcdfPlot};
use super::recalibration_ui::RecalibrationPanel;
use super::warnings_ui::WarningsPanel;

fn pill_style(primary: bool) -> String {
    let (bg, fg, border) = if primary {
        ("#eff6ff", "#1d4ed8", "1px solid #bfdbfe")
    } else {
        ("#f8fafc", "#334155", "1px solid #e2e8f0")
    };
    StyleBuilder::new()
        .display("inline-flex")
        .align_items("center")
        .gap("0.3rem")
        .padding("0.35rem 0.6rem")
        .border_radius("999px")
        .property("background", bg)
        .color(fg)
        .border(border)
        .font_size("0.78rem")
        .font_weight("700")
        .build()
}

struct DistCardStyles {
    grid: String,
    card: String,
    pills: String,
    primary: String,
    muted: String,
}

fn dist_card_styles() -> DistCardStyles {
    DistCardStyles {
        grid: StyleBuilder::new()
            .display("grid")
            .property(
                "grid-template-columns",
                "repeat(auto-fit, minmax(220px, 1fr))",
            )
            .gap("1rem")
            .property("margin-top", "1rem")
            .build(),
        card: StyleBuilder::new()
            .property(
                "background",
                "linear-gradient(135deg, #ffffff 0%, #f8fafc 100%)",
            )
            .padding("0.9rem")
            .border_radius("14px")
            .border("1px solid #e2e8f0")
            .box_shadow("0 10px 24px rgba(15, 23, 42, 0.06)")
            .build(),
        pills: StyleBuilder::new()
            .display("flex")
            .flex_wrap("wrap")
            .gap("0.45rem")
            .property("margin-top", "0.6rem")
            .build(),
        primary: pill_style(true),
        muted: pill_style(false),
    }
}

fn distribution_cards(m: &PrecursorStats) -> Element {
    let valid = |v: f64| if m.spectra > 0 { v } else { f64::NAN };
    let cards = [
        (
            "Observed precursor 𝑚/𝑧 distribution",
            "Range, mean, and median of the observed precursor 𝑚/𝑧 values",
            valid(m.observed_precursor_median),
            valid(m.observed_precursor_mean),
            "range",
            valid(m.observed_precursor_max - m.observed_precursor_min),
        ),
        (
            "Absolute precursor error (Da)",
            "Median absolute error, mean absolute error, and RMS in daltons",
            valid(m.abs_error_da_median),
            valid(m.abs_error_da_mean),
            "RMS",
            valid(m.abs_error_da_rms),
        ),
        (
            "Relative precursor error (ppm)",
            "Median absolute error, mean absolute error, and RMS in ppm",
            valid(m.abs_error_ppm_median),
            valid(m.abs_error_ppm_mean),
            "RMS",
            valid(m.abs_error_ppm_rms),
        ),
        (
            "Signed precursor error (ppm)",
            "Systematic calibration bias: median and mean of observed minus expected; \
             robust σ is the interquartile range divided by 1.349",
            valid(m.signed_error_ppm.median),
            valid(m.signed_error_ppm.mean),
            "robust σ",
            valid(m.signed_error_ppm.robust_sigma),
        ),
    ];
    let styles = dist_card_styles();

    rsx! {
        div {
            style: styles.grid,
            for (title, sub, med, mean, third_lbl, third_val) in cards {
                div { style: styles.card.clone(),
                    h4 { style: heading_style("0 0 0.35rem", "0.95rem", "#0f172a"), "{title}" }
                    p { style: heading_style("0", "0.8rem", "#64748b"), "{sub}" }
                    div { style: styles.pills.clone(),
                        span { style: styles.primary.clone(), "median {fmt_num(med)}" }
                        span { style: styles.muted.clone(), "mean {fmt_num(mean)}" }
                        span { style: styles.muted.clone(), "{third_lbl} {fmt_num(third_val)}" }
                    }
                }
            }
        }
    }
}

/// Folds for the cross-validated precursor recalibration estimate.
const PRECURSOR_FIT_FOLDS: usize = 5;

fn precursor_fit_note(fit: Option<&PrecursorRecalibration>) -> Element {
    let Some(fit) = fit else {
        return rsx! {
            p { style: heading_style("0.75rem 0 0", "0.85rem", "#64748b"),
                "Precursor recalibration estimate: needs at least {PRECURSOR_FIT_FOLDS * 5} spectra with reference masses spread over more than one m/z."
            }
        };
    };
    let slope_per_100 = fit.fit.slope * 100.0;
    rsx! {
        div { style: StyleBuilder::new().property("margin-top", "0.75rem").build(),
            h4 { style: heading_style("0 0 0.35rem", "0.95rem", "#0f172a"), "Precursor recalibration estimate ({fit.folds}-fold cross-validated)" }
            p { style: heading_style("0", "0.85rem", "#475569"),
                "Fitted error: {fit.fit.intercept:.2} ppm {slope_per_100:+.3} ppm per 100 m/z, over {fit.spectra} sampled spectra. "
                "Median |error| {fit.before_median_abs_ppm:.2} ppm before; {fit.held_out_median_abs_ppm:.2} ppm on spectra held out of the fit. "
                "Errors are measured against masses computed from each structure and adduct, so the held-out figure estimates the error after correcting new spectra from the same run."
            }
        }
    }
}

#[component]
pub(super) fn ResultsPanel(
    signals: UploadSignals,
    calibration_model: Signal<CalibrationModel>,
    preferred_lambda: Signal<ShrinkageLambda>,
    cumulative_dist_tab: Signal<ErrorUnit>,
) -> Element {
    let metrics = signals.metrics;
    let diagnostics = use_memo(move || {
        let model = *calibration_model.read();
        let guard = metrics.read();
        let m = guard.as_ref()?;
        compute_recalibration_diagnostics(m, model)
    });

    let guard = metrics.read();
    let Some(m) = guard.as_ref() else {
        return rsx! {};
    };
    let total_spectra = m.total_spectra;
    let spectra = m.spectra;
    let raw_retention_capped = m.raw_retention_capped;
    let cards = distribution_cards(m);
    let compliance = compliance_grid(
        "Tolerance-band compliance",
        "Counts of spectra up to each reported mass-error cutoff (cumulative)",
        |bucket| fmt_bucket_cumul(m, bucket, spectra),
    );
    let precursor_fit = cross_validated_precursor_fit(&m.plot_points, PRECURSOR_FIT_FOLDS);
    drop(guard);

    rsx! {
        div {
            style: surface_box("1rem", "1rem", "16px").build(),
            h2 { style: StyleBuilder::new().margin("0 0 0.4rem").font_size("1rem").build(), "Summary" }
            p {
                style: StyleBuilder::new().margin("0.35rem 0").color("#475569").build(),
                "Processed {total_spectra} spectra; compared {spectra} with usable reference masses."
            }

            WarningsPanel { metrics }
            { cards }
            { compliance }
            { precursor_fit_note(precursor_fit.as_ref()) }

            RecalibrationPanel {
                signals,
                calibration_model,
                preferred_lambda,
                diagnostics,
                raw_retention_capped,
            }

            DiagnosticsPanel { diagnostics, cumulative_dist_tab }

            div {
                EcdfPlot {
                    title: "Observed MS1 precursor-error cumulative distribution (mDa)",
                    subtitle: "Cumulative fraction of observed MS1 errors below each tolerance cutoff (log10 scale)",
                    metrics,
                    diagnostics,
                    unit: ErrorUnit::Mda,
                    status: signals.status,
                }
                EcdfPlot {
                    title: "Observed MS1 precursor-error cumulative distribution (ppm)",
                    subtitle: "Cumulative fraction of observed MS1 errors below each ppm tolerance cutoff (log10 scale)",
                    metrics,
                    diagnostics,
                    unit: ErrorUnit::Ppm,
                    status: signals.status,
                }
                AbsoluteMassBiasPlot {
                    title: "Observed MS1 signed error vs. precursor 𝑚/𝑧 (mDa)",
                    subtitle: "Signed MS1 precursor error centered on zero (symmetric y-axis)",
                    metrics,
                    unit: ErrorUnit::Mda,
                    status: signals.status,
                }
                AbsoluteMassBiasPlot {
                    title: "Observed MS1 signed relative error vs. precursor 𝑚/𝑧 (ppm)",
                    subtitle: "Signed MS1 precursor relative error centered on zero (symmetric y-axis)",
                    metrics,
                    unit: ErrorUnit::Ppm,
                    status: signals.status,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use dioxus::prelude::*;
    use mgf_analysis_core::{
        AdductFamily, CalibrationModel, ErrorUnit, PlotPoint, PrecursorStats, ShrinkageLambda,
    };

    use super::ResultsPanel;
    use crate::app::UploadSignals;

    #[test]
    fn results_panel_renders_summary_recalibration_and_svg_charts() {
        let mut stats = PrecursorStats::default();
        stats.spectra = 2;
        stats.total_spectra = 2;
        stats.observed_precursor_min = 300.0;
        stats.observed_precursor_max = 500.0;
        stats.observed_precursor_mean = 400.0;
        stats.observed_precursor_median = 400.0;
        stats.abs_error_da_mean = 0.001;
        stats.abs_error_da_median = 0.001;
        stats.abs_error_da_rms = 0.001;
        stats.abs_error_ppm_mean = 2.5;
        stats.abs_error_ppm_median = 2.5;
        stats.abs_error_ppm_rms = 2.5;
        stats.within_1_mda = 2;
        stats.within_5_ppm = 2;
        stats.absolute_error_da_values = vec![0.001, 0.001];
        stats.absolute_error_ppm_values = vec![2.5, 2.5];
        stats.plot_points = vec![PlotPoint {
            adduct_family: AdductFamily::Protonated,
            pepmass_header: 400.0,
            ms2_precursor_peak: Some(400.001),
            signed_error_da: 0.001,
            signed_error_ppm: 2.5,
            expected_mass: Some(399.999),
        }];
        stats.unrecognized_adducts.insert("[M+UNKNOWN]+".into(), 1);

        let mut dom = VirtualDom::new_with_props(
            |stats: PrecursorStats| {
                let signals = UploadSignals {
                    file_name: use_signal(|| "sample.mgf".to_owned()),
                    status: use_signal(|| "Done".to_owned()),
                    metrics: use_signal(|| Some(stats)),
                    busy: use_signal(|| false),
                    drag_active: use_signal(|| false),
                    original_mgf_content: use_signal(|| "BEGIN IONS\nEND IONS\n".to_owned()),
                    analysis_generation: upload::use_upload_gen(),
                };
                let calibration_model = use_signal(|| CalibrationModel::orbitrap(1.0));
                let preferred_lambda = use_signal(ShrinkageLambda::default);
                let cumulative_dist_tab = use_signal(|| ErrorUnit::Ppm);
                rsx! {
                    ResultsPanel {
                        signals,
                        calibration_model,
                        preferred_lambda,
                        cumulative_dist_tab,
                    }
                }
            },
            stats,
        );
        let rendered = format!("{:?}", dom.rebuild_to_vec());
        assert!(
            rendered.contains("Processed 2 spectra"),
            "ResultsPanel should render summary counts: {rendered}"
        );
        assert!(
            rendered.contains("[M+UNKNOWN]+"),
            "ResultsPanel should surface unrecognized adduct warnings: {rendered}"
        );
        assert!(
            rendered.contains("<svg"),
            "ResultsPanel should render embedded SVG diagnostic charts: {rendered}"
        );
    }
}
