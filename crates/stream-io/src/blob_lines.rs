// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Line-oriented chunked reader for text-based file formats.

use std::borrow::Cow;

use crate::DEFAULT_CHUNK_SIZE;
use crate::buffer::ChunkBuffer;
use crate::bytes::ChunkSource;
use crate::error::StreamError;
use crate::progress::{PROGRESS_BYTE_INTERVAL, PROGRESS_TIME_INTERVAL_MS, ProgressThrottler};

/// Default cap on a single buffered line (`64 MiB`).
const DEFAULT_MAX_LINE_BYTES: usize = 64 * 1024 * 1024;

#[inline]
fn decode_utf8_cow(bytes: &[u8]) -> Cow<'_, str> {
    std::str::from_utf8(bytes).map_or_else(|_| String::from_utf8_lossy(bytes), Cow::Borrowed)
}

/// A line-oriented, chunked reader yielding lines without trailing `\n` or `\r\n`.
///
/// Invalid UTF-8 byte sequences are decoded lossily via [`String::from_utf8_lossy`].
#[derive(Debug)]
pub struct BlobLines<F, S: ChunkSource> {
    inner: ChunkBuffer<S>,
    /// Buffer index (`>= inner.pos`) up to which no `\n` has been seen yet.
    scan_offset: usize,
    total_bytes: u64,
    chunk_size: usize,
    max_line_bytes: usize,
    progress: ProgressThrottler<F, fn() -> f64>,
}

impl<F, S> BlobLines<F, S>
where
    F: FnMut(u64, u64),
    S: ChunkSource,
{
    /// Creates a new line reader over `source`.
    #[must_use]
    pub fn new(source: S, on_progress: F) -> Self {
        let total_bytes = source.total_bytes();
        Self {
            inner: ChunkBuffer::new(source),
            scan_offset: 0,
            total_bytes,
            chunk_size: DEFAULT_CHUNK_SIZE,
            max_line_bytes: DEFAULT_MAX_LINE_BYTES,
            progress: ProgressThrottler::new(
                on_progress,
                S::clock(),
                PROGRESS_BYTE_INTERVAL,
                PROGRESS_TIME_INTERVAL_MS,
            ),
        }
    }

    /// Overrides the chunk size, clamped to at least 1 byte.
    #[must_use]
    pub fn with_chunk_size(mut self, bytes: usize) -> Self {
        self.chunk_size = bytes.max(1);
        self
    }

    /// Overrides the maximum allowed line length in bytes, clamped to at least 1 byte.
    #[must_use]
    pub const fn with_max_line_bytes(mut self, bytes: usize) -> Self {
        self.max_line_bytes = if bytes == 0 { 1 } else { bytes };
        self
    }

    /// Total bytes in the source.
    #[must_use]
    pub const fn total_bytes(&self) -> u64 {
        self.total_bytes
    }

    /// Returns the next line as a borrowed `&str` when valid UTF-8, or `Ok(None)` at end-of-stream.
    ///
    /// Invalid UTF-8 sequences fall back to [`String::from_utf8_lossy`].
    ///
    /// # Errors
    ///
    /// Returns [`StreamError`] if reading the next chunk fails or a line
    /// exceeds the configured maximum byte length.
    pub async fn next_line_borrowed(&mut self) -> Result<Option<Cow<'_, str>>, StreamError> {
        let (start, content_end) = loop {
            if let Some((start, content_end, next_pos)) = self.locate_line_in_buffer()? {
                self.inner.pos = next_pos;
                self.scan_offset = next_pos;
                break (start, content_end);
            }
            let buffered = self.inner.buf.get(self.inner.pos..).unwrap_or_default();
            // Exclude a trailing `\r` mid-stream because `\r\n` may straddle a chunk boundary.
            let pending_len =
                if self.inner.source_read < self.total_bytes && buffered.ends_with(b"\r") {
                    buffered.len().saturating_sub(1)
                } else {
                    buffered.len()
                };
            if pending_len > self.max_line_bytes {
                return Err(StreamError::LineTooLong {
                    max_bytes: self.max_line_bytes,
                });
            }

            if self.inner.source_read >= self.total_bytes {
                let start = self.inner.pos;
                let end = self.inner.buf.len();
                if start >= end {
                    self.progress
                        .force_report(self.total_bytes, self.total_bytes);
                    return Ok(None);
                }
                self.inner.pos = end;
                self.scan_offset = end;
                break (start, end);
            }

            let prev_read = self.inner.source_read;
            self.load_next_chunk().await?;
            if self.inner.source_read == prev_read {
                return Err(StreamError::io("chunk load made no forward progress"));
            }
        };
        let bytes = self.inner.buf.get(start..content_end).unwrap_or_default();
        Ok(Some(decode_utf8_cow(bytes)))
    }

    /// Returns the next line from the stream, or `Ok(None)` at end-of-stream.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError`] if reading the next chunk fails or a line
    /// exceeds the configured maximum byte length.
    pub async fn next_line(&mut self) -> Result<Option<String>, StreamError> {
        self.next_line_borrowed()
            .await
            .map(|opt| opt.map(Cow::into_owned))
    }

    #[inline]
    fn locate_line_in_buffer(&mut self) -> Result<Option<(usize, usize, usize)>, StreamError> {
        let search_start = self.scan_offset.max(self.inner.pos);
        let Some(search_slice) = self.inner.buf.get(search_start..) else {
            self.scan_offset = self.inner.buf.len();
            return Ok(None);
        };
        if let Some(rel_nl) = search_slice.iter().position(|b| *b == b'\n') {
            let nl_idx = search_start + rel_nl;
            let start = self.inner.pos;
            let Some(line_bytes) = self.inner.buf.get(start..nl_idx) else {
                return Ok(None);
            };
            let content_end = if line_bytes.ends_with(b"\r") {
                nl_idx.saturating_sub(1)
            } else {
                nl_idx
            };
            if content_end.saturating_sub(start) > self.max_line_bytes {
                return Err(StreamError::LineTooLong {
                    max_bytes: self.max_line_bytes,
                });
            }
            Ok(Some((start, content_end, nl_idx + 1)))
        } else {
            self.scan_offset = self.inner.buf.len();
            Ok(None)
        }
    }

    async fn load_next_chunk(&mut self) -> Result<(), StreamError> {
        self.inner.compact_all();
        self.scan_offset = self.inner.buf.len();
        let read_cap = self
            .max_line_bytes
            .saturating_add(2)
            .saturating_sub(self.inner.buf.len());
        if read_cap == 0 {
            return Err(StreamError::LineTooLong {
                max_bytes: self.max_line_bytes,
            });
        }
        let read_size = self.chunk_size.min(read_cap);
        if self
            .inner
            .pull_chunk(read_size, self.total_bytes)
            .await?
            .is_some()
        {
            self.inner
                .report_and_yield(&mut self.progress, self.inner.source_read, self.total_bytes)
                .await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
