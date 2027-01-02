// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

//! Pure-Rust CX-SMILES generation engine (`m:` positional blocks and `Sg:n:` repeats).
//!
//! Pipeline (`generate` / `generate_with_options`):
//! 1. Parse non-empty SMILES lines into molecules.
//! 2. Cluster candidates by ECFP4/Tanimoto similarity.
//! 3. Detect repeating units (`Sg:n:`) or fall back to MCS positional diffs (`m:`).
//! 4. Expand and canonicalise the resulting CX-SMILES to compute round-trip recall.
//!
//! Variable substituents are single fragments joined by a single bond; a
//! substituent that needs a double or triple bond to the scaffold is refused
//! with [`CxError::MultipleBondAttachment`]. `Sg:n` blocks list their two
//! crossing bonds explicitly. The round-trip recall above uses this crate's own
//! reader; `crates/bench` also has `RDKit` parse and enumerate the output
//! (`docs/benchmarks/markush.md`).
//!
//! # Bounds, Complexity & Memory Layout
//!
//! Positional enumeration checks `prod_i |range_i| <= 10_000` and total expanded
//! atom count `<= 512`, reusing a single `BuildScratch` arena (`rem_h`,
//! `added_cost`, `resolved_edges`, `sc`, and `parts`) across every generated
//! arrangement. Coverage recall uses `O(log M)` binary search over sorted
//! canonical SMILES strings.
//!
//! # Example
//!
//! ```rust
//! use cxsmiles_core::{ConstructKind, generate};
//!
//! let inputs = vec![
//!     "Clc1ccccc1-c2ccccc2".to_string(),
//!     "Clc1cccc(-c2ccccc2)c1".to_string(),
//!     "Clc1ccc(-c2ccccc2)cc1".to_string(),
//! ];
//! let res = generate(&inputs).expect("valid biphenyl series");
//! assert_eq!(res.construct, ConstructKind::Positional);
//! assert!(res.coverage.is_clean());
//! assert!(res.cx_smiles.contains("m:"));
//! ```

#![warn(missing_docs)]

mod aromatic;
mod bond_order;
mod error;
mod fragment;
mod graph;
mod parse;
mod pipeline;
mod positional;
mod repeating;
mod roundtrip;
mod splice;
mod types;

pub use error::CxError;
pub use pipeline::{generate, generate_with_options};
pub use types::{ConstructKind, Coverage, CxOptions, CxResult, FloatingPart, RepeatUnit};

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "unit tests unwrap validated fixture parses"
)]
#[expect(clippy::expect_used, reason = "unit tests expect valid fixture inputs")]
#[expect(
    clippy::indexing_slicing,
    reason = "tests index fixtures of asserted lengths"
)]
mod tests;
