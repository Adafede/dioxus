// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Typed domain errors for CSV parsing, `RDKit` JSON decoding, and SPARQL queries.

use lotus_search::FetchError;
use thiserror::Error;

/// Errors returned by CSV ingestion, `RDKit` payload decoding, and SPARQL enrichment.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum SmellfishError {
    /// Input text was empty or whitespace-only.
    #[error("Input is empty")]
    EmptyInput,
    /// CSV header was present without any data rows.
    #[error("CSV does not contain any data rows")]
    NoDataRows,
    /// A quoted CSV field was left unclosed at EOF.
    #[error("Unterminated quoted CSV field")]
    UnterminatedCsvQuote,
    /// Trailing characters appeared after a closing CSV quote.
    #[error("Malformed quoted CSV field")]
    MalformedCsvQuote,
    /// `RDKit` bridge JSON could not be parsed.
    #[error("invalid RDKit response JSON: {0}")]
    InvalidRdkitJson(#[from] serde_json::Error),
    /// Upstream SPARQL HTTP request failed.
    #[error(transparent)]
    SparqlFetch(#[from] FetchError),
    /// SPARQL endpoint returned invalid JSON.
    #[error("invalid SPARQL JSON: {0}")]
    InvalidSparqlJson(#[source] serde_json::Error),
    /// SPARQL JSON lacked the expected `results.bindings` array.
    #[error("SPARQL response missing bindings")]
    MissingSparqlBindings,
    /// Ertl `np_model.bin` binary table failed structural validation.
    #[error("invalid Ertl NP model: {0}")]
    InvalidNpModel(&'static str),
    /// SMILES could not be parsed by `chematic`.
    #[error("invalid SMILES: {0}")]
    InvalidSmiles(String),
    /// Pure-Rust Morgan NP-likeness scoring failed on a structure.
    #[error("NP-likeness scoring failed: {0}")]
    NpScoringFailed(String),
}
