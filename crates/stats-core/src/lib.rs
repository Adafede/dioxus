// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Bounded-memory streaming statistics for spectral-library quality control.
//!
//! Every type here accepts an unbounded stream of observations while holding a
//! fixed amount of state, so a browser tab can summarise millions of spectra:
//!
//! - [`RunningMoments`] — Welford count, mean, variance, and RMS.
//! - [`QuantileSketch`] — merging t-digest (scale function `k1`) for medians,
//!   quartiles, and tail quantiles with relative error concentrated in the
//!   middle of the distribution and exact extremes.
//! - [`Reservoir`] — Algorithm R uniform sample driven by a seeded `SplitMix64`
//!   generator, so two runs over one file draw the same sample.
//! - [`theil_sen`] and [`huber_line`] — resistant straight-line fits for mass
//!   calibration curves (error against `m/z`).
//!
//! # Example
//!
//! ```rust
//! use stats_core::{QuantileSketch, RunningMoments};
//!
//! let mut sketch = QuantileSketch::new();
//! let mut moments = RunningMoments::default();
//! for v in 1..=101 {
//!     let x = f64::from(v);
//!     sketch.push(x);
//!     moments.push(x);
//! }
//! assert!((sketch.quantile(0.5).unwrap_or(f64::NAN) - 51.0).abs() < 1e-9);
//! assert!((moments.mean() - 51.0).abs() < 1e-12);
//! ```

#![warn(missing_docs)]

mod moments;
mod regression;
mod reservoir;
mod tdigest;

pub use moments::RunningMoments;
pub use regression::{LineFit, huber_line, theil_sen};
pub use reservoir::{Reservoir, SplitMix64};
pub use tdigest::QuantileSketch;

/// Converts a count into `f64`, saturating above `u32::MAX` (exact below it).
#[must_use]
pub fn count_to_f64(count: u64) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

pub(crate) fn usize_weight(len: usize) -> f64 {
    f64::from(u32::try_from(len).unwrap_or(u32::MAX))
}

// Centroid budget for a compression already clamped to `[20, 10_000]`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "callers clamp `compression` to [20, 10_000], so ceil() fits a usize exactly"
)]
pub(crate) const fn moments_cap(compression: f64) -> usize {
    compression.ceil().clamp(20.0, 10_000.0) as usize
}

#[cfg(test)]
mod tests;
