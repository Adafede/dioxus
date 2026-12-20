# ms

[![AGPL-3.0
license](https://img.shields.io/badge/License-AGPL%203.0-blue.svg)](https://www.gnu.org/licenses/agpl-3.0.html)
[![CI](https://github.com/Adafede/dioxus/actions/workflows/ci.yml/badge.svg)](https://github.com/Adafede/dioxus/actions/workflows/ci.yml)

Formula algebra and sub-formula annotation for small-molecule mass spectra.

- [`Formula`] holds element counts, computes monoisotopic masses, ion `m/z` and
  the ring-and-double-bond count, and reads and writes Hill notation (C and H
  first, then alphabetical).
- [`Adduct`] reads precursor types such as `[M+H]+`, `[2M+Na]+`, `[M+H-H2O]+` or
  `[M+2H]2+` and builds the ion formula.
- [`annotate_spectrum`] explains each fragment peak by the sub-formulas of the
  precursor ion within a [`Tolerance`], dropping impossible ones
  (ring-and-double-bond count below −0.5) and ranking even-electron ions first.

Masses are those of the most abundant isotopes (AME2020); isotope peaks are not
modelled.

## Example

```rust
use ms::{Adduct, Formula, Tolerance, annotate_spectrum};

let caffeine: Formula = "C8H10N4O2".parse()?;
let adduct: Adduct = "[M+H]+".parse()?;
let ion = adduct.ion_formula(&caffeine).ok_or("adduct needs missing atoms")?;
assert_eq!(ion.to_string(), "C8H11N4O2");

let spectrum = annotate_spectrum(&ion, adduct.charge, &[(138.0662, 100.0)], Tolerance::default());
let best = spectrum.peaks[0].best().ok_or("no candidate")?;
assert_eq!(best.formula.to_string(), "C6H8N3O");
assert!(best.ppm.abs() < 2.0);
```

## License

`AGPL-3.0-only` --- see
[`LICENSE`](https://github.com/Adafede/dioxus/blob/main/LICENSE) for details.
