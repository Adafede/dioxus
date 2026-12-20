// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Parity of the workspace chemistry against a pinned `RDKit` oracle.
//!
//! `oracle/generate.py` writes `RDKit` results for the fixed molecule panel in
//! `oracle/panel.tsv` into `crates/bench/golden/`. This crate recomputes the
//! same quantities with `chematic` and the workspace crates, and reports how
//! often they agree:
//!
//! - unfolded radius-2 Morgan identifiers and counts;
//! - monoisotopic mass;
//! - normalised structure keys (`chem_depict::structure_keys`) of the input
//!   and of the `RDKit` canonical SMILES, which must be equal for lookup to work;
//! - the Ertl natural-product score of `smellfish-core`;
//! - the LIPID MAPS class SMARTS of `lipid-core`.
//!
//! The [`np`] module fits and validates the natural-product probability of
//! `smellfish-core` on LOTUS against `ChEMBL` (`docs/benchmarks/np.md`), and
//! scores the committed held-out sample against the `NP_AUC` and
//! `NP_BRIER_SKILL` floors.
//!
//! The [`markush`] module checks `cxsmiles-core` output with an independent
//! reader: `RDKit` parses and enumerates each emitted CX-SMILES, and the
//! enumeration is scored against the input series
//! (`docs/benchmarks/markush.md`, floors `CXSMILES_PARSE`, `CXSMILES_RECALL`
//! and `CXSMILES_PRECISION`).
//!
//! The crate also builds `metabocheck`, a native command line that runs
//! lipid classification, Ertl scoring and precursor mass error on files too
//! large for the browser apps.
//!
//! Each rate is a ratchet: `mk.local` holds a `SCIENCE_FLOOR_*` per mille
//! value that the `parity` test enforces and that may only go up. The
//! `bench` binary rewrites `docs/benchmarks/parity.md`, and the test fails
//! when that report is stale.
//!
//! ```rust
//! let floors = bench::Floors::parse("SCIENCE_FLOOR_MASS_PERMILLE=\"990\"\n");
//! assert_eq!(floors.get("MASS"), Some(990));
//! ```

#![warn(missing_docs)]

mod floors;
mod golden;
mod lipid;
pub mod markush;
pub mod np;
mod parity;
mod report;

use std::path::PathBuf;

pub use floors::Floors;
pub use golden::{GoldenMolecule, UnparsableCodes, load_panel};
pub use lipid::{LipidBench, measure_lipids, render_lipid_markdown};
pub use parity::{ParityReport, Rate, measure};
pub use report::render_markdown;

/// Absolute path of the workspace root.
#[must_use]
pub fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
