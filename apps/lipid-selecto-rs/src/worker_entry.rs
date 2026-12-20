// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Functions `public/lipid_worker.js` calls inside a Web Worker.
//!
//! The worker imports the same module as the page; `main` returns at once
//! there (no `window`), and these exports do the classification.

use std::cell::RefCell;

use lipid_core::lookup::LmsdIndex;
use lipid_core::{classify_request, lmsd_classes};
use wasm_bindgen::prelude::wasm_bindgen;

thread_local! {
    static INDEX: RefCell<Option<LmsdIndex>> = const { RefCell::new(None) };
}

/// Parses the LMSD index for later [`lipid_worker_classify`] calls.
///
/// # Errors
///
/// Returns the parse error message when `bytes` is not an index.
#[wasm_bindgen]
pub fn lipid_worker_load_index(bytes: &[u8]) -> Result<(), String> {
    let index = LmsdIndex::from_bytes(bytes).map_err(|err| err.to_string())?;
    INDEX.with(|slot| *slot.borrow_mut() = Some(index));
    Ok(())
}

/// Classifies a request from `lipid_core::encode_request`.
///
/// # Errors
///
/// Returns the decoding error message for a malformed request.
#[wasm_bindgen]
pub fn lipid_worker_classify(request: &[u8]) -> Result<Vec<u8>, String> {
    INDEX.with(|slot| {
        classify_request(request, lmsd_classes(), slot.borrow().as_ref())
            .map_err(|err| err.to_string())
    })
}
