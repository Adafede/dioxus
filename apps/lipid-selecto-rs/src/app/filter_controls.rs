// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Mass/precursor bound inputs and adduct selector row for the summary panel.

use dioxus::prelude::*;
use ui::{ColorScheme, Radius, Spacing, StyleBuilder, Typography};

use super::types::SummaryFilters;

/// Validate optional numeric bound input (`""` accepted to keep cleared fields unbounded).
pub(super) fn parse_optional_bound(raw: &str) -> Result<Option<f64>, ()> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(Some)
        .ok_or(())
}

/// Allow intermediate decimal entry states (such as `"."` before digits) without snapping.
pub(super) fn is_editable_bound_text(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.is_empty() || trimmed == "." || parse_optional_bound(trimmed).is_ok()
}

fn control_style(width: &str) -> String {
    let light = ColorScheme::LIGHT;
    StyleBuilder::new()
        .width(width)
        .height("36px")
        .property("padding-inline", Spacing::SM)
        .property_fmt("border", format_args!("1px solid {}", light.border))
        .border_radius(Radius::SM)
        .background_color(light.surface)
        .font_family(Typography::MONO)
        .font_size(Typography::UI)
        .build()
}

fn bound_input(
    mut target: Signal<String>,
    placeholder: &'static str,
    aria_label: &'static str,
    width: &'static str,
) -> Element {
    rsx! {
        input {
            r#type: "text",
            inputmode: "decimal",
            placeholder,
            aria_label,
            value: "{target.read()}",
            oninput: move |evt| {
                let raw = evt.value();
                if is_editable_bound_text(&raw) {
                    target.set(raw);
                }
            },
            style: control_style(width),
        }
    }
}

fn range_filter_group(
    heading: &'static str,
    min_label: &'static str,
    max_label: &'static str,
    label_style: &str,
    min_sig: Signal<String>,
    max_sig: Signal<String>,
    width: &'static str,
) -> Element {
    rsx! {
        div { style: StyleBuilder::new().display("flex").flex_direction("column").gap("4px").build(),
            span { style: "{label_style}", "{heading}" }
            div { style: StyleBuilder::new().display("flex").gap(Spacing::SM).align_items("center").build(),
                { bound_input(min_sig, "min", min_label, width) }
                span { aria_hidden: "true", style: StyleBuilder::new().color(ColorScheme::LIGHT.text3).build(), "–" }
                { bound_input(max_sig, "max", max_label, width) }
            }
        }
    }
}

pub(super) fn filter_controls_row(filters: SummaryFilters, adduct_options: &[String]) -> Element {
    let mut adduct_filter = filters.adduct_filter;
    let label_style = StyleBuilder::new()
        .font_size(Typography::UI)
        .color(ColorScheme::LIGHT.text2)
        .build();
    rsx! {
        div { style: StyleBuilder::new().display("flex").flex_wrap("wrap").gap(Spacing::LG).align_items("flex-end").property("margin", "20px 0").build(),
            { range_filter_group("Exact mass (Da)", "Minimum exact mass (Da)", "Maximum exact mass (Da)", &label_style, filters.mz_min_text, filters.mz_max_text, "96px") }
            { range_filter_group("Precursor m/z", "Minimum precursor m/z", "Maximum precursor m/z", &label_style, filters.precursor_min_text, filters.precursor_max_text, "96px") }
            div { style: StyleBuilder::new().display("flex").flex_direction("column").gap("4px").build(),
                span { style: "{label_style}", "Adduct" }
                select {
                    aria_label: "Filter by adduct",
                    value: "{adduct_filter.read()}",
                    onchange: move |evt| adduct_filter.set(evt.value()),
                    style: control_style("140px"),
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
    use super::super::types::resolve_bound_text;
    use super::{bound_input, is_editable_bound_text, parse_optional_bound};
    use dioxus::prelude::*;

    #[test]
    fn parse_optional_bound_handles_empty_numbers_and_non_finite_text() {
        assert_eq!(parse_optional_bound(""), Ok(None));
        assert_eq!(parse_optional_bound("   "), Ok(None));
        assert_eq!(parse_optional_bound(" 123.5 "), Ok(Some(123.5)));
        assert_eq!(parse_optional_bound("NaN"), Err(()));
        assert_eq!(parse_optional_bound("inf"), Err(()));
        assert_eq!(parse_optional_bound("abc"), Err(()));
        assert!(resolve_bound_text("", f64::INFINITY).is_infinite());
        assert!((resolve_bound_text("6200.5", f64::INFINITY) - 6200.5).abs() < 1e-12);

        for editable in ["", " ", ".", "256.", ".5", "256.24"] {
            assert!(
                is_editable_bound_text(editable),
                "editable decimal input {editable:?} must be accepted"
            );
        }
        for invalid in ["abc", "NaN", "inf", "1.2.3"] {
            assert!(
                !is_editable_bound_text(invalid),
                "invalid numeric input {invalid:?} must be rejected"
            );
        }

        let mut dom = VirtualDom::new(|| {
            let sig = use_signal(String::new);
            let el = bound_input(sig, "min", "Minimum exact mass (Da)", "75px");
            if let Ok(node) = &el {
                let tmpl = format!("{:?}", node.template);
                assert!(
                    tmpl.contains("text") && tmpl.contains("decimal"),
                    "bound_input template must use text/decimal instead of number: {tmpl}"
                );
            }
            el
        });
        let root_edits = format!("{:?}", dom.rebuild_to_vec());
        assert!(
            root_edits.contains("Minimum exact mass (Da)"),
            "bound_input renders aria-label: {root_edits}"
        );
    }
}
