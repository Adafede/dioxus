// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Recompute the golden quantities with the workspace chemistry and count agreement.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use chem_depict::{parse_smiles_safe, structure_keys};
use chematic::core::Molecule;
use chematic::smarts::{MatchConfig, has_match_with_config, parse_smarts};
use smellfish_core::np_score::{NpModel, NpScoringMode};

use crate::golden::GoldenMolecule;

/// Mass agreement tolerance (Da).
const MASS_TOLERANCE: f64 = 1e-4;
/// NP-score agreement tolerance.
const NP_TOLERANCE: f64 = 1e-3;

/// A count of agreeing molecules out of those compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rate {
    /// Molecules where both sides agree.
    pub hits: usize,
    /// Molecules compared.
    pub total: usize,
}

impl Rate {
    fn add(&mut self, agree: bool) {
        self.total += 1;
        self.hits += usize::from(agree);
    }

    /// Agreement in per mille, rounded down (`0` when nothing was compared).
    #[must_use]
    pub fn permille(self) -> u32 {
        if self.total == 0 {
            return 0;
        }
        u32::try_from(self.hits * 1000 / self.total).unwrap_or(u32::MAX)
    }
}

/// Agreement rates between the workspace chemistry and the `RDKit` goldens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParityReport {
    /// Panel molecules.
    pub panel: usize,
    /// Panel molecules `RDKit` parsed (the comparison base).
    pub rdkit_parsed: usize,
    /// Panel molecules by source.
    pub by_source: BTreeMap<String, usize>,
    /// `chematic` parses the input SMILES.
    pub parse: Rate,
    /// Unfolded radius-2 Morgan identifiers and counts are identical.
    pub morgan: Rate,
    /// Monoisotopic mass within 1e-4 Da.
    pub mass: Rate,
    /// Isomeric structure key of the input equals that of the `RDKit` canonical SMILES.
    pub key_isomeric: Rate,
    /// Connectivity structure key of the input equals that of the `RDKit` canonical SMILES.
    pub key_connectivity: Rate,
    /// Ertl score within 1e-3 of `npscorer` (distinct-bit mode, as `npscorer`).
    pub np_distinct: Rate,
    /// Ertl score within 1e-3 of `npscorer` in the count-weighted default mode.
    pub np_count_weighted: Rate,
    /// All LMSD class SMARTS agree with `RDKit` on the molecule.
    pub lmsd_smarts: Rate,
    /// Ertl functional-group labels equal those of `oracle/motifs.py`.
    pub motif_groups: Rate,
    /// Ertl substituent labels (with repeats) equal those of `oracle/motifs.py`.
    pub motif_substituents: Rate,
    /// Panel LMSD rows: the curated rules (no index) give the LMSD main class.
    pub lipid_rules_main: Rate,
    /// Panel `ChEMBL` rows the curated rules leave unclassified.
    pub lipid_rules_decoy_clean: Rate,
    /// Panel LMSD rows the shipped index finds with the right main class.
    pub lipid_lookup_main: Rate,
    /// Per LMSD code: (`RDKit` only, `chematic` only) match counts.
    pub smarts_disagreements: BTreeMap<String, (usize, usize)>,
    /// LMSD codes left out of the SMARTS comparison because `RDKit` cannot parse them.
    pub smarts_skipped: BTreeSet<String>,
}

impl ParityReport {
    /// `(metric name, rate)` pairs in report order; names match `SCIENCE_FLOOR_*`.
    #[must_use]
    pub fn rates(&self) -> Vec<(&'static str, Rate)> {
        vec![
            ("PARSE", self.parse),
            ("MORGAN", self.morgan),
            ("MASS", self.mass),
            ("KEY_ISOMERIC", self.key_isomeric),
            ("KEY_CONNECTIVITY", self.key_connectivity),
            ("NP_DISTINCT", self.np_distinct),
            ("NP_COUNT_WEIGHTED", self.np_count_weighted),
            ("LMSD_SMARTS", self.lmsd_smarts),
            ("MOTIF_GROUPS", self.motif_groups),
            ("MOTIF_SUBSTITUENTS", self.motif_substituents),
            ("LIPID_RULES_MAIN", self.lipid_rules_main),
            ("LIPID_RULES_DECOY_CLEAN", self.lipid_rules_decoy_clean),
            ("LIPID_LOOKUP_MAIN", self.lipid_lookup_main),
        ]
    }
}

struct LmsdQuery {
    code: String,
    query: Option<chematic::smarts::QueryMolecule>,
}

fn lmsd_queries() -> Vec<LmsdQuery> {
    lipid_core::lmsd_classes()
        .iter()
        .map(|class| LmsdQuery {
            code: class
                .name
                .rsplit_once('[')
                .map_or("", |(_, rest)| rest.trim_end_matches(']'))
                .to_string(),
            query: parse_smarts(class.smarts).ok(),
        })
        .collect()
}

fn morgan_counts(mol: &Molecule) -> Option<BTreeMap<u32, u32>> {
    let fp = chematic::fp::rdkit_morgan_ecfp4_experimental(mol).ok()?;
    Some(fp.sparse_counts.into_iter().collect())
}

/// Compares the Rust motif search with `oracle/motifs.py` on one molecule.
fn score_motifs(report: &mut ParityReport, m: &GoldenMolecule, mol: &Molecule) {
    let found = smellfish_core::motifs::inspect_molecule(mol);
    let groups: BTreeSet<String> = found.motifs.into_iter().map(|hit| hit.label).collect();
    report.motif_groups.add(groups == m.functional_groups);
    let mut substituents = found.substituents;
    substituents.sort_unstable();
    report
        .motif_substituents
        .add(substituents == m.substituents);
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    a.is_finite() && b.is_finite() && (a - b).abs() <= tol
}

/// Adds one panel row to the `LIPID_*` rates (no `RDKit` involved).
fn score_lipid_row(
    report: &mut ParityReport,
    m: &GoldenMolecule,
    index: &lipid_core::lookup::LmsdIndex,
    classes: &[lipid_core::ChemicalClass],
) {
    match m.source.as_str() {
        "lmsd" => {
            let rules = crate::lipid::rules_primary(&m.smiles, classes);
            report
                .lipid_rules_main
                .add(rules.is_some_and(|c| c.code() == m.main_class));
            let hit = index.lookup_smiles(&m.smiles);
            report
                .lipid_lookup_main
                .add(hit.is_some_and(|h| h.main_code == m.main_class));
        }
        "chembl" => report
            .lipid_rules_decoy_clean
            .add(crate::lipid::rules_primary(&m.smiles, classes).is_none()),
        _ => {}
    }
}

/// Measures parity of `molecules` against their goldens.
///
/// # Errors
///
/// Returns an I/O error if the Ertl model at `np_model` cannot be read or parsed.
pub fn measure(
    molecules: &[GoldenMolecule],
    skipped_codes: &BTreeSet<String>,
    np_model: &Path,
    lmsd_index: &Path,
) -> io::Result<ParityReport> {
    let model = NpModel::from_bytes(&std::fs::read(np_model)?)
        .map_err(|e| io::Error::other(e.to_string()))?;
    let index = lipid_core::lookup::LmsdIndex::from_bytes(&std::fs::read(lmsd_index)?)
        .map_err(io::Error::other)?;
    let classes = lipid_core::lmsd_classes();
    let queries = lmsd_queries();
    let config = MatchConfig::default();
    let mut report = ParityReport {
        panel: molecules.len(),
        smarts_skipped: skipped_codes.clone(),
        ..ParityReport::default()
    };
    for m in molecules {
        *report.by_source.entry(m.source.clone()).or_default() += 1;
        score_lipid_row(&mut report, m, &index, classes);
        let Some(rdkit_canonical) = m.rdkit_canonical.as_deref() else {
            continue;
        };
        report.rdkit_parsed += 1;
        let parsed = parse_smiles_safe(&m.smiles).ok();
        report.parse.add(parsed.is_some());
        let Some(mol) = parsed else {
            for rate in [
                &mut report.morgan,
                &mut report.mass,
                &mut report.key_isomeric,
                &mut report.key_connectivity,
                &mut report.np_distinct,
                &mut report.np_count_weighted,
                &mut report.lmsd_smarts,
                &mut report.motif_groups,
                &mut report.motif_substituents,
            ] {
                rate.add(false);
            }
            continue;
        };
        report
            .morgan
            .add(morgan_counts(&mol).as_ref() == Some(&m.morgan));
        report.mass.add(close(
            chematic::chem::exact_mass(&mol),
            m.mono_mass,
            MASS_TOLERANCE,
        ));

        let ours = structure_keys(&mol);
        let theirs = parse_smiles_safe(rdkit_canonical)
            .ok()
            .and_then(|r| structure_keys(&r));
        let same = |f: fn(&chem_depict::StructureKeys) -> &String| matches!((&ours, &theirs), (Some(a), Some(b)) if f(a) == f(b));
        report.key_isomeric.add(same(|k| &k.isomeric));
        report.key_connectivity.add(same(|k| &k.connectivity));

        let score = |mode| {
            model
                .score_smiles_with_mode(&m.smiles, mode)
                .map_or(f64::NAN, |s| s.score)
        };
        report.np_distinct.add(close(
            score(NpScoringMode::DistinctBits),
            m.np_score,
            NP_TOLERANCE,
        ));
        report.np_count_weighted.add(close(
            score(NpScoringMode::CountWeighted),
            m.np_score,
            NP_TOLERANCE,
        ));

        let mut all_agree = true;
        for q in &queries {
            if skipped_codes.contains(&q.code) {
                continue;
            }
            let ours = q
                .query
                .as_ref()
                .is_some_and(|query| has_match_with_config(query, &mol, &config));
            let theirs = m.lmsd_codes.contains(&q.code);
            if ours != theirs {
                all_agree = false;
                let entry = report
                    .smarts_disagreements
                    .entry(q.code.clone())
                    .or_default();
                if theirs {
                    entry.0 += 1;
                } else {
                    entry.1 += 1;
                }
            }
        }
        report.lmsd_smarts.add(all_agree);
        score_motifs(&mut report, m, &mol);
    }
    Ok(report)
}
