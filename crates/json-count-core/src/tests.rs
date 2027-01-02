// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the json-count-rs project

use futures_executor::block_on;
use stream_io::{BlobCursor, SliceSource};

use crate::JsonCountError;
use crate::container::ScanBuffers;
use crate::scanner::{count_value_with_bufs, scan_columns};
use crate::strings::read_json_key_into;

mod boundaries;
mod escaping;
mod sorting;
mod streaming;
mod validation;

pub(super) fn cursor(bytes: &[u8], chunk: usize) -> BlobCursor<fn(u64, u64), SliceSource<'_>> {
    let on_progress: fn(u64, u64) = |_, _| {};
    BlobCursor::new(SliceSource::new(bytes), on_progress).with_chunk_size(chunk)
}

pub(super) fn count_str(input: &str) -> Result<u64, JsonCountError> {
    let mut cur = cursor(input.as_bytes(), 64);
    let mut bufs = ScanBuffers::default();
    block_on(count_value_with_bufs(&mut cur, &mut bufs))
}

pub(super) async fn read_json_key<F: FnMut(u64, u64), S: stream_io::ChunkSource>(
    cur: &mut BlobCursor<F, S>,
) -> Result<String, JsonCountError> {
    let mut raw = Vec::new();
    let mut out = String::new();
    read_json_key_into(cur, &mut raw, &mut out).await?;
    Ok(out)
}

pub(super) fn columns(json: &str, chunk: usize) -> Result<Vec<(String, u64)>, JsonCountError> {
    let mut cur = cursor(json.as_bytes(), chunk);
    block_on(scan_columns(&mut cur))
        .map(|cols| cols.into_iter().map(|c| (c.key, c.count)).collect())
}
