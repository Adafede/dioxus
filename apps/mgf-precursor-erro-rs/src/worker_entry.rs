// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Function `public/mgf_worker.js` calls inside a Web Worker.
//!
//! The worker imports the same module as the page; `main` returns at once
//! there (no `window`), and this export fits the recalibration lines.

use wasm_bindgen::prelude::wasm_bindgen;

/// Fits both recalibration lines for a request from
/// `mgf_analysis_core::encode_fit_request`.
///
/// # Errors
///
/// Returns the decoding error message for a malformed request.
#[wasm_bindgen]
pub fn mgf_worker_fit(request: &[u8]) -> Result<Vec<u8>, String> {
    mgf_analysis_core::fit_request(request).map_err(|err| err.to_string())
}
