// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Strongly typed parameters and reusable scratch storage for streaming statistics.

/// Validated probability level `q ∈ [0, 1]` for quantile queries.
///
/// Encoding the domain `[0, 1]` in the type prevents non-finite or
/// out-of-range probabilities from propagating into interpolation kernels.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Quantile(f64);

impl Quantile {
    /// Minimum order statistic (`q = 0.0`).
    pub const MIN: Self = Self(0.0);
    /// First quartile (`q = 0.25`).
    pub const Q1: Self = Self(0.25);
    /// Median (`q = 0.5`).
    pub const MEDIAN: Self = Self(0.5);
    /// Third quartile (`q = 0.75`).
    pub const Q3: Self = Self(0.75);
    /// Maximum order statistic (`q = 1.0`).
    pub const MAX: Self = Self(1.0);

    /// Validates that `q` is finite and lies in `[0.0, 1.0]`.
    #[must_use]
    pub const fn new(q: f64) -> Option<Self> {
        if q.is_finite() && q >= 0.0 && q <= 1.0 {
            Some(Self(q))
        } else {
            None
        }
    }

    /// Clamps a finite probability into `[0.0, 1.0]`; returns `None` otherwise.
    #[must_use]
    pub const fn clamped(q: f64) -> Option<Self> {
        if q.is_finite() {
            Some(Self(q.clamp(0.0, 1.0)))
        } else {
            None
        }
    }

    /// Raw probability value in `[0.0, 1.0]`.
    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }
}

/// Validated t-digest compression parameter `δ ∈ [20, 10_000]`.
///
/// The centroid budget scales linearly with `δ` (at most about `2δ` centroids
/// after merging), while the quantile approximation error shrinks as `O(δ^{-2})`
/// in the tails and `O(δ^{-1})` near the median.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Compression(f64);

impl Compression {
    /// Minimum supported compression (`20.0`).
    pub const MIN: f64 = 20.0;
    /// Default compression (`200.0`).
    pub const DEFAULT_VALUE: f64 = 200.0;
    /// Maximum supported compression (`10_000.0`).
    pub const MAX: f64 = 10_000.0;
    /// Default validated compression (`200.0`).
    pub const DEFAULT: Self = Self(Self::DEFAULT_VALUE);

    /// Clamps any finite value into `[20, 10_000]`; non-finite inputs fall back
    /// to [`Self::DEFAULT`].
    #[must_use]
    pub const fn new(value: f64) -> Self {
        if value.is_finite() {
            Self(value.clamp(Self::MIN, Self::MAX))
        } else {
            Self::DEFAULT
        }
    }

    /// Raw compression value in `[20, 10_000]`.
    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }
}

impl Default for Compression {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Reusable scratch arena for allocation-free repeated [`crate::theil_sen_with_workspace`]
/// and [`crate::huber_line_with_workspace`] fits.
///
/// Reusing one workspace across cross-validation folds keeps all inner-loop
/// working buffers (`O(n)` bytes) resident in cache instead of allocating per call.
#[derive(Clone, Debug, Default)]
pub struct RegressionWorkspace {
    pub(crate) fit_pts: Vec<(f64, f64)>,
    pub(crate) ts_pts: Vec<(f64, f64)>,
    pub(crate) start_j: Vec<usize>,
    pub(crate) d_lo: Vec<(f64, f64)>,
    pub(crate) d_hi: Vec<(f64, f64)>,
    pub(crate) order: Vec<usize>,
    pub(crate) merge_scratch: Vec<usize>,
    pub(crate) ranks: Vec<usize>,
    pub(crate) bit: Vec<u64>,
    pub(crate) slopes: Vec<f64>,
    pub(crate) scalars: Vec<f64>,
    pub(crate) weights: Vec<f64>,
    pub(crate) abs_res: Vec<f64>,
}

impl RegressionWorkspace {
    /// Creates an empty workspace with no initial heap allocation.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            fit_pts: Vec::new(),
            ts_pts: Vec::new(),
            start_j: Vec::new(),
            d_lo: Vec::new(),
            d_hi: Vec::new(),
            order: Vec::new(),
            merge_scratch: Vec::new(),
            ranks: Vec::new(),
            bit: Vec::new(),
            slopes: Vec::new(),
            scalars: Vec::new(),
            weights: Vec::new(),
            abs_res: Vec::new(),
        }
    }

    /// Pre-allocates buffers for inputs of up to `capacity` points.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            fit_pts: Vec::with_capacity(capacity),
            ts_pts: Vec::with_capacity(capacity),
            start_j: Vec::with_capacity(capacity),
            d_lo: Vec::with_capacity(capacity),
            d_hi: Vec::with_capacity(capacity),
            order: Vec::with_capacity(capacity),
            merge_scratch: Vec::with_capacity(capacity),
            ranks: Vec::with_capacity(capacity),
            bit: Vec::with_capacity(capacity + 1),
            slopes: Vec::with_capacity(capacity.min(4_096)),
            scalars: Vec::with_capacity(capacity),
            weights: Vec::with_capacity(capacity),
            abs_res: Vec::with_capacity(capacity),
        }
    }
}
