// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Precursor error units, tolerance buckets, dual-heap median tracker, and detail types.

pub(crate) mod record;
pub(crate) mod stats;

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::adduct::AdductFamily;
use crate::numeric::{OrderedF64, usize_to_f64};

pub(crate) const MDA_THRESHOLDS: [f64; 4] = [0.1, 0.5, 1.0, 5.0];
pub(crate) const PPM_THRESHOLDS: [f64; 4] = [0.5, 1.0, 5.0, 10.0];
pub(crate) const MAX_PLOT_POINTS: usize = 10_000;
pub(crate) const MAX_ECDF_POINTS: usize = 20_000;

/// Unit for precursor mass errors (`mDa` or `ppm`).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ErrorUnit {
    /// Absolute mass error in millidaltons.
    Mda,
    /// Relative mass error in parts per million.
    Ppm,
}

impl ErrorUnit {
    /// Display suffix (`"mDa"` or `"ppm"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mda => "mDa",
            Self::Ppm => "ppm",
        }
    }

    /// Reference compliance cutoffs for this unit.
    #[must_use]
    pub const fn plot_thresholds(self) -> &'static [f64] {
        match self {
            Self::Mda => &MDA_THRESHOLDS,
            Self::Ppm => &PPM_THRESHOLDS,
        }
    }
}

/// Tolerance compliance band for `mDa` and `ppm` error summaries.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ErrorBucket {
    /// `<= 0.1 mDa`.
    Within0_1Mda,
    /// `<= 0.5 mDa`.
    Within0_5Mda,
    /// `<= 1.0 mDa`.
    Within1Mda,
    /// `<= 5.0 mDa`.
    Within5Mda,
    /// `> 5.0 mDa`.
    Above5Mda,
    /// `<= 0.5 ppm`.
    Within0_5Ppm,
    /// `<= 1.0 ppm`.
    Within1Ppm,
    /// `<= 5.0 ppm`.
    Within5Ppm,
    /// `<= 10.0 ppm`.
    Within10Ppm,
    /// `> 10.0 ppm`.
    Above10Ppm,
}

impl ErrorBucket {
    /// All compliance buckets in display order.
    pub const ALL: [Self; 10] = [
        Self::Within0_1Mda,
        Self::Within0_5Mda,
        Self::Within1Mda,
        Self::Within5Mda,
        Self::Above5Mda,
        Self::Within0_5Ppm,
        Self::Within1Ppm,
        Self::Within5Ppm,
        Self::Within10Ppm,
        Self::Above10Ppm,
    ];

    /// Display label for compliance tiles.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Within0_1Mda => "≤ 0.1 mDa",
            Self::Within0_5Mda => "≤ 0.5 mDa",
            Self::Within1Mda => "≤ 1.0 mDa",
            Self::Within5Mda => "≤ 5.0 mDa",
            Self::Above5Mda => "> 5.0 mDa",
            Self::Within0_5Ppm => "≤ 0.5 ppm",
            Self::Within1Ppm => "≤ 1.0 ppm",
            Self::Within5Ppm => "≤ 5.0 ppm",
            Self::Within10Ppm => "≤ 10.0 ppm",
            Self::Above10Ppm => "> 10.0 ppm",
        }
    }

    /// Palette severity tier in `0..=4`.
    #[must_use]
    pub const fn severity_level(self) -> usize {
        match self {
            Self::Within0_1Mda | Self::Within0_5Ppm => 0,
            Self::Within0_5Mda | Self::Within1Ppm => 1,
            Self::Within1Mda | Self::Within5Ppm => 2,
            Self::Within5Mda | Self::Within10Ppm => 3,
            Self::Above5Mda | Self::Above10Ppm => 4,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct MedianTracker {
    lo: BinaryHeap<OrderedF64>,
    hi: BinaryHeap<Reverse<OrderedF64>>,
    n: usize,
    mean_sq: f64,
}

impl MedianTracker {
    pub(crate) fn push(&mut self, value: f64) {
        if !value.is_finite() {
            return;
        }
        self.n += 1;
        let denom = usize_to_f64(self.n);
        self.mean_sq += value.mul_add(value, -self.mean_sq) / denom;

        if self.lo.peek().is_none_or(|top| value <= top.0) {
            self.lo.push(OrderedF64(value));
        } else {
            self.hi.push(Reverse(OrderedF64(value)));
        }

        if self.lo.len() > self.hi.len() + 1 {
            if let Some(moved) = self.lo.pop() {
                self.hi.push(Reverse(moved));
            }
        } else if self.hi.len() > self.lo.len()
            && let Some(Reverse(moved)) = self.hi.pop()
        {
            self.lo.push(moved);
        }
    }

    #[must_use]
    pub(crate) fn median(&self) -> f64 {
        if self.lo.is_empty() && self.hi.is_empty() {
            return 0.0;
        }
        let lo_val = self.lo.peek().map_or(0.0, |v| v.0);
        if self.lo.len() > self.hi.len() {
            lo_val
        } else {
            let hi_val = self.hi.peek().map_or(0.0, |v| v.0.0);
            lo_val.midpoint(hi_val)
        }
    }

    #[must_use]
    pub(crate) fn rms(&self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            self.mean_sq.max(0.0).sqrt()
        }
    }
}

/// Sampled spectrum point used for scatter plots and recalibration previews.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlotPoint {
    /// Adduct family classification.
    pub adduct_family: AdductFamily,
    /// Observed precursor `m/z` from header.
    pub pepmass_header: f64,
    /// Closest MS2 precursor peak `m/z`, if matched.
    pub ms2_precursor_peak: Option<f64>,
    /// Signed mass error in Da (`observed - expected`).
    pub signed_error_da: f64,
    /// Signed mass error in ppm.
    pub signed_error_ppm: f64,
    /// Theoretical precursor `m/z`.
    pub expected_mass: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ErrorMeasurement<'a> {
    pub(crate) abs_error_da: f64,
    pub(crate) abs_ppm: f64,
    pub(crate) adduct_family: AdductFamily,
    pub(crate) ppm_error: f64,
    pub(crate) signed_error_da: f64,
    pub(crate) pepmass_header: f64,
    pub(crate) ms2_precursor_peak: Option<f64>,
    pub(crate) smiles: Option<&'a str>,
    pub(crate) calculated_mass: Option<f64>,
    pub(crate) expected_mass: Option<f64>,
    pub(crate) adduct: Option<&'a str>,
    pub(crate) formula: Option<&'a str>,
}

/// Aggregated count and optional formula for an unparsable SMILES string.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WarningDetail {
    /// Number of skipped spectra with this SMILES.
    pub count: usize,
    /// First non-empty `FORMULA=` observed with this SMILES.
    pub formula: Option<String>,
}

/// Aggregated outlier metadata for SMILES exceeding `0.01 Da` precursor error.
#[derive(Clone, Debug, PartialEq)]
pub struct HighErrorSmilesDetail {
    /// Occurrences above `0.01 Da`.
    pub count: usize,
    /// Neutral monoisotopic mass (Da).
    pub calculated_mass: Option<f64>,
    /// Expected ionized precursor `m/z`.
    pub expected_mass: Option<f64>,
    /// Adduct label associated with the worst error.
    pub adduct: Option<String>,
    /// Formula string if present.
    pub formula: Option<String>,
    /// Maximum observed absolute error (Da).
    pub max_abs_error_da: f64,
    /// Absolute error (ppm) at the worst occurrence.
    pub max_abs_error_ppm: Option<f64>,
    /// Observed precursor `m/z` at the worst occurrence.
    pub observed_precursor_mz: Option<f64>,
}
