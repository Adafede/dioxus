// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Filtered lipid gallery card grid.

use dioxus::prelude::*;
use lipid_core::msms::HeadGroupCheck;
use lipid_core::{Analysis, GalleryItem, build_filtered_gallery};
use ui::{ColorScheme, Radius, SVG_CONTAIN_CLASS, Spacing, StyleBuilder, Typography};

use super::types::{
    MAX_GALLERY_ITEMS, SummaryFilters, class_name, color_dot_style, section_subheading,
};

fn gallery_class_badge(item: &GalleryItem) -> Element {
    let badge_label = item
        .primary_class_name
        .as_deref()
        .or_else(|| item.classification.as_ref().map(|c| c.family.category()));
    let badge_title = item.lmsd_hit.as_ref().map_or_else(
        || {
            item.classification.as_ref().map_or_else(String::new, |c| {
                let src = if c.derived_from_smiles {
                    "curated rules on SMILES"
                } else {
                    "formula only"
                };
                format!("{} ({src})", c.family.category())
            })
        },
        |hit| {
            format!(
                "{} {} (LIPID MAPS: {})",
                hit.lm_id,
                hit.main_code,
                hit.kind.label()
            )
        },
    );
    badge_label.map_or_else(
        || rsx! {},
        |label| {
            rsx! {
                div {
                    title: "{badge_title}",
                    style: StyleBuilder::new().property("margin-bottom", "4px").color(ColorScheme::LIGHT.text2).font_size(Typography::UI).build(),
                    span { aria_hidden: "true", style: color_dot_style(item.primary_class_color) }
                    { class_name(label) }
                }
            }
        },
    )
}

fn lmsd_line(item: &GalleryItem) -> Element {
    let Some(hit) = &item.lmsd_hit else {
        return rsx! {};
    };
    let url = format!("https://www.lipidmaps.org/databases/lmsd/{}", hit.lm_id);
    let note = if hit.ambiguous {
        " · records disagree on class"
    } else {
        ""
    };
    rsx! {
        div { style: StyleBuilder::new().property("margin-bottom", "4px").color(ColorScheme::LIGHT.text3).font_size(Typography::LABEL).build(),
            a { style: StyleBuilder::new().font_family(Typography::MONO).color(ColorScheme::LIGHT.accent).build(), href: "{url}", target: "_blank", rel: "noopener noreferrer", "{hit.lm_id}" }
            " · {hit.kind.label()}{note}"
        }
    }
}

fn msms_line(item: &GalleryItem) -> Element {
    let (text, color) = match item.msms {
        HeadGroupCheck::NoRule => return rsx! {},
        HeadGroupCheck::Supported(label) => {
            (format!("MS/MS: {label} present"), ColorScheme::LIGHT.green)
        }
        HeadGroupCheck::NotObserved(label) => (
            format!("MS/MS: {label} not seen"),
            ColorScheme::LIGHT.yellow,
        ),
    };
    rsx! {
        div { style: StyleBuilder::new().property("margin-bottom", "4px").color(color).font_size(Typography::LABEL).build(), "{text}" }
    }
}

fn gallery_card(item: &GalleryItem) -> Element {
    let precursor_text = item
        .precursor_mz
        .map_or_else(|| "—".to_string(), |mz| format!("{mz:.3}"));
    let adduct_text = item.adduct.as_deref().unwrap_or("-");
    let light = ColorScheme::LIGHT;
    let card_style = StyleBuilder::new()
        .background_color(light.surface)
        .padding(Spacing::MD)
        .border_radius(Radius::MD)
        .property_fmt("border", format_args!("1px solid {}", light.border))
        .property("min-width", "0")
        .property("overflow", "hidden")
        .build();
    let svg_box_style = StyleBuilder::new()
        .height("140px")
        .property("margin-bottom", Spacing::MD)
        .property("overflow", "hidden")
        .build();
    let value_style = StyleBuilder::new()
        .font_family(Typography::MONO)
        .color(light.text)
        .build();

    rsx! {
        div { key: "{item.block_index}", style: card_style,
                div { style: svg_box_style,
                    div {
                        class: SVG_CONTAIN_CLASS,
                        dangerous_inner_html: item.svg.as_str(),
                    }
                }
                    if let Some(title) = &item.title {
                        div { style: StyleBuilder::new().property("margin-bottom", "4px").font_weight("500").build(), "{title}" }
                    }
                    { gallery_class_badge(item) }
                    { lmsd_line(item) }
                    { msms_line(item) }
                    if let Some(smiles) = &item.smiles {
                        div { style: StyleBuilder::new().property("margin-bottom", "4px").color(light.text3).font_size(Typography::LABEL).font_family(Typography::MONO).property("overflow", "hidden").property("text-overflow", "ellipsis").property("white-space", "nowrap").build(), "{smiles}" }
                    }
                    div { style: StyleBuilder::new().color(light.text3).font_size(Typography::LABEL).build(),
                        "exact mass "
                        span { style: value_style.clone(), "{item.exact_mass:.3} Da" }
                        " · precursor "
                        span { style: value_style.clone(), "{precursor_text}" }
                        " · adduct "
                        span { style: value_style, "{adduct_text}" }
            }
        }
    }
}

/// Displays filtered gallery cards matching selected classes, mass/m/z ranges, and adduct.
#[component]
pub(super) fn GalleryPanel(analysis: Signal<Option<Analysis>>, filters: SummaryFilters) -> Element {
    let filtered = use_memo(move || {
        let guard = analysis.read();
        let Some(data) = guard.as_ref() else {
            return Vec::new();
        };
        filters.with_criteria(|criteria| {
            build_filtered_gallery(
                &data.blocks,
                &data.gallery,
                criteria,
                MAX_GALLERY_ITEMS,
                data.all_classes,
            )
        })
    });
    if analysis.read().is_none() {
        return rsx! {};
    }
    let filtered_items = filtered.read();
    let count = filtered_items.len();

    rsx! {
        div { style: StyleBuilder::new().property("margin-top", "40px").build(),
            h2 { style: section_subheading(),
                "Structures matching filters ({count} shown)"
            }
            if count == 0 {
                p { style: StyleBuilder::new().color(ColorScheme::LIGHT.text3).build(),
                    "Select one or more chemical families or adjust filters to see matching structures."
                }
            } else {
                div { style: StyleBuilder::new().display("grid").property("grid-template-columns", "repeat(auto-fill, minmax(min(320px, 100%), 1fr))").gap(Spacing::MD).build(),
                    for item in filtered_items.iter() {
                        { gallery_card(item) }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lipid_core::ClassMatchSet;

    #[test]
    fn gallery_card_wraps_svg_in_contain_class_and_bounds_card() {
        let item = GalleryItem {
            block_index: 1,
            title: Some("Palmitic acid".to_string()),
            smiles: Some("CCCCCCCCCCCCCCCC(=O)O".to_string()),
            exact_mass: 256.24,
            precursor_mz: Some(255.23),
            adduct: Some("[M-H]-".to_string()),
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="200" viewBox="0 0 800 200"></svg>"#.to_string(),
            class_matches: ClassMatchSet::empty(),
            primary_class_color: "#336699",
            primary_class_name: Some("Fatty Acids".to_string()),
            classification: None,
            lmsd_hit: None,
            msms: HeadGroupCheck::NoRule,
        };
        let mut dom = VirtualDom::new_with_props(|item: GalleryItem| gallery_card(&item), item);
        let edits = format!("{:?}", dom.rebuild_to_vec());
        assert!(
            edits.contains("min-width: 0") && edits.contains("overflow: hidden"),
            "gallery_card must constrain card and SVG box width/overflow: {edits}"
        );
        assert!(
            edits.contains(SVG_CONTAIN_CLASS),
            "gallery_card must wrap depiction with SVG_CONTAIN_CLASS: {edits}"
        );
    }
}
