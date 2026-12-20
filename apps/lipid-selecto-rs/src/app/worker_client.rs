// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Page side of the classification worker (`public/lipid_worker.js`).
//!
//! The worker is started once per page through [`upload::ByteWorker`]. When
//! it cannot start, callers classify on the page instead.

use std::rc::Rc;

use lipid_core::{SpectrumBlock, apply_response, encode_request};
use upload::ByteWorker;

/// Script served next to `index.html`.
const WORKER_SCRIPT: &str = "lipid_worker.js";
/// How long the worker may take to load the module and the index.
const START_TIMEOUT_MS: i32 = 30_000;

/// The page's worker and how its index load went.
pub(super) struct ClassifyWorker {
    worker: Rc<ByteWorker>,
    /// Why the worker has no LMSD index; `None` when it loaded.
    pub(super) index_error: Option<String>,
}

/// The page's worker, started on first use; the error says why there is none.
#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded runtime captures JsFuture"
)]
pub(super) async fn classify_worker() -> Result<ClassifyWorker, String> {
    let worker = ByteWorker::shared(WORKER_SCRIPT, START_TIMEOUT_MS).await?;
    Ok(ClassifyWorker {
        index_error: worker.ready_text("indexError"),
        worker,
    })
}

impl ClassifyWorker {
    /// Classifies `blocks` in the worker and writes the results into them.
    #[expect(
        clippy::future_not_send,
        reason = "wasm32 single-threaded runtime captures JsFuture"
    )]
    pub(super) async fn classify(&self, blocks: &mut [SpectrumBlock]) -> Result<(), String> {
        let response = self.worker.request(&encode_request(blocks)).await?;
        apply_response(blocks, &response).map_err(|err| err.to_string())
    }
}
