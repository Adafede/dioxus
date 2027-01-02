// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Pure-Rust MGF precursor mass-error analysis, adduct grammar, fragment
//! recalibration from annotated peaks, and bounded streaming statistics.
//!
//! Zero Dioxus, browser, or plotter dependencies: feeds both the WASM UI and
//! native CLI with deterministic math backed by [`mgf`], [`ms`], and
//! [`stats_core`].
//!
//! # Governing Formulation & Numerical Method
//!
//! Relative error is `ppm = 1e6 * (mz_obs - mz_ref) / mz_ref`. Fragment
//! recalibration ([`cross_validated_fragment_fit`]) annotates up to
//! [`TOP_PEAKS`] (30) most intense peaks per spectrum (selected in `O(P)` via
//! `select_nth_unstable_by` before sorting those 30) and retains peaks with a
//! unique even-electron sub-formula within [`FRAGMENT_SEARCH`] (20 ppm, 5 mDa
//! floor). It fits `ppm(m/z) = intercept + slope * m/z` using exact
//! `stats_core::theil_sen_with_workspace` inside reusable buffers and applies
//! the cross-validated line via [`generate_recalibrated_mgf`].
//!
//! # Validity Regime & Acquisition Safeguards
//!
//! - **DDA fold resonance**: when `spectrum % folds` leaves any fold with fewer
//!   than 3 spectra (for example Top-4 DDA where `spectrum % 5 == 0` is always
//!   MS1), cross-validation partitions by distinct spectrum rank (`rank % folds`)
//!   while keeping every spectrum's peaks strictly in one fold.
//! - **Reservoir protection**: empty MS2 peak lists exit before entering the
//!   [`MAX_FRAGMENT_SPECTRA`] (2,000-slot) Algorithm R reservoir.
//! - **Unified SMILES cache**: `SmilesInfo` caches neutral mass, net charge,
//!   and `Option<ms::Formula>` in an `FxHashMap` so precursor and fragment
//!   stages parse each unique SMILES at most once (including formally charged
//!   ions). Canonical adduct strings hit fast paths before grammar parsing.
//!
//!
//! # Example
//!
//! ```rust
//! use mgf_analysis_core::{LineIngestor, cross_validated_fragment_fit};
//!
//! let mgf_text = "\
//! BEGIN IONS
//! TITLE=caffeine_test
//! PEPMASS=195.0880
//! FORMULA=C8H10N4O2
//! ADDUCT=[M+H]+
//! 195.0884 5000.0
//! 138.0667 2500.0
//! 110.0718 900.0
//! END IONS
//! ";
//! let mut ingestor = LineIngestor::new();
//! for line in mgf_text.lines() {
//!     ingestor.feed_line(line);
//! }
//! let stats = ingestor.finish();
//! assert_eq!(stats.spectra, 1);
//! assert_eq!(stats.fragment_points.len(), 3);
//! assert!(stats.fragment_points.iter().all(|p| p.ppm > 2.0));
//! // One spectrum is too few to cross-validate a fit.
//! assert_eq!(cross_validated_fragment_fit(&stats.fragment_points, 5), None);
//! ```

#![warn(missing_docs)]

mod adduct;
mod fits;
mod fragment_fit;
mod ingestor;
mod mass;
mod metrics;
mod numeric;
mod precursor_fit;
mod recalibration;

pub use adduct::AdductFamily;
pub use fits::{
    FIT_FOLDS, FileFits, FitWireError, decode_fit_response, encode_fit_request, fit_file,
    fit_request,
};
pub use fragment_fit::{
    FragmentPoint, FragmentRecalibration, MAX_FRAGMENT_SPECTRA, SEARCH as FRAGMENT_SEARCH,
    TOP_PEAKS, cross_validated_fragment_fit, fragment_points,
};
pub use ingestor::{LineIngestor, MAX_RAW_RETENTION_BYTES, append_retained_line};
pub use metrics::stats::PrecursorStats;
pub use metrics::{
    ErrorBucket, ErrorUnit, HighErrorSmilesDetail, PlotPoint, SignedErrorSummary, WarningDetail,
};
pub use numeric::{floor_to_usize, usize_to_f64};
pub use precursor_fit::{PrecursorRecalibration, cross_validated_precursor_fit};
pub use recalibration::generator::generate_recalibrated_mgf;

#[cfg(test)]
#[expect(
    clippy::indexing_slicing,
    reason = "verifier test fixtures assert lengths before indexing"
)]
mod tests;
