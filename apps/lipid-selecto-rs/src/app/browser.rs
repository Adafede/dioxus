// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! WASM streaming file ingestion, and classification in a Web Worker with
//! a time-budgeted fallback on the page.

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;
use lipid_core::lookup::LmsdIndex;
use lipid_core::{
    BlockExtractor, LipidFormat, build_analysis_from_classified, classify_blocks,
    classify_blocks_with_index, example_smiles, lmsd_classes,
};
use stream_io::{BlobLines, ChunkSource, SliceSource};
use upload::{Blob, BlobSource};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use super::UploadCtx;
use super::types::MAX_GALLERY_ITEMS;
use super::worker_client::{ClassifyWorker, classify_worker};

/// Reads `blob` in chunks via `BlobSource` and classifies parsed spectra asynchronously.
pub(super) fn start_analysis(
    blob: Blob,
    source_name: String,
    ctx: &UploadCtx,
    initial_format: Option<LipidFormat>,
) {
    let expected_gen = begin_new_upload(ctx);
    let ctx = *ctx;
    spawn(async move {
        run_source(
            BlobSource::new(&blob),
            source_name,
            &ctx,
            initial_format,
            expected_gen,
        )
        .await;
    });
}

/// Loads the curated 204-lipid dataset directly from memory via [`SliceSource`].
pub(super) fn load_example_dataset(ctx: &UploadCtx) {
    let expected_gen = begin_new_upload(ctx);
    let fmt = Some(LipidFormat::Smiles);
    let mut input_format = ctx.input_format;
    input_format.set(fmt);
    let text = example_smiles().join("\n");
    let ctx = *ctx;
    spawn(async move {
        run_source(
            SliceSource::new(text.as_bytes()),
            "example_lipids.smi".to_string(),
            &ctx,
            fmt,
            expected_gen,
        )
        .await;
    });
}

fn begin_new_upload(ctx: &UploadCtx) -> u64 {
    let mut generation = ctx.generation;
    let next_gen = generation.advance();
    let mut busy = ctx.busy;
    let mut mz_min_text = ctx.mz_min_text;
    let mut mz_max_text = ctx.mz_max_text;
    let mut precursor_min_text = ctx.precursor_min_text;
    let mut precursor_max_text = ctx.precursor_max_text;
    let mut adduct_filter = ctx.adduct_filter;
    let mut analysis = ctx.analysis;
    busy.set(true);
    mz_min_text.set(String::new());
    mz_max_text.set(String::new());
    precursor_min_text.set(String::new());
    precursor_max_text.set(String::new());
    adduct_filter.set(String::new());
    analysis.set(None);
    next_gen
}

fn is_stale(ctx: &UploadCtx, expected_gen: u64) -> bool {
    !ctx.generation.is_current(expected_gen)
}

/// Served path of the LMSD lookup index (built by `crates/bench`).
const LMSD_INDEX_URL: &str = "lmsd_index.bin";

thread_local! {
    /// `None` until the first load attempt; then the index, or the reason it failed.
    static LMSD_INDEX: RefCell<Option<Result<Rc<LmsdIndex>, String>>> = const { RefCell::new(None) };
}

#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded runtime captures JsFuture"
)]
async fn fetch_lmsd_index() -> Result<LmsdIndex, String> {
    let win = web_sys::window().ok_or_else(|| "browser window unavailable".to_owned())?;
    let resp: web_sys::Response = JsFuture::from(win.fetch_with_str(LMSD_INDEX_URL))
        .await
        .map_err(|err| format!("fetch failed: {err:?}"))?
        .dyn_into()
        .map_err(|err| format!("not a fetch response: {err:?}"))?;
    if !resp.ok() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let buffer = JsFuture::from(
        resp.array_buffer()
            .map_err(|err| format!("arrayBuffer() failed: {err:?}"))?,
    )
    .await
    .map_err(|err| format!("reading body failed: {err:?}"))?;
    let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
    LmsdIndex::from_bytes(&bytes).map_err(|err| err.to_string())
}

/// Loads the LMSD index once per page; later calls reuse the result.
#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded runtime captures JsFuture"
)]
async fn lmsd_index() -> Result<Rc<LmsdIndex>, String> {
    if let Some(cached) = LMSD_INDEX.with(|slot| slot.borrow().clone()) {
        return cached;
    }
    let loaded = fetch_lmsd_index().await.map(Rc::new);
    LMSD_INDEX.with(|slot| *slot.borrow_mut() = Some(loaded.clone()));
    loaded
}

/// Page time spent classifying before yielding to the event loop.
const FRAME_BUDGET_MS: f64 = 8.0;
/// Blocks per worker request: small enough for progress and cancellation.
const WORKER_BATCH: usize = 2_000;

/// Classifies on the page, yielding after each [`FRAME_BUDGET_MS`] of work.
#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded executor captures Dioxus Signals and TimeoutFuture"
)]
async fn classify_on_page(
    ctx: &UploadCtx,
    blocks: &mut [lipid_core::SpectrumBlock],
    all_classes: &'static [lipid_core::ChemicalClass],
    index: Option<&LmsdIndex>,
    expected_gen: u64,
) -> bool {
    let mut status = ctx.status;
    let total = blocks.len();
    let mut slice_start = js_sys::Date::now();
    for (done, block) in blocks.iter_mut().enumerate() {
        let one = std::slice::from_mut(block);
        match index {
            Some(index) => classify_blocks_with_index(one, all_classes, index),
            None => classify_blocks(one, all_classes),
        }
        if js_sys::Date::now() - slice_start >= FRAME_BUDGET_MS {
            status.set(format!("Classifying… {}/{total} entries", done + 1));
            TimeoutFuture::new(0).await;
            if is_stale(ctx, expected_gen) {
                return false;
            }
            slice_start = js_sys::Date::now();
        }
    }
    true
}

/// Classifies in the worker; `Ok(false)` when the upload went stale.
#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded executor captures Dioxus Signals and JsFuture"
)]
async fn classify_in_worker(
    ctx: &UploadCtx,
    blocks: &mut [lipid_core::SpectrumBlock],
    worker: &ClassifyWorker,
    expected_gen: u64,
) -> Result<bool, String> {
    let mut status = ctx.status;
    let total = blocks.len();
    let mut processed = 0usize;
    for batch in blocks.chunks_mut(WORKER_BATCH) {
        status.set(format!(
            "Classifying in a background worker… {processed}/{total} entries"
        ));
        worker.classify(batch).await?;
        if is_stale(ctx, expected_gen) {
            return Ok(false);
        }
        processed += batch.len();
    }
    Ok(true)
}

fn index_note(err: Option<&str>) -> String {
    err.map_or_else(String::new, |err| {
        format!(" LIPID MAPS index unavailable ({err}); classes come from the curated rules alone.")
    })
}

/// Classifies `blocks` in the worker, or on the page when the worker is
/// unavailable; `None` when the upload went stale. The returned note
/// explains a missing index (empty when the index loaded).
#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded executor captures Dioxus Signals and TimeoutFuture"
)]
async fn classify_stage(
    ctx: &UploadCtx,
    blocks: &mut [lipid_core::SpectrumBlock],
    line_count: usize,
    expected_gen: u64,
) -> Option<String> {
    let mut status = ctx.status;
    status.set(format!(
        "Parsed {line_count} lines — loading the LIPID MAPS index…"
    ));
    let worker_failure = match classify_worker().await {
        Ok(worker) => {
            if is_stale(ctx, expected_gen) {
                return None;
            }
            match classify_in_worker(ctx, blocks, &worker, expected_gen).await {
                Ok(true) => return Some(index_note(worker.index_error.as_deref())),
                Ok(false) => return None,
                Err(err) => err,
            }
        }
        Err(err) => err,
    };
    web_sys::console::warn_1(
        &format!("Classifying on the page; the worker is unavailable: {worker_failure}").into(),
    );
    let index = lmsd_index().await;
    if is_stale(ctx, expected_gen) {
        return None;
    }
    let note = index_note(index.as_ref().err().map(String::as_str));
    let index_ref = index.as_deref().ok();
    classify_on_page(ctx, blocks, lmsd_classes(), index_ref, expected_gen)
        .await
        .then_some(note)
}

#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded executor captures Dioxus Signals and TimeoutFuture"
)]
async fn run_source<S: ChunkSource>(
    source: S,
    source_name: String,
    ctx: &UploadCtx,
    initial_format: Option<LipidFormat>,
    expected_gen: u64,
) {
    if is_stale(ctx, expected_gen) {
        return;
    }
    let mut file_name = ctx.file_name;
    let mut status = ctx.status;
    let mut busy = ctx.busy;
    let mut analysis = ctx.analysis;
    let mut input_format = ctx.input_format;
    let total_bytes = source.total_bytes();
    file_name.set(source_name);
    status.set(format!("Reading {total_bytes} bytes…"));
    busy.set(true);

    let ctx_cb = *ctx;
    let mut reader = BlobLines::new(source, move |processed, total| {
        if !is_stale(&ctx_cb, expected_gen) {
            let mut status = ctx_cb.status;
            status.set(format!(
                "Reading file… {}/{} bytes",
                processed.min(total),
                total
            ));
        }
    });
    let mut extractor = BlockExtractor::with_format(initial_format);
    let mut line_count = 0usize;
    let mut slice_start = js_sys::Date::now();
    loop {
        match reader.next_line_borrowed().await {
            Ok(Some(line)) => {
                if is_stale(ctx, expected_gen) {
                    return;
                }
                line_count += 1;
                extractor.push_line(&line);
                if line_count.is_multiple_of(64)
                    && js_sys::Date::now() - slice_start >= FRAME_BUDGET_MS
                {
                    status.set(format!("Reading file… {line_count} lines parsed"));
                    TimeoutFuture::new(0).await;
                    if is_stale(ctx, expected_gen) {
                        return;
                    }
                    slice_start = js_sys::Date::now();
                }
            }
            Ok(None) => break,
            Err(err) => {
                if !is_stale(ctx, expected_gen) {
                    analysis.set(None);
                    status.set(format!("Error reading file: {err}"));
                    busy.set(false);
                }
                return;
            }
        }
    }
    if is_stale(ctx, expected_gen) {
        return;
    }

    if initial_format.is_none()
        && let Some(detected) = extractor.detected_format()
    {
        input_format.set(Some(detected));
    }
    let mut blocks = extractor.finish();
    if blocks.is_empty() {
        analysis.set(None);
        status.set("No valid entries found in the file.".to_string());
        busy.set(false);
        return;
    }

    let total = blocks.len();
    let Some(index_note) = classify_stage(ctx, &mut blocks, line_count, expected_gen).await else {
        return;
    };
    let all_classes = lmsd_classes();
    status.set(format!("Classified {total} entries — building gallery…"));
    TimeoutFuture::new(0).await;
    if is_stale(ctx, expected_gen) {
        return;
    }

    let result = build_analysis_from_classified(blocks, MAX_GALLERY_ITEMS, all_classes);
    if is_stale(ctx, expected_gen) {
        return;
    }
    let block_count = result.blocks.len();
    let gallery_count = result.gallery.len();
    analysis.set(Some(result));
    status.set(format!(
        "Done — {block_count} entries analyzed (showing {gallery_count} gallery items).{index_note}"
    ));
    busy.set(false);
}
