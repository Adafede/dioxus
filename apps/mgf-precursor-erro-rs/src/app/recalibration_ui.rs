// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! MS2 recalibration model controls, lambda slider, compliance preview, and MGF export.

use dioxus::prelude::*;
use mgf_analysis_core::{
    CalibrationModel, RecalibrationStats, ShrinkageLambda, generate_recalibrated_mgf,
};
use ui::StyleBuilder;

use super::UploadSignals;
use super::browser::download_recalibrated_mgf;
use super::format_ui::{
    alert_banner_style, compliance_grid, fmt_recalibration_bucket, heading_style,
};

fn lambda_slider_control(
    mut calibration_model: Signal<CalibrationModel>,
    mut preferred_lambda: Signal<ShrinkageLambda>,
    active_lambda: ShrinkageLambda,
    label_style: &str,
) -> Element {
    rsx! {
        div {
            label { style: label_style.to_owned(), "Lambda (λ): {active_lambda.get():.2}" }
            input {
                r#type: "range",
                min: "0.0",
                max: "1.0",
                step: "0.05",
                value: "{active_lambda.get()}",
                oninput: move |evt| {
                    if let Ok(v) = evt.value().parse::<f64>() {
                        let clamped = ShrinkageLambda::clamped(v);
                        preferred_lambda.set(clamped);
                        let updated = calibration_model.read().with_lambda(clamped);
                        calibration_model.set(updated);
                    }
                },
                style: StyleBuilder::new().width("100%").cursor("pointer").build(),
            }
            p {
                style: heading_style("0.4rem 0 0", "0.85rem", "#0ea5e9"),
                "0 = no correction, 1 = full correction"
            }
        }
    }
}

struct ControlStyles {
    panel: String,
    label: String,
    select: String,
    grid: String,
}

fn control_styles() -> ControlStyles {
    ControlStyles {
        panel: StyleBuilder::new()
            .property("margin-top", "1.5rem")
            .padding("1.2rem")
            .border("2px solid #3b82f6")
            .border_radius("16px")
            .property(
                "background",
                "linear-gradient(135deg, #dbeafe 0%, #eff6ff 100%)",
            )
            .build(),
        label: StyleBuilder::new()
            .display("block")
            .font_weight("600")
            .color("#1e40af")
            .property("margin-bottom", "0.4rem")
            .build(),
        select: StyleBuilder::new()
            .width("100%")
            .padding("0.5rem")
            .border("1px solid #0ea5e9")
            .border_radius("8px")
            .property("background", "white")
            .color("#1e40af")
            .font_weight("500")
            .cursor("pointer")
            .build(),
        grid: StyleBuilder::new()
            .display("grid")
            .property("grid-template-columns", "1fr 1fr")
            .gap("1rem")
            .property("margin-bottom", "1rem")
            .build(),
    }
}

fn recalibration_controls(
    mut calibration_model: Signal<CalibrationModel>,
    preferred_lambda: Signal<ShrinkageLambda>,
) -> Element {
    let current_model = *calibration_model.read();
    let active_lambda = current_model
        .shrinkage()
        .unwrap_or_else(|| *preferred_lambda.read());
    let styles = control_styles();
    let selected_value = match current_model {
        CalibrationModel::None => "none",
        CalibrationModel::TOFDa { .. } => "tof",
        CalibrationModel::OrbitrapPPM { .. } => "orbitrap",
    };
    let is_active = current_model.is_active();

    rsx! {
        div {
            style: styles.panel,
            h2 { style: heading_style("0 0 0.8rem", "1.1rem", "#1e40af"), "MS2 Fragment Recalibration" }
            p {
                style: heading_style("0 0 1rem", "0.95rem", "#1e40af"),
                "Apply precursor-driven recalibration to MS2 fragments using the discrepancy between MS1 and MS2 precursor m/z."
            }
            div {
                style: styles.grid,
                div {
                    label { style: styles.label.clone(), "Calibration Model" }
                    select {
                        value: selected_value,
                        onchange: move |evt| {
                            let lam = *preferred_lambda.read();
                            calibration_model.set(match evt.value().as_str() {
                                "tof" => CalibrationModel::TOFDa { lambda: lam },
                                "orbitrap" => CalibrationModel::OrbitrapPPM { lambda: lam },
                                _ => CalibrationModel::None,
                            });
                        },
                        style: styles.select,
                        option { value: "none", "None (No Correction)" }
                        option { value: "tof", "TOF (Absolute Da)" }
                        option { value: "orbitrap", "Orbitrap (ppm)" }
                    }
                }
                if is_active {
                    { lambda_slider_control(
                        calibration_model,
                        preferred_lambda,
                        active_lambda,
                        &styles.label,
                    ) }
                }
            }
        }
    }
}

#[component]
pub(super) fn RecalibrationPanel(
    signals: UploadSignals,
    calibration_model: Signal<CalibrationModel>,
    preferred_lambda: Signal<ShrinkageLambda>,
    diagnostics: Memo<Option<RecalibrationStats>>,
    raw_retention_capped: bool,
) -> Element {
    let raw_mgf = signals.original_mgf_content;
    let file_name = signals.file_name;
    let mut status = signals.status;
    let has_raw = !raw_mgf.read().is_empty();
    let is_active = calibration_model.read().is_active();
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
        .transition("background 0.2s")
        .build();

    rsx! {
        { recalibration_controls(calibration_model, preferred_lambda) }

        if let Some(diag) = diagnostics.read().as_ref() {
            { compliance_grid(
                "MS2-to-MS1 alignment of the precursor peak",
                &format!(
                    "Precursor peak in MS2 after shifting MS2 towards MS1 (n = {} sampled spectra). \
                     This measures the peak the shift was computed from, so it shows how far MS2 \
                     now agrees with MS1, not how accurate the fragments are; MS1 bias is carried over.",
                    diag.sample_count
                ),
                |bucket| fmt_recalibration_bucket(diag, bucket),
            ) }
        }

        if has_raw && is_active {
            button {
                r#type: "button",
                style: dl_btn_style,
                onclick: move |_| {
                    let model = *calibration_model.read();
                    let out = generate_recalibrated_mgf(&raw_mgf.read(), model);
                    let dl_res = download_recalibrated_mgf(&file_name.read(), &out);
                    match dl_res {
                        Ok(dl) => status.set(format!("Downloaded: {dl}")),
                        Err(err) => status.set(format!("Download error: {err}")),
                    }
                },
                "Download Recalibrated MGF"
            }
        } else if raw_retention_capped && is_active {
            div {
                style: alert_banner_style("1px solid #fcd34d", "#fffbeb", "#92400e", "1rem"),
                "Recalibrated MGF export is disabled for files larger than 64 MiB because raw spectrum lines are not retained above that limit; precursor error diagnostics above still cover the entire file."
            }
        }
    }
}
