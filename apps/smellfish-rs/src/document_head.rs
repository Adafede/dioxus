// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Programmatic document `<head>` management for smellfish-rs.
//!
//! Sets meta tags, loads CDN scripts, the local motif-library bridge, and the
//! stylesheet from `assets/smellfish.css`.
//!
//! The RDKit/NP-likeness bridge JavaScript lives in [`crate::rdkit_bridge`].

use crate::rdkit_bridge::RDKIT_BRIDGE_JS;
use crate::styles::CSS;
use dioxus::prelude::*;
use ui::{ColorScheme, DocumentHead, EdamAnnotations, EdamTerm, ExternalScript, WebMcpConfig};

const RDKIT_SCRIPT_URL: &str = "https://unpkg.com/@rdkit/rdkit@2026.9.3/dist/RDKit_minimal.js";
const RDKIT_SCRIPT_INTEGRITY: &str =
    "sha384-A2aVw/9NJmIGkU0hL+6EGZxDfqOTb+jXBHRcms54z2ez3MwsgGng3kaS68KwVNfn";

const WEBMCP_CONFIG: WebMcpConfig = WebMcpConfig {
    app_id: "smellfish-rs",
    title: "Smellfish-rs",
    description: "Smellfish-rs literature-backed NP-likeness scoring with RDKit.js, QLever enrichment, and explicit endpoint health checks",
    inputs: &["smiles_csv"],
    outputs: &["np_likeness", "motifs", "enrichment"],
    edam: EdamAnnotations {
        topics: &[
            EdamTerm {
                id: "topic_0154",
                label: "Small molecules",
            },
            EdamTerm {
                id: "topic_2258",
                label: "Cheminformatics",
            },
            EdamTerm {
                id: "topic_3172",
                label: "Metabolomics",
            },
        ],
        operations: &[
            EdamTerm {
                id: "operation_2480",
                label: "Structure analysis",
            },
            EdamTerm {
                id: "operation_2421",
                label: "Database search",
            },
            EdamTerm {
                id: "operation_0570",
                label: "Structure visualisation",
            },
        ],
        input_data: &[EdamTerm {
            id: "data_2301",
            label: "SMILES string",
        }],
        input_formats: &[
            EdamTerm {
                id: "format_3752",
                label: "CSV",
            },
            EdamTerm {
                id: "format_1196",
                label: "SMILES",
            },
        ],
        output_data: &[EdamTerm {
            id: "data_2048",
            label: "Report",
        }],
        output_formats: &[EdamTerm {
            id: "format_3752",
            label: "CSV",
        }],
    },
};

/// Renders the document `<head>` for smellfish-rs.
#[component]
pub(crate) fn SmellfishDocumentHead() -> Element {
    let description = "Drop a CSV of SMILES, render molecules with RDKit.js, and score \
        natural-product originality with Ertl-style NP-likeness, LOTUS/PubChem evidence, \
        and dataset-derived scaffold and decoration motifs.";

    let scripts = vec![
        ExternalScript::new("motif-library.js"),
        ExternalScript::with_integrity(RDKIT_SCRIPT_URL, RDKIT_SCRIPT_INTEGRITY),
    ];

    rsx! {
        DocumentHead {
            title: "smellfish-rs".to_string(),
            webmcp: Some(WEBMCP_CONFIG),
            lang: "en".to_string(),
            description: Some(description.to_string()),
            theme_colors: Some((ColorScheme::LIGHT.bg, ColorScheme::LIGHT.bg)),
            scripts,
            inline_script: Some(RDKIT_BRIDGE_JS.to_string()),
        }

        // Keep the local LOTUS-inspired styling in the initial HTML response so
        // the UI is not blank during the first WASM load.
        document::Style { "{CSS}" }

        // Resource hints — preconnect for external origins
        document::Link { rel: "preconnect", href: "https://unpkg.com", crossorigin: "anonymous" }
        document::Link { rel: "preconnect", href: "https://qlever.dev", crossorigin: "anonymous" }
        document::Link { rel: "preconnect", href: "https://qlever.cs.uni-freiburg.de", crossorigin: "anonymous" }
    }
}

#[cfg(test)]
mod tests {
    use super::{RDKIT_SCRIPT_INTEGRITY, RDKIT_SCRIPT_URL};

    #[test]
    fn rdkit_cdn_script_is_version_pinned_with_valid_sha384_sri() {
        assert!(
            RDKIT_SCRIPT_URL.contains("@rdkit/rdkit@2026.9.3/"),
            "RDKit URL must pin an explicit package version: {RDKIT_SCRIPT_URL}"
        );
        assert!(
            RDKIT_SCRIPT_INTEGRITY.starts_with("sha384-"),
            "SRI must use sha384: {RDKIT_SCRIPT_INTEGRITY}"
        );
        let digest = RDKIT_SCRIPT_INTEGRITY
            .strip_prefix("sha384-")
            .unwrap_or_default();
        assert_eq!(digest.len(), 64, "base64 sha384 digest must be 64 chars");
        assert!(
            digest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')),
            "SRI digest must be valid base64: {digest}"
        );
    }
}
