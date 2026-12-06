// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Chunked, buffering reader with byte-level lookahead over a [`ChunkSource`].

use crate::DEFAULT_CHUNK_SIZE;
use crate::buffer::ChunkBuffer;
use crate::bytes::ChunkSource;
use crate::error::StreamError;
use crate::progress::{PROGRESS_BYTE_INTERVAL, PROGRESS_TIME_INTERVAL_MS, ProgressThrottler};

/// Buffered, chunked reader with byte-level access.
#[derive(Debug)]
pub struct BlobCursor<F, S: ChunkSource> {
    inner: ChunkBuffer<S>,
    total_bytes: u64,
    chunk_size: usize,
    processed_before_buf: u64,
    progress: ProgressThrottler<F, fn() -> f64>,
}

impl<F, S> BlobCursor<F, S>
where
    F: FnMut(u64, u64),
    S: ChunkSource,
{
    /// Creates a new cursor reading from `source` with progress reporting.
    #[must_use]
    pub fn new(source: S, on_progress: F) -> Self {
        let total_bytes = source.total_bytes();
        Self {
            inner: ChunkBuffer::new(source),
            total_bytes,
            chunk_size: DEFAULT_CHUNK_SIZE,
            processed_before_buf: 0,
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

    /// Current position in the stream (including bytes in previous buffers).
    #[must_use]
    pub const fn processed(&self) -> u64 {
        self.processed_before_buf + self.inner.pos as u64
    }

    /// Total byte count passed to the constructor.
    #[must_use]
    pub const fn total_bytes(&self) -> u64 {
        self.total_bytes
    }

    /// Drops consumed bytes and pulls the next chunk from the source.
    ///
    /// Returns `Ok(true)` if buffered data remains, `Ok(false)` at end of stream.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError`] if the underlying chunk read fails.
    pub async fn fill(&mut self) -> Result<bool, StreamError> {
        let consumed = self.inner.pos as u64;
        if consumed != 0 {
            self.inner.compact_all();
            self.processed_before_buf += consumed;
        }

        if self
            .inner
            .pull_chunk(self.chunk_size, self.total_bytes)
            .await?
            .is_none()
        {
            if self.inner.buf.is_empty() {
                self.progress
                    .force_report(self.total_bytes, self.total_bytes);
                return Ok(false);
            }
            return Ok(true);
        }

        self.inner
            .report_and_yield(&mut self.progress, self.inner.source_read, self.total_bytes)
            .await;

        Ok(true)
    }

    /// Ensures at least one byte is available in the buffer.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError`] if reading the next chunk from the source fails.
    pub async fn ensure_any(&mut self) -> Result<bool, StreamError> {
        while self.inner.pos >= self.inner.buf.len() {
            let prev_read = self.inner.source_read;
            if !self.fill().await? {
                return Ok(false);
            }
            if self.inner.source_read == prev_read {
                return Err(StreamError::io(
                    "chunk fill returned true without reading bytes",
                ));
            }
        }
        Ok(true)
    }

    /// Peeks at the next byte without consuming it.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError`] if reading the next chunk from the source fails.
    pub async fn peek(&mut self) -> Result<Option<u8>, StreamError> {
        if self.ensure_any().await? {
            Ok(self.inner.buf.get(self.inner.pos).copied())
        } else {
            Ok(None)
        }
    }

    /// Reads the next byte and advances the cursor.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError`] if reading the next chunk from the source fails.
    pub async fn next_byte(&mut self) -> Result<Option<u8>, StreamError> {
        if self.ensure_any().await? {
            let byte = self.inner.buf.get(self.inner.pos).copied();
            if byte.is_some() {
                self.inner.pos += 1;
            }
            Ok(byte)
        } else {
            Ok(None)
        }
    }

    /// Skips ASCII JSON whitespace in the stream.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError`] if reading the next chunk from the source fails.
    pub async fn skip_ws(&mut self) -> Result<(), StreamError> {
        loop {
            let rest = self.remaining();
            if let Some(non_ws) = rest
                .iter()
                .position(|b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
            {
                self.inner.pos += non_ws;
                return Ok(());
            }
            self.inner.pos = self.inner.buf.len();
            if !self.ensure_any().await? {
                return Ok(());
            }
            if self.remaining().is_empty() {
                return Err(StreamError::io(
                    "ensure_any returned true without buffered bytes",
                ));
            }
        }
    }

    /// Returns the current position within the active buffer.
    #[must_use]
    pub const fn pos(&self) -> usize {
        self.inner.pos
    }

    /// Returns the unconsumed slice of the active buffer starting at `pos`.
    #[must_use]
    pub fn remaining(&self) -> &[u8] {
        self.inner.buf.get(self.inner.pos..).unwrap_or_default()
    }

    /// Returns the byte at the current buffer position, if buffered.
    #[must_use]
    pub fn current_byte(&self) -> Option<u8> {
        self.inner.buf.get(self.inner.pos).copied()
    }

    /// Advances the cursor position by `n`, clamped to the active buffer length.
    pub fn advance(&mut self, n: usize) {
        self.inner.pos = self.inner.pos.saturating_add(n).min(self.inner.buf.len());
    }
}

#[cfg(test)]
mod tests {
    use super::BlobCursor;
    use crate::bytes::{ChunkSource, SliceSource};
    use crate::error::StreamError;
    use futures_executor::block_on;

    #[derive(Debug)]
    struct ShortChunkSource<'a> {
        bytes: &'a [u8],
        max_per_read: usize,
    }

    impl ChunkSource for ShortChunkSource<'_> {
        fn total_bytes(&self) -> u64 {
            self.bytes.len() as u64
        }

        fn read_chunk(
            &self,
            start: u64,
            end: u64,
        ) -> impl std::future::Future<Output = Result<Vec<u8>, StreamError>> {
            let s = usize::try_from(start).unwrap_or(usize::MAX);
            let e = usize::try_from(end)
                .unwrap_or(usize::MAX)
                .min(s.saturating_add(self.max_per_read));
            std::future::ready(Ok(self
                .bytes
                .get(s..e.min(self.bytes.len()))
                .unwrap_or_default()
                .to_vec()))
        }

        async fn yield_now(&self) {}

        fn clock() -> fn() -> f64 {
            SliceSource::clock()
        }
    }

    #[derive(Debug)]
    struct EmptyChunkSource;

    impl ChunkSource for EmptyChunkSource {
        fn total_bytes(&self) -> u64 {
            4
        }

        fn read_chunk(
            &self,
            _start: u64,
            _end: u64,
        ) -> impl std::future::Future<Output = Result<Vec<u8>, StreamError>> {
            std::future::ready(Ok(Vec::new()))
        }

        async fn yield_now(&self) {}

        fn clock() -> fn() -> f64 {
            SliceSource::clock()
        }
    }

    #[test]
    fn short_reads_advance_only_by_returned_len_and_empty_chunk_errors() -> Result<(), StreamError>
    {
        block_on(async {
            let src = ShortChunkSource {
                bytes: b"abcdef",
                max_per_read: 2,
            };
            let mut cursor = BlobCursor::new(src, |_, _| {}).with_chunk_size(5);
            let mut out = Vec::new();
            while let Some(b) = cursor.next_byte().await? {
                out.push(b);
                assert!(out.len() <= 6, "short_reads loop exceeded input length");
            }
            assert_eq!(out, b"abcdef", "short reads must not skip unreturned bytes");

            let mut empty_cursor = BlobCursor::new(EmptyChunkSource, |_, _| {});
            let outcome = empty_cursor.fill().await;
            assert!(
                matches!(outcome, Err(StreamError::Io(_))),
                "empty chunk before EOF must error, got {outcome:?}"
            );
            Ok(())
        })
    }

    #[test]
    fn advance_saturates_at_buffer_length() {
        block_on(async {
            let mut cursor = BlobCursor::new(SliceSource::new(b"abc"), |_, _| {});
            assert!(matches!(cursor.fill().await, Ok(true)));
            cursor.advance(1);
            assert_eq!(cursor.pos(), 1);
            cursor.advance(usize::MAX);
            assert_eq!(cursor.pos(), 3);
        });
    }

    #[test]
    fn peek_and_next_byte_cross_chunk_boundaries() -> Result<(), crate::StreamError> {
        block_on(async {
            let data = b"hello!";
            let mut cursor = BlobCursor::new(SliceSource::new(data), |_, _| {}).with_chunk_size(0);
            let mut out = Vec::new();
            while let Some(peeked) = cursor.peek().await? {
                let next = cursor.next_byte().await?;
                assert_eq!(next, Some(peeked), "next_byte should match peeked byte");
                out.push(peeked);
                assert!(out.len() <= data.len(), "cursor loop exceeded input");
            }
            assert_eq!(out, data, "all bytes should match input");
            assert_eq!(cursor.processed(), 6, "processed count should match input");
            assert_eq!(cursor.total_bytes(), 6, "total_bytes should match input");
            assert_eq!(cursor.next_byte().await?, None, "EOF should yield None");
            Ok(())
        })
    }

    #[test]
    fn current_byte_and_processed_track_offset_across_fills() -> Result<(), crate::StreamError> {
        block_on(async {
            let mut cursor =
                BlobCursor::new(SliceSource::new(b"ABCDEF"), |_, _| {}).with_chunk_size(3);
            assert_eq!(cursor.current_byte(), None, "empty buffer has None");
            assert!(cursor.fill().await?, "first chunk fills buffer");
            assert_eq!(cursor.current_byte(), Some(b'A'));
            cursor.advance(2);
            assert_eq!(cursor.current_byte(), Some(b'C'));
            assert_eq!(
                cursor.processed(),
                2,
                "uncompacted offset adds to processed"
            );
            assert!(cursor.fill().await?, "second chunk compacts first 2 bytes");
            cursor.advance(1);
            assert_eq!(cursor.current_byte(), Some(b'D'));
            assert_eq!(
                cursor.processed(),
                3,
                "processed_before_buf (2) + pos (1) == 3"
            );
            cursor.advance(3);
            assert_eq!(cursor.current_byte(), None, "consumed buffer yields None");
            assert!(!cursor.fill().await?, "EOF fill returns false");
            Ok(())
        })
    }

    #[test]
    fn skip_ws_crosses_chunks_and_stops_at_eof() -> Result<(), crate::StreamError> {
        block_on(async {
            let data = b"  \t\r\n  xyz  \n";
            let mut cursor = BlobCursor::new(SliceSource::new(data), |_, _| {}).with_chunk_size(2);
            cursor.skip_ws().await?;
            assert_eq!(cursor.peek().await?, Some(b'x'), "should stop at 'x'");
            for expected in *b"xyz" {
                assert_eq!(cursor.next_byte().await?, Some(expected), "consume xyz");
            }
            cursor.skip_ws().await?;
            assert_eq!(cursor.peek().await?, None, "trailing ws should reach EOF");
            Ok(())
        })
    }

    #[test]
    fn ensure_any_reports_availability_before_and_after_refill_and_at_eof()
    -> Result<(), StreamError> {
        block_on(async {
            let mut cursor = BlobCursor::new(SliceSource::new(b"ab"), |_, _| {}).with_chunk_size(1);
            assert!(
                cursor.ensure_any().await?,
                "initial ensure_any must refill and return true"
            );
            assert_eq!(cursor.current_byte(), Some(b'a'), "first byte available");
            assert!(
                cursor.ensure_any().await?,
                "ensure_any with unconsumed byte returns true"
            );
            cursor.advance(1);
            assert!(
                cursor.ensure_any().await?,
                "ensure_any after consuming first chunk refills and returns true"
            );
            assert_eq!(cursor.current_byte(), Some(b'b'), "second byte available");
            cursor.advance(1);
            assert!(
                !cursor.ensure_any().await?,
                "ensure_any at EOF must return false"
            );
            Ok(())
        })
    }

    #[test]
    fn fill_reports_progress_on_first_chunk_and_total_at_eof() -> Result<(), StreamError> {
        use std::cell::RefCell;
        use std::rc::Rc;

        block_on(async {
            let chunk = 4 * 1024 * 1024;
            let total = 4 * 1024 * 1024 + 512;
            let data = vec![b'a'; total];
            let events = Rc::new(RefCell::new(Vec::new()));
            let sink = Rc::clone(&events);
            let mut cursor = BlobCursor::new(SliceSource::new(&data), move |p, t| {
                sink.borrow_mut().push((p, t));
            })
            .with_chunk_size(chunk);

            assert!(cursor.fill().await?, "first chunk available");
            assert_eq!(
                events.borrow().first().copied(),
                Some((chunk as u64, total as u64)),
                "first fill must report bytes read from source, not buffered pos=0"
            );
            cursor.advance(chunk);
            assert!(cursor.fill().await?, "tail chunk available");
            cursor.advance(512);
            assert!(!cursor.fill().await?, "EOF fill returns false");
            assert_eq!(
                events.borrow().last().copied(),
                Some((total as u64, total as u64)),
                "EOF fill must flush final (total, total) progress report"
            );
            Ok(())
        })
    }
}
