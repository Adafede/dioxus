// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Rewrites the reports under `docs/benchmarks/`.
//!
//! `bench` (or `bench parity`) rewrites `parity.md` from the committed goldens.
//! `bench lipid` rewrites `lipid.md` from the datasets `data/fetch.sh` downloads.
//! `bench np` refits the natural-product probability model, rewrites `np.md`,
//! the embedded coefficients and the committed held-out sample.
//! `bench markush` writes the CX-SMILES `cxsmiles-core` emits for the markush
//! panel and, from the `RDKit` reading of it, `markush.md`.

use std::fmt::Write as _;
use std::io;
use std::path::Path;
use std::process::ExitCode;

fn parity(root: &Path) -> io::Result<()> {
    let (molecules, skipped) = bench::load_panel(root)?;
    let report = bench::measure(
        &molecules,
        &skipped,
        &root.join("apps/smellfish-rs/public/np_model.bin"),
        &root.join("apps/lipid-selecto-rs/public/lmsd_index.bin"),
    )?;
    let floors = bench::Floors::parse(&std::fs::read_to_string(root.join("mk.local"))?);
    std::fs::write(
        root.join("docs/benchmarks/parity.md"),
        bench::render_markdown(&report, &floors),
    )?;
    for (name, rate) in report.rates() {
        println!(
            "{name}: {}/{} ({}‰)",
            rate.hits,
            rate.total,
            rate.permille()
        );
    }
    Ok(())
}

fn lipid(root: &Path) -> io::Result<()> {
    let index_path = root.join("apps/lipid-selecto-rs/public/lmsd_index.bin");
    let index = lipid_core::lookup::LmsdIndex::from_bytes(&std::fs::read(&index_path)?)
        .map_err(io::Error::other)?;
    let result = bench::measure_lipids(&root.join("target/bench-data"), &index_path)?;
    let page = bench::render_lipid_markdown(&result, index.source());
    std::fs::write(root.join("docs/benchmarks/lipid.md"), &page)?;
    print!("{page}");
    Ok(())
}

fn markush(root: &Path) -> io::Result<()> {
    use bench::markush;
    let emitted = markush::emit(&markush::load_series(root)?);
    std::fs::write(
        root.join("crates/bench/golden/markush_emitted.tsv"),
        &emitted,
    )?;
    match markush::load_judged(root) {
        Ok(judged) => {
            let page = markush::render_markdown(&judged, &emitted);
            std::fs::write(root.join("docs/benchmarks/markush.md"), &page)?;
            print!("{page}");
        }
        Err(err) => eprintln!(
            "no RDKit reading yet ({err}); run oracle/markush.py, then bench markush again"
        ),
    }
    Ok(())
}

/// Held-out molecules committed per class.
const HOLDOUT_PER_CLASS: usize = 1000;

fn np(root: &Path) -> io::Result<()> {
    use bench::np;
    let ertl_path = root.join("apps/smellfish-rs/public/np_model.bin");
    let ertl = smellfish_core::np_score::NpModel::from_bytes(&std::fs::read(&ertl_path)?)
        .map_err(io::Error::other)?;
    let text = std::fs::read_to_string(root.join("target/bench-data/np_benchmark.tsv"))?;
    let (rows, failed) = np::featurise(&ertl, &text);
    let result = np::measure(&rows, failed);
    let source = "LOTUS Wikidata SMILES 2026-10-19 (zenodo 23478723, CC BY 4.0) and ChEMBL 37 (CC BY-SA 3.0)";
    let page = np::render_markdown(&result, source);
    std::fs::write(root.join("docs/benchmarks/np.md"), &page)?;
    std::fs::write(
        root.join("crates/smellfish-core/data/np_probability.tsv"),
        result.model.to_tsv(&[
            "Natural-product probability coefficients, written by `bench np`.",
            "Fitted on scaffold folds 1-4 of LOTUS (CC BY 4.0) against ChEMBL 37 (CC BY-SA 3.0).",
        ]),
    )?;
    let mut holdout = String::from(
        "# Held-out fold 0 sample written by `bench np`; scored by the parity tests.\n\
         # LOTUS rows (label 1): LOTUS Wikidata SMILES 2026-10-19, CC BY 4.0.\n\
         # ChEMBL rows (label 0): ChEMBL 37, EMBL-EBI, CC BY-SA 3.0.\n\
         id\tlabel\tsmiles\n",
    );
    for natural in [true, false] {
        let mut class: Vec<&np::Record> = result
            .holdout_rows
            .iter()
            .filter(|r| r.natural == natural)
            .collect();
        class.sort_by(|a, b| a.id.cmp(&b.id));
        for row in class.into_iter().take(HOLDOUT_PER_CLASS) {
            let _ = writeln!(holdout, "{}\t{}\t{}", row.id, u8::from(natural), row.smiles);
        }
    }
    std::fs::write(root.join("oracle/np_holdout.tsv"), holdout)?;
    print!("{page}");
    Ok(())
}

fn main() -> ExitCode {
    let root = bench::workspace_root();
    let task = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "parity".to_string());
    let result =
        std::fs::create_dir_all(root.join("docs/benchmarks")).and_then(|()| match task.as_str() {
            "parity" => parity(&root),
            "lipid" => lipid(&root),
            "np" => np(&root),
            "markush" => markush(&root),
            other => Err(io::Error::other(format!(
                "unknown task `{other}` (expected parity, lipid, np or markush)"
            ))),
        });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("bench: {err}");
            ExitCode::FAILURE
        }
    }
}
