// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Builds `apps/lipid-selecto-rs/public/lmsd_index.bin` from the LMSD TSV
//! written by `data/fetch.sh` (`target/bench-data/lmsd.tsv`).

use std::process::ExitCode;

use lipid_core::lookup::{IndexRecord, write_index};

/// Splits `"Name [CODE]"` into `(CODE, Name)`.
fn code_and_name(field: &str) -> Option<(String, String)> {
    let (name, rest) = field.rsplit_once(" [")?;
    Some((
        rest.trim_end_matches(']').to_string(),
        name.trim().to_string(),
    ))
}

fn manifest_value(manifest: &str, key: &str) -> String {
    manifest
        .split("[lmsd]")
        .nth(1)
        .and_then(|section| {
            section.lines().find_map(|line| {
                let (k, v) = line.split_once('=')?;
                (k.trim() == key).then(|| v.trim().trim_matches('"').to_string())
            })
        })
        .unwrap_or_default()
}

fn main() -> ExitCode {
    let root = bench::workspace_root();
    let run = || -> std::io::Result<usize> {
        let tsv = std::fs::read_to_string(root.join("target/bench-data/lmsd.tsv"))?;
        let manifest = std::fs::read_to_string(root.join("data/manifest.toml"))?;
        let mut lines = tsv.lines();
        let header: Vec<&str> = lines.next().unwrap_or("").split('\t').collect();
        let col = |name: &str| header.iter().position(|h| *h == name);
        let (Some(id), Some(main), Some(sub), Some(smiles), Some(key)) = (
            col("LM_ID"),
            col("MAIN_CLASS"),
            col("SUB_CLASS"),
            col("SMILES"),
            col("INCHI_KEY"),
        ) else {
            return Err(std::io::Error::other("lmsd.tsv lacks an expected column"));
        };
        let records: Vec<IndexRecord> = lines
            .filter_map(|line| {
                let f: Vec<&str> = line.split('\t').collect();
                let get = |i: usize| f.get(i).copied().unwrap_or("");
                Some(IndexRecord {
                    lm_id: get(id).to_string(),
                    main_class: code_and_name(get(main))?,
                    sub_class: code_and_name(get(sub)),
                    smiles: get(smiles).to_string(),
                    inchikey: get(key).to_string(),
                })
            })
            .collect();
        let source = format!(
            "LIPID MAPS Structure Database (LMSD), {}, retrieved {}, sha256 {}",
            manifest_value(&manifest, "licence"),
            manifest_value(&manifest, "retrieved"),
            manifest_value(&manifest, "sha256"),
        );
        let bytes = write_index(&source, &records);
        std::fs::write(
            root.join("apps/lipid-selecto-rs/public/lmsd_index.bin"),
            &bytes,
        )?;
        println!("{} records, {} bytes", records.len(), bytes.len());
        Ok(records.len())
    };
    match run() {
        Ok(_) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("build-lmsd-index: {err}");
            ExitCode::FAILURE
        }
    }
}
