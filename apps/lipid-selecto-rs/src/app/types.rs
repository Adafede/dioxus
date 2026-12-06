// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Shared signal state for `lipid-selecto-rs` UI components.

use dioxus::prelude::{ReadableExt, Signal};
use lipid_core::{ClassMatchSet, FilterCriteria};
use ui::{ColorScheme, StyleBuilder};

/// Maximum number of structure cards rendered in the interactive gallery grid.
pub(super) const MAX_GALLERY_ITEMS: usize = 96;

/// Shared subheading style for summary and gallery panels.
pub(super) fn section_subheading() -> String {
    StyleBuilder::new()
        .margin("0 0 0.5rem")
        .font_size("1.05rem")
        .color(ColorScheme::LIGHT.text)
        .build()
}

/// Resolve an optional UI numeric filter bound; blank or unparsable falls back to unbounded (`fallback`).
pub(super) fn resolve_bound_text(raw: &str, fallback: f64) -> f64 {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return fallback;
    }
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .unwrap_or(fallback)
}

/// Grouped reactive filter signals shared across summary, gallery, and export panels.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SummaryFilters {
    pub(super) selected_classes: Signal<ClassMatchSet>,
    pub(super) mz_min_text: Signal<String>,
    pub(super) mz_max_text: Signal<String>,
    pub(super) precursor_min_text: Signal<String>,
    pub(super) precursor_max_text: Signal<String>,
    pub(super) adduct_filter: Signal<String>,
}

impl SummaryFilters {
    pub(super) fn with_criteria<R>(&self, f: impl FnOnce(&FilterCriteria<'_>) -> R) -> R {
        let adduct = self.adduct_filter.read();
        let mz_min = resolve_bound_text(&self.mz_min_text.read(), f64::NEG_INFINITY);
        let mz_max = resolve_bound_text(&self.mz_max_text.read(), f64::INFINITY);
        let precursor_min = resolve_bound_text(&self.precursor_min_text.read(), f64::NEG_INFINITY);
        let precursor_max = resolve_bound_text(&self.precursor_max_text.read(), f64::INFINITY);
        let criteria = FilterCriteria {
            selected_classes: *self.selected_classes.read(),
            mz_min,
            mz_max,
            precursor_min,
            precursor_max,
            adduct: &adduct,
        };
        f(&criteria)
    }
}
