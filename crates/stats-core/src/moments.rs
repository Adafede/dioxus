// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Welford running moments.

use crate::count_to_f64;

/// Numerically stable running count, mean, variance, and mean square.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RunningMoments {
    count: u64,
    mean: f64,
    sum_sq_dev: f64,
    mean_square: f64,
}

impl RunningMoments {
    /// Adds one finite observation; non-finite values are ignored.
    pub fn push(&mut self, value: f64) {
        if !value.is_finite() {
            return;
        }
        self.count = self.count.saturating_add(1);
        let n = count_to_f64(self.count);
        let delta = value - self.mean;
        self.mean += delta / n;
        self.sum_sq_dev = delta.mul_add(value - self.mean, self.sum_sq_dev);
        self.mean_square += value.mul_add(value, -self.mean_square) / n;
    }

    /// Number of accepted observations.
    #[must_use]
    pub const fn count(&self) -> u64 {
        self.count
    }

    /// Arithmetic mean (`0.0` when empty).
    #[must_use]
    pub const fn mean(&self) -> f64 {
        self.mean
    }

    /// Unbiased sample variance (`0.0` with fewer than two observations).
    #[must_use]
    pub fn variance(&self) -> f64 {
        if self.count < 2 {
            0.0
        } else {
            (self.sum_sq_dev / count_to_f64(self.count - 1)).max(0.0)
        }
    }

    /// Sample standard deviation.
    #[must_use]
    pub fn std_dev(&self) -> f64 {
        self.variance().sqrt()
    }

    /// Root mean square of the observations themselves (not of deviations).
    #[must_use]
    pub fn rms(&self) -> f64 {
        self.mean_square.max(0.0).sqrt()
    }

    /// Standard error of the mean (`0.0` with fewer than two observations).
    #[must_use]
    pub fn std_error(&self) -> f64 {
        if self.count < 2 {
            0.0
        } else {
            self.std_dev() / count_to_f64(self.count).sqrt()
        }
    }
}
