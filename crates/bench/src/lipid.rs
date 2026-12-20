// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Lipid classification benchmark over the full LMSD and `ChEMBL` decoys.
//!
//! Needs `data/fetch.sh` to have populated `target/bench-data/`; the data is
//! not committed, so this runs from the `bench` binary, not from `cargo test`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io;
use std::path::Path;

use lipid_core::lookup::LmsdIndex;
use lipid_core::{ChemicalClass, SpectrumBlock, lmsd_classes};

use crate::parity::Rate;

/// Results of [`measure_lipids`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LipidBench {
    /// LMSD records with a SMILES.
    pub records: usize,
    /// Index lookup of each record's own SMILES returns its main class.
    pub lookup_main: Rate,
    /// ... and the hit is exact (isomeric) rather than connectivity-only.
    pub lookup_exact: Rate,
    /// Records whose matched key is shared with a record of another main class.
    pub lookup_ambiguous: usize,
    /// SMARTS rules assign any lipid class (no index).
    pub rules_coverage: Rate,
    /// SMARTS rules' primary class equals the LMSD main class (no index).
    pub rules_main: Rate,
    /// SMARTS rules' family equals the LMSD category (no index).
    pub rules_category: Rate,
    /// Rules' main class on the half of LMSD the rules were tuned on.
    pub rules_main_tuning: Rate,
    /// Rules' main class on the other half (held out while tuning).
    pub rules_main_held_out: Rate,
    /// Per LMSD category: rules' main-class hits out of records.
    pub rules_main_by_category: BTreeMap<String, Rate>,
    /// Most frequent (true main class, rules' class) confusions.
    pub confusions: Vec<((String, String), usize)>,
    /// Decoys the SMARTS rules call a lipid.
    pub decoys_rules_lipid: Rate,
    /// Legacy evolved rules: primary class equals LMSD main class.
    pub legacy_main: Rate,
    /// Legacy evolved rules: family equals LMSD category.
    pub legacy_category: Rate,
    /// Legacy evolved rules: decoys called a lipid.
    pub decoys_legacy_lipid: Rate,
    /// Decoys the index lookup finds in LMSD.
    pub decoys_lookup_hit: Rate,
}

fn add(rate: &mut Rate, ok: bool) {
    rate.total += 1;
    rate.hits += usize::from(ok);
}

fn tsv_rows(text: &str) -> (Vec<&str>, impl Iterator<Item = Vec<&str>>) {
    let mut lines = text.lines();
    let header = lines.next().unwrap_or("").split('\t').collect();
    (header, lines.map(|l| l.split('\t').collect()))
}

/// CRC-32 (IEEE, as `zlib.crc32`) of `bytes`.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// The tuning half: records whose first `InChIKey` block has an even CRC-32.
fn in_tuning_half(inchikey: &str) -> bool {
    crc32(inchikey.get(..14).unwrap_or(inchikey).as_bytes()).is_multiple_of(2)
}

fn code_of(field: &str) -> &str {
    field
        .rsplit_once('[')
        .map_or("", |(_, rest)| rest.trim_end_matches(']'))
}

fn legacy_primary(smiles: &str) -> Option<&'static ChemicalClass> {
    let mol = chem_depict::parse_smiles_safe(smiles).ok()?;
    lipid_core::legacy::primary_class(&mol)
}

pub(crate) fn rules_primary<'a>(
    smiles: &str,
    classes: &'a [ChemicalClass],
) -> Option<&'a ChemicalClass> {
    let mut block = SpectrumBlock::new(1);
    block.psm_smiles = Some(smiles.to_string());
    block.classify_and_match(classes);
    block
        .is_lipid()
        .then(|| block.primary_class(classes))
        .flatten()
}

/// Runs the benchmark on the files under `data_dir` with the index at `index_path`.
///
/// # Errors
///
/// Returns an I/O error when an input file is missing or the index is invalid.
pub fn measure_lipids(data_dir: &Path, index_path: &Path) -> io::Result<LipidBench> {
    let index = LmsdIndex::from_bytes(&std::fs::read(index_path)?).map_err(io::Error::other)?;
    let classes = lmsd_classes();
    let mut out = LipidBench::default();
    let mut confusions: BTreeMap<(String, String), usize> = BTreeMap::new();

    let lmsd = std::fs::read_to_string(data_dir.join("lmsd.tsv"))?;
    let (header, rows) = tsv_rows(&lmsd);
    let col = |name: &str| header.iter().position(|h| *h == name).unwrap_or(usize::MAX);
    let (main_col, smiles_col, key_col) = (col("MAIN_CLASS"), col("SMILES"), col("INCHI_KEY"));
    for row in rows {
        let get = |i: usize| row.get(i).copied().unwrap_or("");
        let (main, smiles) = (code_of(get(main_col)), get(smiles_col));
        if smiles.is_empty() || main.len() < 2 {
            continue;
        }
        out.records += 1;
        let hit = index.lookup_smiles(smiles);
        add(
            &mut out.lookup_main,
            hit.as_ref().is_some_and(|h| h.main_code == main),
        );
        add(
            &mut out.lookup_exact,
            hit.as_ref().is_some_and(|h| h.kind.is_exact()),
        );
        out.lookup_ambiguous += usize::from(hit.as_ref().is_some_and(|h| h.ambiguous));

        let predicted = rules_primary(smiles, classes);
        let category = main.get(..2).unwrap_or("");
        add(&mut out.rules_coverage, predicted.is_some());
        let correct = predicted.is_some_and(|c| c.code() == main);
        add(&mut out.rules_main, correct);
        let half = if in_tuning_half(get(key_col)) {
            &mut out.rules_main_tuning
        } else {
            &mut out.rules_main_held_out
        };
        add(half, correct);
        add(
            &mut out.rules_category,
            predicted.is_some_and(|c| c.family.code() == category),
        );
        add(
            out.rules_main_by_category
                .entry(category.to_string())
                .or_default(),
            correct,
        );
        let legacy = legacy_primary(smiles);
        add(
            &mut out.legacy_main,
            legacy.is_some_and(|c| c.code() == main),
        );
        add(
            &mut out.legacy_category,
            legacy.is_some_and(|c| c.family.code() == category),
        );
        if !correct {
            let said = predicted.map_or("none", ChemicalClass::code);
            *confusions
                .entry((main.to_string(), said.to_string()))
                .or_default() += 1;
        }
    }
    let mut ranked: Vec<_> = confusions.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.truncate(15);
    out.confusions = ranked;

    let decoys = std::fs::read_to_string(data_dir.join("chembl_decoys.tsv"))?;
    let (_, rows) = tsv_rows(&decoys);
    for row in rows {
        let smiles = row.get(1).copied().unwrap_or("");
        add(
            &mut out.decoys_rules_lipid,
            rules_primary(smiles, classes).is_some(),
        );
        add(
            &mut out.decoys_legacy_lipid,
            legacy_primary(smiles).is_some(),
        );
        add(
            &mut out.decoys_lookup_hit,
            index.lookup_smiles(smiles).is_some(),
        );
    }
    Ok(out)
}

fn pct(rate: Rate) -> String {
    if rate.total == 0 {
        return "n/a".to_string();
    }
    let tenths = rate.hits * 1000 / rate.total;
    format!(
        "{}/{} ({}.{}%)",
        rate.hits,
        rate.total,
        tenths / 10,
        tenths % 10
    )
}

/// Renders `bench` as `docs/benchmarks/lipid.md`.
#[must_use]
pub fn render_lipid_markdown(bench: &LipidBench, provenance: &str) -> String {
    let mut out = String::from("# Lipid classification\n\n");
    out.push_str(
        "Generated by `cargo run -p bench --bin bench --release -- lipid` after \
         `data/fetch.sh`; do not edit by hand.\n\n",
    );
    let _ = writeln!(out, "Index: {provenance}.\n");
    out.push_str("## LMSD lookup (lipid-selecto default path)\n\n");
    out.push_str("| Measure | Result |\n| --- | --- |\n");
    let _ = writeln!(
        out,
        "| Own SMILES returns the LMSD main class | {} |",
        pct(bench.lookup_main)
    );
    let _ = writeln!(
        out,
        "| Match is exact (isomeric key) | {} |",
        pct(bench.lookup_exact)
    );
    let _ = writeln!(
        out,
        "| Matched key shared with another main class | {} records |",
        bench.lookup_ambiguous
    );
    let _ = writeln!(
        out,
        "| ChEMBL decoys found in LMSD | {} |",
        pct(bench.decoys_lookup_hit)
    );
    out.push_str(
        "\nThis measures the index, not generalisation: every record is in it. \
         Structures outside LMSD fall through to the SMARTS rules below.\n\n",
    );
    out.push_str("## Rules alone (fallback path, no index)\n\n");
    out.push_str(
        "The curated rules (`crates/lipid-core/src/chemical_class/curated.rules`) \
         were written from the LIPID MAPS class definitions and tuned by looking \
         at errors on half of LMSD (records whose first `InChIKey` block has an \
         even CRC-32). The held-out half is reported separately below; a small \
         gap between the halves means the tuning did not overfit. The legacy evolved rules were selected on \
         LMSD itself, so their figures are in-sample. ChEMBL contains natural \
         products (steroids, terpenoids, macrolides, flavonoids) that LIPID \
         MAPS would class as lipids, so the decoy rate is an upper bound on \
         false positives.\n\n",
    );
    out.push_str("| Measure | Curated rules | Legacy evolved rules |\n| --- | --- | --- |\n");
    let _ = writeln!(
        out,
        "| Main class equals LMSD | {} | {} |",
        pct(bench.rules_main),
        pct(bench.legacy_main)
    );
    let _ = writeln!(
        out,
        "| Family equals LMSD category | {} | {} |",
        pct(bench.rules_category),
        pct(bench.legacy_category)
    );
    let _ = writeln!(
        out,
        "| ChEMBL decoys called a lipid | {} | {} |",
        pct(bench.decoys_rules_lipid),
        pct(bench.decoys_legacy_lipid)
    );
    out.push_str("\nCurated rules in detail:\n\n| Measure | Result |\n| --- | --- |\n");
    let _ = writeln!(
        out,
        "| Any lipid class assigned | {} |",
        pct(bench.rules_coverage)
    );
    let _ = writeln!(
        out,
        "| Primary class equals LMSD main class | {} |",
        pct(bench.rules_main)
    );
    let _ = writeln!(
        out,
        "| Main class, tuning half | {} |",
        pct(bench.rules_main_tuning)
    );
    let _ = writeln!(
        out,
        "| Main class, held-out half | {} |",
        pct(bench.rules_main_held_out)
    );
    out.push_str("\n| Category | Main class correct |\n| --- | --- |\n");
    for (category, rate) in &bench.rules_main_by_category {
        let _ = writeln!(out, "| {category} | {} |", pct(*rate));
    }
    out.push_str("\nMost frequent errors:\n\n| LMSD main class | Rules said | Records |\n| --- | --- | --- |\n");
    for ((truth, said), n) in &bench.confusions {
        let _ = writeln!(out, "| {truth} | {said} | {n} |");
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn crc32_matches_zlib() {
        // zlib.crc32(b"123456789") == 0xCBF43926, the standard check value.
        assert_eq!(super::crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(super::crc32(b""), 0);
    }
}
