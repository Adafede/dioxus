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
pub use keys::{StructureKeys, key_hash, structure_keys};
pub use parse::parse_smiles_safe;
pub use svg::{
    empty_compact_svg, render_molecule_svg_compact, render_smiles_svg, render_smiles_svg_compact,
    render_smiles_svg_highlighted,
};

#[cfg(test)]
mod tests;
