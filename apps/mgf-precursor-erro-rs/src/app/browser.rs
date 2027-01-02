// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Browser file streaming, example MGF fetching, and `.svg`/`.mgf` downloads.

use dioxus::html::FileData;
use dioxus::prelude::WritableExt;
#[cfg(target_arch = "wasm32")]
use dioxus::prelude::{Signal, spawn};

use super::UploadSignals;

#[cfg(target_arch = "wasm32")]
use mgf_analysis_core::{
    LineIngestor, MAX_RAW_RETENTION_BYTES, PrecursorStats, append_retained_line,
};
#[cfg(target_arch = "wasm32")]
use stream_io::BlobLines;
#[cfg(target_arch = "wasm32")]
use upload::{BlobSource, UploadError};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_futures::JsFuture;
#[cfg(target_arch = "wasm32")]
use web_sys::Blob;

#[cfg(target_arch = "wasm32")]
const EXAMPLE_MGF_URL: &str =
    "https://raw.githubusercontent.com/zamboni-lab/MultiMS2/main/data/multims2_spectra.mgf";

#[cfg(any(target_arch = "wasm32", test))]
fn svg_download_filename(title: &str) -> String {
    let mut slug = String::new();
    for ch in title.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('_') {
            slug.push('_');
        }
    }
    let clean = slug.trim_matches('_');
    let stem = clean.strip_suffix("_svg").unwrap_or(clean);
    let stem = if stem.is_empty() { "plot" } else { stem };
    format!("{stem}.svg")
}

#[cfg(target_arch = "wasm32")]
pub(super) fn download_svg(svg: &str, title: &str, mut status: Signal<String>) {
    let name = svg_download_filename(title);
    let msg = match upload::download_svg(svg, &name) {
        Ok(()) => format!("Downloaded: {name}"),
        Err(err) => format!("SVG download error: {err}"),
    };
    status.set(msg);
}

#[cfg(any(target_arch = "wasm32", test))]
#[must_use]
fn recalibrated_mgf_filename(filename: &str) -> String {
    let prefix = filename
        .len()
        .checked_sub(4)
        .filter(|&cut| {
            filename
                .get(cut..)
                .is_some_and(|ext| ext.eq_ignore_ascii_case(".mgf"))
        })
        .and_then(|cut| filename.get(..cut))
        .unwrap_or(filename);
    format!("{prefix}_recalibrated.mgf")
}

#[cfg(target_arch = "wasm32")]
pub(super) fn download_recalibrated_mgf(filename: &str, content: &str) -> Result<String, String> {
    let out_name = recalibrated_mgf_filename(filename);
    upload::download_text(content, &out_name).map_err(|err| err.to_string())?;
    Ok(out_name)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn download_recalibrated_mgf(_filename: &str, _content: &str) -> Result<String, String> {
    Err("Download is only available in the browser".to_owned())
}

#[cfg(target_arch = "wasm32")]
#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded runtime captures JsFuture and web_sys::Blob"
)]
async fn fetch_example_blob(url: &str) -> Result<Blob, String> {
    let win = web_sys::window().ok_or_else(|| "Browser window unavailable.".to_owned())?;
    let resp_val = JsFuture::from(win.fetch_with_str(url))
        .await
        .map_err(|err| format!("Unable to fetch the example MGF: {err:?}"))?;
    let resp: web_sys::Response = resp_val
        .dyn_into()
        .map_err(|err| format!("Expected a fetch response: {err:?}"))?;
    if !resp.ok() {
        return Err(format!(
            "The example MGF could not be loaded (HTTP {}).",
            resp.status()
        ));
    }
    let promise = resp
        .blob()
        .map_err(|err| format!("Failed to call blob(): {err:?}"))?;
    JsFuture::from(promise)
        .await
        .map_err(|err| format!("Unable to read the example MGF blob: {err:?}"))?
        .dyn_into::<Blob>()
        .map_err(|err| format!("Expected a blob: {err:?}"))
}

#[cfg(target_arch = "wasm32")]
#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded runtime captures BlobSource and stream futures"
)]
async fn scan_blob(
    blob: &Blob,
    msp: bool,
    on_progress: impl FnMut(u64, u64),
) -> Result<(PrecursorStats, String), UploadError> {
    let mut lines = BlobLines::new(BlobSource::new(blob), on_progress);
    let mut ingestor = if msp {
        LineIngestor::msp()
    } else {
        LineIngestor::new()
    };
    let mut retained = String::new();
    let mut capped = false;

    while let Some(line) = lines.next_line_borrowed().await? {
        ingestor.feed_line(&line);
        // The recalibrated download rewrites MGF text; an MSP library keeps
        // nothing, which hides the download.
        if !msp {
            append_retained_line(&mut retained, &mut capped, &line, MAX_RAW_RETENTION_BYTES);
        }
    }
    let mut stats = ingestor.finish();
    stats.raw_retention_capped = capped;
    Ok((stats, retained))
}

#[cfg(target_arch = "wasm32")]
fn run_blob_scan(blob: Blob, mut signals: UploadSignals, gen_id: u64) {
    spawn(async move {
        let total_bytes = BlobSource::new(&blob).total_bytes();
        if !signals.analysis_generation.is_current(gen_id) {
            return;
        }
        signals
            .status
            .set(format!("Scanning {total_bytes} bytes..."));

        let msp = dioxus::prelude::ReadableExt::peek(&signals.file_name)
            .to_ascii_lowercase()
            .ends_with(".msp");
        let outcome = scan_blob(&blob, msp, |done, total| {
            if signals.analysis_generation.is_current(gen_id) {
                signals
                    .status
                    .set(format!("Scanning... {}/{total} bytes", done.min(total)));
            }
        })
        .await;

        if !signals.analysis_generation.is_current(gen_id) {
            return;
        }
        match outcome {
            Ok((stats, raw)) => {
                signals.status.set(format!(
                    "Read {} spectra; fitting recalibration lines...",
                    stats.total_spectra
                ));
                let (fits, worker_failure) = super::fit_client::fit(&stats).await;
                if !signals.analysis_generation.is_current(gen_id) {
                    return;
                }
                let note = worker_failure.map_or_else(String::new, |err| {
                    format!(" (fitted on the page; the background worker is unavailable: {err})")
                });
                signals
                    .status
                    .set(format!("Processed {} spectra.{note}", stats.total_spectra));
                signals.original_mgf_content.set(raw);
                signals.fits.set(fits);
                signals.metrics.set(Some(stats));
            }
            Err(err) => {
                signals.status.set(format!("Error scanning MGF: {err}"));
                signals.original_mgf_content.set(String::new());
                signals.metrics.set(None);
            }
        }
        signals.busy.set(false);
    });
}

#[cfg(target_arch = "wasm32")]
fn start_from_blob(blob: Blob, file_name: String, mut signals: UploadSignals) {
    let gen_id = signals.analysis_generation.advance();
    signals.file_name.set(file_name);
    signals.busy.set(true);
    signals.drag_active.set(false);
    signals.status.set("Reading MGF...".to_owned());
    signals.original_mgf_content.set(String::new());
    signals.metrics.set(None);
    run_blob_scan(blob, signals, gen_id);
}

pub(super) fn attempt_analysis_from_files(files: &[FileData], signals: UploadSignals) {
    upload::dispatch_file_upload(files, signals.status, |file| {
        #[cfg(target_arch = "wasm32")]
        start_from_blob(file.blob, file.name, signals);

        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut s = signals;
            s.drag_active.set(false);
            s.original_mgf_content.set(String::new());
            s.metrics.set(None);
            s.busy.set(false);
            upload::report_browser_only_upload(s.file_name, s.status, file.name);
        }
    });
}

#[cfg(target_arch = "wasm32")]
pub(super) fn load_example_mgf(mut signals: UploadSignals) {
    let gen_id = signals.analysis_generation.advance();
    signals.busy.set(true);
    signals.status.set("Loading example MGF...".to_owned());
    signals.original_mgf_content.set(String::new());
    signals.metrics.set(None);
    spawn(async move {
        match fetch_example_blob(EXAMPLE_MGF_URL).await {
            Ok(blob) => {
                if !signals.analysis_generation.is_current(gen_id) {
                    return;
                }
                signals.file_name.set("multims2_spectra.mgf".to_owned());
                run_blob_scan(blob, signals, gen_id);
            }
            Err(err) => {
                if !signals.analysis_generation.is_current(gen_id) {
                    return;
                }
                signals.status.set(err);
                signals.busy.set(false);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{recalibrated_mgf_filename, svg_download_filename};

    #[test]
    fn recalibrated_mgf_filename_strips_mgf_suffix_case_insensitively() {
        assert_eq!(
            recalibrated_mgf_filename("spectra.mgf"),
            "spectra_recalibrated.mgf",
            "lowercase .mgf suffix should be replaced"
        );
        assert_eq!(
            recalibrated_mgf_filename("spectra.MGF"),
            "spectra_recalibrated.mgf",
            "uppercase .MGF suffix should be replaced"
        );
        assert_eq!(
            recalibrated_mgf_filename("spectra"),
            "spectra_recalibrated.mgf",
            "missing suffix should still append _recalibrated.mgf"
        );
    }

    #[test]
    fn svg_download_filename_sanitizes_titles_and_appends_svg() {
        assert_eq!(
            svg_download_filename("Absolute Mass Error Distribution"),
            "absolute_mass_error_distribution.svg",
            "spaces should become underscores"
        );
        assert_eq!(
            svg_download_filename("Error (ppm / mDa)"),
            "error_ppm_mda.svg",
            "punctuation should collapse to single underscores"
        );
        assert_eq!(
            svg_download_filename("chart.svg"),
            "chart.svg",
            "existing .svg extension should not be doubled"
        );
        assert_eq!(
            svg_download_filename("   "),
            "plot.svg",
            "blank title should fall back to plot.svg"
        );
    }
}
