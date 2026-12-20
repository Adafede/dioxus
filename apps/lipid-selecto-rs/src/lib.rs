// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! `lipid-selecto-rs` — browser-based lipid classification and filtering.
//!
//! Thin Dioxus WebAssembly UI over `lipid-core` (MGF/SMILES extraction,
//! compiled LIPID MAPS SMARTS classification, gallery projection, and filtered
//! exports).
//!
//! # Usage
//!
//! ## Locally
//!
//! ```bash
//! dx serve --package lipid-selecto-rs
//! ```
//!
//! ## Build for deployment
//!
//! ```bash
//! dx build --profile wasm-release --platform web --package lipid-selecto-rs
//! ```
//!
//! ## Tests
//!
//! ```bash
//! cargo nextest run -p lipid-core -p lipid-selecto-rs --locked
//! ```

pub(crate) mod app;
#[cfg(target_arch = "wasm32")]
mod worker_entry;

/// Root application component.
pub use app::app;
#[cfg(target_arch = "wasm32")]
pub use worker_entry::{lipid_worker_classify, lipid_worker_load_index};

/// `false` inside a Web Worker, where the module is loaded only for its
/// classification exports and must not mount the UI.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn has_window() -> bool {
    web_sys::window().is_some()
}

/// Always `true` outside the browser.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub const fn has_window() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use lipid_core::{
        BlockExtractor, build_analysis_from_classified, classify_blocks, example_smiles,
        lmsd_classes,
    };

    #[test]
    fn bundled_example_asset_matches_curated_dataset() {
        let asset_text = include_str!("../assets/example_lipids.smi");
        let mut extractor = BlockExtractor::default();
        for line in asset_text.lines() {
            extractor.push_line(line);
        }
        let mut blocks = extractor.finish();
        let classes = lmsd_classes();
        classify_blocks(&mut blocks, classes);
        let analysis = build_analysis_from_classified(blocks, 16, classes);
        assert_eq!(analysis.summary.total_items, example_smiles().len());
        assert_eq!(analysis.summary.total_items, 204);
        // Curated rules, no LMSD index. Mirrors
        // `example_smiles_parse_classify_and_depict` in lipid-core.
        assert_eq!(analysis.summary.lipid_items, 198);
        assert_eq!(analysis.summary.unclassified, 6);

        let asset_rows: Vec<&str> = asset_text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        let code_rows = example_smiles();
        assert_eq!(
            asset_rows, code_rows,
            "bundled assets/example_lipids.smi must match example_smiles() verbatim"
        );
    }
}
