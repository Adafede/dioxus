// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Rewrites the reports under `docs/benchmarks/`.
//!
//! `bench` (or `bench parity`) rewrites `parity.md` from the committed goldens.
//! `bench lipid` rewrites `lipid.md` from the datasets `data/fetch.sh` downloads.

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

fn main() -> ExitCode {
    let root = bench::workspace_root();
    let task = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "parity".to_string());
    let result =
        std::fs::create_dir_all(root.join("docs/benchmarks")).and_then(|()| match task.as_str() {
            "parity" => parity(&root),
            "lipid" => lipid(&root),
            other => Err(io::Error::other(format!(
                "unknown task `{other}` (expected parity or lipid)"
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
