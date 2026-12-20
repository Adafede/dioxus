// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Fits both recalibration lines in `public/mgf_worker.js`, so the page stays
//! responsive while twelve Theil–Sen lines are fitted, or on the page when
//! the worker cannot start.

use mgf_analysis_core::{
    FileFits, PrecursorStats, decode_fit_response, encode_fit_request, fit_file,
};
use upload::ByteWorker;

/// Script served next to `index.html`.
const WORKER_SCRIPT: &str = "mgf_worker.js";
/// How long the worker may take to load the module.
const START_TIMEOUT_MS: i32 = 30_000;

#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded runtime captures JsFuture"
)]
async fn fit_in_worker(stats: &PrecursorStats) -> Result<FileFits, String> {
    let worker = ByteWorker::shared(WORKER_SCRIPT, START_TIMEOUT_MS).await?;
    let reply = worker.request(&encode_fit_request(stats)).await?;
    decode_fit_response(&reply).map_err(|err| err.to_string())
}

/// Both fits of `stats`, and whether they were computed on the page because
/// the worker failed (with its reason).
#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded runtime captures JsFuture"
)]
pub(super) async fn fit(stats: &PrecursorStats) -> (FileFits, Option<String>) {
    match fit_in_worker(stats).await {
        Ok(fits) => (fits, None),
        Err(err) => (fit_file(stats), Some(err)),
    }
}
