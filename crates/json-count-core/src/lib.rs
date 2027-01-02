// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Portable streaming RFC 8259 JSON non-empty leaf field counter and result sorter.
//!
//! Counts non-empty leaf values per top-level key over any [`stream_io::ChunkSource`]
//! with bounded memory and reusable scratch buffers across array rows:
//!
//! - `null`, empty strings (`""`), empty arrays (`[]`), and empty objects (`{}`)
//!   contribute `0`.
//! - Top-level objects (`{...}`) sum non-empty leaf counts across duplicate keys.
//! - Top-level arrays of row objects (`[{...}, ...]`) count each key at most once
//!   per row object when at least one non-empty leaf appears under that key.
//!
//! # Algorithmic Method & Bounds
//!
//! - **`O(1)`-space bare scalar DFA (`number::ScalarDfa`)**: validates `null`,
//!   `true`, `false`, and RFC 8259 numbers byte-by-byte without heap buffering
//!   while tracking byte length so `ScalarTooLong` preserves exact precedence
//!   over `InvalidBareScalar` at `65_536` bytes.
//! - **Chunk-local fast path (`scanner`)**: parses complete plain-ASCII object
//!   pairs synchronously directly from the cursor slice, avoiding per-byte
//!   async polling. Homogeneous row arrays probe `fields[expected_col].key`
//!   before falling back to an `FxHashMap` lookup on borrowed `&str` keys.
//! - **Depth & key caps**: container nesting is bounded to `1_024` levels and
//!   key length to `1_048_576` bytes. Output is invariant across chunk sizes
//!   `>= 1`.
//!
//! # Example
//!
//! ```rust
//! use futures_executor::block_on;
//! use json_count_core::{ColumnResult, scan_source_with_progress};
//! use stream_io::SliceSource;
//!
//! let doc = br#"{"a":1,"b":[null,"ok"]}"#;
//! let cols = block_on(scan_source_with_progress(
//!     SliceSource::new(doc),
//!     |_, _| {},
//! ));
//! assert_eq!(
//!     cols,
//!     Ok(vec![
//!         ColumnResult { key: "a".to_string(), count: 1 },
//!         ColumnResult { key: "b".to_string(), count: 1 },
//!     ])
//! );
//! ```

#![expect(
    clippy::future_not_send,
    reason = "ChunkSource implementations on wasm32 are !Send so public async scanning helpers cannot require Send bounds"
)]
#![warn(missing_docs)]

mod container;
mod error;
mod model;
mod number;
mod scanner;
mod strings;
mod unescape;

pub use error::JsonCountError;
pub use model::{
    ColumnResult, SortColumn, SortDirection, SortSpec, aria_sort_for, next_sort_state,
    progress_message, sorted_results,
};
pub use scanner::scan_source_with_progress;

#[cfg(test)]
mod tests;
