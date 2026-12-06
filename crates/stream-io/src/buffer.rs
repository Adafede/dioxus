// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Shared buffer compaction and chunk refill helper for chunked readers.

use crate::bytes::ChunkSource;
use crate::error::StreamError;
use crate::progress::ProgressThrottler;

/// Shared buffered-chunk state used by both [`crate::BlobCursor`] and [`crate::BlobLines`].
#[derive(Debug)]
pub(crate) struct ChunkBuffer<S> {
    pub(crate) source: S,
    pub(crate) buf: Vec<u8>,
    pub(crate) pos: usize,
    pub(crate) source_read: u64,
}

impl<S: ChunkSource> ChunkBuffer<S> {
    #[must_use]
    pub(crate) const fn new(source: S) -> Self {
        Self {
            source,
            buf: Vec::new(),
            pos: 0,
            source_read: 0,
        }
    }

    /// Discards bytes before `pos` and resets `pos` to `0`.
    pub(crate) fn compact_all(&mut self) {
        if self.pos == 0 {
            return;
        }
        if self.pos >= self.buf.len() {
            self.buf.clear();
        } else {
            self.buf.drain(..self.pos);
        }
        self.pos = 0;
    }

    /// Pulls the next `chunk_size` slice up to `total_limit` and updates `source_read`.
    ///
    /// Returns the `(start, end)` range read, or `None` when `source_read >= total_limit`.
    pub(crate) async fn pull_chunk(
        &mut self,
        chunk_size: usize,
        total_limit: u64,
    ) -> Result<Option<(u64, u64)>, StreamError> {
        let start = self.source_read;
        let end = start.saturating_add(chunk_size as u64).min(total_limit);
        if start >= end {
            return Ok(None);
        }

        let chunk = self.source.read_chunk(start, end).await?;
        let read_len = chunk.len() as u64;
        if read_len == 0 {
            return Err(StreamError::io(
                "unexpected EOF: source returned empty chunk",
            ));
        }
        if read_len > end - start {
            return Err(StreamError::io("source returned more bytes than requested"));
        }
        if self.buf.is_empty() {
            self.buf = chunk;
        } else {
            self.buf.extend_from_slice(&chunk);
        }
        self.source_read = start.saturating_add(read_len);
        Ok(Some((start, self.source_read)))
    }

    /// Reports progress if due and yields to the scheduler when a report fired.
    pub(crate) async fn report_and_yield<F: FnMut(u64, u64)>(
        &self,
        progress: &mut ProgressThrottler<F, fn() -> f64>,
        reported_bytes: u64,
        total_bytes: u64,
    ) {
        if progress.maybe_report(reported_bytes, total_bytes) {
            self.source.yield_now().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ChunkBuffer;
    use crate::bytes::{ChunkSource, SliceSource};
    use crate::progress::ProgressThrottler;
    use futures_executor::block_on;

    #[test]
    fn report_and_yield_invokes_progress_callback_when_due() {
        let buf = ChunkBuffer::new(SliceSource::new(b"abcd"));
        let mut seen = Vec::new();
        let mut throttler = ProgressThrottler::new(
            |done, total| seen.push((done, total)),
            SliceSource::clock(),
            1,
            f64::INFINITY,
        );
        block_on(buf.report_and_yield(&mut throttler, 2, 4));
        assert_eq!(seen, vec![(2, 4)], "report_and_yield must invoke callback");
    }

    #[derive(Debug)]
    struct OversizedChunkSource;

    impl ChunkSource for OversizedChunkSource {
        fn total_bytes(&self) -> u64 {
            4
        }

        fn read_chunk(
            &self,
            _start: u64,
            _end: u64,
        ) -> impl std::future::Future<Output = Result<Vec<u8>, crate::StreamError>> {
            std::future::ready(Ok(vec![b'x'; 8]))
        }

        async fn yield_now(&self) {}

        fn clock() -> fn() -> f64 {
            SliceSource::clock()
        }
    }

    #[derive(Debug)]
    struct OversizedSecondChunkSource;

    impl ChunkSource for OversizedSecondChunkSource {
        fn total_bytes(&self) -> u64 {
            6
        }

        fn read_chunk(
            &self,
            start: u64,
            _end: u64,
        ) -> impl std::future::Future<Output = Result<Vec<u8>, crate::StreamError>> {
            let payload = if start == 0 {
                vec![b'a'; 2]
            } else {
                vec![b'b'; 3]
            };
            std::future::ready(Ok(payload))
        }

        async fn yield_now(&self) {}

        fn clock() -> fn() -> f64 {
            SliceSource::clock()
        }
    }

    #[test]
    fn pull_chunk_rejects_oversized_chunk() {
        let mut buf = ChunkBuffer::new(OversizedChunkSource);
        let outcome = block_on(buf.pull_chunk(4, 4));
        assert!(
            matches!(outcome, Err(crate::StreamError::Io(_))),
            "oversized chunk from source must error, got {outcome:?}"
        );

        let mut second_buf = ChunkBuffer::new(OversizedSecondChunkSource);
        assert!(
            matches!(block_on(second_buf.pull_chunk(2, 6)), Ok(Some((0, 2)))),
            "first chunk of exact requested length 2 should succeed"
        );
        let second = block_on(second_buf.pull_chunk(2, 6));
        assert!(
            matches!(second, Err(crate::StreamError::Io(_))),
            "second chunk returning 3 bytes for [2, 4) must be rejected, got {second:?}"
        );
    }
}
