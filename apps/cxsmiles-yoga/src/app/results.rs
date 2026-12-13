// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

//! Memoized result card showing CX-SMILES output, scaffold SVG, and candidates.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use chem_depict::{render_smiles_svg, render_smiles_svg_highlighted};
use cxsmiles_core::{ConstructKind, CxResult};
use dioxus::prelude::*;
use ui::{
    Card, ColorScheme, NoticeBar, NoticeTone, Radius, SVG_CONTAIN_CLASS, SVG_FLUID_CLASS,
    StyleBuilder, Typography,
};

use super::clipboard::CopyCell;

pub(super) const CANDIDATE_PAGE_SIZE: usize = 60;

fn depict_scaffold(res: &CxResult) -> String {
    let highlight_atoms: Vec<usize> = res
        .floating
        .iter()
        .flat_map(|f| f.equiv.iter().copied())
        .chain(res.repeat_unit.iter().flat_map(|u| u.atoms.iter().copied()))
        .collect();
    render_smiles_svg_highlighted(&res.scaffold_smiles, &highlight_atoms)
}

fn card_surface(flex: bool) -> String {
    let light = ColorScheme::LIGHT;
    let b = StyleBuilder::new()
        .background_color(light.surface)
        .property_fmt("border", format_args!("1px solid {}", light.border))
        .border_radius(Radius::MD)
        .padding("0.5rem")
        .min_height("120px")
        .property("min-width", "0")
        .property("box-sizing", "border-box")
        .property("overflow", "hidden");
    if flex {
        b.display("flex")
            .flex_direction("column")
            .gap("0.5rem")
            .build()
    } else {
        b.build()
    }
}

fn field_label(with_margin: bool) -> String {
    let b = StyleBuilder::new()
        .font_size(Typography::LABEL)
        .font_weight("600")
        .color(ColorScheme::LIGHT.text2);
    if with_margin {
        b.property("margin-bottom", "0.25rem").build()
    } else {
        b.build()
    }
}

fn floating_badges(res: &CxResult) -> Element {
    if res.floating.is_empty() && res.repeat_unit.is_none() {
        return rsx! {};
    }
    let light = ColorScheme::LIGHT;
    let badge_style = StyleBuilder::new()
        .font_family("ui-monospace, monospace")
        .font_size(Typography::LABEL)
        .padding("2px 0.5rem")
        .border_radius("999px")
        .background_color(light.bg)
        .property_fmt("border", format_args!("1px solid {}", light.border))
        .color(light.text2)
        .build();
    rsx! {
        div { style: StyleBuilder::new().display("flex").flex_wrap("wrap").gap("0.4rem").property("margin-top", "0.4rem").build(),
            for part in &res.floating {
                {
                    let target_desc = if part.split {
                        "attached to parent group".to_string()
                    } else {
                        let idx = part.equiv.iter().map(ToString::to_string).collect::<Vec<_>>().join(".");
                        format!("atoms {idx}")
                    };
                    rsx! {
                        span { style: "{badge_style}", "{part.fragment_smiles} → {target_desc}" }
                    }
                }
            }
            if let Some(unit) = &res.repeat_unit {
                {
                    let atoms = unit.atoms.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
                    rsx! {
                        span { style: "{badge_style}", "Sg:n → atoms {atoms} ({unit.min}–{unit.max} repeats)" }
                    }
                }
            }
        }
    }
}

fn recall_notice(res: &CxResult) -> (NoticeTone, String) {
    let frac = res.coverage.fraction() * 100.0;
    if res.coverage.is_clean() {
        (
            NoticeTone::Success,
            format!(
                "Round-trip recall: 100% ({}/{})",
                res.coverage.covered, res.coverage.total
            ),
        )
    } else {
        let floored = (frac * 10.0).floor() / 10.0;
        (
            NoticeTone::Warning,
            format!(
                "Round-trip recall: {floored:.1}% ({}/{})",
                res.coverage.covered, res.coverage.total
            ),
        )
    }
}

const fn construct_label(kind: ConstructKind) -> &'static str {
    match kind {
        ConstructKind::Positional => "Positional isomer (m: blocks)",
        ConstructKind::Repeating => "Variable-length repeat (Sg:n: block)",
        ConstructKind::BestEffort => "Best-effort (no clean shared scaffold)",
    }
}

fn candidates_section(
    total_enumerated: usize,
    all_enumerated: Arc<str>,
    candidates: &[(Arc<str>, Arc<str>)],
    mut visible_count: Signal<usize>,
) -> Element {
    if candidates.is_empty() {
        return rsx! {};
    }
    let light = ColorScheme::LIGHT;
    let shown = candidates.len();
    let remaining = total_enumerated.saturating_sub(shown);
    let next_batch = remaining.min(CANDIDATE_PAGE_SIZE);
    let cell_style = StyleBuilder::new()
        .width("100%")
        .height("90px")
        .padding("4px")
        .property("box-sizing", "border-box")
        .property("min-width", "0")
        .background_color(light.surface)
        .property_fmt("border", format_args!("1px solid {}", light.border))
        .border_radius(Radius::MD)
        .property("overflow", "hidden")
        .build();
    rsx! {
        div { style: card_surface(true),
            div { style: StyleBuilder::new().display("flex").justify_content("space-between").align_items("center").build(),
                div { style: field_label(false), "Enumerated candidates ({total_enumerated})" }
                CopyCell { text: all_enumerated, aria_label: "Copy all enumerated SMILES" }
            }
            div { style: StyleBuilder::new().display("grid").property("grid-template-columns", "repeat(auto-fill, minmax(110px, 1fr))").gap("0.4rem").width("100%").property("max-height", "420px").property("overflow-y", "auto").build(),
                for (idx, (smi, svg)) in candidates.iter().enumerate() {
                    div {
                        key: "{idx}-{smi}",
                        title: "{smi}",
                        aria_label: "{smi}",
                        style: "{cell_style}",
                        div {
                            class: SVG_CONTAIN_CLASS,
                            dangerous_inner_html: "{svg}",
                        }
                    }
                }
            }
            if remaining > 0 {
                button {
                    r#type: "button",
                    onclick: move |_| visible_count.with_mut(|n| *n = n.saturating_add(CANDIDATE_PAGE_SIZE)),
                    style: StyleBuilder::new().background_color(light.bg).color(light.text2).property_fmt("border", format_args!("1px solid {}", light.border)).border_radius(Radius::MD).padding("0.3rem 0.6rem").font_size(Typography::UI).cursor("pointer").build(),
                    "Load {next_batch} more ({shown}/{total_enumerated})"
                }
            }
        }
    }
}

#[derive(Default)]
struct CandidateCache {
    cx_smiles: String,
    total_enumerated: usize,
    rendered: Vec<(Arc<str>, Arc<str>)>,
}

impl CandidateCache {
    fn extend_to(
        &mut self,
        cx_smiles: &str,
        enumerated: &[String],
        limit: usize,
        mut render: impl FnMut(&str) -> String,
    ) -> Vec<(Arc<str>, Arc<str>)> {
        if self.cx_smiles != cx_smiles || self.total_enumerated != enumerated.len() {
            self.cx_smiles.clear();
            self.cx_smiles.push_str(cx_smiles);
            self.total_enumerated = enumerated.len();
            self.rendered.clear();
        }
        let target = limit.min(enumerated.len());
        let missing = target.saturating_sub(self.rendered.len());
        for smi in enumerated.iter().skip(self.rendered.len()).take(missing) {
            self.rendered
                .push((Arc::from(smi.as_str()), Arc::from(render(smi).as_str())));
        }
        self.rendered.get(..target).unwrap_or_default().to_vec()
    }
}

/// Renders the CX-SMILES output card when a result is present, lazily memoizing SVGs.
#[component]
pub(super) fn ResultsPanel(
    result: Signal<Option<CxResult>>,
    visible_count: Signal<usize>,
) -> Element {
    let scaffold_svg = use_memo(move || result.read().as_ref().map(depict_scaffold));
    let cx_copy_text = use_memo(move || {
        result
            .read()
            .as_ref()
            .map(|r| Arc::<str>::from(r.cx_smiles.as_str()))
    });
    let all_enumerated_text = use_memo(move || {
        result
            .read()
            .as_ref()
            .map(|r| Arc::<str>::from(r.enumerated.join("\n").as_str()))
    });
    let candidate_cache = use_hook(|| Rc::new(RefCell::new(CandidateCache::default())));
    let candidates = use_memo(move || {
        let guard = result.read();
        let Some(res) = guard.as_ref() else {
            return Vec::new();
        };
        let limit = (*visible_count.read()).min(res.enumerated.len());
        let mut cache = candidate_cache.borrow_mut();
        cache.extend_to(&res.cx_smiles, &res.enumerated, limit, render_smiles_svg)
    });

    let res_guard = result.read();
    let Some(res) = res_guard.as_ref() else {
        return rsx! {};
    };
    let svg_guard = scaffold_svg.read();
    let Some(scaffold) = svg_guard.as_deref() else {
        return rsx! {};
    };
    let Some(cx_arc) = cx_copy_text.read().as_ref().cloned() else {
        return rsx! {};
    };
    let Some(all_arc) = all_enumerated_text.read().as_ref().cloned() else {
        return rsx! {};
    };
    let cand_guard = candidates.read();
    let light = ColorScheme::LIGHT;
    let (tone, recall_text) = recall_notice(res);
    let construct_text = construct_label(res.construct);
    let cx_box_style = StyleBuilder::new()
        .padding("0.6rem 0.7rem")
        .background_color(light.bg)
        .border_radius(Radius::MD)
        .property_fmt("border", format_args!("1px solid {}", light.border))
        .font_family("ui-monospace, monospace")
        .font_size(Typography::UI)
        .property("word-break", "break-all")
        .color(light.text)
        .build();

    rsx! {
        Card {
            title: "Generated CX-SMILES".to_string(),
            div { style: StyleBuilder::new().display("flex").flex_direction("column").gap("0.75rem").build(),
                div { style: cx_box_style, "{res.cx_smiles}" }
                div { style: StyleBuilder::new().display("flex").align_items("center").gap("0.5rem").flex_wrap("wrap").build(),
                    CopyCell { text: cx_arc, aria_label: "Copy generated CX-SMILES" }
                    span { style: StyleBuilder::new().font_size(Typography::UI).color(light.text3).build(), "{construct_text}" }
                }
                NoticeBar {
                    label: recall_text,
                    tone,
                }
                div { style: StyleBuilder::new().display("grid").property("grid-template-columns", "repeat(auto-fit, minmax(min(280px, 100%), 1fr))").gap("0.75rem").build(),
                    div { style: card_surface(false),
                        div { style: field_label(true), "Shared scaffold" }
                        div {
                            class: SVG_FLUID_CLASS,
                            dangerous_inner_html: "{scaffold}",
                        }
                        { floating_badges(res) }
                    }
                    { candidates_section(res.enumerated.len(), all_arc, &cand_guard, visible_count) }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cxsmiles_core::generate;

    #[test]
    fn card_surface_and_results_panel_constrain_depictions()
    -> Result<(), Box<dyn std::error::Error>> {
        let surface_css = card_surface(false);
        assert!(
            surface_css.contains("min-width: 0") && surface_css.contains("overflow: hidden"),
            "card_surface must constrain grid/flex width and overflow: {surface_css}"
        );

        let inputs = vec![
            "Clc1ccccc1-c2ccccc2".to_string(),
            "Clc1cccc(-c2ccccc2)c1".to_string(),
        ];
        let cx_res = generate(&inputs)?;
        let mut dom = VirtualDom::new_with_props(
            |cx_res: CxResult| {
                let result = use_signal(|| Some(cx_res));
                let visible_count = use_signal(|| CANDIDATE_PAGE_SIZE);
                rsx! {
                    ResultsPanel { result, visible_count }
                }
            },
            cx_res,
        );
        let edits = format!("{:?}", dom.rebuild_to_vec());
        assert!(
            edits.contains(SVG_FLUID_CLASS),
            "ResultsPanel must wrap scaffold SVG with SVG_FLUID_CLASS: {edits}"
        );
        assert!(
            edits.contains(SVG_CONTAIN_CLASS),
            "ResultsPanel must wrap candidate SVGs with SVG_CONTAIN_CLASS: {edits}"
        );
        Ok(())
    }

    #[test]
    fn candidate_cache_reuses_depictions_across_pages_and_resets_on_new_result() {
        let mut cache = CandidateCache::default();
        let items = vec![
            "C".to_string(),
            "CC".to_string(),
            "CCC".to_string(),
            "CCCC".to_string(),
        ];
        let mut renders = 0usize;
        let first = cache.extend_to("cx1", &items, 2, |smi| {
            renders += 1;
            format!("<svg>{smi}</svg>")
        });
        assert_eq!(first.len(), 2, "first page yields 2 items");
        assert_eq!(renders, 2, "first page depicts 2 items");

        let second = cache.extend_to("cx1", &items, 4, |smi| {
            renders += 1;
            format!("<svg>{smi}</svg>")
        });
        assert_eq!(second.len(), 4, "second page yields 4 items");
        assert_eq!(
            renders, 4,
            "second page must depict only the 2 newly revealed items"
        );

        let reset = cache.extend_to("cx2", &items, 2, |smi| {
            renders += 1;
            format!("<svg>{smi}</svg>")
        });
        assert_eq!(reset.len(), 2, "reset page yields 2 items");
        assert_eq!(
            renders, 6,
            "switching cx_smiles invalidates cache and depicts fresh items"
        );
    }
}
