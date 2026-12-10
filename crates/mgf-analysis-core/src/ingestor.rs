// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Line-by-line MGF block ingestion and retained raw text capping.

use std::collections::HashMap;
use std::hash::BuildHasher;

use mgf::{MgfBlock, MgfLineParser, is_ions_marker};

use crate::adduct::{
    AdductFamily, effective_polarity, expected_precursor_mz_with_spec, normalize_adduct_label,
    resolve_adduct_mass_spec_cached,
};
use crate::mass::{exact_mass_from_formula_cached, exact_mass_from_smiles_cached};
use crate::metrics::stats::PrecursorStats;
use crate::metrics::{ErrorMeasurement, WarningDetail};
use crate::numeric::da_to_ppm;
use crate::recalibration::parsing::closest_ms2_precursor_mz;

/// Maximum raw MGF bytes retained in memory for recalibrated export (`64 MiB`).
pub const MAX_RAW_RETENTION_BYTES: usize = 64 * 1024 * 1024;

/// Appends `line` + `\n` to `raw_content`, clearing and capping permanently once `max_bytes`
/// would be exceeded.
pub fn append_retained_line(
    raw_content: &mut String,
    raw_retention_capped: &mut bool,
    line: &str,
    max_bytes: usize,
) {
    if *raw_retention_capped {
        return;
    }
    let line_bytes = line.len().saturating_add(1);
    let needed = raw_content.len().saturating_add(line_bytes);
    if needed > max_bytes {
        raw_content.clear();
        raw_content.shrink_to_fit();
        *raw_retention_capped = true;
    } else {
        raw_content.push_str(line);
        raw_content.push('\n');
    }
}

/// Streaming MGF line ingestor with cached formula, SMILES, and adduct lookups.
#[derive(Debug, Default)]
pub struct LineIngestor {
    parser: MgfLineParser,
    stats: PrecursorStats,
    smiles_cache: HashMap<String, Option<f64>>,
    formula_cache: HashMap<String, Option<f64>>,
    adduct_cache: HashMap<String, Option<(f64, f64)>>,
}

impl LineIngestor {
    /// Creates an empty ingestor.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Processes a single MGF line, evaluating each completed `END IONS` block.
    pub fn feed_line(&mut self, line: &str) {
        if let Some(block) = self.parser.push_line(line)
            && is_ions_marker(line, "END IONS")
        {
            record_block(
                &mut self.stats,
                &block,
                &mut self.smiles_cache,
                &mut self.formula_cache,
                &mut self.adduct_cache,
            );
        }
    }

    /// Consumes the ingestor and returns accumulated [`PrecursorStats`].
    #[must_use]
    pub fn finish(self) -> PrecursorStats {
        self.stats
    }
}

#[cfg(test)]
pub(crate) fn ingest_lines<'a>(
    lines: impl Iterator<Item = &'a str>,
    mut on_block_line: impl FnMut(u64),
) -> PrecursorStats {
    let mut ingestor = LineIngestor::new();
    for (idx, line) in lines.enumerate() {
        ingestor.feed_line(line);
        if is_ions_marker(line, "END IONS") {
            on_block_line(u64::try_from(idx).unwrap_or(u64::MAX));
        }
    }
    ingestor.finish()
}

fn resolve_reference_mass<S: BuildHasher>(
    block: &MgfBlock,
    smiles_cache: &mut HashMap<String, Option<f64>, S>,
    formula_cache: &mut HashMap<String, Option<f64>, S>,
) -> Option<f64> {
    block
        .header
        .reference_mass()
        .or_else(|| {
            block
                .header
                .formula
                .as_deref()
                .and_then(|f| exact_mass_from_formula_cached(f, formula_cache))
        })
        .or_else(|| {
            block
                .header
                .smiles
                .as_deref()
                .and_then(|s| exact_mass_from_smiles_cached(s, smiles_cache))
        })
        .filter(|&m| m.is_finite() && m > 0.0)
}

fn record_missing_mass(metrics: &mut PrecursorStats, block: &MgfBlock) {
    metrics.record_skipped();
    let Some(smiles) = block
        .header
        .smiles
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return;
    };
    metrics.unparsed_smiles += 1;
    if let Some(warn) = metrics.unparsed_smiles_warnings.get_mut(smiles) {
        warn.count = warn.count.saturating_add(1);
        if warn.formula.is_none() {
            warn.formula.clone_from(&block.header.formula);
        }
    } else {
        metrics.unparsed_smiles_warnings.insert(
            smiles.to_owned(),
            WarningDetail {
                count: 1,
                formula: block.header.formula.clone(),
            },
        );
    }
}

fn record_unrecognized_adduct(metrics: &mut PrecursorStats, raw_adduct: &str) {
    metrics.record_skipped();
    *metrics
        .unrecognized_adducts
        .entry(raw_adduct.to_owned())
        .or_insert(0) += 1;
}

pub(crate) fn record_block<S: BuildHasher>(
    metrics: &mut PrecursorStats,
    block: &MgfBlock,
    smiles_cache: &mut HashMap<String, Option<f64>, S>,
    formula_cache: &mut HashMap<String, Option<f64>, S>,
    adduct_cache: &mut HashMap<String, Option<(f64, f64)>, S>,
) {
    let Some(observed) = block
        .header
        .effective_precursor_mz()
        .filter(|&mz| mz.is_finite() && mz > 0.0)
    else {
        metrics.record_skipped();
        return;
    };
    let Some(ref_mass) = resolve_reference_mass(block, smiles_cache, formula_cache) else {
        record_missing_mass(metrics, block);
        return;
    };

    let raw_adduct = block.header.adduct.as_deref().unwrap_or("").trim();
    let norm_adduct = normalize_adduct_label(raw_adduct);
    let charge = block.header.charge.as_deref();
    let ion_mode = block.header.ion_mode.as_deref();
    let pol = effective_polarity(Some(norm_adduct.as_ref()), charge, ion_mode);

    let adduct_spec = if raw_adduct.is_empty() {
        None
    } else {
        let Some(spec) = resolve_adduct_mass_spec_cached(raw_adduct, pol, charge, adduct_cache)
        else {
            record_unrecognized_adduct(metrics, raw_adduct);
            return;
        };
        Some(spec)
    };

    let expected = expected_precursor_mz_with_spec(
        ref_mass,
        adduct_spec,
        Some(norm_adduct.as_ref()),
        charge,
        ion_mode,
    );
    if !expected.is_finite() || expected <= 0.0 {
        metrics.record_skipped();
        return;
    }

    let err_da = observed - expected;
    let err_ppm = da_to_ppm(err_da, expected);
    let ms2_peak = closest_ms2_precursor_mz(block.peaks.iter().map(|p| p.mz), observed);
    let adduct_opt = (!raw_adduct.is_empty()).then_some(norm_adduct.as_ref());

    metrics.record_error(ErrorMeasurement {
        abs_error_da: err_da.abs(),
        abs_ppm: err_ppm.abs(),
        adduct_family: AdductFamily::from_label(norm_adduct.as_ref()),
        ppm_error: err_ppm,
        signed_error_da: err_da,
        pepmass_header: observed,
        ms2_precursor_peak: ms2_peak,
        smiles: block.header.smiles.as_deref(),
        calculated_mass: Some(ref_mass),
        expected_mass: Some(expected),
        adduct: adduct_opt,
        formula: block.header.formula.as_deref(),
    });
}
