// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Root Dioxus application shell, `WebMCP` metadata, and upload workflow wiring.

#![expect(
    clippy::empty_enums,
    reason = "Dioxus component macro generates an empty Props marker enum"
)]

use dioxus::events::{DragData, FormData};
use dioxus::html::HasFileData;
use dioxus::prelude::*;
use mgf_analysis_core::{FileFits, PrecursorStats};
use ui::{
    Button, ButtonVariant, ColorScheme, DocumentHead, EdamAnnotations, EdamTerm, Header,
    SimpleAnalyticsBadge, Spacing, StyleBuilder, Typography, UploadZone, WebMcpConfig, skip_link,
};

mod browser;
#[cfg(target_arch = "wasm32")]
mod fit_client;
mod format_ui;
mod plot_ui;
mod recalibration_ui;
mod summary;
mod warnings_ui;

use self::summary::ResultsPanel;

const WEBMCP_CONFIG: WebMcpConfig = WebMcpConfig {
    app_id: "mgf-precursor-erro-rs",
    title: "MGF Precursor Erro-rs",
    description: "Web app for summarizing precursor mass errors from uploaded MGF files",
    inputs: &["mgf_file"],
    outputs: &["precursor_error_stats"],
    edam: EdamAnnotations {
        topics: &[
            EdamTerm {
                id: "topic_3520",
                label: "Proteomics experiment",
            },
            EdamTerm {
                id: "topic_3172",
                label: "Metabolomics",
            },
        ],
        operations: &[
            EdamTerm {
                id: "operation_3627",
                label: "Mass spectra calibration",
            },
            EdamTerm {
                id: "operation_2428",
                label: "Validation",
            },
            EdamTerm {
                id: "operation_0337",
                label: "Visualisation",
            },
        ],
        input_data: &[EdamTerm {
            id: "data_0943",
            label: "Mass spectrum",
        }],
        input_formats: &[EdamTerm {
            id: "format_3651",
            label: "MGF",
        }],
        output_data: &[
            EdamTerm {
                id: "data_0943",
                label: "Mass spectrum",
            },
            EdamTerm {
                id: "data_2884",
                label: "Plot",
            },
        ],
        output_formats: &[
            EdamTerm {
                id: "format_3651",
                label: "MGF",
            },
            EdamTerm {
                id: "format_3604",
                label: "SVG",
            },
        ],
    },
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct UploadSignals {
    pub(super) file_name: Signal<String>,
    pub(super) status: Signal<String>,
    pub(super) metrics: Signal<Option<PrecursorStats>>,
    /// Recalibration fits of `metrics`, set together with it.
    pub(super) fits: Signal<FileFits>,
    pub(super) busy: Signal<bool>,
    pub(super) drag_active: Signal<bool>,
    pub(super) original_mgf_content: Signal<String>,
    pub(super) analysis_generation: upload::UploadGen,
}

/// Root Dioxus component for MGF precursor mass-error analysis.
///
/// # Errors
///
/// Propagates any Dioxus RSX rendering error.
pub fn app() -> Element {
    let signals = UploadSignals {
        file_name: use_signal(String::new),
        status: use_signal(|| "Drop an MGF file to begin.".to_owned()),
        metrics: use_signal(|| None::<PrecursorStats>),
        fits: use_signal(FileFits::default),
        busy: use_signal(|| false),
        drag_active: use_signal(|| false),
        original_mgf_content: use_signal(String::new),
        analysis_generation: upload::use_upload_gen(),
    };

    let on_file_change = move |evt: Event<FormData>| {
        browser::attempt_analysis_from_files(&evt.data().files(), signals);
    };
    let on_drop = move |evt: Event<DragData>| {
        browser::attempt_analysis_from_files(&evt.data().files(), signals);
    };

    rsx! {
        DocumentHead {
            title: "MGF Precursor Error".to_owned(),
            webmcp: Some(WEBMCP_CONFIG),
            lang: "en".to_owned(),
            theme_colors: Some((ColorScheme::LIGHT.bg, ColorScheme::LIGHT.bg)),
        }

        skip_link {}

        Header {
            title: "MGF Precursor Error".to_owned(),
            subtitle: Some("Upload an MGF file and explore precursor mass errors in Da and ppm".to_owned()),
        }

        main { id: "main-content",
            style: StyleBuilder::page_column("1120px").property("padding-block", "20px 48px").build(),
            UploadZone {
                file_name: signals.file_name,
                status: signals.status,
                busy: signals.busy,
                drag_active: signals.drag_active,
                on_file_change,
                on_drop,
                accept: ".mgf,.msp",
                label: "Drop an MGF or MSP file here or click to browse",
                hint: "Accepts .mgf and NIST .msp files",
            }
            p {
                style: StyleBuilder::new().font_size(Typography::UI).color(ColorScheme::LIGHT.text3).margin("4px 0 0").build(),
                "Plots cap at 5 mDa / 10 ppm for the signed-error views"
            }

            example_load_button { signals }

            ResultsPanel { signals }
        }
        SimpleAnalyticsBadge {
            domain: "adafede.github.io".to_owned(),
            path: "/dioxus/mgf-precursor-erro-rs/".to_owned(),
        }
    }
}

#[component]
fn example_load_button(signals: UploadSignals) -> Element {
    let show = signals.file_name.read().is_empty()
        && signals.metrics.read().is_none()
        && !(*signals.busy.read());
    if !show {
        return rsx! {};
    }
    rsx! {
        div { style: StyleBuilder::new().property("margin-top", Spacing::MD).build(),
            Button {
                label: "Load example MGF",
                variant: ButtonVariant::Secondary,
                onclick: move |_| {
                    #[cfg(target_arch = "wasm32")]
                    browser::load_example_mgf(signals);
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let mut status = signals.status;
                        status.set(upload::BROWSER_ONLY_MESSAGE.to_owned());
                    }
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use dioxus::prelude::VirtualDom;

    use super::app;

    #[test]
    fn app_renders_landmarks_upload_zone_and_analytics_badge() {
        let mut dom = VirtualDom::new(app);
        let rendered = format!("{:?}", dom.rebuild_to_vec());
        assert!(
            rendered.contains("Drop an MGF file to begin."),
            "initial status should appear in root render: {rendered}"
        );
        assert!(
            rendered.contains("adafede.github.io") && rendered.contains("mgf-precursor-erro-rs"),
            "root render should include SimpleAnalyticsBadge: {rendered}"
        );
    }
}
