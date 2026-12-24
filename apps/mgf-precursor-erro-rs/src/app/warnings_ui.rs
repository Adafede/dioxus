// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Skipped spectra, unparsed SMILES, unrecognized adducts, and high-error warnings panel.

use dioxus::prelude::*;
use mgf_analysis_core::{HighErrorSmilesDetail, PrecursorStats, WarningDetail};
use ui::StyleBuilder;

use super::format_ui::{alert_banner_style, error_banner_style, fmt_num};

#[derive(Clone, PartialEq)]
struct WarningSnapshot {
    skipped: usize,
    unparsed_count: usize,
    unparsed: Vec<(String, WarningDetail)>,
    adducts: Vec<(String, usize)>,
    high_error: Vec<(String, HighErrorSmilesDetail)>,
    ms1_skipped: usize,
    unterminated: usize,
    unresolved: usize,
    assumed_protons: usize,
    charge_mismatches: Vec<(String, usize)>,
    mass_conflicts: Vec<(String, usize)>,
}

fn owned_counts(rows: Vec<(&str, usize)>) -> Vec<(String, usize)> {
    rows.into_iter().map(|(k, c)| (k.to_owned(), c)).collect()
}

fn count_list(title: &str, rows: &[(String, usize)]) -> Element {
    let list = StyleBuilder::new()
        .margin("0.25rem 0 0 1.1rem")
        .padding("0")
        .font_size("0.86rem")
        .property("max-height", "160px")
        .property("overflow", "auto")
        .build();
    rsx! {
        if !rows.is_empty() {
            p { style: StyleBuilder::new().margin("0.45rem 0 0").font_weight("700").font_size("0.86rem").build(), "{title}" }
            ul {
                style: list,
                for (label, count) in rows {
                    li { "{label}: {count}" }
                }
            }
        }
    }
}

fn high_error_section(items: &[(String, HighErrorSmilesDetail)], heading: &str) -> Element {
    let fmt_opt = |v: Option<f64>| v.map_or_else(|| "n/a".to_owned(), fmt_num);
    let list_style = StyleBuilder::new()
        .margin("0.25rem 0 0 1.1rem")
        .padding("0")
        .font_size("0.88rem")
        .property("max-height", "240px")
        .property("overflow", "auto")
        .build();
    rsx! {
        if !items.is_empty() {
            div {
                style: error_banner_style("1rem"),
                p { style: heading.to_owned(), "SMILES for spectra above 20 ppm" }
                ul {
                    style: list_style,
                    for (smiles, d) in items {
                        {
                            let mult = if d.count > 1 {
                                format!(" (x{})", d.count)
                            } else {
                                String::new()
                            };
                            let calc = fmt_opt(d.calculated_mass);
                            let exp = fmt_opt(d.expected_mass);
                            let obs = fmt_opt(d.observed_precursor_mz);
                            let err_da = fmt_num(d.max_abs_error_da);
                            let err_ppm = fmt_opt(d.max_abs_error_ppm);
                            let adduct = d
                                .adduct
                                .as_deref()
                                .filter(|a| !a.trim().is_empty())
                                .map_or_else(String::new, |a| format!("; adduct {a}"));
                            let formula = d
                                .formula
                                .as_deref()
                                .filter(|f| !f.trim().is_empty())
                                .map_or_else(String::new, |f| format!("; formula {f}"));
                            rsx! {
                                li {
                                    "{smiles}{mult} — worst error {err_da} Da / {err_ppm} ppm (derived expected precursor {exp}; observed precursor {obs}; reference mass {calc}){adduct}{formula}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(super) fn WarningsPanel(metrics: Signal<Option<PrecursorStats>>) -> Element {
    let snapshot = use_memo(move || {
        metrics.read().as_ref().map(|m| WarningSnapshot {
            skipped: m.skipped_spectra,
            unparsed_count: m.unparsed_smiles,
            unparsed: m
                .sorted_unparsed_warnings()
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.clone()))
                .collect(),
            adducts: owned_counts(m.sorted_unrecognized_adducts()),
            ms1_skipped: m.ms1_blocks_skipped,
            unterminated: m.unterminated_blocks,
            unresolved: m.unresolved_ionization,
            assumed_protons: m.assumed_proton_adducts,
            charge_mismatches: owned_counts(m.sorted_charge_mismatches()),
            mass_conflicts: owned_counts(m.sorted_reference_mass_conflicts()),
            high_error: m
                .sorted_high_error_smiles()
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.clone()))
                .collect(),
        })
    });
    let bold_heading = StyleBuilder::new()
        .margin("0 0 0.35rem")
        .font_weight("700")
        .build();
    let unparsed_list = StyleBuilder::new()
        .margin("0.25rem 0 0 1.05rem")
        .padding("0")
        .font_size("0.84rem")
        .property("max-height", "160px")
        .property("overflow", "auto")
        .build();
    let guard = snapshot.read();
    let Some(data) = guard.as_ref() else {
        return rsx! {};
    };

    rsx! {
        if data.skipped > 0 || !data.adducts.is_empty() || data.unterminated > 0 || data.assumed_protons > 0 || !data.mass_conflicts.is_empty() {
            div {
                style: alert_banner_style("1px solid #fcd34d", "#fffbeb", "#92400e", "0.9rem"),
                p { style: bold_heading.clone(), "Warnings" }
                p { style: StyleBuilder::new().margin("0").font_size("0.9rem").build(), "{data.skipped} spectra were skipped because the adduct or reference mass could not be resolved." }
                if data.ms1_skipped > 0 {
                    p { style: StyleBuilder::new().margin("0.45rem 0 0").font_size("0.88rem").build(), "{data.ms1_skipped} MSLEVEL=1 blocks were skipped (no fragment spectrum)." }
                }
                if data.unresolved > 0 {
                    p { style: StyleBuilder::new().margin("0.45rem 0 0").font_size("0.88rem").build(), "{data.unresolved} spectra had neither a charged adduct nor a polarity (CHARGE sign or IONMODE), so their expected m/z is unknown." }
                }
                if data.assumed_protons > 0 {
                    p { style: StyleBuilder::new().margin("0.45rem 0 0").font_size("0.88rem").build(), "{data.assumed_protons} spectra had no adduct and were scored as [M+zH]z+ or [M−zH]z− from their polarity, counting any charge the SMILES already carries; another ion (sodium, ammonium, an in-source loss) shows up here as a large error." }
                }
                if data.unterminated > 0 {
                    p { style: StyleBuilder::new().margin("0.45rem 0 0").font_size("0.88rem").build(), "{data.unterminated} blocks were closed by the next BEGIN IONS instead of END IONS; they were analysed, but the file is malformed." }
                }
                { count_list("CHARGE contradicts the adduct (skipped)", &data.charge_mismatches) }
                { count_list("EXACTMASS, FORMULA and SMILES disagree by more than 1 mDa (scored with EXACTMASS first)", &data.mass_conflicts) }
                if data.unparsed_count > 0 {
                    p { style: StyleBuilder::new().margin("0.45rem 0 0").font_size("0.88rem").build(), "{data.unparsed_count} spectra had SMILES that could not be parsed into a reference mass." }
                }
                if !data.unparsed.is_empty() {
                    div {
                        style: alert_banner_style("1px solid #fde68a", "#fffbeb", "#92400e", "0.6rem"),
                        p { style: StyleBuilder::new().margin("0 0 0.35rem").font_weight("700").font_size("0.86rem").build(), "Excluded unparsed SMILES" }
                        ul {
                            style: unparsed_list,
                            for (smiles, detail) in &data.unparsed {
                                {
                                    let formula = detail
                                        .formula
                                        .as_deref()
                                        .filter(|f| !f.trim().is_empty())
                                        .map_or_else(String::new, |f| format!(" [formula: {f}]"));
                                    let count = detail.count;
                                    rsx! { li { "{smiles} ({count}){formula}" } }
                                }
                            }
                        }
                    }
                }
                if !data.adducts.is_empty() {
                    ul {
                        style: StyleBuilder::new().margin("0.45rem 0 0 1.1rem").padding("0").font_size("0.88rem").build(),
                        for (adduct, count) in &data.adducts {
                            li { "{adduct}: {count}" }
                        }
                    }
                }
            }
        }
        { high_error_section(&data.high_error, &bold_heading) }
    }
}
