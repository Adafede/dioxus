// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! `smellfish-rs` — literature-backed NP-likeness scoring.
//!
//! Scores natural-product-likeness of SMILES structures with a calibrated
//! probability built on Ertl fragment-contribution scores, checks LOTUS
//! organism records over QLever/Wikidata SPARQL, and draws structures with
//! RDKit.js.
//!
//! # Run locally
//!
//! ```bash
//! dx serve --package smellfish-rs
//! ```
//!
//! # Build for deployment
//!
//! ```bash
//! dx build --profile wasm-release --platform web --package smellfish-rs
//! ```
//!
//! # Tests
//!
//! ```bash
//! cargo nextest run -p smellfish-core -p smellfish-rs
//! ```

pub(crate) mod app;
pub(crate) mod document_head;
pub(crate) mod literature;
#[cfg(target_arch = "wasm32")]
pub(crate) mod pipeline;
#[cfg(target_arch = "wasm32")]
pub(crate) mod rdkit;
pub(crate) mod rdkit_bridge;
pub(crate) mod styles;

/// Root application component. The only externally consumed item.
pub use app::app;
