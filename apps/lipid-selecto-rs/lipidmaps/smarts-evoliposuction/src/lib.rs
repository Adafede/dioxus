// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smarts-evoliposuction project

//! Core logic for splitting SMILES datasets into positive/negative pairs
//! and running smarts-evolution on each pair.
//!
//! - **Fixed-slot SDF conversion (`sdf_zip_to_tsv`)**: parses records into a
//!   stack `[Option<Cow<'a, str>>; 19]` array without per-record `HashMap`
//!   allocations, borrowing header names and single-line values directly.
//! - **Preloaded decoys (`prepare_decoys`)**: parses `--decoys` once before
//!   sequential or parallel evolution runs via `evolve_all_with_decoys`.
//! - **Reused split buffers (`split_dataset`)**: samples negatives with
//!   `sample_strs_into` over a reused scratch buffer while preserving exact
//!   `swap_remove` RNG draws.

mod download;
mod error;
mod evolve;
mod manifest;
mod results_io;
mod splitting;

pub use download::{LIPIDMAPS_LMSD_URL, MAX_SDF_BYTES, SdfConvertError, sdf_zip_to_tsv};
pub use error::CliError;
pub use evolve::{
    Config, EvolutionResult, HeldOut, ParseCounts, PreparedDecoys, TestedSmartsRecord, evolve_all,
    evolve_all_with_decoys, evolve_all_with_progress, evolve_all_with_progress_and_decoys,
    prepare_decoys,
};
pub use manifest::{ManifestRow, is_safe_slug, read_manifest, write_manifest};
pub use results_io::{RESULTS_HEADERS, ResultsOpenMode, already_done, open_results_writer};
pub use splitting::{
    ClassSplit, Dataset, DatasetRow, Level, SkippedClass, SplitConfig, SplitResult,
    SubclassNegatives, parse_lmsd_tsv, split_dataset, split_dataset_with_positive_cap,
};
