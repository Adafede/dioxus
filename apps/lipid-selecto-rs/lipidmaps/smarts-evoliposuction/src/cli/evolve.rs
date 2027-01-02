// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smarts-evoliposuction project

//! SMARTS evolution CLI execution step (sequential and rayon parallel modes).

use std::collections::HashSet;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rayon::prelude::*;
use smarts_evoliposuction::{
    CliError, Config, EvolutionResult, ManifestRow, PreparedDecoys, RESULTS_HEADERS,
    ResultsOpenMode, already_done, evolve_all_with_decoys, evolve_all_with_progress_and_decoys,
    is_safe_slug, open_results_writer, prepare_decoys, read_manifest,
};

use super::LevelFilter;
use super::ordering::order_rows_for_evolution;
use super::report::{process_evolution_result, write_evolution_fields};

/// Configuration for [`evolve_step`].
pub(crate) struct EvolveOptions<'a> {
    pub(crate) manifest: &'a Path,
    pub(crate) output: &'a Path,
    pub(crate) population: usize,
    pub(crate) generations: u64,
    pub(crate) stagnation: u64,
    pub(crate) seed: Option<u64>,
    pub(crate) resume: bool,
    pub(crate) level: Option<LevelFilter>,
    pub(crate) match_timeout_secs: u64,
    pub(crate) show_progress: bool,
    pub(crate) with_subclasses: bool,
    pub(crate) folds: usize,
    pub(crate) decoys: Option<&'a Path>,
}

pub(crate) fn evolve_step(opts: &EvolveOptions<'_>) -> Result<(), CliError> {
    let rows = load_filtered_rows(opts.manifest, opts.level, opts.with_subclasses)?;
    let done = if opts.resume {
        already_done(opts.output)?
    } else {
        HashSet::new()
    };

    let stem = opts
        .output
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("smarts_results");
    let tested_smarts_dir = opts.output.with_file_name(format!("{stem}_tested_smarts"));
    fs::create_dir_all(&tested_smarts_dir)?;

    let mode = if opts.resume {
        ResultsOpenMode::Resume
    } else {
        ResultsOpenMode::Truncate
    };
    let (mut writer, need_headers) = open_results_writer(opts.output, mode)?;
    if need_headers {
        writer.write_record(RESULTS_HEADERS)?;
    }

    let config = Config {
        population_size: opts.population,
        generation_limit: opts.generations,
        stagnation_limit: opts.stagnation,
        seed: opts.seed,
        match_time_limit: Some(Duration::from_secs(opts.match_timeout_secs)),
        folds: opts.folds,
        decoys: opts.decoys.map(Path::to_path_buf),
    };
    let preloaded_decoys = opts.decoys.map(prepare_decoys).transpose()?;

    eprintln!(" Evolving SMARTS for {} classes...", rows.len());
    if opts.show_progress {
        run_sequential(
            &rows,
            &done,
            &config,
            preloaded_decoys.as_ref(),
            &mut writer,
            &tested_smarts_dir,
        )?;
    } else {
        run_parallel(
            &rows,
            &done,
            &config,
            preloaded_decoys.as_ref(),
            &mut writer,
            &tested_smarts_dir,
        )?;
    }
    eprintln!("[OK] Results: {}", opts.output.display());
    Ok(())
}

pub(crate) fn load_filtered_rows(
    manifest: &Path,
    level: Option<LevelFilter>,
    with_subclasses: bool,
) -> Result<Vec<ManifestRow>, CliError> {
    let mut rows = read_manifest(manifest)?;
    for row in &rows {
        if !is_safe_slug(&row.slug) {
            return Err(CliError::InvalidSlug(row.slug.clone()));
        }
    }
    if let Some(filter) = level {
        rows.retain(|r| r.level == filter.as_str());
    } else if !with_subclasses {
        rows.retain(|r| r.level == "category" || r.level == "main_class");
    }
    Ok(order_rows_for_evolution(rows))
}

fn evolve_one_row(
    idx: usize,
    total: usize,
    row: &ManifestRow,
    config: &Config,
    decoys: Option<&PreparedDecoys>,
    show_progress: bool,
) -> (EvolutionResult, f64) {
    let pos_path = Path::new(&row.positive_path);
    let neg_path = Path::new(&row.negative_path);
    let start = Instant::now();
    let result = if show_progress {
        eprintln!("[{idx}/{total}] {} ", row.slug);
        drop(std::io::stderr().flush());
        evolve_all_with_progress_and_decoys(config, pos_path, neg_path, decoys)
    } else {
        eprintln!("[{idx}/{total}] {} evolving...", row.slug);
        evolve_all_with_decoys(config, pos_path, neg_path, decoys)
    };
    let elapsed = start.elapsed().as_secs_f64();
    if show_progress {
        eprintln!("(done in {elapsed:.1}s)");
    } else {
        eprintln!("[{idx}/{total}] {} done in {elapsed:.1}s", row.slug);
    }
    (result, elapsed)
}

fn run_sequential(
    rows: &[ManifestRow],
    done: &HashSet<String>,
    config: &Config,
    decoys: Option<&PreparedDecoys>,
    writer: &mut csv::Writer<fs::File>,
    tested_smarts_dir: &Path,
) -> Result<(), CliError> {
    let len = rows.len();
    for (i, row) in rows.iter().enumerate() {
        if done.contains(&row.slug) {
            eprintln!("[{i}/{len}] {} skipped (already done)", row.slug);
            continue;
        }
        let (result, elapsed) = evolve_one_row(i, len, row, config, decoys, true);
        let fields = process_evolution_result(&result, row, tested_smarts_dir)?;
        write_evolution_fields(writer, row, elapsed, &fields)?;
    }
    Ok(())
}

fn run_parallel(
    rows: &[ManifestRow],
    done: &HashSet<String>,
    config: &Config,
    decoys: Option<&PreparedDecoys>,
    writer: &mut csv::Writer<fs::File>,
    tested_smarts_dir: &Path,
) -> Result<(), CliError> {
    eprintln!(" Running in parallel batch mode (no progress output).");
    let to_evolve: Vec<&ManifestRow> = rows.iter().filter(|r| !done.contains(&r.slug)).collect();
    let total = to_evolve.len();
    let writer_mutex = Mutex::new(writer);

    to_evolve
        .par_iter()
        .enumerate()
        .try_for_each(|(i, row)| -> Result<(), CliError> {
            let (result, elapsed) = evolve_one_row(i, total, row, config, decoys, false);
            let fields = process_evolution_result(&result, row, tested_smarts_dir)?;
            let mut guard = writer_mutex
                .lock()
                .map_err(|_| CliError::Io(std::io::Error::other("results writer lock poisoned")))?;
            write_evolution_fields(&mut guard, row, elapsed, &fields)
        })
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "tests unwrap controlled fixtures")]
mod tests {
    use super::*;
    use smarts_evoliposuction::write_manifest;
    use tempfile::tempdir;

    #[test]
    fn evolve_step_runs_sequential_and_parallel_with_decoys() {
        let dir = tempdir().unwrap();
        let pos = dir.path().join("pos.smiles");
        let neg = dir.path().join("neg.smiles");
        let decoys = dir.path().join("decoys.smiles");
        let manifest = dir.path().join("manifest.csv");
        let out_seq = dir.path().join("results_seq.tsv");
        let out_par = dir.path().join("results_par.tsv");

        fs::write(&pos, "CC(=O)O\nCCC(=O)O\n").unwrap();
        fs::write(&neg, "CCO\nCCCO\n").unwrap();
        fs::write(&decoys, "c1ccccc1\nc1ccncc1\n").unwrap();

        let rows = vec![ManifestRow {
            level: "category".to_owned(),
            label: "FA".to_owned(),
            category: "FA".to_owned(),
            main_class: String::new(),
            subclass: String::new(),
            slug: "fa_test".to_owned(),
            positive_path: pos.to_string_lossy().into_owned(),
            negative_path: neg.to_string_lossy().into_owned(),
            positive_count: "2".to_owned(),
            negative_count: "2".to_owned(),
        }];
        write_manifest(&manifest, &rows).unwrap();

        let seq_opts = EvolveOptions {
            manifest: &manifest,
            output: &out_seq,
            population: 4,
            generations: 1,
            stagnation: 1,
            seed: Some(11),
            resume: false,
            level: None,
            match_timeout_secs: 2,
            show_progress: true,
            with_subclasses: false,
            folds: 2,
            decoys: Some(&decoys),
        };
        assert!(
            evolve_step(&seq_opts).is_ok(),
            "sequential evolve_step should succeed"
        );
        assert!(
            out_seq.exists(),
            "sequential evolve_step should create output file"
        );

        let par_opts = EvolveOptions {
            output: &out_par,
            show_progress: false,
            ..seq_opts
        };
        assert!(
            evolve_step(&par_opts).is_ok(),
            "parallel evolve_step should succeed"
        );
        assert!(
            out_par.exists(),
            "parallel evolve_step should create output file"
        );
    }
}
