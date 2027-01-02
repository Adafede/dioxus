// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Bounded-memory streaming statistics and exact resistant regression for
//! spectral-library quality control.
//!
//! Every type accepts an unbounded stream of observations while holding a fixed
//! amount of state, allowing a browser tab or native CLI to summarise millions
//! of spectra:
//!
//! - [`RunningMoments`] — Welford online count, mean, variance, and RMS.
//! - [`QuantileSketch`] — merging t-digest (scale function `k_1`) with exact
//!   extremes, alternating merge sweeps, and angle-addition limit updates.
//! - [`Reservoir`] — Algorithm R uniform sample driven by a seeded `SplitMix64`
//!   generator for reproducible sampling.
//! - [`theil_sen()`] and [`huber_line`] — high-breakdown straight-line fits
//!   (with reusable [`RegressionWorkspace`] buffers) for mass calibration curves.
//!
//! # Mathematical Formulation & Stability
//!
//! - **Exact Theil–Sen** (`theil_sen`, `theil_sen_exact`): sorts points by `x`,
//!   counts dual-line inversions `d_j(tau) <= d_i(tau)` where
//!   `d_k(tau) = y_k - tau * x_k` using 106-bit `TwoSum` + FMA `TwoProd`
//!   arithmetic and a Fenwick tree over valid pairs
//!   `x_j - x_i > eps * max(|x_i|, |x_j|, 1)`. Sterbenz rounding brackets and
//!   a 65-bin ULP histogram (or bottom-up merge-sort pair extraction) resolve
//!   the exact IEEE-754 median slope to 0 ULPs in `O(n log^2 n)` expected time
//!   and `O(n)` heap space instead of materializing all `n(n - 1) / 2` slopes.
//! - **Merging t-digest** (`QuantileSketch`): maps quantile `q` through
//!   `k_1(q) = (delta / (2 * pi)) * arcsin(2q - 1)` with validated
//!   [`Compression`] in `[20, 10_000]` and [`Quantile`] in `[0, 1]`. Boundary
//!   steps use trigonometric angle addition rather than repeated `asin`/`sin`.
//!   `q = 0` and `q = 1` always return the exact tracked extremes.
//! - **Exact count conversion** (`count_to_f64`): preserves integers exactly
//!   through `2^53` via high/low 32-bit FMA splitting and saturates above it.
//!
//! # Complexity & Memory Layout
//!
//! - [`RunningMoments`]: `O(1)` time per push, `O(1)` space.
//! - [`QuantileSketch`]: `O(1)` amortized push, at most `~2 * delta` centroids.
//! - [`theil_sen_with_workspace`]: `O(n log^2 n)` time, `O(n)` reusable space.
//! - [`huber_line_with_workspace`]: `O(k * n)` time for `k` IRLS iterations,
//!   `O(n)` reusable space using linear-time `select_nth_unstable_by` medians.
//!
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
mod theil_sen;
mod types;

pub use moments::RunningMoments;
pub use regression::{
    LineFit, huber_line, huber_line_with_workspace, theil_sen, theil_sen_exact,
    theil_sen_with_workspace,
};
pub use reservoir::{Reservoir, SplitMix64};
pub use tdigest::QuantileSketch;
pub use types::{Compression, Quantile, RegressionWorkspace};

/// Converts a count into `f64`, exact through `2^53` and saturating above it.
#[must_use]
pub fn count_to_f64(count: u64) -> f64 {
    const MAX_EXACT_U64: u64 = 1_u64 << 53;
    let clamped = count.min(MAX_EXACT_U64);
    let hi = u32::try_from(clamped >> 32).unwrap_or(0);
    let lo = u32::try_from(clamped & u64::from(u32::MAX)).unwrap_or(0);
    f64::from(hi).mul_add(4_294_967_296.0, f64::from(lo))
}

pub(crate) fn usize_weight(len: usize) -> f64 {
    count_to_f64(u64::try_from(len).unwrap_or(u64::MAX))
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
