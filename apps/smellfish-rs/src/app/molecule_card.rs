// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Per-molecule assessment card component.

use dioxus::prelude::*;
use smellfish_core::model::MoleculeRow;

use super::motif_display::{chip_class_for, display_label};
use super::results::MOTIF_GROUPS;

/// `PubChem` links shown before the rest folds away.
const VISIBLE_CIDS: usize = 3;

fn render_card_head(row: &MoleculeRow) -> Element {
    rsx! {
        div { class: "card-head",
            h3 { "{row.label}" }
            div { class: "small muted", "Row {row.index} \u{00b7} {row.num_atoms} heavy atoms" }
            div { class: "verdict {row.verdict.category.css_class()}", "{row.verdict}" }
        }
    }
}

fn render_np_section(row: &MoleculeRow) -> Element {
    rsx! {
        div { class: "meta",
            h4 { "NP probability and Ertl NP-likeness" }
            div { class: "np-figures",
                if let Some(p) = row.np_probability {
                    span {
                        class: if p >= 0.8 { "chip good" } else if p >= 0.2 { "chip warn" } else { "chip fail" },
                        title: "Calibrated on LOTUS against ChEMBL, 1:1 prior (docs/benchmarks/np.md)",
                        "p(NP) {p:.2}"
                    }
                }
                if let Some(np) = row.np_score {
                    span {
                        class: np.chip_class(),
                        "{np.score:+.2}"
                    }
                } else {
                    span { class: "chip warn", "model unloaded" }
                }
                span { class: "chip alt", "{row.np_label}" }
            }
            div { class: "small", "{row.ring_family}" }
            if row.motif_context.is_detected() {
                div { class: "small muted", "{row.motif_context}" }
            }
        }
    }
}

fn render_checklist_section(row: &MoleculeRow) -> Element {
    rsx! {
        div { class: "meta",
            h4 { "Chemist's checklist" }
            if row.chemist_checks.is_empty() {
                div { class: "small muted", "No checks available." }
            } else {
                div { class: "checklist",
                    for check in row.chemist_checks.iter() {
                        div { key: "{check.name}", class: "check-row",
                            span { class: "check-status {check.status}", "{check.name}" }
                            span { class: "small muted", "{check.detail}" }
                        }
                    }
                }
            }
        }
    }
}

fn is_valid_qid(qid: &str) -> bool {
    qid.strip_prefix('Q')
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

fn is_valid_cid(cid: &str) -> bool {
    !cid.is_empty() && cid.bytes().all(|b| b.is_ascii_digit())
}

fn render_database_section(row: &MoleculeRow) -> Element {
    rsx! {
        if !row.lotus_compounds.is_empty() || !row.lotus_taxa.is_empty() {
            div { class: "meta",
                h4 { "LOTUS" }
                div { class: "chip-list",
                    if row.lotus_stereo_mismatch {
                        span {
                            class: "chip warn",
                            title: "Matched by 14-char connectivity layer across stereoisomers",
                            "connectivity-only"
                        }
                    }
                    for compound in row.lotus_compounds.iter() {
                        if is_valid_qid(&compound.qid) {
                            a {
                                key: "{compound.qid}",
                                class: if compound.has_taxa { "cid-link green" } else { "cid-link red" },
                                href: "https://www.wikidata.org/wiki/{compound.qid}",
                                target: "_blank",
                                rel: "noopener noreferrer",
                                "{compound.qid}"
                            }
                        } else {
                            span {
                                key: "{compound.qid}",
                                class: "cid-link red",
                                "{compound.qid}"
                            }
                        }
                    }
                    for taxon in row.lotus_taxa.iter() {
                        span { key: "{taxon}", class: "cid-link green", "{taxon}" }
                    }
                }
            }
        }
        if !row.pubchem_cids.is_empty() {
            div { class: "meta",
                h4 { "PubChem" }
                div { class: "chip-list",
                    for cid in row.pubchem_cids.iter().take(VISIBLE_CIDS) {
                        { render_cid(cid) }
                    }
                }
                if row.pubchem_cids.len() > VISIBLE_CIDS {
                    details {
                        summary { "{row.pubchem_cids.len() - VISIBLE_CIDS} more" }
                        div { class: "chip-list",
                            for cid in row.pubchem_cids.iter().skip(VISIBLE_CIDS) {
                                { render_cid(cid) }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn render_motif_sections(row: &MoleculeRow) -> Element {
    rsx! {
        if !row.motif_hits.is_empty() {
            div { class: "meta",
                h4 { "Functional groups" }
                div { class: "motif-groups",
                    for (heading, title, matches_group) in MOTIF_GROUPS {
                        if row.motif_hits.iter().any(|m| matches_group(m.source_class)) {
                            div { key: "{heading}", class: "motif-group",
                                h5 { "{heading}" }
                                div { class: "chip-list",
                                    for motif in row.motif_hits.iter().filter(|m| matches_group(m.source_class)) {
                                        span {
                                            key: "{motif.label}",
                                            class: "{chip_class_for(motif.source_class)}",
                                            title: "{title}",
                                            "{display_label(motif.source_class, &motif.label, &motif.kingdom, &motif.kingdoms)}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if !row.substituents_counts.is_empty() {
            div { class: "meta",
                h4 { "Ertl substituents" }
                div { class: "chip-list",
                    for (substituent, count) in row.substituents_counts.iter().take(6) {
                        span { key: "{substituent}", class: "chip alt notation", title: "Occurrence count: {count}", "{substituent}" }
                    }
                    if row.substituents_counts.len() > 6 {
                        span { class: "chip alt", "+{row.substituents_counts.len() - 6} more" }
                    }
                }
            }
        }
        if !row.lotus_scaffolds.is_empty() {
            div { class: "meta",
                h4 { "LOTUS 1% scaffolds" }
                div { class: "chip-list",
                    for scaffold in row.lotus_scaffolds.iter() {
                        span { key: "{scaffold}", class: "chip lotus notation", title: "LOTUS scaffold (Rutz et al.) present above 1% frequency", "{scaffold}" }
                    }
                }
            }
        }
    }
}

fn render_evidence(row: &MoleculeRow) -> Element {
    rsx! {
        if !row.evidence_notes.is_empty() {
            details { class: "meta", open: true,
                summary { "Evidence" }
                ul { class: "evidence-list",
                    for (idx, note) in row.evidence_notes.iter().enumerate() {
                        li { key: "{idx}", "{note}" }
                    }
                }
            }
        }
    }
}

fn render_cid(cid: &str) -> Element {
    rsx! {
        if is_valid_cid(cid) {
            a {
                class: "cid-link",
                href: "https://pubchem.ncbi.nlm.nih.gov/compound/{cid}",
                target: "_blank",
                rel: "noopener noreferrer",
                "CID {cid}"
            }
        } else {
            span { class: "cid-link", "CID {cid}" }
        }
    }
}

/// Renders a single molecule result card directly from a borrowed [`MoleculeRow`].
pub(super) fn render_molecule_card(row: &MoleculeRow) -> Element {
    rsx! {
        article { key: "{row.index}", class: "card",
            { render_card_head(row) }
            div { class: "card-body",
                div { class: "svg-wrap",
                    if let Some(svg) = row.svg.as_deref() {
                        div { dangerous_inner_html: "{svg}" }
                    } else {
                        div { class: "small muted", "No structure." }
                    }
                }
                { render_np_section(row) }
                { render_checklist_section(row) }
                { render_database_section(row) }
                { render_motif_sections(row) }
                { render_evidence(row) }
                code { class: "smiles", "{row.smiles}" }
            }
        }
    }
}
