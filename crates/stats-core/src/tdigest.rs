// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Merging t-digest quantile sketch (Dunning & Ertl, 2019), scale function `k1`.
//!
//! # Mathematical Formulation
//!
//! Quantile positions map through `k_1(q) = (delta / (2 * pi)) * asin(2q - 1)`.
//! During `flush()`, cluster limits advance via the trigonometric angle-addition
//! identity `sin(theta + step) = sin(theta) * cos(step) + cos(theta) * sin(step)`
//! (`step = 2 * pi / delta`), avoiding per-centroid `asin`/`sin` calls.
//! Merge sweeps alternate left-to-right and right-to-left across flushes to
//! suppress directional drift while keeping exact tracked extremes (`q = 0`
//! and `q = 1`) and exact linear sample quantiles under unit weights.

use std::f64::consts::PI;

use crate::types::Compression;

const BUFFER_FACTOR: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Centroid {
    mean: f64,
    weight: f64,
}

/// Bounded-memory streaming quantile estimator.
///
/// Holds at most about `2 x compression` centroids plus an insertion buffer,
/// independent of how many values are pushed. Extremes (`q = 0` and `q = 1`)
/// are exact; quantiles between them are interpolated continuously between
/// centroid centres and extremes. With fewer values than the buffer holds,
/// every centroid has weight one and quantiles equal the linear-interpolation
/// sample quantiles.
#[derive(Clone, Debug, PartialEq)]
pub struct QuantileSketch {
    compression: f64,
    cos_step: f64,
    sin_step: f64,
    centroids: Vec<Centroid>,
    merge_scratch: Vec<Centroid>,
    buffer: Vec<f64>,
    buffer_cap: usize,
    total_weight: f64,
    min: f64,
    max: f64,
    all_unit_weights: bool,
    merge_forward: bool,
}

impl Default for QuantileSketch {
    fn default() -> Self {
        Self::new()
    }
}

/// Upper quantile limit `q_limit = k1^{-1}(k1(q_left) + 1)` via angle addition.
///
/// With `k1(q) = (delta / (2*pi)) * asin(2q - 1)`, incrementing `k1` by `1`
/// rotates `theta = asin(2q - 1)` by `step = 2*pi / delta`. When
/// `sin(theta) >= cos(step)`, `theta + step >= pi/2` and the limit saturates
/// at `1.0`.
#[inline]
fn next_q_limit(q_left: f64, cos_step: f64, sin_step: f64) -> f64 {
    let sin_t = 2.0_f64.mul_add(q_left.clamp(0.0, 1.0), -1.0);
    if sin_t >= cos_step {
        return 1.0;
    }
    let cos_t = sin_t.mul_add(-sin_t, 1.0).max(0.0).sqrt();
    let sin_next = sin_t.mul_add(cos_step, cos_t * sin_step);
    sin_next.mul_add(0.5, 0.5).clamp(0.0, 1.0)
}

#[inline]
fn merge_pair(current: &mut Centroid, next: Centroid) {
    let weight = current.weight + next.weight;
    current.mean += (next.mean - current.mean) * next.weight / weight;
    current.weight = weight;
}

impl QuantileSketch {
    /// Creates a sketch with the default compression (`200`).
    #[must_use]
    pub fn new() -> Self {
        Self::with_compression(Compression::DEFAULT_VALUE)
    }

    /// Creates a sketch with `compression` clamped to `[20, 10_000]`.
    #[must_use]
    pub fn with_compression(compression: f64) -> Self {
        let compression = Compression::new(compression).get();
        let step = 2.0 * PI / compression;
        let buffer_cap = crate::moments_cap(compression).saturating_mul(BUFFER_FACTOR);
        Self {
            compression,
            cos_step: step.cos(),
            sin_step: step.sin(),
            centroids: Vec::new(),
            merge_scratch: Vec::new(),
            buffer: Vec::with_capacity(buffer_cap.min(4_096)),
            buffer_cap,
            total_weight: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            all_unit_weights: true,
            merge_forward: true,
        }
    }

    /// Adds one finite value; non-finite values are ignored.
    pub fn push(&mut self, value: f64) {
        if !value.is_finite() {
            return;
        }
        self.min = self.min.min(value);
        self.max = self.max.max(value);
        self.buffer.push(value);
        if self.buffer.len() >= self.buffer_cap {
            self.flush();
        }
    }

    /// Number of values pushed so far.
    #[must_use]
    pub fn count(&self) -> f64 {
        self.total_weight + crate::usize_weight(self.buffer.len())
    }

    /// Smallest value seen, if any.
    #[must_use]
    pub fn min(&self) -> Option<f64> {
        self.min.is_finite().then_some(self.min)
    }

    /// Largest value seen, if any.
    #[must_use]
    pub fn max(&self) -> Option<f64> {
        self.max.is_finite().then_some(self.max)
    }

    /// Number of retained centroids after flushing the buffer (memory footprint).
    #[must_use]
    pub fn centroid_count(&self) -> usize {
        if self.buffer.is_empty() {
            return self.centroids.len();
        }
        let mut clone = self.clone();
        clone.flush();
        clone.centroids.len()
    }
}

fn next_merge_item(
    centroids: &[Centroid],
    buffer: &[f64],
    ci: &mut usize,
    bi: &mut usize,
    forward: bool,
) -> Option<Centroid> {
    if forward {
        match (centroids.get(*ci).copied(), buffer.get(*bi).copied()) {
            (Some(c), Some(b)) => {
                if c.mean.total_cmp(&b) == std::cmp::Ordering::Greater {
                    *bi += 1;
                    Some(Centroid {
                        mean: b,
                        weight: 1.0,
                    })
                } else {
                    *ci += 1;
                    Some(c)
                }
            }
            (Some(c), None) => {
                *ci += 1;
                Some(c)
            }
            (None, Some(b)) => {
                *bi += 1;
                Some(Centroid {
                    mean: b,
                    weight: 1.0,
                })
            }
            (None, None) => None,
        }
    } else {
        let c_opt = (*ci > 0).then(|| centroids.get(*ci - 1).copied()).flatten();
        let b_opt = (*bi > 0).then(|| buffer.get(*bi - 1).copied()).flatten();
        match (c_opt, b_opt) {
            (Some(c), Some(b)) => {
                if c.mean.total_cmp(&b) == std::cmp::Ordering::Less {
                    *bi -= 1;
                    Some(Centroid {
                        mean: b,
                        weight: 1.0,
                    })
                } else {
                    *ci -= 1;
                    Some(c)
                }
            }
            (Some(c), None) => {
                *ci -= 1;
                Some(c)
            }
            (None, Some(b)) => {
                *bi -= 1;
                Some(Centroid {
                    mean: b,
                    weight: 1.0,
                })
            }
            (None, None) => None,
        }
    }
}

impl QuantileSketch {
    fn flush(&mut self) {
        if self.buffer.is_empty() {
            return;
        }
        self.buffer.sort_by(f64::total_cmp);
        let total = self.total_weight + crate::usize_weight(self.buffer.len());
        let forward = self.merge_forward;
        self.merge_forward = !forward;

        self.merge_scratch.clear();
        let expected_cap = self.centroids.len().saturating_add(self.buffer.len());
        let cap = expected_cap.min(crate::moments_cap(self.compression).saturating_mul(2) + 16);
        self.merge_scratch
            .reserve(cap.saturating_sub(self.merge_scratch.capacity()));

        let mut ci = if forward { 0 } else { self.centroids.len() };
        let mut bi = if forward { 0 } else { self.buffer.len() };
        let Some(mut current) =
            next_merge_item(&self.centroids, &self.buffer, &mut ci, &mut bi, forward)
        else {
            return;
        };
        let mut q_left = 0.0;
        let mut q_limit = next_q_limit(q_left, self.cos_step, self.sin_step);
        let mut all_unit = current.weight <= 1.0;

        while let Some(next) =
            next_merge_item(&self.centroids, &self.buffer, &mut ci, &mut bi, forward)
        {
            let q_right = q_left + (current.weight + next.weight) / total;
            if q_right <= q_limit {
                merge_pair(&mut current, next);
                all_unit = false;
            } else {
                q_left += current.weight / total;
                q_limit = next_q_limit(q_left, self.cos_step, self.sin_step);
                all_unit &= current.weight <= 1.0;
                self.merge_scratch.push(current);
                current = next;
            }
        }
        all_unit &= current.weight <= 1.0;
        self.merge_scratch.push(current);
        if !forward {
            self.merge_scratch.reverse();
        }

        self.buffer.clear();
        self.total_weight = total;
        self.all_unit_weights = all_unit;
        std::mem::swap(&mut self.centroids, &mut self.merge_scratch);
    }

    /// Estimates quantile `q` in `[0, 1]`; `None` when empty or `q` is not finite.
    #[must_use]
    pub fn quantile(&self, q: f64) -> Option<f64> {
        if !q.is_finite() {
            return None;
        }
        let q = q.clamp(0.0, 1.0);
        if self.buffer.is_empty() {
            return self.quantile_flushed(q);
        }
        let mut sketch = self.clone();
        sketch.flush();
        sketch.quantile_flushed(q)
    }

    /// Several quantiles at once (one flush), in the order requested.
    ///
    /// When finite entries in `qs` are non-decreasing, all queries share one
    /// forward centroid cursor (`O(|C| + |Q|)`).
    #[must_use]
    pub fn quantiles(&self, qs: &[f64]) -> Vec<Option<f64>> {
        if self.buffer.is_empty() {
            return self.quantiles_flushed(qs);
        }
        let mut sketch = self.clone();
        sketch.flush();
        sketch.quantiles_flushed(qs)
    }

    fn quantiles_flushed(&self, qs: &[f64]) -> Vec<Option<f64>> {
        let mut out = Vec::with_capacity(qs.len());
        let mut prev_q = -1.0_f64;
        let mut pair_idx = 0_usize;
        let mut cumulative = 0.0_f64;
        for &raw_q in qs {
            if !raw_q.is_finite() {
                out.push(None);
                continue;
            }
            let q = raw_q.clamp(0.0, 1.0);
            if q < prev_q {
                pair_idx = 0;
                cumulative = 0.0;
            }
            prev_q = q;
            out.push(self.quantile_flushed_from(q, &mut pair_idx, &mut cumulative));
        }
        out
    }

    /// Median estimate.
    #[must_use]
    pub fn median(&self) -> Option<f64> {
        self.quantile(0.5)
    }

    fn quantile_flushed(&self, q: f64) -> Option<f64> {
        let mut pair_idx = 0_usize;
        let mut cumulative = 0.0_f64;
        self.quantile_flushed_from(q, &mut pair_idx, &mut cumulative)
    }

    fn quantile_flushed_from(
        &self,
        q: f64,
        pair_idx: &mut usize,
        cumulative: &mut f64,
    ) -> Option<f64> {
        let (first, last) = (self.centroids.first()?, self.centroids.last()?);
        if q <= 0.0 {
            return Some(self.min);
        }
        if q >= 1.0 {
            return Some(self.max);
        }
        if self.centroids.len() == 1 {
            return Some(first.mean);
        }
        // Preserve exact linear sample quantiles when every centroid has weight 1;
        // once merged, map [0, 1] continuously onto [0, total_weight] so extremes
        // converge smoothly to `min` and `max`.
        let target = if self.all_unit_weights {
            q.mul_add(self.total_weight - 1.0, 0.5)
        } else {
            q * self.total_weight
        };
        let first_centre = first.weight * 0.5;
        if target <= first_centre {
            if first.weight <= 1.0 {
                return Some(first.mean);
            }
            let frac = (target / first_centre).clamp(0.0, 1.0);
            return Some((first.mean - self.min).mul_add(frac, self.min));
        }
        let last_centre = self.total_weight - last.weight * 0.5;
        if target >= last_centre {
            if last.weight <= 1.0 {
                return Some(last.mean);
            }
            let span = self.total_weight - last_centre;
            let frac = ((target - last_centre) / span).clamp(0.0, 1.0);
            return Some((self.max - last.mean).mul_add(frac, last.mean));
        }
        while let (Some(&left), Some(&right)) = (
            self.centroids.get(*pair_idx),
            self.centroids.get(*pair_idx + 1),
        ) {
            let left_centre = left.weight.mul_add(0.5, *cumulative);
            let right_centre = right.weight.mul_add(0.5, *cumulative + left.weight);
            if target <= right_centre {
                let span = right_centre - left_centre;
                let frac = if span > 0.0 {
                    ((target - left_centre) / span).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                return Some((right.mean - left.mean).mul_add(frac, left.mean));
            }
            *cumulative += left.weight;
            *pair_idx += 1;
        }
        Some(last.mean)
    }
}
