# stats-core

[![AGPL-3.0
license](https://img.shields.io/badge/License-AGPL%203.0-blue.svg)](https://www.gnu.org/licenses/agpl-3.0.html)
[![CI](https://github.com/Adafede/dioxus/actions/workflows/ci.yml/badge.svg)](https://github.com/Adafede/dioxus/actions/workflows/ci.yml)

Bounded-memory streaming statistics for spectral-library quality control.

Every type here accepts an unbounded stream of observations while holding a
fixed amount of state, so a browser tab can summarise millions of spectra:

- [`RunningMoments`] --- Welford count, mean, variance, and RMS.
- [`QuantileSketch`] --- merging t-digest (scale function `k1`) for medians,
  quartiles, and tail quantiles with relative error concentrated in the middle
  of the distribution and exact extremes.
- [`Reservoir`] --- Algorithm R uniform sample driven by a seeded `SplitMix64`
  generator, so two runs over one file draw the same sample.
- [`theil_sen`] and [`huber_line`] --- resistant straight-line fits for mass
  calibration curves (error against `m/z`).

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
