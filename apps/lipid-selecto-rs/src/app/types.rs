// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Shared signal state for `lipid-selecto-rs` UI components.

use dioxus::prelude::*;
use lipid_core::{ClassMatchSet, FilterCriteria};
use ui::{ColorScheme, Spacing, StyleBuilder, Typography};

/// Maximum number of structure cards rendered in the interactive gallery grid.
pub(super) const MAX_GALLERY_ITEMS: usize = 96;

/// Shared subheading style for summary and gallery panels.
pub(super) fn section_subheading() -> String {
    StyleBuilder::new()
        .property_fmt("margin", format_args!("0 0 {}", Spacing::SM))
        .font_size(Typography::H2)
        .color(ColorScheme::LIGHT.text)
        .build()
}

/// Swatch that carries the class color next to its name.
pub(super) fn color_dot_style(color: &str) -> String {
    StyleBuilder::new()
        .display("inline-block")
        .width("8px")
        .height("8px")
        .property("margin-right", Spacing::SM)
        .border_radius("50%")
        .property("background", color)
        .build()
}

/// Class name with its bracketed LIPID MAPS code set in the monospace face.
pub(super) fn class_name(name: &str) -> Element {
    let (text, code) = name.rsplit_once(" [").unwrap_or((name, ""));
    let code = code.trim_end_matches(']');
    rsx! {
        "{text}"
        if !code.is_empty() {
            " "
            code { style: StyleBuilder::new().color(ColorScheme::LIGHT.text3).build(), "{code}" }
        }
    }
}

/// Resolve an optional UI numeric filter bound; blank or unparsable falls back to unbounded (`fallback`).
pub(super) fn resolve_bound_text(raw: &str, fallback: f64) -> f64 {
    super::filter_controls::parse_optional_bound(raw)
        .ok()
        .flatten()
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
