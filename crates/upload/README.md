# upload

[![AGPL-3.0
license](https://img.shields.io/badge/License-AGPL%203.0-blue.svg)](https://www.gnu.org/licenses/agpl-3.0.html)
[![CI](https://github.com/Adafede/dioxus/actions/workflows/ci.yml/badge.svg)](https://github.com/Adafede/dioxus/actions/workflows/ci.yml)

Browser file I/O, extraction, and download adapters.

Browser-facing adapter over [`stream_io`] providing:

- `BlobSource` (`wasm32`) --- [`stream_io::ChunkSource`] backed by a browser
  `Blob` with a monotonic `performance.now()` clock.
- [`dispatch_file_upload`], [`UploadGen`], [`use_upload_gen`],
  [`BROWSER_ONLY_MESSAGE`], and [`report_browser_only_upload`] --- unified
  file-input / drag-drop dispatch and generation-guarded upload tracking.
- [`download_text`] / [`download_svg`] --- browser download helpers returning
  [`UploadError`].
- `ByteWorker` (`wasm32`) --- page side of a module Web Worker that answers byte
  requests, for work too slow to run on the page.

Streaming primitives (`BlobCursor`, `BlobLines`, `ChunkSource`, `SliceSource`,
`StreamError`) live directly in [`stream_io`].

## License

`AGPL-3.0-only` --- see
[`LICENSE`](https://github.com/Adafede/dioxus/blob/main/LICENSE) for details.
