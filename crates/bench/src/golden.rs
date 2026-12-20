// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Reader for `oracle/panel.tsv` and the `RDKit` goldens.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

/// One panel molecule joined with its `RDKit` results.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GoldenMolecule {
    /// Panel identifier (LMSD id, `ChEMBL` id or `EX-*`).
    pub id: String,
    /// Panel source: `example`, `lmsd` or `chembl`.
    pub source: String,
    /// LIPID MAPS category code, or `decoy`.
    pub category: String,
    /// LIPID MAPS main-class code (LMSD rows only).
    pub main_class: String,
    /// Input SMILES.
    pub smiles: String,
    /// `RDKit` isomeric canonical SMILES (`None` if `RDKit` failed to parse).
    pub rdkit_canonical: Option<String>,
    /// `RDKit` standard `InChIKey`.
    pub inchikey: String,
    /// `RDKit` monoisotopic mass.
    pub mono_mass: f64,
    /// `RDKit` `npscorer` NP-likeness.
    pub np_score: f64,
    /// `RDKit` `npscorer` confidence.
    pub np_confidence: f64,
    /// `RDKit` unfolded radius-2 Morgan identifiers with counts.
    pub morgan: BTreeMap<u32, u32>,
    /// LMSD codes whose SMARTS match under `RDKit`.
    pub lmsd_codes: BTreeSet<String>,
    /// Ertl functional-group labels found by `oracle/motifs.py`.
    pub functional_groups: BTreeSet<String>,
    /// Ertl substituent labels found by `oracle/motifs.py`, sorted, with repeats.
    pub substituents: Vec<String>,
}

/// LMSD codes whose SMARTS `RDKit` cannot parse, from the golden header.
pub type UnparsableCodes = BTreeSet<String>;

fn data_rows(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("id\t"))
        .map(|l| l.split('\t').collect())
}

/// `|`-separated motif labels of one golden cell.
fn labels(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split('|')
        .filter(|l| !l.is_empty())
        .map(str::to_string)
}

fn field<'a>(row: &[&'a str], i: usize) -> &'a str {
    row.get(i).copied().unwrap_or("")
}

/// Loads the panel and goldens under `root` (the workspace root).
///
/// # Errors
///
/// Returns an I/O error if a file is missing or the goldens do not cover the panel.
pub fn load_panel(root: &Path) -> io::Result<(Vec<GoldenMolecule>, UnparsableCodes)> {
    let panel = fs::read_to_string(root.join("oracle/panel.tsv"))?;
    let golden = root.join("crates/bench/golden");
    let molecules = fs::read_to_string(golden.join("molecules.tsv"))?;
    let morgan = fs::read_to_string(golden.join("morgan.tsv"))?;
    let smarts = fs::read_to_string(golden.join("lmsd_smarts.tsv"))?;
    let motifs = fs::read_to_string(golden.join("motifs.tsv"))?;

    let mut by_id: BTreeMap<&str, GoldenMolecule> = BTreeMap::new();
    let mut order = Vec::new();
    for row in data_rows(&panel) {
        let id = field(&row, 0);
        order.push(id);
        by_id.insert(
            id,
            GoldenMolecule {
                id: id.to_string(),
                source: field(&row, 1).to_string(),
                category: field(&row, 2).to_string(),
                main_class: field(&row, 3).to_string(),
                smiles: field(&row, 4).to_string(),
                ..GoldenMolecule::default()
            },
        );
    }
    for row in data_rows(&molecules) {
        let Some(m) = by_id.get_mut(field(&row, 0)) else {
            continue;
        };
        let canonical = field(&row, 1);
        if canonical == "!parse" {
            continue;
        }
        m.rdkit_canonical = Some(canonical.to_string());
        m.inchikey = field(&row, 3).to_string();
        m.mono_mass = field(&row, 5).parse().unwrap_or(f64::NAN);
        m.np_score = field(&row, 7).parse().unwrap_or(f64::NAN);
        m.np_confidence = field(&row, 8).parse().unwrap_or(f64::NAN);
    }
    for row in data_rows(&morgan) {
        let Some(m) = by_id.get_mut(field(&row, 0)) else {
            continue;
        };
        m.morgan = field(&row, 1)
            .split(',')
            .filter_map(|pair| {
                let (k, v) = pair.split_once(':')?;
                Some((k.parse().ok()?, v.parse().ok()?))
            })
            .collect();
    }
    let unparsable = smarts
        .lines()
        .find_map(|l| {
            l.split_once("unparsable under RDKit: ")
                .map(|(_, rest)| rest)
        })
        .unwrap_or("")
        .split(',')
        .filter(|c| !c.is_empty())
        .map(str::to_string)
        .collect();
    for row in data_rows(&smarts) {
        if let Some(m) = by_id.get_mut(field(&row, 0)) {
            m.lmsd_codes = field(&row, 1)
                .split(',')
                .filter(|c| !c.is_empty())
                .map(str::to_string)
                .collect();
        }
    }
    for row in data_rows(&motifs) {
        if let Some(m) = by_id.get_mut(field(&row, 0)) {
            m.functional_groups = labels(field(&row, 1)).collect();
            m.substituents = labels(field(&row, 2)).collect();
        }
    }
    let out: Vec<GoldenMolecule> = order.iter().filter_map(|id| by_id.remove(id)).collect();
    if out
        .iter()
        .any(|m| m.rdkit_canonical.is_some() && m.morgan.is_empty())
    {
        return Err(io::Error::other(
            "goldens do not cover the panel; rerun oracle/generate.py",
        ));
    }
    Ok((out, unparsable))
}
