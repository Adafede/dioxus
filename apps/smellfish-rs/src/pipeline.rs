// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Wasm32 async import orchestrator delegating pure Pass-1/Pass-2 logic to
//! `smellfish_core` while guarding signals against concurrent import races.

use crate::app::browser::ImportSignals;
use crate::rdkit::{
    bridge_warnings, ensure_np_model, inspect_and_score_smiles_rust, inspect_smiles, read_file_text,
};
use dioxus::prelude::{Signal, WritableExt, spawn};
use lotus_search::reqwest_client::ReqwestClient;
use smellfish_core::csv::parse_csv_rows;
use smellfish_core::model::{EndpointStatus, Enrichment, EnrichmentOutcome, RdkitInspectResponse};
use smellfish_core::pipeline::{ImportOutcome, RowInspection, finalize_pass2, prepare_pass1};
use smellfish_core::qlever::enrich_sources;
use upload::UploadGen;

const FRAME_BUDGET_MS: f64 = 8.0;

pub(crate) enum ImportSource {
    Blob(upload::Blob),
    Text(String),
}

pub(crate) fn begin_import(
    source: ImportSource,
    file_name_value: String,
    mut signals: ImportSignals,
) {
    if let Some(prev) = signals.import_task.write().take() {
        prev.cancel();
    }
    let expected_gen = signals.generation.advance();

    signals.file_name.set(file_name_value);
    signals.busy.set(true);
    signals.drag_active.set(false);
    signals.status.set("Preparing…".to_string());
    signals.rows.set(Vec::new());
    signals.motifs.set(Vec::new());
    signals.endpoints.set(Vec::new());
    signals.warnings.set(Vec::new());

    let task = spawn(async move {
        let outcome = run_import(source, signals.generation, expected_gen, signals.status).await;
        if !signals.generation.is_current(expected_gen) {
            return;
        }
        match outcome {
            Ok(outcome) => apply_import_outcome(outcome, "Done", signals),
            Err(err) => signals.status.set(format!("Error analyzing input: {err}")),
        }
        signals.busy.set(false);
    });
    signals.import_task.set(Some(task));
}

/// Rows that `RDKit.js` drew but a Rust step could not process.
#[derive(Default)]
struct RowFailures {
    motifs: usize,
    np_score: usize,
}

impl RowFailures {
    fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.motifs > 0 {
            out.push(format!(
                "Motif search could not read {} structure(s) that RDKit.js drew",
                self.motifs
            ));
        }
        if self.np_score > 0 {
            out.push(format!(
                "Rust Ertl NP-likeness scoring unavailable for {} row(s)",
                self.np_score
            ));
        }
        out
    }
}

/// Finds motifs and NP score in a single Rust parse, then depicts the structure
/// with highlights in `RDKit.js`.
#[expect(
    clippy::future_not_send,
    reason = "wasm32 JS bridge futures are single-threaded (!Send)"
)]
async fn inspect_row(
    smiles: &str,
    failures: &mut RowFailures,
) -> Result<RdkitInspectResponse, String> {
    let (motifs, scored) = inspect_and_score_smiles_rust(smiles);
    let highlight = motifs
        .as_ref()
        .map_or_else(|_| "{}".to_string(), |found| found.highlight.to_json());
    let mut outcome = inspect_smiles(smiles, &highlight).await;
    if let Ok(ref mut inspect) = outcome
        && inspect.error.is_none()
    {
        match motifs {
            Ok(found) => {
                inspect.motifs = Some(found.motifs);
                inspect.substituents = found.substituents;
                inspect.lotus_scaffolds = found.lotus_scaffolds;
            }
            Err(_) => failures.motifs += 1,
        }
        if let Ok((np, probability)) = scored {
            inspect.np_score = Some(np.score);
            inspect.np_confidence = Some(np.confidence);
            inspect.np_probability = Some(probability);
        } else {
            failures.np_score += 1;
            inspect.np_score = None;
            inspect.np_confidence = None;
            inspect.np_probability = None;
        }
    }
    outcome
}

#[expect(
    clippy::future_not_send,
    reason = "wasm32 JS Blob/bridge futures are single-threaded (!Send)"
)]
async fn run_import(
    source: ImportSource,
    generation: UploadGen,
    expected_gen: u64,
    status: Signal<String>,
) -> Result<ImportOutcome, String> {
    let text = match source {
        ImportSource::Blob(file) => {
            set_status_if_current(status, generation, expected_gen, "Reading CSV file…");
            read_file_text(&file).await?
        }
        ImportSource::Text(text) => text,
    };

    set_status_if_current(status, generation, expected_gen, "Parsing CSV…");
    let raw_rows = parse_csv_rows(&text).map_err(|err| err.to_string())?;
    let total = raw_rows.len();

    set_status_if_current(status, generation, expected_gen, "Loading RDKit module…");
    let mut local_warnings = bridge_warnings().await;
    if let Err(err) = ensure_np_model().await {
        local_warnings.push(format!("Rust NP-likeness model unavailable: {err}"));
    }
    let mut failures = RowFailures::default();
    let mut inspections = Vec::with_capacity(total);
    let mut slice_start = js_sys::Date::now();
    for (idx, raw) in raw_rows.into_iter().enumerate() {
        if !generation.is_current(expected_gen) {
            return Err("cancelled".to_string());
        }
        if js_sys::Date::now() - slice_start >= FRAME_BUDGET_MS {
            let current = idx + 1;
            set_status_if_current(
                status,
                generation,
                expected_gen,
                &format!("Inspecting structure {current}/{total}…"),
            );
            gloo_timers::future::TimeoutFuture::new(0).await;
            if !generation.is_current(expected_gen) {
                return Err("cancelled".to_string());
            }
            slice_start = js_sys::Date::now();
        }
        let outcome = inspect_row(&raw.smiles, &mut failures).await;
        if !generation.is_current(expected_gen) {
            return Err("cancelled".to_string());
        }
        inspections.push(RowInspection { raw, outcome });
    }
    local_warnings.extend(failures.warnings());

    if !generation.is_current(expected_gen) {
        return Err("cancelled".to_string());
    }
    let batch = prepare_pass1(inspections);
    set_status_if_current(
        status,
        generation,
        expected_gen,
        "Querying LOTUS and PubChem…",
    );

    let enrichment = match ReqwestClient::new() {
        Ok(http) => {
            enrich_sources(&http, &batch.unique_inchikeys, |msg| {
                set_status_if_current(status, generation, expected_gen, msg);
            })
            .await
        }
        Err(err) => EnrichmentOutcome {
            enrichment: Enrichment::default(),
            endpoints: vec![EndpointStatus {
                name: "HTTP client".to_string(),
                endpoint: String::new(),
                reachable: false,
                detail: err.to_string(),
            }],
            warnings: vec![format!("could not open an HTTP client: {err}")],
        },
    };

    if !generation.is_current(expected_gen) {
        return Err("cancelled".to_string());
    }
    set_status_if_current(status, generation, expected_gen, "Assessing NP evidence…");
    let mut final_outcome = finalize_pass2(batch, enrichment);
    if !local_warnings.is_empty() {
        local_warnings.append(&mut final_outcome.warnings);
        final_outcome.warnings = local_warnings;
    }
    Ok(final_outcome)
}

fn set_status_if_current(
    mut status: Signal<String>,
    generation: UploadGen,
    expected_gen: u64,
    message: &str,
) {
    if generation.is_current(expected_gen) {
        status.set(message.to_string());
    }
}

fn apply_import_outcome(outcome: ImportOutcome, prefix: &str, mut signals: ImportSignals) {
    let row_count = outcome.rows.len();
    let motif_count = outcome.motifs.len();
    let sub_count = outcome.unique_substituents;
    let unique = outcome.unique_inchikeys;
    let has_warnings = !outcome.warnings.is_empty();
    signals.rows.set(outcome.rows);
    signals.motifs.set(outcome.motifs);
    signals.endpoints.set(outcome.endpoints);
    signals.warnings.set(outcome.warnings);
    let suffix = if has_warnings { " with warnings" } else { "" };
    signals.status.set(format!(
        "{prefix}{suffix} — {row_count} results, {motif_count} motifs, {sub_count} Ertl substituents, {unique} unique InChIKeys"
    ));
}
