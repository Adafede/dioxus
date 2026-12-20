// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Fragment recalibration from annotated MS2 peaks: cross-validated fit,
//! held-out error, diagnostic charts, and recalibrated MGF export.

use dioxus::prelude::*;
use mgf_analysis_core::{
    FRAGMENT_SEARCH, FragmentRecalibration, MAX_FRAGMENT_SPECTRA, TOP_PEAKS,
    cross_validated_fragment_fit, generate_recalibrated_mgf,
};
use ui::StyleBuilder;

use super::UploadSignals;
use super::browser::download_recalibrated_mgf;
use super::format_ui::{alert_banner_style, error_banner_style, heading_style, surface_box};
use crate::plotting::svg_helpers::make_svg_responsive;
use crate::plotting::{render_fragment_error_histogram, render_fragment_error_vs_mz};

/// Spectrum-grouped folds for the fragment fit.
const FRAGMENT_FIT_FOLDS: usize = 5;

fn chart(svg: &Result<String, String>) -> Element {
    match svg {
        Ok(svg) => rsx! { div { dangerous_inner_html: "{svg}" } },
        Err(err) => rsx! {
            div { role: "alert", style: error_banner_style(""), "Unable to render chart: {err}" }
        },
    }
}

fn fit_summary(fit: &FragmentRecalibration) -> Element {
    let slope_per_100 = fit.fit.slope * 100.0;
    rsx! {
        p { style: heading_style("0 0 0.6rem", "0.9rem", "#1e3a8a"),
            "Fitted fragment error: {fit.fit.intercept:.2} ppm {slope_per_100:+.3} ppm per 100 m/z, "
            "from {fit.points} annotated peaks in {fit.spectra} spectra ({fit.folds}-fold, grouped by spectrum). "
            "Median |error| {fit.before_median_abs_ppm:.2} ppm before; "
            "{fit.held_out_median_abs_ppm:.2} ppm on spectra held out of the fit."
        }
    }
}

fn method_note() -> Element {
    let ppm = FRAGMENT_SEARCH.ppm;
    let mda = FRAGMENT_SEARCH.da * 1000.0;
    rsx! {
        p { style: heading_style("0 0 0.8rem", "0.85rem", "#475569"),
            "A peak is used when exactly one even-electron sub-formula of the precursor ion lies within {ppm} ppm or {mda} mDa of it, whichever is wider. "
            "Only the {TOP_PEAKS} most intense peaks are searched, in at most {MAX_FRAGMENT_SPECTRA} spectra that carry a FORMULA or SMILES "
            "and a singly charged ADDUCT, sampled evenly across the file. Errors beyond the search window are not seen."
        }
    }
}

#[component]
pub(super) fn RecalibrationPanel(signals: UploadSignals, raw_retention_capped: bool) -> Element {
    let metrics = signals.metrics;
    let raw_mgf = signals.original_mgf_content;
    let file_name = signals.file_name;
    let mut status = signals.status;
    let fit = use_memo(move || {
        let guard = metrics.read();
        cross_validated_fragment_fit(&guard.as_ref()?.fragment_points, FRAGMENT_FIT_FOLDS)
    });
    let charts = use_memo(move || {
        let guard = fit.read();
        let Some(fit) = guard.as_ref() else {
            return (Ok(String::new()), Ok(String::new()));
        };
        let before: Vec<f64> = fit.residuals_ppm.iter().map(|r| r.1).collect();
        let after: Vec<f64> = fit.residuals_ppm.iter().map(|r| r.2).collect();
        let scatter = render_fragment_error_vs_mz(&fit.residuals_ppm)
            .map(make_svg_responsive)
            .map_err(|e| e.to_string());
        let hist = render_fragment_error_histogram(&before, &after, 24)
            .map(make_svg_responsive)
            .map_err(|e| e.to_string());
        (scatter, hist)
    });

    let annotated = metrics
        .read()
        .as_ref()
        .map_or((0, 0), |m| (m.fragment_points.len(), m.fragment_spectra));
    let has_raw = !raw_mgf.read().is_empty();
    let has_fit = fit.read().is_some();
    let dl_btn_style = StyleBuilder::new()
        .property("margin-top", "1rem")
        .width("100%")
        .padding("0.75rem 1rem")
        .border("2px solid #10b981")
        .border_radius("8px")
        .property("background", "#10b981")
        .color("white")
        .font_size("0.95rem")
        .font_weight("700")
        .cursor("pointer")
        .build();

    rsx! {
        div {
            style: surface_box("1.5rem", "1.2rem", "16px").border("1px solid #bfdbfe").build(),
            h2 { style: heading_style("0 0 0.6rem", "1.1rem", "#1e40af"), "MS2 fragment recalibration" }
            { method_note() }
            if let Some(fit) = fit.read().as_ref() {
                { fit_summary(fit) }
                { chart(&charts.read().0) }
                { chart(&charts.read().1) }
            } else {
                div {
                    style: alert_banner_style("1px solid #cbd5e1", "#f8fafc", "#334155", "0"),
                    "Too few annotated fragments for a cross-validated fit ({annotated.0} peaks in {annotated.1} spectra; "
                    "at least {FRAGMENT_FIT_FOLDS * 3} spectra are needed)."
                }
            }
            if has_raw && has_fit {
                button {
                    r#type: "button",
                    style: dl_btn_style,
                    onclick: move |_| {
                        let Some(fit) = fit.read().clone() else { return };
                        let out = generate_recalibrated_mgf(&raw_mgf.read(), &fit);
                        match download_recalibrated_mgf(&file_name.read(), &out) {
                            Ok(dl) => status.set(format!("Downloaded: {dl}")),
                            Err(err) => status.set(format!("Download error: {err}")),
                        }
                    },
                    "Download recalibrated MGF"
                }
            } else if raw_retention_capped && has_fit {
                div {
                    style: alert_banner_style("1px solid #fcd34d", "#fffbeb", "#92400e", "1rem"),
                    "Recalibrated MGF export is disabled for files larger than 64 MiB because raw spectrum lines are not retained above that limit."
                }
            }
        }
    }
}
