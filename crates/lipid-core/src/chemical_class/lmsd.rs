// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Static LMSD subclass table assembly in LIPID MAPS hierarchy order.

use std::sync::LazyLock;

use chematic::smarts::SmartsSet;

use super::ChemicalClass;
use super::lmsd_part1::ENTRIES_PART_1;
use super::lmsd_part2::ENTRIES_PART_2;
use crate::family::LipidFamily;

pub(super) struct LmsdEntry {
    pub(super) family: LipidFamily,
    pub(super) code: &'static str,
    pub(super) description: &'static str,
    pub(super) smarts: &'static str,
    pub(super) count: usize,
}

impl LmsdEntry {
    pub(super) const fn new(
        family: LipidFamily,
        code: &'static str,
        description: &'static str,
        smarts: &'static str,
        count: usize,
    ) -> Self {
        Self {
            family,
            code,
            description,
            smarts,
            count,
        }
    }
}

/// LMSD codes whose genetic-algorithm-evolved SMARTS are degenerate and must
/// not assign classes.
///
/// These rules were selected offline by in-sample MCC on a single training
/// split (no held-out evaluation) and contain tokens that encode artefacts of
/// that sample rather than chemistry: range quantifiers (`D{-11}`, `x{7-}`),
/// isotope wildcards (`[!224*]`), impossible counts (`H14`, `X12`, `R14`),
/// octahedral/square-planar chirality classes (`@OH23`), or fewer than three
/// atoms (`*#,-,=[As]`, `[#6]/[x4]`). The entries stay in the table so class
/// indices, the UI list, and the formula-only `XX00` fallback stay stable, but
/// [`ChemicalClass::is_disabled`] is `true` and their SMARTS never match. Re-enable a code only
/// after replacing its SMARTS with a curated or validated rule; the
/// `disabled_lmsd_rules_match_degenerate_token_heuristic` test enforces that this list equals the
/// set of rules flagged by its syntactic token heuristic. That heuristic only catches the patterns
/// above: an enabled rule is not thereby validated as chemically meaningful.
pub(crate) const DISABLED_CLASS_CODES: &[&str] = &[
    "FA00", "FA04", "FA09", "FA10", "GL00", "GL04", "GL05", "GP00", "GP04", "GP14", "GP15", "SP00",
    "SP02", "SP05", "SP06", "ST01", "ST05", "SL03", "SL05", "PK01", "PK09", "PK11",
];

/// Static slice of all 86 precompiled LMSD main-class SMARTS entries, ordered
/// by [`LipidFamily::ALL`] and descending LMSD compound count within each family.
#[must_use]
pub fn lmsd_classes() -> &'static [ChemicalClass] {
    static CLASSES: LazyLock<Vec<ChemicalClass>> = LazyLock::new(|| {
        let total = ENTRIES_PART_1.len() + ENTRIES_PART_2.len();
        let mut result = Vec::with_capacity(total);
        for family in LipidFamily::ALL {
            let palette = family.palette();
            let mut matching: Vec<&LmsdEntry> = ENTRIES_PART_1
                .iter()
                .chain(ENTRIES_PART_2.iter())
                .filter(|e| e.family == family)
                .collect();
            matching.sort_by_key(|e| std::cmp::Reverse(e.count));
            for (rank, entry) in matching.iter().enumerate() {
                let shade = match rank {
                    0 => palette[0],
                    1 => palette[1],
                    2 => palette[2],
                    3 => palette[3],
                    _ => palette[4],
                };
                let disabled = DISABLED_CLASS_CODES.contains(&entry.code);
                let full_name = format!("{} [{}]", entry.description, entry.code);
                let index = result.len();
                result.push(ChemicalClass::new(
                    index,
                    entry.code,
                    full_name,
                    entry.smarts,
                    shade,
                    family,
                    disabled,
                ));
            }
        }
        result
    });
    &CLASSES
}

/// Shared [`SmartsSet`] compiled from the enabled [`lmsd_classes`] for single-pass screening.
///
/// Disabled rules are left out so they cost nothing at match time. The second
/// element maps each set pattern index back to its [`ChemicalClass::index`].
#[must_use]
pub(crate) fn lmsd_smarts_set() -> &'static (SmartsSet, Vec<usize>) {
    static SET: LazyLock<(SmartsSet, Vec<usize>)> = LazyLock::new(|| {
        let enabled: Vec<&ChemicalClass> = lmsd_classes()
            .iter()
            .filter(|class| !class.is_disabled())
            .collect();
        #[expect(
            clippy::expect_used,
            reason = "all built-in LMSD SMARTS patterns are static literals validated by tests"
        )]
        let set = SmartsSet::from_smarts(enabled.iter().map(|class| class.smarts))
            .expect("all enabled built-in LMSD SMARTS patterns must compile into SmartsSet");
        (set, enabled.iter().map(|class| class.index).collect())
    });
    &SET
}
