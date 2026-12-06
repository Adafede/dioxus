// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Pure-Rust Ertl natural-product-likeness scoring using unfolded radius-2
//! Morgan fingerprints.
//!
//! # Model Contract and Folded Error Bounds
//!
//! The runtime model table (`np_model.bin`) stores sorted little-endian
//! `(u32, f32)` pairs pre-folded modulo [`N_MODEL_BITS`] (`2^20 = 1_048_576`),
//! with 235,095 populated buckets (occupancy `p = 235_095 / 1_048_576 ≈ 0.2242`,
//! Poisson load `λ = -ln(1 - p) ≈ 0.2539`, ~2.7% of all buckets and ~12.2% of
//! occupied buckets subject to collision summing in the pre-built table).
//!
//! Scoring via [`NpModel::score_smiles`] defaults to [`NpScoringMode::CountWeighted`]
//! over `chematic`'s unfolded radius-2 Morgan counts (`sparse_counts`), weighting
//! each fragment by multiplicity per Ertl, Roggo & Schuffenhauer (2008). Callers
//! requiring `RDKit` `Contrib/NP_Score` unweighted bit-presence scoring can select
//! [`NpScoringMode::DistinctBits`] explicitly via [`NpModel::score_smiles_with_mode`].

use crate::error::SmellfishError;
use crate::model::NpScore;

/// Folding modulus (`2^20`) used by the precomputed `np_model.bin` lookup table.
pub const N_MODEL_BITS: u32 = 1_048_576;

/// Fragment-contribution weighting convention for Ertl NP-likeness scoring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NpScoringMode {
    /// Weight each fragment environment by its occurrence multiplicity (Ertl et al., 2008).
    #[default]
    CountWeighted,
    /// Weight each distinct fragment environment once regardless of multiplicity (`RDKit` `npscorer.py`).
    DistinctBits,
}

/// Pre-folded Ertl natural-product-likeness fragment contribution table.
#[derive(Clone, Debug, PartialEq)]
pub struct NpModel {
    keys: Vec<u32>,
    scores: Vec<f32>,
}

impl NpModel {
    /// Parses a sorted little-endian `(u32, f32)` model table (`np_model.bin`).
    ///
    /// # Errors
    ///
    /// Returns [`SmellfishError::InvalidNpModel`] if `bytes` is empty, not a
    /// multiple of 8 bytes, out of `[0, N_MODEL_BITS)` range, unsorted/duplicate,
    /// or contains non-finite scores.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SmellfishError> {
        if bytes.is_empty() || !bytes.len().is_multiple_of(8) {
            return Err(SmellfishError::InvalidNpModel(
                "byte length must be a non-zero multiple of 8",
            ));
        }
        let count = bytes.len() / 8;
        let mut keys = Vec::with_capacity(count);
        let mut scores = Vec::with_capacity(count);
        let mut prev_key: Option<u32> = None;

        for &[k0, k1, k2, k3, s0, s1, s2, s3] in bytes.as_chunks::<8>().0 {
            let key = u32::from_le_bytes([k0, k1, k2, k3]);
            let score = f32::from_le_bytes([s0, s1, s2, s3]);
            if key >= N_MODEL_BITS {
                return Err(SmellfishError::InvalidNpModel(
                    "bucket key exceeds N_MODEL_BITS",
                ));
            }
            if !score.is_finite() {
                return Err(SmellfishError::InvalidNpModel("non-finite fragment score"));
            }
            if let Some(prev) = prev_key
                && key <= prev
            {
                return Err(SmellfishError::InvalidNpModel(
                    "keys must be strictly ascending",
                ));
            }
            prev_key = Some(key);
            keys.push(key);
            scores.push(score);
        }

        Ok(Self { keys, scores })
    }

    /// Number of fragment buckets in the loaded model.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.keys.len()
    }

    /// Returns `true` when the model contains no entries.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Computes count-weighted Ertl NP-likeness from unfolded Morgan `(raw_id, count)` pairs.
    ///
    /// Returns `None` if `heavy_atoms == 0` or the model is empty.
    #[must_use]
    pub fn score_counts(
        &self,
        counts: impl IntoIterator<Item = (u32, u32)>,
        heavy_atoms: usize,
    ) -> Option<NpScore> {
        self.score_counts_with_mode(counts, heavy_atoms, NpScoringMode::CountWeighted)
    }

    /// Computes Ertl NP-likeness from unfolded Morgan `(raw_id, count)` pairs under `mode`.
    ///
    /// Returns `None` if `heavy_atoms == 0` or the model is empty.
    #[must_use]
    pub fn score_counts_with_mode(
        &self,
        counts: impl IntoIterator<Item = (u32, u32)>,
        heavy_atoms: usize,
        mode: NpScoringMode,
    ) -> Option<NpScore> {
        if heavy_atoms == 0 || self.keys.is_empty() {
            return None;
        }
        let mut raw_score = 0.0_f64;
        let mut matched_count = 0_u64;
        let mut total_count = 0_u64;

        for (raw_id, mult) in counts {
            if mult == 0 {
                continue;
            }
            let effective_mult = match mode {
                NpScoringMode::CountWeighted => mult,
                NpScoringMode::DistinctBits => 1,
            };
            let mult_u64 = u64::from(effective_mult);
            total_count = total_count.saturating_add(mult_u64);
            let bucket = raw_id % N_MODEL_BITS;
            if let Ok(idx) = self.keys.binary_search(&bucket)
                && let Some(&contrib) = self.scores.get(idx)
            {
                raw_score += f64::from(contrib) * f64::from(effective_mult);
                matched_count = matched_count.saturating_add(mult_u64);
            }
        }

        let heavy_f64 = f64::from(u32::try_from(heavy_atoms).unwrap_or(u32::MAX));
        let score = compress_ertl_score(raw_score / heavy_f64);
        let confidence = if total_count > 0 {
            u64_ratio(matched_count, total_count)
        } else {
            0.0
        };
        Some(NpScore { score, confidence })
    }

    /// Parses `smiles`, extracts unfolded radius-2 `RDKit` Morgan counts, and scores NP-likeness
    /// using [`NpScoringMode::CountWeighted`].
    ///
    /// # Errors
    ///
    /// Returns [`SmellfishError::InvalidSmiles`] if SMILES parsing fails or has no
    /// heavy atoms, or [`SmellfishError::NpScoringFailed`] if Morgan fingerprint
    /// preprocessing fails.
    pub fn score_smiles(&self, smiles: &str) -> Result<NpScore, SmellfishError> {
        self.score_smiles_with_mode(smiles, NpScoringMode::CountWeighted)
    }

    /// Parses `smiles`, extracts unfolded radius-2 `RDKit` Morgan counts, and scores NP-likeness
    /// under `mode`.
    ///
    /// # Errors
    ///
    /// Returns [`SmellfishError::InvalidSmiles`] if SMILES parsing fails or has no
    /// heavy atoms, or [`SmellfishError::NpScoringFailed`] if Morgan fingerprint
    /// preprocessing fails.
    pub fn score_smiles_with_mode(
        &self,
        smiles: &str,
        mode: NpScoringMode,
    ) -> Result<NpScore, SmellfishError> {
        let trimmed = smiles.trim();
        if trimmed.is_empty() {
            return Err(SmellfishError::InvalidSmiles("empty SMILES".to_string()));
        }
        let mol = chematic::smiles::parse(trimmed)
            .map_err(|err| SmellfishError::InvalidSmiles(format!("{err:?}")))?;
        let heavy_atoms = mol
            .atoms()
            .filter(|(_, atom)| atom.element.atomic_number() > 1)
            .count();
        if heavy_atoms == 0 {
            return Err(SmellfishError::InvalidSmiles(
                "molecule has no heavy atoms".to_string(),
            ));
        }
        let fp = chematic::fp::rdkit_morgan_ecfp4_experimental(&mol)
            .map_err(|err| SmellfishError::NpScoringFailed(err.to_string()))?;
        self.score_counts_with_mode(fp.sparse_counts, heavy_atoms, mode)
            .ok_or_else(|| SmellfishError::NpScoringFailed("Ertl NP model is empty".to_string()))
    }
}

fn compress_ertl_score(score: f64) -> f64 {
    if score > 4.0 {
        4.0 + (score - 4.0 + 1.0).log10()
    } else if score < -4.0 {
        -4.0 - (-4.0 - score + 1.0).log10()
    } else {
        score
    }
}

fn u64_ratio(numerator: u64, denominator: u64) -> f64 {
    let shift = 64u32
        .saturating_sub(denominator.leading_zeros())
        .saturating_sub(32);
    let n_scaled = u32::try_from(numerator >> shift).unwrap_or(u32::MAX);
    let d_scaled = u32::try_from((denominator >> shift).max(1)).unwrap_or(u32::MAX);
    f64::from(n_scaled) / f64::from(d_scaled)
}
