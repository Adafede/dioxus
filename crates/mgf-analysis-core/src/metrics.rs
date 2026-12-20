// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Precursor error units, tolerance buckets, bounded-memory summary trackers, and detail types.

pub(crate) mod record;
pub(crate) mod stats;

use stats_core::{QuantileSketch, RunningMoments};

use crate::adduct::AdductFamily;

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

/// Bounded-memory tracker: t-digest quantiles plus Welford moments.
#[derive(Clone, Debug, Default)]
pub(crate) struct SummaryTracker {
    sketch: QuantileSketch,
    moments: RunningMoments,
}

impl SummaryTracker {
    pub(crate) fn push(&mut self, value: f64) {
        if !value.is_finite() {
            return;
        }
        self.sketch.push(value);
        self.moments.push(value);
    }

    #[must_use]
    pub(crate) fn median(&self) -> f64 {
        self.sketch.median().unwrap_or(0.0)
    }

    #[must_use]
    pub(crate) fn rms(&self) -> f64 {
        self.moments.rms()
    }

    #[must_use]
    pub(crate) fn signed_summary(&self) -> SignedErrorSummary {
        let qs = self.sketch.quantiles(&[0.05, 0.25, 0.5, 0.75, 0.95]);
        let at = |i: usize| qs.get(i).copied().flatten().unwrap_or(0.0);
        SignedErrorSummary {
            count: usize::try_from(self.moments.count()).unwrap_or(usize::MAX),
            mean: self.moments.mean(),
            std_dev: self.moments.std_dev(),
            std_error: self.moments.std_error(),
            median: at(2),
            robust_sigma: (at(3) - at(1)) / IQR_TO_SIGMA,
            q05: at(0),
            q95: at(4),
        }
    }
}

/// Interquartile range of a standard normal distribution (`2 x 0.674 49`).
const IQR_TO_SIGMA: f64 = 1.348_979_500_392_163_5;

/// Distribution of the signed precursor error (`observed - expected`).
///
/// The mean and median measure systematic calibration bias; `robust_sigma`
/// (interquartile range divided by `1.349`) measures spread without being
/// inflated by a few gross annotation errors the way `std_dev` is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SignedErrorSummary {
    /// Number of measurements.
    pub count: usize,
    /// Mean signed error (systematic bias).
    pub mean: f64,
    /// Sample standard deviation.
    pub std_dev: f64,
    /// Standard error of the mean (`std_dev / sqrt(count)`).
    pub std_error: f64,
    /// Median signed error (bias estimate that resists outliers).
    pub median: f64,
    /// Interquartile range expressed as a normal-equivalent sigma.
    pub robust_sigma: f64,
    /// 5th percentile.
    pub q05: f64,
    /// 95th percentile.
    pub q95: f64,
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

/// Aggregated outlier metadata for SMILES exceeding the `20 ppm` precursor-error
/// outlier threshold.
#[derive(Clone, Debug, PartialEq)]
pub struct HighErrorSmilesDetail {
    /// Occurrences above `20 ppm`.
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
