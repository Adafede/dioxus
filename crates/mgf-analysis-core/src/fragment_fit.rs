// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Fragment recalibration from annotated peaks: `ppm error = a + b * m/z`.
//!
//! A spectrum whose structure (`FORMULA=`, else `SMILES=`) and singly charged
//! adduct are known has a precursor ion formula. Its most intense peaks are
//! annotated with [`ms::candidates`]; a peak explained by exactly one
//! even-electron sub-formula within [`SEARCH`] (20 ppm, 5 mDa floor) gives
//! one point: its `m/z` and its error against that formula.
//!
//! A Theil–Sen line through the points is cross-validated by spectrum: the
//! line is fitted on all but one fold of spectra and scored on the held-out
//! fold, so the reported "after" error is an estimate for spectra the fit has
//! not seen. Errors larger than the search window are not seen at all, and a
//! peak with two even-electron candidates is left out rather than guessed.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::str::FromStr;

use mgf::MgfBlock;
use ms::{Adduct, Formula, Tolerance};
use stats_core::{LineFit, RegressionWorkspace, theil_sen_with_workspace};

use crate::mass::{SmilesInfo, parse_smiles_info, smiles_info_cached};
use crate::precursor_fit::median;

/// Window used to find each peak's formula.
pub const SEARCH: Tolerance = Tolerance {
    ppm: 20.0,
    da: 0.005,
};
/// Most intense peaks annotated per spectrum.
pub const TOP_PEAKS: usize = 30;
/// Spectra annotated per file, which bounds the work in the browser.
///
/// When a file has more spectra with a structure and adduct, a uniform sample
/// of them is annotated (see `LineIngestor`), not the first ones.
pub const MAX_FRAGMENT_SPECTRA: usize = 2_000;
/// Smallest number of spectra per fold.
const MIN_SPECTRA_PER_FOLD: usize = 3;

/// One annotated fragment peak.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FragmentPoint {
    /// Index of the spectrum the peak belongs to.
    pub spectrum: usize,
    /// Observed `m/z`.
    pub mz: f64,
    /// `(observed − theoretical) / theoretical`, in ppm.
    pub ppm: f64,
}

fn neutral_formula(block: &MgfBlock) -> Option<Formula> {
    let header = &block.header;
    if let Some(formula) = header
        .formula
        .as_deref()
        .and_then(|f| Formula::from_str(f.trim()).ok())
    {
        return Some(formula);
    }
    parse_smiles_info(header.smiles.as_deref()?.trim()).and_then(|info| info.ms_formula)
}

fn neutral_formula_cached<S: BuildHasher>(
    block: &MgfBlock,
    smiles_cache: &mut HashMap<String, Option<SmilesInfo>, S>,
) -> Option<Formula> {
    let header = &block.header;
    if let Some(formula) = header
        .formula
        .as_deref()
        .and_then(|f| Formula::from_str(f.trim()).ok())
    {
        return Some(formula);
    }
    smiles_info_cached(header.smiles.as_deref()?, smiles_cache).and_then(|info| info.ms_formula)
}

/// Precursor ion formula and adduct of `block`, when its structure is known
/// and its adduct singly charged: the spectra whose peaks can be annotated.
#[must_use]
pub(crate) fn annotatable_ion(block: &MgfBlock) -> Option<(Formula, Adduct)> {
    let adduct = block
        .header
        .effective_adduct()
        .and_then(|a| Adduct::from_str(a).ok())
        .filter(|a| a.charge.abs() == 1)?;
    let ion = neutral_formula(block).and_then(|n| adduct.ion_formula(&n))?;
    Some((ion, adduct))
}

/// Cached variant of [`annotatable_ion`] reusing `smiles_cache`.
#[must_use]
pub(crate) fn annotatable_ion_cached<S: BuildHasher>(
    block: &MgfBlock,
    smiles_cache: &mut HashMap<String, Option<SmilesInfo>, S>,
) -> Option<(Formula, Adduct)> {
    let adduct = block
        .header
        .effective_adduct()
        .and_then(|a| Adduct::from_str(a).ok())
        .filter(|a| a.charge.abs() == 1)?;
    let ion = neutral_formula_cached(block, smiles_cache).and_then(|n| adduct.ion_formula(&n))?;
    Some((ion, adduct))
}

/// Annotated fragment points of `block`; empty when its structure, adduct or
/// charge is unknown or not singly charged.
#[must_use]
pub fn fragment_points(block: &MgfBlock) -> Vec<FragmentPoint> {
    annotatable_ion(block).map_or_else(Vec::new, |(ion, adduct)| annotate(block, &ion, &adduct))
}

/// Fragment points of `block` against the precursor ion formula `ion`.
pub(crate) fn annotate(block: &MgfBlock, ion: &Formula, adduct: &Adduct) -> Vec<FragmentPoint> {
    if block.peaks.is_empty() {
        return Vec::new();
    }
    let mut peaks: Vec<(f64, f64)> = block
        .peaks
        .iter()
        .map(|p| (p.mz, p.intensity.unwrap_or(0.0)))
        .collect();
    if peaks.len() > TOP_PEAKS {
        peaks.select_nth_unstable_by(TOP_PEAKS - 1, |a, b| b.1.total_cmp(&a.1));
        peaks.truncate(TOP_PEAKS);
    }
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mzs: Vec<f64> = peaks.into_iter().map(|(mz, _)| mz).collect();
    ms::unique_even_electron_peaks(ion, adduct.charge, &mzs, SEARCH)
        .into_iter()
        .map(|(mz, cand)| FragmentPoint {
            spectrum: block.index,
            mz,
            ppm: cand.ppm,
        })
        .collect()
}

/// Result of [`cross_validated_fragment_fit`].
#[derive(Clone, Debug, PartialEq)]
pub struct FragmentRecalibration {
    /// Line fitted on every point, to apply to the file.
    pub fit: LineFit,
    /// Annotated peaks used.
    pub points: usize,
    /// Spectra they come from.
    pub spectra: usize,
    /// Number of cross-validation folds.
    pub folds: usize,
    /// Median absolute fragment error before correction (ppm).
    pub before_median_abs_ppm: f64,
    /// Median absolute fragment error of held-out spectra after correction
    /// by a line fitted without them (ppm).
    pub held_out_median_abs_ppm: f64,
    /// Per finite input point, in input order: `(m/z, error before
    /// correction, held-out error after it)`, errors in ppm.
    pub residuals_ppm: Vec<(f64, f64, f64)>,
}

impl FragmentRecalibration {
    /// `mz` corrected by the fitted line.
    #[must_use]
    pub fn corrected_mz(&self, mz: f64) -> f64 {
        let ppm = self.fit.predict(mz);
        let corrected = mz / ppm.mul_add(1e-6, 1.0);
        if corrected.is_finite() && corrected > 0.0 {
            corrected
        } else {
            mz
        }
    }
}

/// Fits fragment ppm error against `m/z` with `folds`-fold cross-validation.
///
/// Grouped by spectrum (`spectrum % folds`, falling back to sorted spectrum
/// `rank % folds` when scan-cycle resonance such as Top-4 DDA leaves a fold
/// below three spectra).
///
/// Returns `None` with fewer than two folds, fewer than `folds * 3` spectra,
/// or a training set with a single `m/z`.
///
/// ```rust
/// use mgf_analysis_core::{FragmentPoint, cross_validated_fragment_fit};
///
/// // 4 ppm everywhere, measured on 20 spectra of 5 peaks each.
/// let points: Vec<FragmentPoint> = (0..100)
///     .map(|i| FragmentPoint {
///         spectrum: i / 5,
///         mz: 100.0 + 7.0 * f64::from(u32::try_from(i).unwrap_or(0)),
///         ppm: 4.0,
///     })
///     .collect();
/// let fit = cross_validated_fragment_fit(&points, 5).expect("enough spectra");
/// assert_eq!(fit.spectra, 20);
/// assert!((fit.before_median_abs_ppm - 4.0).abs() < 1e-9);
/// assert!(fit.held_out_median_abs_ppm < 1e-6);
/// assert!((fit.corrected_mz(500.002) - 500.0).abs() < 1e-6);
/// ```
#[must_use]
pub fn cross_validated_fragment_fit(
    points: &[FragmentPoint],
    folds: usize,
) -> Option<FragmentRecalibration> {
    let data: Vec<&FragmentPoint> = points
        .iter()
        .filter(|p| p.mz.is_finite() && p.ppm.is_finite())
        .collect();
    if folds < 2 {
        return None;
    }
    let mut spectra: Vec<usize> = data.iter().map(|p| p.spectrum).collect();
    spectra.sort_unstable();
    spectra.dedup();
    if spectra.len() < folds * MIN_SPECTRA_PER_FOLD {
        return None;
    }
    let use_rank_folds = (0..folds)
        .any(|fold| spectra.iter().filter(|s| *s % folds == fold).count() < MIN_SPECTRA_PER_FOLD);
    let fold_of = |p: &FragmentPoint| {
        if use_rank_folds {
            spectra.binary_search(&p.spectrum).unwrap_or(0) % folds
        } else {
            p.spectrum % folds
        }
    };
    let mut ws = RegressionWorkspace::with_capacity(data.len());
    let mut train = Vec::with_capacity(data.len());
    let mut lines = Vec::with_capacity(folds);
    for fold in 0..folds {
        train.clear();
        train.extend(
            data.iter()
                .filter(|p| fold_of(p) != fold)
                .map(|p| (p.mz, p.ppm)),
        );
        lines.push(theil_sen_with_workspace(&train, &mut ws)?);
    }
    let residuals_ppm: Vec<(f64, f64, f64)> = data
        .iter()
        .map(|p| {
            let after = lines
                .get(fold_of(p))
                .map_or(f64::NAN, |line| p.ppm - line.predict(p.mz));
            (p.mz, p.ppm, after)
        })
        .collect();
    let mut held_out: Vec<f64> = residuals_ppm.iter().map(|r| r.2.abs()).collect();
    train.clear();
    train.extend(data.iter().map(|p| (p.mz, p.ppm)));
    let mut before: Vec<f64> = data.iter().map(|p| p.ppm.abs()).collect();
    Some(FragmentRecalibration {
        fit: theil_sen_with_workspace(&train, &mut ws)?,
        points: data.len(),
        spectra: spectra.len(),
        folds,
        before_median_abs_ppm: median(&mut before),
        held_out_median_abs_ppm: median(&mut held_out),
        residuals_ppm,
    })
}
