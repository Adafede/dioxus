// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Line-by-line MGF block ingestion and retained raw text capping.

use std::collections::HashMap;
use std::hash::BuildHasher;

use mgf::{MgfBlock, MgfLineParser, MspLineParser};
use rustc_hash::FxHashMap;

use crate::adduct::parse::{HYDROGEN_MASS, adduct_charge, header_charge_value};
use crate::adduct::{
    AdductFamily, Polarity, effective_polarity, expected_precursor_mz_with_spec,
    normalize_adduct_label, resolve_adduct_mass_spec_cached,
};
use crate::mass::{SmilesInfo, exact_mass_from_formula_cached, smiles_info_cached};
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

#[derive(Debug)]
enum Parser {
    Mgf(MgfLineParser),
    Msp(MspLineParser),
}

impl Default for Parser {
    fn default() -> Self {
        Self::Mgf(MgfLineParser::new())
    }
}

/// Streaming MGF (or MSP, [`LineIngestor::msp`]) line ingestor with cached
/// formula, SMILES, and adduct lookups. Spectra read some other way, such as
/// from mzML, go through [`LineIngestor::feed_block`].
#[derive(Debug, Default)]
pub struct LineIngestor {
    parser: Parser,
    stats: PrecursorStats,
    smiles_cache: FxHashMap<String, Option<SmilesInfo>>,
    formula_cache: FxHashMap<String, Option<f64>>,
    adduct_cache: FxHashMap<String, Option<(f64, f64)>>,
    /// Reservoir of annotated spectra, one slot per sampled spectrum.
    fragment_slots: Vec<Vec<crate::FragmentPoint>>,
    /// Non-empty annotatable spectra seen so far.
    fragment_seen: usize,
}

impl LineIngestor {
    /// Creates an empty ingestor.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an empty ingestor that reads NIST MSP records.
    #[must_use]
    pub fn msp() -> Self {
        Self {
            parser: Parser::Msp(MspLineParser::new()),
            ..Self::default()
        }
    }

    /// Processes a single line, evaluating every block the parser completes.
    /// For MGF that is at `END IONS` or a following `BEGIN IONS` (the latter is
    /// also counted in [`PrecursorStats::unterminated_blocks`]).
    pub fn feed_line(&mut self, line: &str) {
        let block = match &mut self.parser {
            Parser::Mgf(parser) => parser.push_line(line),
            Parser::Msp(parser) => parser.push_line(line),
        };
        if let Some(block) = block {
            self.feed_block(&block);
        }
    }

    /// Evaluates one spectrum read by another reader.
    pub fn feed_block(&mut self, block: &MgfBlock) {
        if !block.terminated {
            self.stats.unterminated_blocks += 1;
        }
        record_block(
            &mut self.stats,
            block,
            &mut self.smiles_cache,
            &mut self.formula_cache,
            &mut self.adduct_cache,
        );
        if !block.header.is_ms1() {
            self.sample_fragments(block);
        }
    }

    /// Reservoir sampling over annotatable spectra that yield at least one
    /// unique even-electron fragment annotation: the first
    /// [`MAX_FRAGMENT_SPECTRA`](crate::MAX_FRAGMENT_SPECTRA) fill the slots,
    /// and each later one replaces a slot with probability `k / seen`.
    fn sample_fragments(&mut self, block: &MgfBlock) {
        if block.peaks.is_empty() {
            return;
        }
        let Some((ion, adduct)) =
            crate::fragment_fit::annotatable_ion_cached(block, &mut self.smiles_cache)
        else {
            return;
        };
        if self.fragment_slots.len() < crate::MAX_FRAGMENT_SPECTRA {
            let pts = crate::fragment_fit::annotate(block, &ion, &adduct);
            if !pts.is_empty() {
                self.fragment_seen += 1;
                self.fragment_slots.push(pts);
            }
        } else {
            let next_seen = self.fragment_seen + 1;
            let idx = crate::numeric::reservoir_index(next_seen);
            if idx < self.fragment_slots.len() {
                let pts = crate::fragment_fit::annotate(block, &ion, &adduct);
                if !pts.is_empty() {
                    self.fragment_seen = next_seen;
                    if let Some(slot) = self.fragment_slots.get_mut(idx) {
                        *slot = pts;
                    }
                }
            } else {
                self.fragment_seen = next_seen;
            }
        }
    }

    /// Consumes the ingestor and returns finalized [`PrecursorStats`].
    #[must_use]
    pub fn finish(mut self) -> PrecursorStats {
        if let Parser::Msp(parser) = &mut self.parser
            && let Some(block) = parser.finish()
        {
            self.feed_block(&block);
        }
        let mut stats = self.stats;
        let mut slots = self.fragment_slots;
        slots.retain(|points| !points.is_empty());
        slots.sort_by_key(|points| points.first().map_or(0, |p| p.spectrum));
        stats.fragment_spectra = slots.len();
        stats.fragment_points = slots.into_iter().flatten().collect();
        stats.finalize();
        stats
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
        if mgf::is_ions_marker(line, "END IONS") {
            on_block_line(u64::try_from(idx).unwrap_or(u64::MAX));
        }
    }
    ingestor.finish()
}

/// Largest tolerated disagreement between `EXACTMASS` (or `MOLECULEMASS`), `FORMULA`, and `SMILES`
/// monoisotopic masses before a record is reported as internally inconsistent.
const REFERENCE_MASS_TOLERANCE_DA: f64 = 1.0e-3;

fn positive(mass: Option<f64>) -> Option<f64> {
    mass.filter(|&m| m.is_finite() && m > 0.0)
}

// Precedence: EXACTMASS (or MOLECULEMASS), then FORMULA, then SMILES. Every
// available source is computed so that disagreement between them is reported
// instead of silently resolved by the precedence.
fn resolve_reference_mass<S: BuildHasher, S2: BuildHasher>(
    metrics: &mut PrecursorStats,
    block: &MgfBlock,
    smiles_cache: &mut HashMap<String, Option<SmilesInfo>, S>,
    formula_cache: &mut HashMap<String, Option<f64>, S2>,
) -> (Option<f64>, Option<SmilesInfo>) {
    let header = &block.header;
    let exact = positive(header.reference_mass());
    let formula = positive(
        header
            .formula
            .as_deref()
            .and_then(|f| exact_mass_from_formula_cached(f, formula_cache)),
    );
    let info = header
        .smiles
        .as_deref()
        .and_then(|s| smiles_info_cached(s, smiles_cache));
    let smiles = positive(info.and_then(|i| i.neutral_mass));
    let sources = [exact, formula, smiles];
    let (lo, hi) = sources
        .iter()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &m| {
            (lo.min(m), hi.max(m))
        });
    if hi - lo > REFERENCE_MASS_TOLERANCE_DA {
        let key = header
            .smiles
            .as_deref()
            .or(header.formula.as_deref())
            .unwrap_or("(no structure)")
            .trim()
            .to_owned();
        *metrics.reference_mass_conflicts.entry(key).or_insert(0) += 1;
    }
    (exact.or(formula).or(smiles), info)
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

// With no adduct the ion is taken to be the molecule brought to charge `z` by
// protons alone, `[M+nH]z+` or `[M-nH]z-`. A structure drawn with a net charge
// already carries part of it, so a quaternary ammonium at `1+` gains none.
fn proton_only_spec(
    pol: Polarity,
    charge: Option<&str>,
    smiles_info: Option<SmilesInfo>,
) -> (f64, f64) {
    let z = f64::from(header_charge_value(charge).unwrap_or(1));
    let drawn = f64::from(smiles_info.map_or(0, |info| info.net_charge));
    let protons = match pol {
        Polarity::Positive => z - drawn,
        Polarity::Negative => -z - drawn,
    };
    (1.0, protons * HYDROGEN_MASS)
}

pub(crate) fn record_block<S1: BuildHasher, S2: BuildHasher, S3: BuildHasher>(
    metrics: &mut PrecursorStats,
    block: &MgfBlock,
    smiles_cache: &mut HashMap<String, Option<SmilesInfo>, S1>,
    formula_cache: &mut HashMap<String, Option<f64>, S2>,
    adduct_cache: &mut HashMap<String, Option<(f64, f64)>, S3>,
) {
    let Some(observed) = block
        .header
        .effective_precursor_mz()
        .filter(|&mz| mz.is_finite() && mz > 0.0)
    else {
        metrics.record_skipped();
        return;
    };
    if block.header.is_ms1() {
        metrics.ms1_blocks_skipped += 1;
        metrics.record_skipped();
        return;
    }
    let (Some(ref_mass), smiles_info) =
        resolve_reference_mass(metrics, block, smiles_cache, formula_cache)
    else {
        record_missing_mass(metrics, block);
        return;
    };

    let raw_adduct = block.header.effective_adduct().unwrap_or("");
    let norm_adduct = normalize_adduct_label(raw_adduct);
    let charge = block.header.charge.as_deref();
    let ion_mode = block.header.ion_mode.as_deref();
    let pol = effective_polarity(Some(norm_adduct.as_ref()), charge, ion_mode);

    if let (Some(header_z), Some(adduct_z)) =
        (header_charge_value(charge), adduct_charge(raw_adduct))
        && header_z != adduct_z
    {
        metrics.record_skipped();
        let key = format!("{raw_adduct} | CHARGE={}", charge.unwrap_or("").trim());
        *metrics.charge_mismatches.entry(key).or_insert(0) += 1;
        return;
    }
    if raw_adduct.is_empty() && pol.is_none() {
        // Without an adduct or a polarity the ion is unknown: assuming M/z would
        // report a ~1 Da "error" for every protonated or deprotonated ion.
        metrics.record_skipped();
        metrics.unresolved_ionization += 1;
        return;
    }

    let adduct_spec = if raw_adduct.is_empty() {
        metrics.assumed_proton_adducts += 1;
        pol.map(|pol| proton_only_spec(pol, charge, smiles_info))
    } else {
        let Some(spec) = resolve_adduct_mass_spec_cached(raw_adduct, pol, charge, adduct_cache)
        else {
            record_unrecognized_adduct(metrics, raw_adduct);
            return;
        };
        if pol.is_none() {
            // `[M]` or `[M+FA]` alone does not say which way the ion is charged.
            metrics.record_skipped();
            metrics.unresolved_ionization += 1;
            return;
        }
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
