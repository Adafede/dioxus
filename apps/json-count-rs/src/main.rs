// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the json-count-rs project

//! `json-count-rs` — count non-empty JSON leaf values from an uploaded file.
//!
//! Drag-and-drop (or browse) a JSON file and see a live count of non-empty
//! leaf values per top-level key (`null`, `""`, `[]`, and `{}` count as `0`),
//! rendered as a sortable table backed by `json-count-core`. Duplicate keys in
//! a top-level object accumulate their leaf counts, while duplicate keys inside
//! one array row object count at most once per row.
//!
//! # Run locally
//!
//! ```bash
//! dx serve --package json-count-rs
//! ```
//!
//! # Build for the website
//!
//! ```bash
//! dx build --profile wasm-release --platform web --package json-count-rs
//! ```

mod app_state;
#[cfg(target_arch = "wasm32")]
mod wasm_entry;

use dioxus::events::{DragData, FormData};
use dioxus::html::HasFileData;
use dioxus::prelude::*;
use json_count_core::{ColumnResult, SortSpec};
use ui::{
    ColorScheme, DocumentHead, EdamAnnotations, EdamTerm, Header, SimpleAnalyticsBadge, Spacing,
    StyleBuilder, Typography, UploadZone, WebMcpConfig, skip_link,
};

use app_state::{JsonCountCtx, ResultsTable, handle_uploaded_files};

fn main() {
    launch(app);
}

const WEBMCP_CONFIG: WebMcpConfig = WebMcpConfig {
    app_id: "json-count-rs",
    title: "JSON Count-rs",
    description: "Web app for counting non-empty JSON fields from uploaded files",
    inputs: &["json_file"],
    outputs: &["field_stats"],
    edam: EdamAnnotations {
        topics: &[
            EdamTerm {
                id: "topic_3071",
                label: "Data management",
            },
            EdamTerm {
                id: "topic_3366",
                label: "Data integration and warehousing",
            },
        ],
        operations: &[
            EdamTerm {
                id: "operation_2238",
                label: "Statistical calculation",
            },
            EdamTerm {
                id: "operation_0336",
                label: "Format validation",
            },
        ],
        input_data: &[EdamTerm {
            id: "data_0006",
            label: "Data",
        }],
        input_formats: &[EdamTerm {
            id: "format_3464",
            label: "JSON",
        }],
        output_data: &[EdamTerm {
            id: "data_2048",
            label: "Report",
        }],
        output_formats: &[EdamTerm {
            id: "format_2331",
            label: "HTML",
        }],
    },
};

/// Width of the single reading column.
const PAGE_WIDTH: &str = "800px";

#[component]
fn app() -> Element {
    let file_name = use_signal(String::new);

    let results = use_signal(Vec::<ColumnResult>::new);
    let sort_spec = use_signal(|| None::<SortSpec>);
    let status = use_signal(|| "Choose a JSON file to begin.".to_string());
    let busy = use_signal(|| false);
    let drag_active = use_signal(|| false);
    let generation = upload::use_upload_gen();
    #[cfg(not(target_arch = "wasm32"))]
    let _ = generation;
    #[cfg(target_arch = "wasm32")]
    let scan_task = use_signal(|| None::<dioxus::core::Task>);

    let ctx = JsonCountCtx {
        file_name,
        status,
        #[cfg(target_arch = "wasm32")]
        results,
        #[cfg(target_arch = "wasm32")]
        busy,
        #[cfg(target_arch = "wasm32")]
        drag_active,
        #[cfg(target_arch = "wasm32")]
        generation,
        #[cfg(target_arch = "wasm32")]
        scan_task,
    };

    let on_file_change = move |evt: Event<FormData>| {
        handle_uploaded_files(ctx, &evt.data().files());
    };
    let on_drop = move |evt: Event<DragData>| {
        handle_uploaded_files(ctx, &evt.data().files());
    };

    rsx! {
        DocumentHead {
            title: "JSON Non-Empty Field Counter".to_string(),
            webmcp: Some(WEBMCP_CONFIG),
            lang: "en".to_string(),
            theme_colors: Some((ColorScheme::LIGHT.bg, ColorScheme::LIGHT.bg)),
        }

        skip_link {}

        Header {
            title: "JSON Non-Empty Field Counter".to_string(),
            subtitle: Some("Drop a JSON file into the upload area below or browse for it on disk. The scanner streams multi-gigabyte files in the browser while keeping memory bounded.".to_string()),
            max_width: PAGE_WIDTH,
        }

        main {
            id: "main-content",
            style: StyleBuilder::page_column(PAGE_WIDTH)
                .property("padding-block", Spacing::LG)
                .build(),

            UploadZone {
                file_name,
                status,
                busy,
                drag_active,
                on_file_change,
                on_drop,
                accept: ".json",
                label: "Drop JSON file here or click to browse",
                hint: ".json files only",
            }

            p {
                style: StyleBuilder::new()
                    .property_fmt("margin", format_args!("{} 0 0", Spacing::MD))
                    .color(ColorScheme::LIGHT.text3)
                    .font_size(Typography::UI)
                    .build(),
                "Accepts .json files (top-level object or array of objects). Counts non-empty leaf values (null, \"\", [], and empty objects count as 0); duplicate keys sum in top-level objects and count at most once per row in arrays."
            }

            ResultsTable { results, sort_spec }
        }

        SimpleAnalyticsBadge {
            domain: "adafede.github.io".to_string(),
            path: "/dioxus/json-count-rs/".to_string(),
        }
    }
}
