// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! `mgf-precursor-erro-rs` — MGF precursor mass-error analysis.
//!
//! Thin Dioxus WebAssembly UI and SVG plotting adapter over [`mgf_analysis_core`],
//! streaming MGF spectra, recalibrating precursor and fragment *m/z* values, and
//! rendering interactive mass-error diagnostics.
//!
//! # Run locally
//!
//! ```bash
//! dx serve --package mgf-precursor-erro-rs
//! ```
//!
//! # Build for the website
//!
//! ```bash
//! dx build --profile wasm-release --platform web --package mgf-precursor-erro-rs
//! ```
//!
//! # Plot benchmark smoke check
//!
//! ```bash
//! cargo run --release -p mgf-precursor-erro-rs --example plot_bench_smoke --locked
//! ```

pub(crate) mod app;
pub(crate) mod errors;
/// SVG chart renderers used by the web UI.
pub mod plotting;
#[cfg(target_arch = "wasm32")]
mod worker_entry;

pub use app::app;
/// Error surfaced by SVG plotting routines.
pub use errors::PlotError;
#[cfg(target_arch = "wasm32")]
pub use worker_entry::mgf_worker_fit;
