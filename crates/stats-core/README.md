# stats-core

[![AGPL-3.0
license](https://img.shields.io/badge/License-AGPL%203.0-blue.svg)](https://www.gnu.org/licenses/agpl-3.0.html)
[![CI](https://github.com/Adafede/dioxus/actions/workflows/ci.yml/badge.svg)](https://github.com/Adafede/dioxus/actions/workflows/ci.yml)

Bounded-memory streaming statistics and exact resistant regression for
spectral-library quality control.

Every type accepts an unbounded stream of observations while holding a fixed
amount of state, allowing a browser tab or native CLI to summarise millions of
spectra:

- [`RunningMoments`] --- Welford online count, mean, variance, and RMS.
- [`QuantileSketch`] --- merging t-digest (scale function `k_1`) with exact
  extremes, alternating merge sweeps, and angle-addition limit updates.
- [`Reservoir`] --- Algorithm R uniform sample driven by a seeded `SplitMix64`
  generator for reproducible sampling.
- [`theil_sen()`] and [`huber_line`] --- high-breakdown straight-line fits (with
  reusable [`RegressionWorkspace`] buffers) for mass calibration curves.

## Mathematical Formulation & Stability

- **Exact Theil--Sen** (`theil_sen`, `theil_sen_exact`): sorts points by `x`,
  counts dual-line inversions `d_j(tau) <= d_i(tau)` where
  `d_k(tau) = y_k - tau * x_k` using 106-bit `TwoSum` + FMA `TwoProd` arithmetic
  and a Fenwick tree over valid pairs `x_j - x_i > eps * max(|x_i|, |x_j|, 1)`.
  Sterbenz rounding brackets and a 65-bin ULP histogram (or bottom-up merge-sort
  pair extraction) resolve the exact IEEE-754 median slope to 0 ULPs in
  `O(n log^2 n)` expected time and `O(n)` heap space instead of materializing
  all `n(n - 1) / 2` slopes.
- **Merging t-digest** (`QuantileSketch`): maps quantile `q` through
  `k_1(q) = (delta / (2 * pi)) * arcsin(2q - 1)` with validated [`Compression`]
  in `[20, 10_000]` and [`Quantile`] in `[0, 1]`. Boundary steps use
  trigonometric angle addition rather than repeated `asin`/`sin`. `q = 0` and
  `q = 1` always return the exact tracked extremes.
- **Exact count conversion** (`count_to_f64`): preserves integers exactly
  through `2^53` via high/low 32-bit FMA splitting and saturates above it.

## Complexity & Memory Layout

- [`RunningMoments`]: `O(1)` time per push, `O(1)` space.
- [`QuantileSketch`]: `O(1)` amortized push, at most `~2 * delta` centroids.
- [`theil_sen_with_workspace`]: `O(n log^2 n)` time, `O(n)` reusable space.
- [`huber_line_with_workspace`]: `O(k * n)` time for `k` IRLS iterations, `O(n)`
  reusable space using linear-time `select_nth_unstable_by` medians.

## Example

```rust
use stats_core::{QuantileSketch, RunningMoments};

let mut sketch = QuantileSketch::new();
let mut moments = RunningMoments::default();
for v in 1..=101 {
    let x = f64::from(v);
    sketch.push(x);
    moments.push(x);
}
assert!((sketch.quantile(0.5).unwrap_or(f64::NAN) - 51.0).abs() < 1e-9);
assert!((moments.mean() - 51.0).abs() < 1e-12);
```

## License

`AGPL-3.0-only` --- see
[`LICENSE`](https://github.com/Adafede/dioxus/blob/main/LICENSE) for details.
