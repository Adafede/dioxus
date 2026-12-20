# mgf-analysis-core

[![AGPL-3.0
license](https://img.shields.io/badge/License-AGPL%203.0-blue.svg)](https://www.gnu.org/licenses/agpl-3.0.html)
[![CI](https://github.com/Adafede/dioxus/actions/workflows/ci.yml/badge.svg)](https://github.com/Adafede/dioxus/actions/workflows/ci.yml)

Pure-Rust MGF precursor mass-error analysis, adduct grammar, fragment
recalibration from annotated peaks, and summary statistics.

Zero Dioxus, browser, or plotter dependencies: feeds the thin WASM shell and
native/host CLI or example runners with deterministic math and streaming block
ingestion backed by [`mgf`].

Fragment recalibration ([`cross_validated_fragment_fit`]) fits the ppm error of
fragment peaks against their sub-formula annotation ([`ms`]), cross-validated
across spectra, and [`generate_recalibrated_mgf`] applies the fitted line to
every fragment of the file.

## Example

```rust
use mgf_analysis_core::{LineIngestor, cross_validated_fragment_fit};

let mgf_text = "\
BEGIN IONS
TITLE=caffeine_test
PEPMASS=195.0880
FORMULA=C8H10N4O2
ADDUCT=[M+H]+
195.0884 5000.0
138.0667 2500.0
110.0718 900.0
END IONS
";
let mut ingestor = LineIngestor::new();
for line in mgf_text.lines() {
    ingestor.feed_line(line);
}
let stats = ingestor.finish();
assert_eq!(stats.spectra, 1);
assert_eq!(stats.fragment_points.len(), 3);
assert!(stats.fragment_points.iter().all(|p| p.ppm > 2.0));
// One spectrum is too few to cross-validate a fit.
assert_eq!(cross_validated_fragment_fit(&stats.fragment_points, 5), None);
```

## License

`AGPL-3.0-only` --- see
[`LICENSE`](https://github.com/Adafede/dioxus/blob/main/LICENSE) for details.
