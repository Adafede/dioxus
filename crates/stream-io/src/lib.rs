// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Portable async chunked byte and line streaming primitives.
//!
//! Provides bounded-memory streaming readers over [`ChunkSource`] without
//! coupling to browser or UI frameworks:
//!
//! - [`BlobCursor`] — byte-level chunked lookahead, slice access, and cursor advancement.
//! - [`BlobLines`] — line-oriented `\n`/`\r\n` streaming reader with line length
//!   caps and zero-copy [`BlobLines::next_line_borrowed`] returning
//!   `Cow::Borrowed(&str)` on valid UTF-8 chunks without per-line allocation.
//! - [`SliceSource`] — in-memory [`ChunkSource`] for host execution and tests.
//!
//! # Complexity & Chunk-Boundary Invariants
//!
//! Each byte is scanned at most once for `\n` using a monotonic `scan_offset`.
//! Trailing `\r` bytes mid-stream are excluded from pending length checks so
//! `\r\n` sequences straddling arbitrary chunk boundaries (`>= 1` byte) produce
//! identical lines.
//!
//! # Example
//!
//! ```rust
//! use futures_executor::block_on;
//! use stream_io::{BlobLines, SliceSource};
//!
//! let lines = block_on(async {
//!     let mut reader = BlobLines::new(SliceSource::new(b"alpha\nbeta\n"), |_, _| {});
//!     let mut out = Vec::new();
//!     while let Some(line) = reader.next_line().await? {
//!         out.push(line);
//!     }
//!     Ok::<_, stream_io::StreamError>(out)
//! });
//! assert_eq!(lines, Ok(vec!["alpha".to_string(), "beta".to_string()]));
//! ```

#![expect(
    clippy::future_not_send,
    reason = "ChunkSource implementations on wasm32 (such as browser Blob readers) are !Send"
)]
#![warn(missing_docs)]

mod blob_cursor;
mod blob_lines;
mod buffer;
mod bytes;
mod error;
mod progress;

pub use blob_cursor::BlobCursor;
pub use blob_lines::BlobLines;
pub use bytes::{ChunkSource, SliceSource};
pub use error::StreamError;

/// Default chunk size per read (`16 MiB`).
pub(crate) const DEFAULT_CHUNK_SIZE: usize = 16 * 1024 * 1024;
