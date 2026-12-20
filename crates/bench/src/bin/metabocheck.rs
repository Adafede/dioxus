// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Native command line over the workspace's scientific crates.
//!
//! ```text
//! metabocheck lipid FILE [INDEX]   classes of MGF or SMILES records (TSV)
//! metabocheck np FILE              Ertl NP-likeness of SMILES lines (TSV)
//! metabocheck masserror FILE       precursor mass-error summary of an MGF, MSP or mzML file
//! ```
//!
//! The browser apps run the same code; this binary is for files too large for
//! a browser tab and for scripting. Timing goes to standard error.

use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use lipid_core::lookup::LmsdIndex;
use lipid_core::msms::HeadGroupCheck;
use lipid_core::{
    BlockExtractor, ChemicalClass, LipidFormat, SpectrumBlock, classify_blocks_with_index,
    is_smiles_record, lmsd_classes,
};
use mgf_analysis_core::{
    LineIngestor, cross_validated_fragment_fit, cross_validated_precursor_fit,
};
use smellfish_core::np_score::NpModel;

/// Blocks classified per batch, to bound memory on large files.
const BATCH: usize = 50_000;

fn lines(path: &Path) -> io::Result<impl Iterator<Item = io::Result<String>>> {
    Ok(BufReader::new(File::open(path)?).lines())
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

/// Classifies `blocks` on every available core.
fn classify_parallel(blocks: &mut [SpectrumBlock], classes: &[ChemicalClass], index: &LmsdIndex) {
    let per_thread = blocks.len().div_ceil(threads()).max(1);
    std::thread::scope(|scope| {
        for chunk in blocks.chunks_mut(per_thread) {
            scope.spawn(|| classify_blocks_with_index(chunk, classes, index));
        }
    });
}

/// Lines per unit of parallel SMILES work: small enough that a slow slice
/// does not leave the other cores idle at the end of a batch.
const SLICE: usize = 500;

/// Runs `work` on every item across all cores, each thread taking the next
/// unclaimed item, and returns the results in item order.
fn parallel_map<T: Sync, R: Send>(
    items: &[T],
    work: impl Fn(&T) -> R + Sync,
) -> io::Result<Vec<R>> {
    let next = AtomicUsize::new(0);
    let per_thread: Vec<Vec<(usize, R)>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads())
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else {
                            return done;
                        };
                        done.push((i, work(item)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|w| {
                w.join()
                    .map_err(|_| io::Error::other("classification thread panicked"))
            })
            .collect::<io::Result<_>>()
    })?;
    let mut results: Vec<(usize, R)> = per_thread.into_iter().flatten().collect();
    results.sort_unstable_by_key(|&(i, _)| i);
    Ok(results.into_iter().map(|(_, r)| r).collect())
}

/// Extracts and classifies SMILES-per-line `lines` on every available core,
/// numbering records from `records_before + 1` as one extractor would.
fn extract_classify_smiles(
    lines: &[String],
    records_before: usize,
    classes: &[ChemicalClass],
    index: &LmsdIndex,
) -> io::Result<Vec<SpectrumBlock>> {
    let mut seen = records_before;
    let slices: Vec<(&[String], usize)> = lines
        .chunks(SLICE)
        .map(|chunk| {
            let before = seen;
            seen += chunk.iter().filter(|l| is_smiles_record(l)).count();
            (chunk, before)
        })
        .collect();
    let classified = parallel_map(&slices, |&(chunk, before)| {
        let mut extractor = BlockExtractor::smiles_continuing(before);
        for line in chunk {
            extractor.push_line(line);
        }
        let mut blocks = extractor.finish();
        classify_blocks_with_index(&mut blocks, classes, index);
        blocks
    })?;
    Ok(classified.into_iter().flatten().collect())
}

/// Writes one TSV row per classified block.
fn write_rows(
    blocks: &[SpectrumBlock],
    classes: &[ChemicalClass],
    out: &mut dyn Write,
) -> io::Result<()> {
    for block in blocks {
        let class = block
            .lmsd_hit
            .as_ref()
            .map(|h| h.main_code.clone())
            .or_else(|| {
                block
                    .is_lipid()
                    .then(|| block.primary_class(classes).map(|c| c.code().to_string()))
                    .flatten()
            })
            .unwrap_or_default();
        let (lm_id, kind) = block.lmsd_hit.as_ref().map_or(("", "curated rules"), |h| {
            (h.lm_id.as_str(), h.kind.label())
        });
        let kind = if class.is_empty() { "" } else { kind };
        let msms = match block.msms {
            HeadGroupCheck::NoRule => String::new(),
            HeadGroupCheck::Supported(l) => format!("present: {l}"),
            HeadGroupCheck::NotObserved(l) => format!("not seen: {l}"),
        };
        let title = block.title.as_deref().unwrap_or("");
        writeln!(
            out,
            "{}\t{title}\t{class}\t{lm_id}\t{kind}\t{msms}",
            block.index
        )?;
    }
    Ok(())
}

/// Classifies every record of `path`. The first batch goes through one
/// extractor, which settles the format and any column header; later batches
/// of SMILES-per-line input are extracted and classified in parallel slices.
/// MGF blocks span lines, so MGF input keeps one extractor throughout and
/// only classification runs in parallel.
fn lipid(path: &Path, index_path: &Path) -> io::Result<usize> {
    let index = LmsdIndex::from_bytes(&std::fs::read(index_path)?).map_err(io::Error::other)?;
    let classes = lmsd_classes();
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(out, "index\ttitle\tmain_class\tlm_id\tmatch\tmsms")?;
    let mut input = lines(path)?;
    let mut extractor = BlockExtractor::default();
    let mut total = 0;
    let mut first_batch_done = false;
    for line in input.by_ref() {
        extractor.push_line(&line?);
        if extractor.pending_blocks() >= BATCH {
            let mut blocks = extractor.take_blocks();
            classify_parallel(&mut blocks, classes, &index);
            write_rows(&blocks, classes, &mut out)?;
            total += blocks.len();
            first_batch_done = true;
            break;
        }
    }
    if first_batch_done && extractor.detected_format() == Some(LipidFormat::Smiles) {
        let mut before = extractor.records_seen();
        let mut pending = Vec::with_capacity(BATCH);
        loop {
            pending.clear();
            for line in input.by_ref().take(BATCH) {
                pending.push(line?);
            }
            if pending.is_empty() {
                break;
            }
            let blocks = extract_classify_smiles(&pending, before, classes, &index)?;
            before += pending.iter().filter(|l| is_smiles_record(l)).count();
            write_rows(&blocks, classes, &mut out)?;
            total += blocks.len();
        }
    } else {
        for line in input {
            extractor.push_line(&line?);
            if extractor.pending_blocks() >= BATCH {
                let mut blocks = extractor.take_blocks();
                classify_parallel(&mut blocks, classes, &index);
                write_rows(&blocks, classes, &mut out)?;
                total += blocks.len();
            }
        }
        let mut blocks = extractor.finish();
        classify_parallel(&mut blocks, classes, &index);
        write_rows(&blocks, classes, &mut out)?;
        total += blocks.len();
    }
    out.flush()?;
    Ok(total)
}

fn np(path: &Path, model_path: &Path) -> io::Result<usize> {
    let model = NpModel::from_bytes(&std::fs::read(model_path)?)
        .map_err(|e| io::Error::other(e.to_string()))?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(out, "smiles\tnp_score\tconfidence")?;
    let mut total = 0;
    for line in lines(path)? {
        let line = line?;
        let smiles = line.split('\t').next().unwrap_or("").trim();
        if smiles.is_empty() || smiles.starts_with('#') {
            continue;
        }
        total += 1;
        match model.score_smiles(smiles) {
            Ok(s) => writeln!(out, "{smiles}\t{:.4}\t{:.3}", s.score, s.confidence)?,
            Err(_) => writeln!(out, "{smiles}\t\t")?,
        }
    }
    out.flush()?;
    Ok(total)
}

fn masserror(path: &Path) -> io::Result<usize> {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let mut ingestor = if extension.as_deref() == Some("msp") {
        LineIngestor::msp()
    } else {
        LineIngestor::new()
    };
    if extension.as_deref() == Some("mzml") {
        let file = io::BufReader::new(std::fs::File::open(path)?);
        let mut unreadable = 0_usize;
        for spectrum in mgf::read_mzml(file) {
            match spectrum {
                Ok(block) => ingestor.feed_block(&block),
                Err(_) => unreadable += 1,
            }
        }
        println!("unreadable_spectra\t{unreadable}");
    } else {
        for line in lines(path)? {
            ingestor.feed_line(&line?);
        }
    }
    let stats = ingestor.finish();
    println!("spectra\t{}", stats.total_spectra);
    println!("with_reference_mass\t{}", stats.spectra);
    println!("median_abs_ppm\t{:.4}", stats.abs_error_ppm_median);
    println!("median_abs_da\t{:.6}", stats.abs_error_da_median);
    if let Some(fit) = cross_validated_precursor_fit(&stats.plot_points, 5) {
        println!("fit_intercept_ppm\t{:.4}", fit.fit.intercept);
        println!("fit_slope_ppm_per_mz\t{:.6}", fit.fit.slope);
        println!(
            "held_out_median_abs_ppm\t{:.4}",
            fit.held_out_median_abs_ppm
        );
    }
    println!("fragment_spectra\t{}", stats.fragment_spectra);
    println!("fragment_points\t{}", stats.fragment_points.len());
    if let Some(fit) = cross_validated_fragment_fit(&stats.fragment_points, 5) {
        println!("fragment_fit_intercept_ppm\t{:.4}", fit.fit.intercept);
        println!("fragment_fit_slope_ppm_per_mz\t{:.6}", fit.fit.slope);
        println!(
            "fragment_before_median_abs_ppm\t{:.4}",
            fit.before_median_abs_ppm
        );
        println!(
            "fragment_held_out_median_abs_ppm\t{:.4}",
            fit.held_out_median_abs_ppm
        );
    }
    Ok(stats.total_spectra)
}

fn asset(relative: &str) -> PathBuf {
    bench::workspace_root().join(relative)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let started = Instant::now();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["lipid", file] => lipid(
            Path::new(file),
            &asset("apps/lipid-selecto-rs/public/lmsd_index.bin"),
        ),
        ["lipid", file, index] => lipid(Path::new(file), Path::new(index)),
        ["np", file] => np(
            Path::new(file),
            &asset("apps/smellfish-rs/public/np_model.bin"),
        ),
        ["masserror", file] => masserror(Path::new(file)),
        _ => {
            eprintln!("usage: metabocheck lipid FILE [INDEX] | np FILE | masserror FILE");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(records) => {
            eprintln!(
                "{records} records in {:.2} s",
                started.elapsed().as_secs_f64()
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("metabocheck: {err}");
            ExitCode::FAILURE
        }
    }
}
