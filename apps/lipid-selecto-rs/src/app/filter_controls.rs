// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Mass/precursor bound inputs and adduct selector row for the summary panel.

use dioxus::prelude::*;
use ui::StyleBuilder;

use super::types::{DEFAULT_MASS_MAX, DEFAULT_MASS_MIN, SummaryFilters};

pub(super) fn parse_filter_bound(raw: &str, empty_default: f64) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some(empty_default);
    }
    trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn bound_input(
    mut target: Signal<f64>,
    placeholder: &'static str,
    empty_default: f64,
    width: &'static str,
) -> Element {
    rsx! {
        input {
            r#type: "number",
            placeholder,
            value: "{target.read()}",
            oninput: move |evt| {
                if let Some(val) = parse_filter_bound(&evt.value(), empty_default) {
                    target.set(val);
                }
            },
            style: StyleBuilder::new().width(width).padding("0.3rem 0.5rem").border("1px solid #cbd5e1").border_radius("6px").font_size("0.8rem").build(),
        }
    }
}

fn range_filter_group(
    heading: &'static str,
    label_style: &str,
    min_sig: Signal<f64>,
    max_sig: Signal<f64>,
    width: &'static str,
) -> Element {
    rsx! {
        div { style: StyleBuilder::new().display("flex").flex_direction("column").gap("0.25rem").build(),
            span { style: "{label_style}", "{heading}" }
            div { style: StyleBuilder::new().display("flex").gap("0.3rem").align_items("center").build(),
                { bound_input(min_sig, "min", DEFAULT_MASS_MIN, width) }
                span { style: StyleBuilder::new().color("#94a3b8").font_size("0.9rem").build(), "–" }
                { bound_input(max_sig, "max", DEFAULT_MASS_MAX, width) }
            }
        }
    }
}

pub(super) fn filter_controls_row(filters: SummaryFilters, adduct_options: &[String]) -> Element {
    let mut adduct_filter = filters.adduct_filter;
    let label_style = StyleBuilder::new()
        .font_size("0.7rem")
        .color("#475569")
        .font_weight("600")
        .build();
    rsx! {
        div { style: StyleBuilder::new().display("flex").flex_wrap("wrap").gap("0.75rem").align_items("flex-end").property("margin", "0.75rem 0").build(),
            { range_filter_group("Exact mass (Da)", &label_style, filters.mz_min, filters.mz_max, "75px") }
            { range_filter_group("Precursor m/z", &label_style, filters.precursor_min, filters.precursor_max, "80px") }
            div { style: StyleBuilder::new().display("flex").flex_direction("column").gap("0.25rem").build(),
                span { style: "{label_style}", "Adduct" }
                select {
                    value: "{adduct_filter.read()}",
                    onchange: move |evt| adduct_filter.set(evt.value()),
                    style: StyleBuilder::new().width("110px").padding("0.3rem 0.5rem").border("1px solid #cbd5e1").border_radius("6px").font_size("0.8rem").build(),
                    option { value: "", "All" }
                    for opt in adduct_options {
                        option { key: "{opt}", value: "{opt}", "{opt}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_filter_bound;

    #[test]
    fn parse_filter_bound_handles_empty_numbers_and_non_finite_text() {
        assert_eq!(parse_filter_bound("", 0.0), Some(0.0));
        assert_eq!(parse_filter_bound("   ", 5000.0), Some(5000.0));
        assert_eq!(parse_filter_bound(" 123.5 ", 0.0), Some(123.5));
        assert_eq!(parse_filter_bound("NaN", 0.0), None);
        assert_eq!(parse_filter_bound("inf", 5000.0), None);
        assert_eq!(parse_filter_bound("abc", 0.0), None);
    }
}
