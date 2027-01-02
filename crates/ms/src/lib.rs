// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Formula algebra and pruned sub-formula annotation for small-molecule mass
//! spectra.
//!
//! - [`Formula`] stores a fixed 15-element count vector (`C, H, N, O, P, S, F,
//!   Cl, Br, I, Si, B, Na, K, Se`), computes monoisotopic masses via a 15-lane
//!   AME2012 dot product, evaluates exact integer ring-and-double-bond parity,
//!   and reads/writes Hill notation without intermediate heap `String`s.
//! - [`Adduct`] parses precursor notations such as `[M+H]+`, `[2M+Na]+`,
//!   `[M+H-H2O]+`, or `[M+2H]2+` (rejecting mixed-sign charge suffixes) and
//!   constructs the corresponding ion formula.
//! - [`annotate_spectrum`] and [`unique_even_electron_peaks`] enumerate
//!   sub-formulas of the precursor ion within a [`Tolerance`], rejecting
//!   impossible ions and ranking even-electron ions ahead of radical ones.
//!
//! # Governing Equations & Validity Regime
//!
//! - Monoisotopic mass: `M(n) = sum_e n_e * m_e` (AME2012 most-abundant
//!   isotopes; isotopic envelopes are not modelled).
//! - Ion `m/z` for formal charge `z != 0`: `(M(n) - z * m_electron) / |z|`.
//! - Exact integer RDBE (`twice_rdbe`): `2 * RDBE = 2 + sum_e n_e * (v_e - 2)`.
//!   Feasibility enforces `twice_rdbe >= -1`; odd `twice_rdbe` marks
//!   even-electron ions without floating-point rounding drift.
//!
//! # Algorithmic Method & Complexity
//!
//! Multi-peak annotation sorts target windows ascending and executes the
//! heavy-element Diophantine recursion once in a stack-allocated `HeavyPlan`,
//! applying two-sided suffix-maximum mass bounds (`m_cur > M_max` and
//! `m_cur + R_d < M_min`) and solving feasible hydrogen counts directly by
//! division. Time scales with feasible sub-formulas instead of multiplying the
//! full DFS by peak count.
//!
//!
//! # Example
//!
//! ```rust
//! use ms::{Adduct, Formula, Tolerance, annotate_spectrum};
//!
//! let caffeine: Formula = "C8H10N4O2".parse()?;
//! let adduct: Adduct = "[M+H]+".parse()?;
//! let ion = adduct.ion_formula(&caffeine).ok_or("adduct needs missing atoms")?;
//! assert_eq!(ion.to_string(), "C8H11N4O2");
//!
//! let spectrum = annotate_spectrum(&ion, adduct.charge, &[(138.0662, 100.0)], Tolerance::default());
//! let best = spectrum.peaks[0].best().ok_or("no candidate")?;
//! assert_eq!(best.formula.to_string(), "C6H8N3O");
//! assert!(best.ppm.abs() < 2.0);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![warn(missing_docs)]

mod adduct;
mod annotate;
mod formula;

pub use adduct::Adduct;
pub use annotate::{
    Candidate, PeakAnnotation, SpectrumAnnotation, Tolerance, annotate_spectrum, candidates,
    unique_even_electron_peaks,
};
pub use formula::{ELECTRON_MASS, ELEMENTS, Element, Formula, FormulaError};

#[cfg(test)]
mod tests;
