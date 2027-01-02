// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Size-guarded `chematic` SMILES parsing, normalised structure keys for
//! database lookup, and local 2D SVG depiction.
//!
//! Enforces SMILES byte-length (`16_384`) before calling `chematic::smiles` and
//! atom-count (`512`) bounds before calling `chematic::depict`. Those bounds are
//! the primary guard on `panic = "abort"` targets (`wasm32-unknown-unknown` and
//! `--release`), while `std::panic::catch_unwind` provides additional recovery
//! on unwinding native targets.
//!
//! # Identity-Preserving Canonicalisation
//!
//! [`structure_keys`], [`isomeric_structure_key`], and
//! [`connectivity_structure_key_from_isomeric`] run a single-pass
//! `O(|V| + |E|)` feature scan into a 1-byte `MolFlags` bitmask (checking
//! hydrogens, isotopes, atom tags, R-groups, aromatic flags, charges,
//! neutralisable sites, chirality, bond directions, stereo groups, connectivity,
//! and Euler cyclomatic rank `|E| + C - |V| = 0`). Normalisation passes whose
//! preconditions are absent are skipped as exact mathematical identities,
//! avoiding redundant graph clones while remaining byte-identical to running
//! every stage unconditionally.
//!
//!
//! # Example
//!
//! ```rust
//! use chem_depict::{parse_smiles_safe, render_smiles_svg};
//!
//! assert!(parse_smiles_safe("CCO").is_ok());
//! assert!(parse_smiles_safe("   ").is_err());
//! let svg = render_smiles_svg("CCO");
//! assert!(svg.trim_start().starts_with("<svg"));
//! ```

#![warn(missing_docs)]

mod error;
mod keys;
mod parse;
mod svg;

pub use error::ChemParseError;
pub use keys::{
    StructureKeys, connectivity_structure_key_from_isomeric, isomeric_structure_key, key_hash,
    structure_keys,
};
pub use parse::parse_smiles_safe;
pub use svg::{
    empty_compact_svg, render_molecule_svg_compact, render_smiles_svg, render_smiles_svg_compact,
    render_smiles_svg_highlighted,
};

#[cfg(test)]
mod tests;
