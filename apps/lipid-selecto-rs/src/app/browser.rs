// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! WASM streaming file ingestion and cooperative chunked classification.

use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;
use lipid_core::{
    BlockExtractor, LipidFormat, build_analysis_from_classified, classify_blocks, example_smiles,
    lmsd_classes,
};
use stream_io::{BlobLines, ChunkSource, SliceSource};
use upload::{Blob, BlobSource};

use super::UploadCtx;
use super::types::MAX_GALLERY_ITEMS;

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

#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded executor captures Dioxus Signals and TimeoutFuture"
)]
async fn classify_in_chunks(
    ctx: &UploadCtx,
    blocks: &mut [lipid_core::SpectrumBlock],
    all_classes: &'static [lipid_core::ChemicalClass],
    expected_gen: u64,
) -> bool {
    let mut status = ctx.status;
    let total = blocks.len();
    let mut processed = 0usize;
    for chunk in blocks.chunks_mut(500) {
        if is_stale(ctx, expected_gen) {
            return false;
        }
        classify_blocks(chunk, all_classes);
        processed += chunk.len();
        status.set(format!("Classifying… {processed}/{total} entries"));
        TimeoutFuture::new(0).await;
        if is_stale(ctx, expected_gen) {
            return false;
        }
    }
    true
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
    loop {
        match reader.next_line().await {
            Ok(Some(line)) => {
                if is_stale(ctx, expected_gen) {
                    return;
                }
                line_count += 1;
                extractor.push_line(&line);
                if line_count.is_multiple_of(500) {
                    status.set(format!("Reading file… {line_count} lines parsed"));
                    TimeoutFuture::new(0).await;
                    if is_stale(ctx, expected_gen) {
                        return;
                    }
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

    status.set(format!("Parsed {line_count} lines — classifying…"));
    let all_classes = lmsd_classes();
    let total = blocks.len();
    if !classify_in_chunks(ctx, &mut blocks, all_classes, expected_gen).await {
        return;
    }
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
        "Done — {block_count} entries analyzed (showing {gallery_count} gallery items)."
    ));
    busy.set(false);
}
