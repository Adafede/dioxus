// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

#![expect(
    clippy::future_not_send,
    reason = "wasm32 JsFuture and JsValue interop futures are single-threaded"
)]

use std::cell::RefCell;

use js_sys::{JSON, Promise, Reflect, Uint8Array};
use smellfish_core::model::{
    NpScore, RdkitInspectResponse, parse_bridge_diagnostics_json, parse_rdkit_inspect_json,
};
use smellfish_core::np_score::NpModel;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

thread_local! {
    static NP_MODEL: RefCell<Option<NpModel>> = const { RefCell::new(None) };
}

/// Ensures the pure-Rust Ertl [`NpModel`] is parsed from the preloaded `np_model.bin` buffer.
///
/// # Errors
///
/// Returns a diagnostic message if the bridge bytes cannot be fetched or fail validation.
pub(crate) async fn ensure_np_model() -> Result<(), String> {
    if NP_MODEL.with(|cell| cell.borrow().is_some()) {
        return Ok(());
    }
    let val = bridge_call("getNpModelBytes", &[]).await?;
    if val.is_null() || val.is_undefined() {
        return Err("np_model.bin bytes unavailable from JS bridge".to_string());
    }
    let arr = val
        .dyn_into::<Uint8Array>()
        .map_err(|_| "getNpModelBytes did not return a Uint8Array".to_string())?;
    let model = NpModel::from_bytes(&arr.to_vec()).map_err(|err| err.to_string())?;
    NP_MODEL.with(|cell| {
        *cell.borrow_mut() = Some(model);
    });
    Ok(())
}

/// Collects asset-loading warnings reported by the `RDKit.js` bridge.
pub(crate) async fn bridge_warnings() -> Vec<String> {
    let value = match bridge_call("diagnostics", &[]).await {
        Ok(val) => val,
        Err(err) => {
            return vec![format!("RDKit bridge diagnostics unavailable: {err}")];
        }
    };
    let Some(text) = JSON::stringify(&value).ok().and_then(|val| val.as_string()) else {
        return vec!["RDKit bridge diagnostics could not be serialized".to_string()];
    };
    match parse_bridge_diagnostics_json(&text) {
        Ok(diag) => diag.into_warnings(),
        Err(err) => vec![format!("RDKit bridge diagnostics invalid JSON: {err}")],
    }
}

/// Parses `smiles` once to compute motifs and (when the Ertl model is loaded)
/// the NP-likeness score and calibrated natural-product probability.
pub(crate) fn inspect_and_score_smiles_rust(
    smiles: &str,
) -> (
    Result<smellfish_core::motifs::MotifInspection, String>,
    Result<(NpScore, f64), String>,
) {
    NP_MODEL.with(|cell| {
        let borrow = cell.borrow();
        let Some(model) = borrow.as_ref() else {
            return (
                smellfish_core::motifs::inspect_smiles(smiles),
                Err("Ertl NP model is not loaded".to_string()),
            );
        };
        match smellfish_core::np_probability::inspect_and_score_smiles(model, smiles) {
            Ok((inspection, np, probability)) => (Ok(inspection), Ok((np, probability))),
            Err(err) => (
                smellfish_core::motifs::inspect_smiles(smiles),
                Err(err.to_string()),
            ),
        }
    })
}

/// Read a [`web_sys::Blob`] as text via the File API.
///
/// # Errors
///
/// Returns an error if the file read promise is rejected or does not resolve
/// to a string.
pub(crate) async fn read_file_text(file: &web_sys::Blob) -> Result<String, String> {
    let promise = file.text();
    let value = JsFuture::from(promise)
        .await
        .map_err(|err| format!("failed to read file: {}", js_error_text(&err)))?;
    value
        .as_string()
        .ok_or_else(|| "file did not resolve to text".to_string())
}

/// Depicts a SMILES string with the `RDKit.js` bridge, drawing the
/// `highlight_json` colours from [`smellfish_core::motifs::Highlight`], and
/// returns its `InChIKey`, descriptors and stereo tags.
///
/// # Errors
///
/// Returns an error if the bridge call fails or the JSON response cannot be deserialized.
pub(crate) async fn inspect_smiles(
    smiles: &str,
    highlight_json: &str,
) -> Result<RdkitInspectResponse, String> {
    let value = bridge_call("inspect", &[smiles, highlight_json]).await?;
    let text = JSON::stringify(&value)
        .ok()
        .and_then(|val| val.as_string())
        .ok_or_else(|| "rdkit.js returned a non-serializable value".to_string())?;
    parse_rdkit_inspect_json(&text).map_err(|err| err.to_string())
}

/// `message` of a thrown `Error`, or the thrown string itself.
fn js_error_text(err: &JsValue) -> String {
    err.dyn_ref::<js_sys::Error>()
        .map(|e| String::from(e.message()))
        .or_else(|| err.as_string())
        .unwrap_or_else(|| "unknown error".to_string())
}

async fn bridge_call(method: &str, args: &[&str]) -> Result<JsValue, String> {
    let window = web_sys::window().ok_or_else(|| "window is unavailable".to_string())?;
    let window_value = JsValue::from(window);
    let bridge = Reflect::get(&window_value, &JsValue::from_str("__smilesRdkit"))
        .map_err(|_| "rdkit.js bridge lookup failed".to_string())?;
    if bridge.is_null() || bridge.is_undefined() {
        return Err("rdkit.js bridge is unavailable".to_string());
    }

    let ready = Reflect::get(&bridge, &JsValue::from_str("ready"))
        .map_err(|_| "rdkit.js readiness promise missing".to_string())?;
    if let Ok(promise) = ready.dyn_into::<Promise>() {
        JsFuture::from(promise)
            .await
            .map_err(|err| format!("rdkit.js failed to initialize: {}", js_error_text(&err)))?;
    }

    let function = Reflect::get(&bridge, &JsValue::from_str(method))
        .map_err(|_| format!("rdkit.js method '{method}' not found"))?
        .dyn_into::<js_sys::Function>()
        .map_err(|_| format!("rdkit.js method '{method}' is not callable"))?;

    let result = match args {
        [] => function.call0(&bridge),
        [one] => function.call1(&bridge, &JsValue::from_str(one)),
        [one, two, ..] => function.call2(&bridge, &JsValue::from_str(one), &JsValue::from_str(two)),
    }
    .map_err(|err| format!("rdkit.js {method} call failed: {}", js_error_text(&err)))?;

    match result.dyn_into::<Promise>() {
        Ok(promise) => JsFuture::from(promise)
            .await
            .map_err(|err| format!("rdkit.js {method} failed: {}", js_error_text(&err))),
        Err(val) => Ok(val),
    }
}
