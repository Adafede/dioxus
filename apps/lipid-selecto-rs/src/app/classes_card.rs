// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Collapsible LMSD class list grouped by LIPID MAPS family.

use dioxus::prelude::*;
use lipid_core::{Analysis, ChemicalClass, LipidFamily, lmsd_classes, lmsd_classes_by_family};
use ui::{ColorScheme, Spacing, StyleBuilder, Typography};

use super::types::{class_name, color_dot_style};

/// Displays all 86 compiled LMSD main classes by family. Folds once results
/// are present, where the family filter lists the same classes.
#[component]
pub(super) fn LipidClassesCard(analysis: Signal<Option<Analysis>>) -> Element {
    let families = lmsd_classes_by_family();
    let total_classes = lmsd_classes().len();
    let fam_count = families.len();
    let light = ColorScheme::LIGHT;
    let summary_style = StyleBuilder::new()
        .cursor("pointer")
        .font_weight("500")
        .color(light.text)
        .build();
    let grid_style = StyleBuilder::new()
        .display("grid")
        .property(
            "grid-template-columns",
            "repeat(auto-fit, minmax(min(360px, 100%), 1fr))",
        )
        .property("gap", "0 32px")
        .align_items("start")
        .property("margin-top", Spacing::MD)
        .build();

    rsx! {
        details {
            open: analysis.read().is_none(),
            style: StyleBuilder::new().property("margin-top", Spacing::XL).build(),
            summary { style: summary_style,
                "LMSD classification scheme: {total_classes} classes across {fam_count} families"
            }
            div { style: grid_style,
                for (family, classes) in families {
                    { family_group(*family, classes) }
                }
            }
        }
    }
}

fn family_group(family: LipidFamily, classes: &[&'static ChemicalClass]) -> Element {
    let light = ColorScheme::LIGHT;
    let family_color = classes.first().map_or(light.border, |c| c.color);
    let row_style = StyleBuilder::new()
        .property("padding-block", Spacing::SM)
        .cursor("pointer")
        .color(light.text)
        .build();
    let count_style = StyleBuilder::new()
        .property("float", "right")
        .font_size(Typography::UI)
        .color(light.text3)
        .build();

    rsx! {
        details {
            key: "{family.code()}",
            style: StyleBuilder::new().property_fmt("border-bottom", format_args!("1px solid {}", light.border)).build(),
            summary { style: row_style,
                span { aria_hidden: "true", style: color_dot_style(family_color) }
                "{family.name()}"
                span { style: count_style, "{classes.len()} classes" }
            }
            ul { style: StyleBuilder::new().margin("0 0 12px").padding("0 0 0 20px").property("list-style", "none").build(),
                for class in classes {
                    li {
                        key: "{class.index}",
                        title: "{class.smarts}",
                        style: StyleBuilder::new().property("padding-block", "4px").font_size(Typography::UI).color(light.text2).build(),
                        span { aria_hidden: "true", style: color_dot_style(class.color) }
                        { class_name(&class.name) }
                        if class.is_disabled() {
                            span { style: StyleBuilder::new().color(light.red).build(), " (SMARTS disabled: degenerate rule)" }
                        }
                    }
                }
            }
        }
    }
}
