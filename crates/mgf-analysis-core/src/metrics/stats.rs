// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Streaming `PrecursorStats` summary state, reservoir sampling, and sorted queries.

use std::collections::BTreeMap;

use super::{
    ErrorBucket, HighErrorSmilesDetail, PlotPoint, SignedErrorSummary, SummaryTracker,
    WarningDetail,
};
use crate::numeric::reservoir_index;

/// Streaming precursor mass-error summary, compliance counts, warnings, and reservoirs.
#[derive(Clone, Debug, Default)]
pub struct PrecursorStats {
    /// Comparable spectra with valid precursor, reference mass, and adduct.
    pub spectra: usize,
    /// Total completed spectrum blocks seen.
    pub total_spectra: usize,
    /// Skipped spectrum blocks.
    pub skipped_spectra: usize,
    /// Spectra skipped due to unparsable SMILES.
    pub unparsed_smiles: usize,
    /// Per-SMILES warning details for unparsable SMILES.
    pub unparsed_smiles_warnings: BTreeMap<String, WarningDetail>,
    /// Minimum observed precursor `m/z`.
    pub observed_precursor_min: f64,
    /// Maximum observed precursor `m/z`.
    pub observed_precursor_max: f64,
    /// Mean observed precursor `m/z`.
    pub observed_precursor_mean: f64,
    /// Median observed precursor `m/z` (set by [`PrecursorStats::finalize`]).
    pub observed_precursor_median: f64,
    /// Mean absolute error (Da).
    pub abs_error_da_mean: f64,
    /// Median absolute error (Da), set by [`PrecursorStats::finalize`].
    pub abs_error_da_median: f64,
    /// RMS absolute error (Da).
    pub abs_error_da_rms: f64,
    /// Mean absolute error (ppm).
    pub abs_error_ppm_mean: f64,
    /// Median absolute error (ppm), set by [`PrecursorStats::finalize`].
    pub abs_error_ppm_median: f64,
    /// RMS absolute error (ppm).
    pub abs_error_ppm_rms: f64,
    /// Spectra with error `<= 0.1 mDa`.
    pub within_0_1_mda: usize,
    /// Spectra with error in `(0.1, 0.5] mDa`.
    pub within_0_5_mda: usize,
    /// Spectra with error in `(0.5, 1.0] mDa`.
    pub within_1_mda: usize,
    /// Spectra with error in `(1.0, 5.0] mDa`.
    pub within_5_mda: usize,
    /// Spectra with error `> 5.0 mDa`.
    pub above_5_mda: usize,
    /// Spectra with error `<= 0.5 ppm`.
    pub within_0_5_ppm: usize,
    /// Spectra with error in `(0.5, 1.0] ppm`.
    pub within_1_ppm: usize,
    /// Spectra with error in `(1.0, 5.0] ppm`.
    pub within_5_ppm: usize,
    /// Spectra with error in `(5.0, 10.0] ppm`.
    pub within_10_ppm: usize,
    /// Spectra with error `> 10.0 ppm`.
    pub above_10_ppm: usize,
    /// Reservoir-sampled absolute errors in Da.
    pub absolute_error_da_values: Vec<f64>,
    /// Reservoir-sampled absolute errors in ppm.
    pub absolute_error_ppm_values: Vec<f64>,
    pub(super) absolute_error_da_sample_seen: usize,
    pub(super) absolute_error_ppm_sample_seen: usize,
    /// Reservoir-sampled scatter points.
    pub plot_points: Vec<PlotPoint>,
    /// Annotated fragment peaks of a uniform sample of at most
    /// [`MAX_FRAGMENT_SPECTRA`](crate::MAX_FRAGMENT_SPECTRA) spectra with a
    /// known structure and adduct, in file order.
    pub fragment_points: Vec<crate::FragmentPoint>,
    /// Spectra that contributed to [`Self::fragment_points`].
    pub fragment_spectra: usize,
    pub(super) plot_point_stream_seen: usize,
    pub(super) observed_precursor_tracker: SummaryTracker,
    pub(super) abs_error_da_tracker: SummaryTracker,
    pub(super) abs_error_ppm_tracker: SummaryTracker,
    pub(super) signed_error_da_tracker: SummaryTracker,
    pub(super) signed_error_ppm_tracker: SummaryTracker,
    /// Signed error distribution in Da (set by [`PrecursorStats::finalize`]).
    pub signed_error_da: SignedErrorSummary,
    /// Signed error distribution in ppm (set by [`PrecursorStats::finalize`]).
    pub signed_error_ppm: SignedErrorSummary,
    /// Blocks closed by a following `BEGIN IONS` instead of `END IONS`
    /// (analysed, but reported because the file is malformed).
    pub unterminated_blocks: usize,
    /// `MSLEVEL=1` blocks, skipped because they carry no fragment spectrum.
    pub ms1_blocks_skipped: usize,
    /// Blocks skipped because `CHARGE` contradicts the adduct's own charge,
    /// keyed by `ADDUCT | CHARGE`.
    pub charge_mismatches: BTreeMap<String, usize>,
    /// Blocks skipped because neither the adduct nor a polarity (`CHARGE` sign,
    /// `IONMODE`) says which way the ion is charged.
    pub unresolved_ionization: usize,
    /// Blocks scored without an adduct, as `[M+zH]z+` or `[M-zH]z-` from the
    /// polarity (fewer protons where the SMILES itself is charged).
    pub assumed_proton_adducts: usize,
    /// Blocks whose `EXACTMASS`, `FORMULA`, and `SMILES` masses disagree by more
    /// than `1 mDa`, keyed by the SMILES (or formula) of the record.
    pub reference_mass_conflicts: BTreeMap<String, usize>,
    /// Unrecognized adduct counts keyed by raw `ADDUCT=` text.
    pub unrecognized_adducts: BTreeMap<String, usize>,
    /// Outliers exceeding `20 ppm` keyed by SMILES.
    pub high_error_smiles: BTreeMap<String, HighErrorSmilesDetail>,
    /// True when raw MGF retention hit `MAX_RAW_RETENTION_BYTES`.
    pub raw_retention_capped: bool,
}

fn sorted_counts(map: &BTreeMap<String, usize>) -> Vec<(&str, usize)> {
    let mut rows: Vec<_> = map.iter().map(|(k, &v)| (k.as_str(), v)).collect();
    rows.sort_by(|(first_key, first_cnt), (other_key, other_cnt)| {
        let count_ord = other_cnt.cmp(first_cnt);
        count_ord.then_with(|| first_key.cmp(other_key))
    });
    rows
}

pub(super) fn sample_into<T>(item: T, buf: &mut Vec<T>, seen: &mut usize, cap: usize) {
    *seen = seen.saturating_add(1);
    if buf.len() < cap {
        buf.push(item);
        return;
    }
    let slot = reservoir_index(*seen);
    if slot < cap
        && let Some(dest) = buf.get_mut(slot)
    {
        *dest = item;
    }
}

impl PrecursorStats {
    pub(crate) const fn record_skipped(&mut self) {
        self.total_spectra += 1;
        self.skipped_spectra += 1;
    }

    /// Computes the quantile-based summaries (medians, signed-error
    /// distributions) from the streaming sketches. Idempotent; called by
    /// [`crate::LineIngestor::finish`].
    pub fn finalize(&mut self) {
        self.observed_precursor_median = self.observed_precursor_tracker.median();
        self.abs_error_da_median = self.abs_error_da_tracker.median();
        self.abs_error_ppm_median = self.abs_error_ppm_tracker.median();
        self.signed_error_da = self.signed_error_da_tracker.signed_summary();
        self.signed_error_ppm = self.signed_error_ppm_tracker.signed_summary();
    }

    /// Charge mismatches sorted by count descending, then key ascending.
    #[must_use]
    pub fn sorted_charge_mismatches(&self) -> Vec<(&str, usize)> {
        sorted_counts(&self.charge_mismatches)
    }

    /// Reference-mass conflicts sorted by count descending, then key ascending.
    #[must_use]
    pub fn sorted_reference_mass_conflicts(&self) -> Vec<(&str, usize)> {
        sorted_counts(&self.reference_mass_conflicts)
    }

    /// Cumulative count for tolerance `bucket` (`Above*` returns tail count).
    #[must_use]
    pub const fn cumulative_bucket_count(&self, bucket: ErrorBucket) -> usize {
        match bucket {
            ErrorBucket::Within0_1Mda => self.within_0_1_mda,
            ErrorBucket::Within0_5Mda => self.within_0_1_mda + self.within_0_5_mda,
            ErrorBucket::Within1Mda => {
                self.within_0_1_mda + self.within_0_5_mda + self.within_1_mda
            }
            ErrorBucket::Within5Mda => {
                self.within_0_1_mda + self.within_0_5_mda + self.within_1_mda + self.within_5_mda
            }
            ErrorBucket::Above5Mda => self.above_5_mda,
            ErrorBucket::Within0_5Ppm => self.within_0_5_ppm,
            ErrorBucket::Within1Ppm => self.within_0_5_ppm + self.within_1_ppm,
            ErrorBucket::Within5Ppm => self.within_0_5_ppm + self.within_1_ppm + self.within_5_ppm,
            ErrorBucket::Within10Ppm => {
                self.within_0_5_ppm + self.within_1_ppm + self.within_5_ppm + self.within_10_ppm
            }
            ErrorBucket::Above10Ppm => self.above_10_ppm,
        }
    }

    /// Unparsable SMILES warnings sorted by count descending, then SMILES ascending.
    #[must_use]
    pub fn sorted_unparsed_warnings(&self) -> Vec<(&str, &WarningDetail)> {
        let mut rows: Vec<_> = self
            .unparsed_smiles_warnings
            .iter()
            .map(|(k, v)| (k.as_str(), v))
            .collect();
        rows.sort_by(|(first_key, first_val), (other_key, other_val)| {
            let count_ord = other_val.count.cmp(&first_val.count);
            count_ord.then_with(|| first_key.cmp(other_key))
        });
        rows
    }

    /// Unrecognized adducts sorted by count descending, then label ascending.
    #[must_use]
    pub fn sorted_unrecognized_adducts(&self) -> Vec<(&str, usize)> {
        sorted_counts(&self.unrecognized_adducts)
    }

    /// High-error SMILES sorted by worst Da error descending, count descending, then SMILES
    /// ascending.
    #[must_use]
    pub fn sorted_high_error_smiles(&self) -> Vec<(&str, &HighErrorSmilesDetail)> {
        let mut rows: Vec<_> = self
            .high_error_smiles
            .iter()
            .map(|(k, v)| (k.as_str(), v))
            .collect();
        rows.sort_by(|(first_key, first_val), (other_key, other_val)| {
            let other_da = other_val.max_abs_error_da;
            let ord = other_da.total_cmp(&first_val.max_abs_error_da);
            let cnt_ord = other_val.count.cmp(&first_val.count);
            ord.then(cnt_ord).then_with(|| first_key.cmp(other_key))
        });
        rows
    }
}
