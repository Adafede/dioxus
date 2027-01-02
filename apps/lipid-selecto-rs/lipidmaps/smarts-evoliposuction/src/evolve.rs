// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smarts-evoliposuction project

//! Evolution runner wrapping `smarts-evolution` with per-class error isolation.

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use smarts_evolution::{EvolutionConfig, EvolutionTask, FoldData, SeedCorpus, TaskResult};
use smarts_rs::PreparedTarget;
use smiles_rs::Smiles;

mod holdout;
mod observer;
#[cfg(test)]
mod tests;

pub use holdout::HeldOut;
use holdout::{CrossValidation, Label};
use observer::TestedSmartsObserver;
pub use observer::TestedSmartsRecord;

/// Configuration passed through to `smarts-evolution`'s [`EvolutionConfig`].
#[derive(Debug, Clone)]
pub struct Config {
    pub population_size: usize,
    pub generation_limit: u64,
    pub stagnation_limit: u64,
    pub seed: Option<u64>,
    pub match_time_limit: Option<Duration>,
    /// Stratified folds for held-out scoring; below 2, only the in-sample
    /// score of the full-data run is reported.
    pub folds: usize,
    /// SMILES file of non-lipid structures added to every class as negatives.
    pub decoys: Option<PathBuf>,
}

/// Input and parse failure counts collected before running evolution.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParseCounts {
    pub positive_total: usize,
    pub negative_total: usize,
    pub positive_failed: usize,
    pub negative_failed: usize,
    pub decoy_total: usize,
    pub decoy_failed: usize,
}

/// Outcome of evolving one positive/negative class split.
#[derive(Debug)]
pub enum EvolutionResult {
    /// Evolution succeeded with `TaskResult`, observed candidates, parse
    /// counts, and held-out scores when cross-validation ran.
    Ok(
        TaskResult,
        Vec<TestedSmartsRecord>,
        ParseCounts,
        Option<HeldOut>,
    ),
    /// At least one side had zero valid parsed structures.
    EmptyAfterParse(ParseCounts),
    /// Reading either SMILES file failed.
    ReadError(ParseCounts),
    /// `smarts-evolution` configuration or execution failed.
    EvolutionError(String, ParseCounts),
}

impl EvolutionResult {
    /// Returns the `TaskResult` when evolution succeeded.
    #[cfg(test)]
    #[must_use]
    pub(crate) const fn as_task_result(&self) -> Option<&TaskResult> {
        match self {
            Self::Ok(result, ..) => Some(result),
            _ => None,
        }
    }
}

struct EvolutionSetup {
    task_id: String,
    structures: Vec<(PreparedTarget, Label)>,
    evolution_config: EvolutionConfig,
    seed_corpus: SeedCorpus,
    counts: ParseCounts,
}

enum SetupError {
    EmptyAfterParse(ParseCounts),
    ReadError(ParseCounts),
    InvalidConfig(String, ParseCounts),
}

impl SetupError {
    fn into_evolution_result(self) -> EvolutionResult {
        match self {
            Self::EmptyAfterParse(counts) => EvolutionResult::EmptyAfterParse(counts),
            Self::ReadError(counts) => EvolutionResult::ReadError(counts),
            Self::InvalidConfig(msg, counts) => EvolutionResult::EvolutionError(msg, counts),
        }
    }
}

/// Pre-parsed decoy pool shared across every class evolution task.
#[derive(Debug, Clone)]
pub struct PreparedDecoys {
    targets: Arc<Vec<PreparedTarget>>,
    total: usize,
    failed: usize,
}

/// Reads and parses a decoy SMILES file once for reuse across class splits.
///
/// # Errors
///
/// Returns an I/O error if `path` cannot be read.
pub fn prepare_decoys(path: &Path) -> io::Result<PreparedDecoys> {
    let lines = read_smiles_lines(path)?;
    let (targets, failed) = prepare_all(&lines);
    Ok(PreparedDecoys {
        targets: Arc::new(targets),
        total: lines.len(),
        failed,
    })
}

fn setup_evolution(
    config: &Config,
    positive_path: &Path,
    negative_path: &Path,
    preloaded_decoys: Option<&PreparedDecoys>,
) -> Result<EvolutionSetup, SetupError> {
    let positive_lines = read_smiles_lines(positive_path)
        .map_err(|_| SetupError::ReadError(ParseCounts::default()))?;
    let negative_lines = read_smiles_lines(negative_path).map_err(|_| {
        SetupError::ReadError(ParseCounts {
            positive_total: positive_lines.len(),
            ..ParseCounts::default()
        })
    })?;

    let partial = ParseCounts {
        positive_total: positive_lines.len(),
        negative_total: negative_lines.len(),
        ..ParseCounts::default()
    };
    let (decoys, decoy_total, decoy_failed) = if let Some(pre) = preloaded_decoys {
        ((*pre.targets).clone(), pre.total, pre.failed)
    } else if let Some(path) = &config.decoys {
        let decoy_lines = read_smiles_lines(path).map_err(|_| SetupError::ReadError(partial))?;
        let (parsed, failed) = prepare_all(&decoy_lines);
        (parsed, decoy_lines.len(), failed)
    } else {
        (Vec::new(), 0, 0)
    };

    let (positive, positive_failed) = prepare_all(&positive_lines);
    let (negative, negative_failed) = prepare_all(&negative_lines);
    let counts = ParseCounts {
        positive_failed,
        negative_failed,
        decoy_total,
        decoy_failed,
        ..partial
    };

    if positive.is_empty() || (negative.is_empty() && decoys.is_empty()) {
        return Err(SetupError::EmptyAfterParse(counts));
    }

    let mut structures = Vec::with_capacity(positive.len() + negative.len() + decoys.len());
    structures.extend(positive.into_iter().map(|t| (t, Label::Positive)));
    structures.extend(negative.into_iter().map(|t| (t, Label::Negative)));
    structures.extend(decoys.into_iter().map(|t| (t, Label::Decoy)));

    let evolution_config =
        build_evolution_config(config).map_err(|msg| SetupError::InvalidConfig(msg, counts))?;

    let task_id = format!(
        "{}__{}",
        positive_path
            .file_stem()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or("unknown"),
        negative_path
            .file_stem()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or("unknown"),
    );

    Ok(EvolutionSetup {
        task_id,
        structures,
        evolution_config,
        seed_corpus: SeedCorpus::builtin(),
        counts,
    })
}

fn build_evolution_config(config: &Config) -> Result<EvolutionConfig, String> {
    let mut builder = EvolutionConfig::builder()
        .population_size(config.population_size)
        .generation_limit(config.generation_limit)
        .stagnation_limit(config.stagnation_limit);
    if let Some(seed) = config.seed {
        builder = builder.rng_seed(seed);
    }
    if let Some(timeout) = config.match_time_limit {
        builder = builder.match_time_limit(timeout);
    }
    builder.build().map_err(|e| format!("invalid config: {e}"))
}

fn evolve_inner(
    config: &Config,
    positive_path: &Path,
    negative_path: &Path,
    show_progress: bool,
    preloaded_decoys: Option<&PreparedDecoys>,
) -> EvolutionResult {
    let setup = match setup_evolution(config, positive_path, negative_path, preloaded_decoys) {
        Ok(v) => v,
        Err(e) => return e.into_evolution_result(),
    };

    let held_out = match (CrossValidation {
        task_id: &setup.task_id,
        structures: &setup.structures,
        folds: config.folds,
        seed: config.seed,
        config: &setup.evolution_config,
        seed_corpus: &setup.seed_corpus,
    })
    .run()
    {
        Ok(held_out) => held_out,
        Err(msg) => return EvolutionResult::EvolutionError(msg, setup.counts),
    };

    let samples = setup
        .structures
        .into_iter()
        .map(|(target, label)| label.sample(target))
        .collect();
    let task = EvolutionTask::new(setup.task_id, vec![FoldData::new(samples)]);
    let tested = Arc::new(Mutex::new(Vec::new()));
    let observer = TestedSmartsObserver::new(Arc::clone(&tested), show_progress);
    match task.evolve_with_observer(&setup.evolution_config, &setup.seed_corpus, 1, observer) {
        Ok(result) => EvolutionResult::Ok(
            result,
            tested
                .lock()
                .map_or_else(|_| Vec::new(), |mut records| std::mem::take(&mut *records)),
            setup.counts,
            held_out,
        ),
        Err(e) => EvolutionResult::EvolutionError(e.to_string(), setup.counts),
    }
}

/// Run evolution silently in batch mode for one class split.
#[must_use]
pub fn evolve_all(config: &Config, positive_path: &Path, negative_path: &Path) -> EvolutionResult {
    evolve_inner(config, positive_path, negative_path, false, None)
}

/// Run evolution silently with pre-parsed decoys shared across classes.
#[must_use]
pub fn evolve_all_with_decoys(
    config: &Config,
    positive_path: &Path,
    negative_path: &Path,
    decoys: Option<&PreparedDecoys>,
) -> EvolutionResult {
    evolve_inner(config, positive_path, negative_path, false, decoys)
}

/// Run evolution with stderr progress output for one class split.
#[must_use]
pub fn evolve_all_with_progress(
    config: &Config,
    positive_path: &Path,
    negative_path: &Path,
) -> EvolutionResult {
    evolve_inner(config, positive_path, negative_path, true, None)
}

/// Run evolution with stderr progress output and pre-parsed decoys.
#[must_use]
pub fn evolve_all_with_progress_and_decoys(
    config: &Config,
    positive_path: &Path,
    negative_path: &Path,
    decoys: Option<&PreparedDecoys>,
) -> EvolutionResult {
    evolve_inner(config, positive_path, negative_path, true, decoys)
}

fn read_smiles_lines(path: &Path) -> io::Result<Vec<String>> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);
    let mut out = Vec::new();
    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            out.push(trimmed.to_string());
        }
    }
    Ok(out)
}

fn prepare_all(lines: &[String]) -> (Vec<PreparedTarget>, usize) {
    let mut prepared = Vec::with_capacity(lines.len());
    let mut failed = 0usize;
    for smi in lines {
        match Smiles::from_str(smi) {
            Ok(parsed) => prepared.push(PreparedTarget::new(parsed)),
            Err(_) => failed += 1,
        }
    }
    (prepared, failed)
}
