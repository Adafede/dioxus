// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! `mgf-precursor-erro-rs` — MGF precursor mass-error analysis and MS2 recalibration.
//!
//! Streams uploaded MGF files in the browser, summarizes MS1 precursor mass errors
//! across tolerance bands as interactive ECDF, signed mass-bias scatter, and
//! cumulative-distribution SVGs, and previews or exports TOF/Orbitrap MS2
//! recalibrated MGF spectra.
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

fn main() {
    if !upload::has_window() {
        return;
    }
    dioxus::launch(mgf_precursor_erro_rs::app);
}
