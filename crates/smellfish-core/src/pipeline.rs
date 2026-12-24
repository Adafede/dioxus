// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Pure Pass-1 (dataset inspection & motif aggregation) and Pass-2 (enrichment merge & evidence
//! evaluation) orchestration.

use crate::evidence::assessment::{EvidenceInputs, assess_np_evidence_with_counts};
use crate::evidence::chemist::{count_evidence, run_checks};
use crate::evidence::verdict::{is_informative_lotus_scaffold, row_verdict};
use crate::model::{
    DatasetMotifContext, EndpointStatus, EnrichmentOutcome, InChIKey14, LotusCompound, MoleculeRow,
    MotifSummary, NpScore, RawRow, RdkitInspectResponse, SourceClass, Verdict,
};
use crate::svg::sanitize_svg;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Single-row `RDKit` inspection pair consumed by [`prepare_pass1`].
#[derive(Debug)]
pub struct RowInspection {
    /// Parsed CSV / SMILES input row.
    pub raw: RawRow,
    /// Successful `RDKit` inspection payload or error message.
    pub outcome: Result<RdkitInspectResponse, String>,
}

/// Intermediate Pass-1 batch ready for SPARQL enrichment and [`finalize_pass2`].
#[derive(Debug)]
pub struct PreparedBatch {
    /// Provisional molecule rows before database enrichment and Pass-2 assessment.
    pub rows: Vec<MoleculeRow>,
    /// Sorted dataset-wide motif summaries.
    pub motifs: Vec<MotifSummary>,
    /// Dataset motif prevalence context for Pass-2 evaluation.
    pub(crate) dataset_context: DatasetMotifContext,
    /// Sorted deduplicated full `InChIKey`s to query remotely.
    pub unique_inchikeys: Vec<String>,
    /// Mapping from 14-char connectivity layer to indices in `rows`.
    pub(crate) connectivity_index: HashMap<String, Vec<usize>>,
}

/// Final screening output produced by [`finalize_pass2`].
#[derive(Debug, PartialEq)]
pub struct ImportOutcome {
    /// Assessed molecule rows.
    pub rows: Vec<MoleculeRow>,
    /// Sorted dataset-wide motif summaries.
    pub motifs: Vec<MotifSummary>,
    /// Number of unique `InChIKey`s queried.
    pub unique_inchikeys: usize,
    /// Count of distinct Ertl substituents matched across the dataset.
    pub unique_substituents: usize,
    /// SPARQL endpoint status chips.
    pub endpoints: Vec<EndpointStatus>,
    /// Non-fatal enrichment warnings.
    pub warnings: Vec<String>,
}

struct MotifAcc {
    source_class: SourceClass,
    kingdom: String,
    kingdoms: BTreeSet<String>,
    row_indices: HashSet<usize>,
}

type MotifAccumulator = HashMap<String, MotifAcc>;

/// Aggregates Pass-1 `RDKit` inspections, sanitizes SVGs once, and builds the enrichment index.
#[must_use]
pub fn prepare_pass1(inspections: Vec<RowInspection>) -> PreparedBatch {
    let mut motif_counts: MotifAccumulator = HashMap::new();
    let mut unique_inchikeys = BTreeSet::new();
    let mut rows = Vec::with_capacity(inspections.len());

    for item in inspections {
        rows.push(build_pass1_row(
            item,
            &mut motif_counts,
            &mut unique_inchikeys,
        ));
    }

    let motifs = sorted_motifs(
        motif_counts
            .into_iter()
            .map(|(label, acc)| MotifSummary {
                label,
                source_class: acc.source_class,
                kingdom: acc.kingdom,
                kingdoms: acc.kingdoms.into_iter().collect(),
                count: acc.row_indices.len(),
            })
            .collect(),
    );
    let dataset_context = compute_dataset_context(&motifs, rows.len());
    let connectivity_index = build_connectivity_index(&rows);

    PreparedBatch {
        rows,
        motifs,
        dataset_context,
        unique_inchikeys: unique_inchikeys.into_iter().collect(),
        connectivity_index,
    }
}

fn build_pass1_row(
    item: RowInspection,
    motif_counts: &mut MotifAccumulator,
    unique_inchikeys: &mut BTreeSet<String>,
) -> MoleculeRow {
    let RawRow {
        index,
        label,
        smiles,
    } = item.raw;
    let inspect = match item.outcome {
        Ok(inspect) => inspect,
        Err(err) => return error_row(index, label, smiles, err),
    };
    if let Some(err) = inspect.error {
        return error_row(index, label, smiles, err);
    }

    let motif_hits = inspect.motifs.unwrap_or_default();
    for hit in &motif_hits {
        let Some(entry) = motif_counts.get_mut(&hit.label) else {
            motif_counts.insert(
                hit.label.clone(),
                MotifAcc {
                    source_class: hit.source_class,
                    kingdom: hit.kingdom.clone(),
                    kingdoms: hit.kingdoms.iter().cloned().collect(),
                    row_indices: HashSet::from([index]),
                },
            );
            continue;
        };
        for kingdom in &hit.kingdoms {
            if !entry.kingdoms.contains(kingdom) {
                entry.kingdoms.insert(kingdom.clone());
            }
        }
        entry.row_indices.insert(index);
    }

    let inchikey = inspect.inchikey.unwrap_or_default();
    if InChIKey14::from_inchikey(&inchikey).is_some() && !unique_inchikeys.contains(&inchikey) {
        unique_inchikeys.insert(inchikey.clone());
    }
    let substituents_counts =
        inspect
            .substituents
            .into_iter()
            .fold(BTreeMap::new(), |mut acc, sub| {
                *acc.entry(sub).or_insert(0) += 1;
                acc
            });
    let np_score = inspect
        .np_score
        .filter(|s| s.is_finite())
        .map(|score| NpScore {
            score,
            confidence: inspect
                .np_confidence
                .filter(|c| c.is_finite())
                .unwrap_or(0.0),
        });

    MoleculeRow {
        index,
        label,
        smiles,
        inchikey,
        svg: sanitize_svg(inspect.svg),
        motif_hits,
        substituents_counts,
        lotus_scaffolds: inspect
            .lotus_scaffolds
            .into_iter()
            .filter(|s| is_informative_lotus_scaffold(s))
            .collect(),
        np_score,
        np_probability: inspect.np_probability.filter(|p| p.is_finite()),
        descriptors: inspect.descriptors.unwrap_or_default(),
        stereo_tags: inspect.stereo_tags.unwrap_or_default(),
        num_atoms: inspect.num_atoms.unwrap_or(0),
        ..MoleculeRow::default()
    }
}

/// Merges database enrichment results and completes Pass-2 evidence, checks, and verdicts.
#[must_use]
pub fn finalize_pass2(
    mut batch: PreparedBatch,
    mut enrichment: EnrichmentOutcome,
) -> ImportOutcome {
    merge_enrichment(&mut batch.rows, &mut enrichment, &batch.connectivity_index);

    let unique_substituents = batch
        .rows
        .iter()
        .flat_map(|r| r.substituents_counts.keys())
        .collect::<HashSet<_>>()
        .len();

    for row in &mut batch.rows {
        let counts = count_evidence(&row.motif_hits);
        if row.error.is_none() {
            let evidence = assess_np_evidence_with_counts(
                &EvidenceInputs {
                    descriptors: &row.descriptors,
                    motif_hits: &row.motif_hits,
                    stereo_tags: &row.stereo_tags,
                    np_score: row.np_score,
                    dataset_context: &batch.dataset_context,
                    lotus_scaffolds: &row.lotus_scaffolds,
                    lotus_stereo_mismatch: row.lotus_stereo_mismatch,
                },
                counts,
            );
            row.np_label = evidence.np_label;
            row.ring_family = evidence.ring_family;
            row.motif_context = evidence.motif_context;
            let mut notes = evidence.evidence_notes;
            notes.push(evidence.motif_context.as_str().to_string());
            row.evidence_notes = notes;
            row.chemist_checks = run_checks(row);
        }
        row.verdict = row_verdict(row);
    }

    ImportOutcome {
        rows: batch.rows,
        motifs: batch.motifs,
        unique_inchikeys: batch.unique_inchikeys.len(),
        unique_substituents,
        endpoints: enrichment.endpoints,
        warnings: enrichment.warnings,
    }
}

fn build_connectivity_index(rows: &[MoleculeRow]) -> HashMap<String, Vec<usize>> {
    let mut map: HashMap<String, Vec<usize>> = HashMap::new();
    for (idx, row) in rows.iter().enumerate() {
        if let Some(key) = InChIKey14::from_inchikey(&row.inchikey) {
            map.entry(key.into_string()).or_default().push(idx);
        }
    }
    map
}

fn apply_lotus_summary(row: &mut MoleculeRow, mut summary: crate::model::SourceSummary) {
    let by_key = if summary.taxa_matched_inchikeys.is_empty() {
        &summary.matched_inchikeys
    } else {
        &summary.taxa_matched_inchikeys
    };
    let own_key = by_key
        .keys()
        .find(|ik| ik.eq_ignore_ascii_case(&row.inchikey))
        .cloned();
    row.lotus_stereo_mismatch = !by_key.is_empty() && !row.inchikey.is_empty() && own_key.is_none();
    if let Some(key) = own_key {
        // The exact structure is on record: its stereoisomers' records are not its own.
        summary.taxa = summary
            .taxa_matched_inchikeys
            .remove(&key)
            .unwrap_or_default();
        summary.compounds = summary.matched_inchikeys.remove(&key).unwrap_or_default();
    }
    row.lotus_taxa = summary.taxa.into_iter().collect();
    let with_taxa = &summary.compounds_with_taxa;
    row.lotus_compounds = summary
        .compounds
        .into_iter()
        .map(|qid| LotusCompound {
            has_taxa: with_taxa.contains(&qid),
            qid,
        })
        .collect();
}

fn apply_pubchem_summary(row: &mut MoleculeRow, summary: crate::model::SourceSummary) {
    row.pubchem_cids = summary.cids.into_iter().collect();
}

fn apply_summary_to_indices(
    rows: &mut [MoleculeRow],
    rest: &[usize],
    last_idx: usize,
    summary: crate::model::SourceSummary,
    apply: fn(&mut MoleculeRow, crate::model::SourceSummary),
) {
    for &idx in rest {
        if let Some(row) = rows.get_mut(idx) {
            apply(row, summary.clone());
        }
    }
    if let Some(row) = rows.get_mut(last_idx) {
        apply(row, summary);
    }
}

fn merge_enrichment(
    rows: &mut [MoleculeRow],
    outcome: &mut EnrichmentOutcome,
    connectivity_index: &HashMap<String, Vec<usize>>,
) {
    for row in rows.iter_mut() {
        let no_key = InChIKey14::from_inchikey(&row.inchikey).is_none();
        row.lotus_unchecked = no_key || outcome.enrichment.lotus.is_none();
        row.pubchem_unchecked = no_key || outcome.enrichment.pubchem.is_none();
    }
    let mut lotus = outcome.enrichment.lotus.take().unwrap_or_default();
    let mut pubchem = outcome.enrichment.pubchem.take().unwrap_or_default();
    for (connectivity, indices) in connectivity_index {
        let Some((&last_idx, rest)) = indices.split_last() else {
            continue;
        };
        if let Some(summary) = lotus.remove(connectivity) {
            apply_summary_to_indices(rows, rest, last_idx, summary, apply_lotus_summary);
        }
        if let Some(summary) = pubchem.remove(connectivity) {
            apply_summary_to_indices(rows, rest, last_idx, summary, apply_pubchem_summary);
        }
    }
}

fn compute_dataset_context(motif_summaries: &[MotifSummary], total: usize) -> DatasetMotifContext {
    DatasetMotifContext {
        motif_counts: motif_summaries
            .iter()
            .map(|motif| (motif.label.clone(), motif.count))
            .collect(),
        common_threshold: total.div_ceil(10).max(2),
    }
}

fn sorted_motifs(mut motifs: Vec<MotifSummary>) -> Vec<MotifSummary> {
    motifs.sort_by(|left, right| {
        right
            .count
            .cmp(&left.count)
            .then(left.source_class.cmp(&right.source_class))
            .then(left.kingdom.cmp(&right.kingdom))
            .then(left.kingdoms.len().cmp(&right.kingdoms.len()))
            .then(left.label.cmp(&right.label))
    });
    motifs
}

fn error_row(index: usize, label: String, smiles: String, error: String) -> MoleculeRow {
    MoleculeRow {
        index,
        label,
        smiles,
        np_label: "—".to_string(),
        verdict: Verdict::error(&error),
        error: Some(error),
        ..MoleculeRow::default()
    }
}
