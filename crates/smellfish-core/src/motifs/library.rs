// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Ertl's functional-group frequency tables, his natural-product
//! substituent list and the LOTUS 1 % scaffold list, embedded at build time.

use crate::model::SourceClass;

use super::pattern::{CompiledPattern, LabelKind, compile_label};

/// Functional-group frequencies (% of molecules) in DNP, `OpenNP` and a
/// synthetic set (Ertl et al., J. Nat. Prod. 2019, 10.1021/acs.jnatprod.8b01022).
pub(crate) const ERTL_SOURCE_TABLE: &str = include_str!("../../data/ertl_source_vs_synthetic.txt");
/// The same groups split by kingdom: animals, plants, fungi, bacteria, synthetic.
pub(crate) const ERTL_KINGDOM_TABLE: &str = include_str!("../../data/ertl_kingdom_enrichment.txt");
/// Ertl's 2,000 most common natural-product substituents (Bioorg. Med. Chem. 2022).
pub(crate) const ERTL_SUBSTITUENTS: &str = include_str!("../../data/ertl_npsubstituents.txt");
/// LOTUS scaffolds present in more than 1 % of LOTUS molecules (Rutz et al.).
pub(crate) const LOTUS_SCAFFOLDS: &str = include_str!("../../data/lotus_1percent_scaffolds.txt");

/// Kingdom columns of [`ERTL_KINGDOM_TABLE`], before the synthetic column.
const KINGDOMS: [&str; 4] = ["animals", "plants", "fungi", "bacteria"];
/// A kingdom is enriched when a group occurs in at least this percentage of
/// its molecules ...
const KINGDOM_MIN_PERCENT: f64 = 5.0;
/// ... at least this many percentage points above the synthetic set ...
const KINGDOM_MIN_DELTA: f64 = 5.0;
/// ... and at least this many times the synthetic frequency.
const KINGDOM_MIN_RATIO: f64 = 1.5;

/// One table row: label and percentages, synthetic last.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TableRow {
    pub(crate) label: String,
    pub(crate) values: Vec<f64>,
}

/// Parses a whitespace table, skipping `#` comments and the `FG` header.
pub(crate) fn parse_table(text: &str) -> Vec<TableRow> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let label = parts.next()?;
            if label == "FG" {
                return None;
            }
            let values: Vec<f64> = parts.filter_map(|p| p.parse().ok()).collect();
            (!values.is_empty()).then(|| TableRow {
                label: label.to_string(),
                values,
            })
        })
        .collect()
}

/// Natural when the highest natural-product column is at least the synthetic one.
pub(crate) fn classify_source(values: &[f64]) -> SourceClass {
    let Some((&synthetic, natural)) = values.split_last() else {
        return SourceClass::Unknown;
    };
    let best = natural.iter().copied().fold(0.0_f64, f64::max);
    if best >= synthetic {
        SourceClass::Natural
    } else {
        SourceClass::Synthetic
    }
}

/// Kingdoms in which the group is enriched over synthetic molecules.
pub(crate) fn enriched_kingdoms(values: &[f64]) -> Vec<String> {
    let Some((&synthetic, by_kingdom)) = values.split_last() else {
        return Vec::new();
    };
    KINGDOMS
        .iter()
        .zip(by_kingdom)
        .filter(|&(_, &value)| {
            value >= KINGDOM_MIN_PERCENT
                && value - synthetic >= KINGDOM_MIN_DELTA
                && (synthetic == 0.0 || value >= synthetic * KINGDOM_MIN_RATIO)
        })
        .map(|(name, _)| (*name).to_string())
        .collect()
}

/// Display label for [`enriched_kingdoms`].
pub(crate) fn kingdom_label(kingdoms: &[String]) -> String {
    match kingdoms {
        [] => "unknown".to_string(),
        [one] => one.clone(),
        _ => "multiple kingdoms".to_string(),
    }
}

/// One functional group of the library.
#[derive(Debug)]
pub(crate) struct FunctionalGroup {
    pub(crate) pattern: CompiledPattern,
    pub(crate) source_class: SourceClass,
    pub(crate) kingdom: String,
    pub(crate) kingdoms: Vec<String>,
}

/// Builds the functional-group library.
///
/// The source class comes from the source table when the label is there and
/// from the kingdom table otherwise: the source table compares two
/// natural-product databases with the synthetic set, while the kingdom table
/// splits one of them, so it is the better-supported call. Six labels get
/// different calls from the two tables; a test lists them.
/// Returns the groups and the labels that failed to compile.
pub(crate) fn functional_groups() -> (Vec<FunctionalGroup>, Vec<String>) {
    let source = parse_table(ERTL_SOURCE_TABLE);
    let kingdom = parse_table(ERTL_KINGDOM_TABLE);
    let mut labels: Vec<&str> = source
        .iter()
        .chain(&kingdom)
        .map(|row| row.label.as_str())
        .collect();
    labels.sort_unstable();
    labels.dedup();

    let mut groups = Vec::with_capacity(labels.len());
    let mut failed = Vec::new();
    for label in labels {
        let source_row = source.iter().find(|row| row.label == label);
        let kingdom_row = kingdom.iter().find(|row| row.label == label);
        let Some(pattern) = compile_label(label, LabelKind::FunctionalGroup) else {
            failed.push(label.to_string());
            continue;
        };
        let source_class = source_row
            .or(kingdom_row)
            .map_or(SourceClass::Unknown, |row| classify_source(&row.values));
        let kingdoms = kingdom_row.map_or_default(|row| enriched_kingdoms(&row.values));
        groups.push(FunctionalGroup {
            pattern,
            source_class,
            kingdom: kingdom_label(&kingdoms),
            kingdoms,
        });
    }
    (groups, failed)
}

/// Builds the substituent library. Returns the patterns and the labels that
/// failed to compile.
pub(crate) fn substituents() -> (Vec<CompiledPattern>, Vec<String>) {
    let mut patterns = Vec::new();
    let mut failed = Vec::new();
    for label in ERTL_SUBSTITUENTS
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        match compile_label(label, LabelKind::Substituent) {
            Some(pattern) => patterns.push(pattern),
            None => failed.push(label.to_string()),
        }
    }
    (patterns, failed)
}

/// SMILES of the LOTUS 1 % scaffold list.
pub(crate) fn lotus_scaffold_smiles() -> impl Iterator<Item = &'static str> {
    LOTUS_SCAFFOLDS
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}
