// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Merging t-digest quantile sketch (Dunning & Ertl, 2019), scale function `k1`.

use std::f64::consts::PI;

const DEFAULT_COMPRESSION: f64 = 200.0;
const BUFFER_FACTOR: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Centroid {
    mean: f64,
    weight: f64,
}

/// Bounded-memory streaming quantile estimator.
///
/// Holds at most about `2 x compression` centroids plus an insertion buffer,
/// independent of how many values are pushed. Extremes are exact; quantiles
/// between them are interpolated between centroid centres. With fewer values
/// than the buffer holds, every centroid has weight one and quantiles equal the
/// linear-interpolation sample quantiles.
#[derive(Clone, Debug, PartialEq)]
pub struct QuantileSketch {
    compression: f64,
    centroids: Vec<Centroid>,
    buffer: Vec<f64>,
    buffer_cap: usize,
    total_weight: f64,
    min: f64,
    max: f64,
}

impl Default for QuantileSketch {
    fn default() -> Self {
        Self::new()
    }
}

fn k_scale(q: f64, compression: f64) -> f64 {
    compression / (2.0 * PI) * 2.0f64.mul_add(q.clamp(0.0, 1.0), -1.0).asin()
}

fn q_scale(k: f64, compression: f64) -> f64 {
    (2.0 * PI * k / compression)
        .sin()
        .mul_add(0.5, 0.5)
        .clamp(0.0, 1.0)
}

impl QuantileSketch {
    /// Creates a sketch with the default compression (`200`).
    #[must_use]
    pub fn new() -> Self {
        Self::with_compression(DEFAULT_COMPRESSION)
    }

    /// Creates a sketch with `compression` clamped to `[20, 10_000]`.
    #[must_use]
    pub fn with_compression(compression: f64) -> Self {
        let compression = if compression.is_finite() {
            compression.clamp(20.0, 10_000.0)
        } else {
            DEFAULT_COMPRESSION
        };
        let buffer_cap = crate::moments_cap(compression).saturating_mul(BUFFER_FACTOR);
        Self {
            compression,
            centroids: Vec::new(),
            buffer: Vec::with_capacity(buffer_cap.min(4096)),
            buffer_cap,
            total_weight: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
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
        let mut clone = self.clone();
        clone.flush();
        clone.centroids.len()
    }

    fn flush(&mut self) {
        if self.buffer.is_empty() {
            return;
        }
        let mut all: Vec<Centroid> = self
            .centroids
            .drain(..)
            .chain(
                self.buffer
                    .drain(..)
                    .map(|mean| Centroid { mean, weight: 1.0 }),
            )
            .collect();
        all.sort_by(|a, b| a.mean.total_cmp(&b.mean));
        let total: f64 = all.iter().map(|c| c.weight).sum();
        let mut merged: Vec<Centroid> = Vec::with_capacity(all.len());
        let mut iter = all.into_iter();
        let Some(mut current) = iter.next() else {
            return;
        };
        let mut q_left = 0.0;
        let mut q_limit = q_scale(k_scale(q_left, self.compression) + 1.0, self.compression);
        for next in iter {
            let q_right = q_left + (current.weight + next.weight) / total;
            if q_right <= q_limit {
                let weight = current.weight + next.weight;
                current.mean += (next.mean - current.mean) * next.weight / weight;
                current.weight = weight;
            } else {
                q_left += current.weight / total;
                q_limit = q_scale(k_scale(q_left, self.compression) + 1.0, self.compression);
                merged.push(current);
                current = next;
            }
        }
        merged.push(current);
        self.total_weight = total;
        self.centroids = merged;
    }

    /// Estimates quantile `q` in `[0, 1]`; `None` when empty or `q` is not finite.
    #[must_use]
    pub fn quantile(&self, q: f64) -> Option<f64> {
        if !q.is_finite() {
            return None;
        }
        let mut sketch = self.clone();
        sketch.flush();
        sketch.quantile_flushed(q.clamp(0.0, 1.0))
    }

    /// Several quantiles at once (one flush), in the order requested.
    #[must_use]
    pub fn quantiles(&self, qs: &[f64]) -> Vec<Option<f64>> {
        let mut sketch = self.clone();
        sketch.flush();
        qs.iter()
            .map(|&q| {
                q.is_finite()
                    .then(|| sketch.quantile_flushed(q.clamp(0.0, 1.0)))
                    .flatten()
            })
            .collect()
    }

    /// Median estimate.
    #[must_use]
    pub fn median(&self) -> Option<f64> {
        self.quantile(0.5)
    }

    fn quantile_flushed(&self, q: f64) -> Option<f64> {
        let (first, last) = (self.centroids.first()?, self.centroids.last()?);
        if self.centroids.len() == 1 {
            return Some(first.mean);
        }
        // Sample-quantile convention: position in [0, n-1] over centroid centres.
        let target = q * (self.total_weight - 1.0) + 0.5;
        let first_centre = first.weight / 2.0;
        if target <= first_centre {
            if first.weight <= 1.0 {
                return Some(first.mean);
            }
            let frac = (target / first_centre).clamp(0.0, 1.0);
            return Some((first.mean - self.min).mul_add(frac, self.min));
        }
        let last_centre = self.total_weight - last.weight / 2.0;
        if target >= last_centre {
            if last.weight <= 1.0 {
                return Some(last.mean);
            }
            let span = self.total_weight - last_centre;
            let frac = ((target - last_centre) / span).clamp(0.0, 1.0);
            return Some((self.max - last.mean).mul_add(frac, last.mean));
        }
        let mut cumulative = 0.0;
        for pair in self.centroids.windows(2) {
            let [left, right] = pair else { continue };
            let left_centre = cumulative + left.weight / 2.0;
            let right_centre = cumulative + left.weight + right.weight / 2.0;
            if target <= right_centre {
                let span = right_centre - left_centre;
                let frac = if span > 0.0 {
                    ((target - left_centre) / span).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                return Some((right.mean - left.mean).mul_add(frac, left.mean));
            }
            cumulative += left.weight;
        }
        Some(last.mean)
    }
}
