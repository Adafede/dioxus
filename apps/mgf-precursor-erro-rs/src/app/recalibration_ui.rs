// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Fragment recalibration from annotated MS2 peaks: cross-validated fit,
//! held-out error, diagnostic charts, and recalibrated MGF export.

use dioxus::prelude::*;
use mgf_analysis_core::{
    FIT_FOLDS, FRAGMENT_SEARCH, FragmentRecalibration, MAX_FRAGMENT_SPECTRA,
    MAX_RAW_RETENTION_BYTES, TOP_PEAKS, generate_recalibrated_mgf,
};
use ui::{Button, ColorScheme, Typography};

use super::UploadSignals;
use super::browser::download_recalibrated_mgf;
use super::format_ui::{banner_style, heading_style, surface_box};
use crate::plotting::svg_helpers::make_svg_responsive;
use crate::plotting::{render_fragment_error_histogram, render_fragment_error_vs_mz};

fn chart(svg: &Result<String, String>) -> Element {
    match svg {
        Ok(svg) => rsx! { div { dangerous_inner_html: "{svg}" } },
        Err(err) => rsx! {
            div { role: "alert", style: banner_style(ColorScheme::LIGHT.red, "0"), "Unable to render chart: {err}" }
        },
    }
}

fn fit_summary(fit: &FragmentRecalibration) -> Element {
    let slope_per_100 = fit.fit.slope * 100.0;
    rsx! {
        p { style: heading_style("0 0 12px", Typography::BODY, ColorScheme::LIGHT.text),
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
        p { style: heading_style("0 0 12px", Typography::UI, ColorScheme::LIGHT.text3),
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
    let fits = signals.fits;
    let fit = use_memo(move || fits.read().fragment.clone());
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
    let light = ColorScheme::LIGHT;

    rsx! {
        div {
            style: surface_box().build(),
            h2 { style: heading_style("0 0 8px", "1.125rem", light.text), "MS2 fragment recalibration" }
            { method_note() }
            if let Some(fit) = fit.read().as_ref() {
                { fit_summary(fit) }
                { chart(&charts.read().0) }
                { chart(&charts.read().1) }
            } else {
                div {
                    style: banner_style(light.text2, "0"),
                    "Too few annotated fragments for a cross-validated fit ({annotated.0} peaks in {annotated.1} spectra; "
                    "at least {FIT_FOLDS * 3} spectra are needed)."
                }
            }
            if has_raw && has_fit {
                Button {
                    label: "Download recalibrated MGF",
                    onclick: move |_| {
                        let Some(fit) = fit.read().clone() else { return };
                        let out = generate_recalibrated_mgf(&raw_mgf.read(), &fit);
                        match download_recalibrated_mgf(&file_name.read(), &out) {
                            Ok(dl) => status.set(format!("Downloaded: {dl}")),
                            Err(err) => status.set(format!("Download error: {err}")),
                        }
                    },
                }
            } else if raw_retention_capped && has_fit {
                div {
                    style: banner_style(light.yellow, "16px"),
                    {format!("Recalibrated MGF export is disabled for files larger than {} MiB because raw spectrum lines are not retained above that limit.", MAX_RAW_RETENTION_BYTES / (1024 * 1024))}
                }
            }
        }
    }
}
