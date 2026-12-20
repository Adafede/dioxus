// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Browser file I/O, extraction, and download adapters.
//!
//! Browser-facing adapter over [`stream_io`] providing:
//!
//! - `BlobSource` (`wasm32`) — [`stream_io::ChunkSource`] backed by a browser
//!   `Blob` with a monotonic `performance.now()` clock.
//! - [`dispatch_file_upload`], [`UploadGen`], [`use_upload_gen`],
//!   [`BROWSER_ONLY_MESSAGE`], and [`report_browser_only_upload`] — unified
//!   file-input / drag-drop dispatch and generation-guarded upload tracking.
//! - [`download_text`] / [`download_svg`] — browser download helpers returning
//!   [`UploadError`].
//! - `ByteWorker` (`wasm32`) — page side of a module Web Worker that answers
//!   byte requests, for work too slow to run on the page.
//!
//! Streaming primitives (`BlobCursor`, `BlobLines`, `ChunkSource`,
//! `SliceSource`, `StreamError`) live directly in [`stream_io`].

#![cfg_attr(
    target_arch = "wasm32",
    expect(
        clippy::future_not_send,
        reason = "browser Blob async ChunkSource implementation on wasm32 is !Send"
    )
)]
#![warn(missing_docs)]

/// Browser `Blob` chunk source (`wasm32`).
#[cfg(target_arch = "wasm32")]
mod bytes;
/// Download helpers (browser-triggered and native checks).
mod download;
/// Unified error type for all upload, extraction, and download operations.
mod error;
/// Drag-and-drop / file-input event extraction.
mod event;
/// Page side of a module Web Worker (`wasm32`).
#[cfg(target_arch = "wasm32")]
mod worker;

#[cfg(target_arch = "wasm32")]
pub use bytes::BlobSource;
#[cfg(target_arch = "wasm32")]
pub use worker::ByteWorker;

/// `false` inside a Web Worker, where an app's module is loaded only for its
/// exports and must not mount the UI.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn has_window() -> bool {
    web_sys::window().is_some()
}

/// Always `true` outside the browser.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub const fn has_window() -> bool {
    true
}
pub use download::{download_svg, download_text};
pub use error::UploadError;
pub use event::{
    BROWSER_ONLY_MESSAGE, Blob, ExtractedFile, UploadGen, dispatch_file_upload,
    report_browser_only_upload, use_upload_gen,
};
