// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Pure natural-product originality assessment, CSV I/O, SPARQL queries, and
//! Pass-1/Pass-2 dataset pipeline for `smellfish-rs`.
//!
//! Structure work runs here, not in the browser: [`motifs`] finds Ertl
//! functional groups (Ertl's 2017 algorithm), Ertl substituents and LOTUS
//! scaffolds, [`np_score`] computes the Ertl NP-likeness score, and
//! [`np_probability`] turns it and a few descriptors into a calibrated
//! natural-product probability (`docs/benchmarks/np.md`). A verdict reports a
//! LOTUS organism record as a known natural product, and otherwise bands the
//! probability (ADR-0007). `RDKit.js`
//! in the app only draws the structure and computes descriptors and the
//! `InChIKey`.
//!
//! # Algorithmic Method & Memory Layout
//!
//! - **Dense motif search (`motifs`)**: Ertl functional-group BFS (`ifg`),
//!   non-ring substituent cleavage (`far_side`), and highlight painting use
//!   dense `Vec<bool>` / `Vec<Option<_>>` arrays indexed by atom index rather
//!   than `BTreeSet`/`BTreeMap`, preserving lowest-atom-first ordering identically.
//! - **Fast group counting (`np_probability`)**: `NpFeatures::compute` calls
//!   `motifs::count_group_sources` directly, skipping 2,003 substituent checks,
//!   45 LOTUS scaffold decompositions, and depiction painting when only
//!   `(natural_count, synthetic_count)` are required.
//!   `np_probability::inspect_and_score_smiles` parses SMILES once and reuses
//!   group counts for single-fragment molecules.
//! - **Logistic calibration**: `p = 1 / (1 + exp(-(b + sum_j w_j * (x_j - mu_j) / sigma_j)))`
//!   over 12 standardised descriptors assuming a 1:1 prior.
//!
//! All domain logic in this crate compiles for both native hosts and
//! `wasm32-unknown-unknown` with zero Dioxus or browser dependencies, using
//! [`lotus_search::Http`] for transport-agnostic SPARQL queries.
//!
//! # Example
//!
//! ```
//! use smellfish_core::csv::{format_csv_rows, parse_csv_rows};
//! use smellfish_core::model::{EnrichmentOutcome, RdkitInspectResponse};
//! use smellfish_core::pipeline::{RowInspection, finalize_pass2, prepare_pass1};
//!
//! let rows = parse_csv_rows("name,smiles\ncaffeine,CN1C=NC2=C1C(=O)N(C(=O)N2C)C\n").unwrap();
//! assert_eq!(rows[0].label, "caffeine");
//!
//! let batch = prepare_pass1(vec![RowInspection {
//!     raw: rows.into_iter().next().unwrap(),
//!     outcome: Ok(RdkitInspectResponse::default()),
//! }]);
//! let outcome = finalize_pass2(batch, EnrichmentOutcome::default());
//! assert!(format_csv_rows(&outcome.rows).contains("caffeine"));
//! ```

#![warn(missing_docs)]

pub mod csv;
mod error;
mod evidence;
pub mod model;
pub mod motifs;
pub mod np_probability;
pub mod np_score;
pub mod pipeline;
pub mod qlever;
mod query;
mod sparql;
mod svg;

#[cfg(test)]
mod tests;

pub use error::SmellfishError;
