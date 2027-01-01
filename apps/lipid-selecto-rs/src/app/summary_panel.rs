// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Summary header, mass/adduct filters, family checklist, and export button.

use dioxus::prelude::*;
use lipid_core::{
    Analysis, ChemicalClass, ClassMatchSet, LipidFamily, LipidFormat, collect_adduct_options,
    count_filtered_blocks, lmsd_classes_by_family,
};
use ui::{Button, ColorScheme, Spacing, StyleBuilder, Typography};

use super::download::download_filtered;
use super::filter_controls::filter_controls_row;
use super::types::{SummaryFilters, class_name, color_dot_style, section_subheading};

fn checkbox_style(margin: &str) -> String {
    StyleBuilder::new()
        .property("flex", "0 0 auto")
        .width("16px")
        .height("16px")
        .margin(margin)
        .property("accent-color", ColorScheme::LIGHT.accent)
        .cursor("pointer")
        .build()
}

fn family_filter_panel(
    total_classes: usize,
    mut selected_classes: Signal<ClassMatchSet>,
    families: &[(LipidFamily, Vec<&'static ChemicalClass>)],
) -> Element {
    if total_classes == 0 {
        return rsx! {};
    }
    let current_len = selected_classes.read().len();
    rsx! {
        div {
            div { style: StyleBuilder::new().display("flex").align_items("center").justify_content("space-between").property("margin-bottom", Spacing::SM).build(),
                h3 { style: StyleBuilder::new().margin("0").font_size("1rem").build(), "Filter by chemical family" }
                label { style: StyleBuilder::new().display("flex").align_items("center").gap(Spacing::SM).cursor("pointer").font_size(Typography::UI).color(ColorScheme::LIGHT.text2).build(),
                    input {
                        r#type: "checkbox",
                        checked: current_len == total_classes,
                        onchange: move |_| {
                            if selected_classes.read().len() == total_classes {
                                selected_classes.set(ClassMatchSet::empty());
                            } else {
                                selected_classes.set(ClassMatchSet::all(total_classes));
                            }
                        },
                        style: checkbox_style("0"),
                    }
                    "Select all"
                }
            }
            for (family, family_classes) in families {
                { family_entry(*family, family_classes, selected_classes) }
            }
        }
    }
}

fn family_entry(
    family: LipidFamily,
    family_classes: &[&'static ChemicalClass],
    mut selected_classes: Signal<ClassMatchSet>,
) -> Element {
    let selected = *selected_classes.read();
    let selected_count = family_classes
        .iter()
        .filter(|c| selected.contains(c.index))
        .count();
    let all_selected = selected_count == family_classes.len();
    let some_selected = selected_count > 0 && !all_selected;
    let family_indices: Vec<usize> = family_classes.iter().map(|c| c.index).collect();

    rsx! {
        div { key: "{family.code()}", style: StyleBuilder::new().property("padding-block", Spacing::MD).property_fmt("border-top", format_args!("1px solid {}", ColorScheme::LIGHT.border)).build(),
            label { style: StyleBuilder::new().display("flex").align_items("center").gap(Spacing::SM).cursor("pointer").property("margin-bottom", Spacing::SM).build(),
                input {
                    r#type: "checkbox",
                    checked: all_selected || some_selected,
                    onchange: move |_| {
                        let mut next = *selected_classes.read();
                        for &idx in &family_indices {
                            if all_selected || some_selected {
                                next.remove(idx);
                            } else {
                                next.insert(idx);
                            }
                        }
                        selected_classes.set(next);
                    },
                    style: checkbox_style("0"),
                }
                span { style: StyleBuilder::new().font_weight("500").color(ColorScheme::LIGHT.text).build(), "{family.name()}" }
                if some_selected {
                    span { style: StyleBuilder::new().font_size(Typography::UI).color(ColorScheme::LIGHT.text3).build(), "({selected_count}/{family_classes.len()})" }
                }
            }
            ul { style: StyleBuilder::new().margin("0").padding("0 0 0 24px").property("list-style", "none").display("grid").property("grid-template-columns", "repeat(auto-fill, minmax(min(300px, 100%), 1fr))").property("gap", "8px 20px").build(),
                for class in family_classes {
                    { class_checkbox(class, selected_classes) }
                }
            }
        }
    }
}

fn class_checkbox(
    class: &'static ChemicalClass,
    mut selected_classes: Signal<ClassMatchSet>,
) -> Element {
    let is_selected = selected_classes.read().contains(class.index);
    let disabled = class.is_disabled();
    let tooltip = if disabled {
        "Legacy SMARTS disabled; curated rules and LMSD lookup remain active"
    } else {
        class.smarts
    };
    let label_style = StyleBuilder::new()
        .display("flex")
        .align_items("flex-start")
        .property("overflow-wrap", "anywhere")
        .gap(Spacing::SM)
        .cursor("pointer")
        .font_size(Typography::UI)
        .color(if disabled {
            ColorScheme::LIGHT.text3
        } else {
            ColorScheme::LIGHT.text
        })
        .build();
    rsx! {
        li { key: "{class.index}",
            label { title: "{tooltip}", style: label_style,
                input {
                    r#type: "checkbox",
                    checked: is_selected,
                    onchange: move |_| {
                        let mut next = *selected_classes.read();
                        next.toggle(class.index);
                        selected_classes.set(next);
                    },
                    style: checkbox_style("2px 0 0"),
                }
                span {
                    span { aria_hidden: "true", style: color_dot_style(class.color) }
                    { class_name(&class.name) }
                }
            }
        }
    }
}

fn download_buttons(
    filters: SummaryFilters,
    input_format: LipidFormat,
    analysis_signal: Signal<Option<Analysis>>,
    filtered_count: usize,
    status: Signal<String>,
) -> Element {
    let label = match input_format {
        LipidFormat::Mgf => "Download filtered MGF (.mgf)",
        LipidFormat::Smiles => "Download annotated SMILES (.smi TSV)",
    };
    let disabled = filtered_count == 0;
    rsx! {
        div { style: StyleBuilder::new().display("flex").flex_wrap("wrap").align_items("center").gap(Spacing::MD).property("margin-top", Spacing::SM).build(),
            Button {
                label,
                disabled,
                onclick: move |_| {
                    if let Some(analysis) = analysis_signal.read().as_ref() {
                        filters.with_criteria(|criteria| {
                            download_filtered(input_format, analysis, criteria, status);
                        });
                    }
                },
            }
            if input_format == LipidFormat::Smiles {
                span {
                    style: StyleBuilder::new().font_size(Typography::UI).color(ColorScheme::LIGHT.text3).build(),
                    "5-column TSV ("
                    code { "lipids.smi" }
                    "): SMILES, Title, CATEGORY, MAIN_CLASS, -"
                }
            }
        }
    }
}

/// Renders counts, interactive filters (memoized options/families), and export controls.
#[component]
pub(super) fn SummaryPanel(
    analysis: Signal<Option<Analysis>>,
    filters: SummaryFilters,
    input_format: LipidFormat,
    status: Signal<String>,
) -> Element {
    let adduct_options = use_memo(move || {
        analysis
            .read()
            .as_ref()
            .map_or_else(Vec::new, |a| collect_adduct_options(&a.blocks))
    });
    let filtered_count = use_memo(move || {
        let guard = analysis.read();
        let Some(data) = guard.as_ref() else {
            return 0usize;
        };
        filters.with_criteria(|criteria| count_filtered_blocks(&data.blocks, criteria))
    });
    let families = lmsd_classes_by_family();
    let guard = analysis.read();
    let Some(data) = guard.as_ref() else {
        return rsx! {};
    };
    let s = data.summary;
    let filtered_count = *filtered_count.read();

    rsx! {
        div {
            style: StyleBuilder::new().property("margin-top", "40px").build(),
            h2 { style: section_subheading(), "Results" }
            div { style: StyleBuilder::new().display("flex").flex_wrap("wrap").property("gap", "4px 8px").align_items("baseline").build(),
                span { style: StyleBuilder::new().color(ColorScheme::LIGHT.text).font_weight("500").build(), "{filtered_count} items matching filters" }
                span { style: StyleBuilder::new().color(ColorScheme::LIGHT.text2).build(), "· {s.lipid_items} lipids out of {s.total_items} total" }
                span { style: StyleBuilder::new().color(ColorScheme::LIGHT.text2).build(), "({s.lmsd_matches} found in LIPID MAPS, the rest classified by curated rules)" }
                if s.msms_supported + s.msms_not_observed > 0 {
                    span { style: StyleBuilder::new().color(ColorScheme::LIGHT.text2).build(), "· MS/MS head-group fragment seen in {s.msms_supported}, not seen in {s.msms_not_observed} spectra with a rule" }
                }
                if s.formula_only_guesses > 0 {
                    span { style: StyleBuilder::new().color(ColorScheme::LIGHT.yellow).build(), "(+{s.formula_only_guesses} formula-only family guesses, no structure)" }
                }
                if s.skipped > 0 {
                    span { style: StyleBuilder::new().color(ColorScheme::LIGHT.text3).build(), "(skipped {s.skipped} items without SMILES or formula)" }
                }
                if s.unclassified > 0 {
                    span { style: StyleBuilder::new().color(ColorScheme::LIGHT.text3).build(), "(ignored {s.unclassified} annotated non-lipid items)" }
                }
            }
            { filter_controls_row(filters, &adduct_options.read()) }
            { family_filter_panel(data.all_classes.len(), filters.selected_classes, families) }
            { download_buttons(filters, input_format, analysis, filtered_count, status) }
        }
    }
}
