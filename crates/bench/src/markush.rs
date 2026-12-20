// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Independent check of `cxsmiles-core` output with `RDKit`.
//!
//! `bench markush` runs `cxsmiles_core::generate` on each series of
//! `oracle/markush_series.tsv` and writes the CX-SMILES to
//! `golden/markush_emitted.tsv`. `oracle/markush.py` parses that text with
//! `RDKit`, enumerates it with `MolEnumerator` and writes the enumerated and
//! input canonical SMILES to `golden/markush_rdkit.tsv`. This module scores
//! the enumeration against the inputs:
//!
//! - **parse**: emitted CX-SMILES `RDKit` reads (a series `cxsmiles-core`
//!   refuses with an error emits none);
//! - **recall**: inputs the enumeration contains, over all series;
//! - **precision**: enumerated molecules that are inputs. Over-generation
//!   lowers it: a Markush structure that also stands for molecules nobody
//!   submitted claims more than the series shows.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io;
use std::path::Path;

use crate::Rate;

/// One series of the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Series {
    /// Identifier.
    pub id: String,
    /// Input SMILES.
    pub smiles: Vec<String>,
}

/// Reads `oracle/markush_series.tsv`.
///
/// # Errors
///
/// Returns the I/O error when the file cannot be read.
pub fn load_series(root: &Path) -> io::Result<Vec<Series>> {
    let text = std::fs::read_to_string(root.join("oracle/markush_series.tsv"))?;
    Ok(text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("id\t"))
        .filter_map(|l| {
            let (id, smiles) = l.split_once('\t')?;
            Some(Series {
                id: id.to_owned(),
                smiles: smiles.split_whitespace().map(str::to_owned).collect(),
            })
        })
        .collect())
}

/// `generate` output per series, as written to `golden/markush_emitted.tsv`.
#[must_use]
pub fn emit(series: &[Series]) -> String {
    let mut out = String::from(
        "# CX-SMILES emitted by cxsmiles-core for oracle/markush_series.tsv; written by `bench markush`.\n\
         id\tconstruct\tcx_smiles\n",
    );
    for s in series {
        let (construct, cx) = match cxsmiles_core::generate(&s.smiles) {
            Ok(res) => (format!("{:?}", res.construct), res.cx_smiles),
            Err(err) => ("Error".to_owned(), err.to_string()),
        };
        let _ = writeln!(out, "{}\t{construct}\t{cx}", s.id);
    }
    out
}

/// `RDKit`'s reading of one emitted CX-SMILES.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judged {
    /// Series identifier.
    pub id: String,
    /// Whether `RDKit` parsed the CX-SMILES; `None` when `cxsmiles-core`
    /// refused the series.
    pub parsed: Option<bool>,
    /// Canonical SMILES of the inputs.
    pub inputs: BTreeSet<String>,
    /// Canonical SMILES of the enumeration.
    pub enumerated: BTreeSet<String>,
}

impl Judged {
    /// Inputs present in the enumeration.
    #[must_use]
    pub fn hits(&self) -> usize {
        self.inputs.intersection(&self.enumerated).count()
    }
}

/// Reads `golden/markush_rdkit.tsv`.
///
/// # Errors
///
/// Returns the I/O error when the file cannot be read.
pub fn load_judged(root: &Path) -> io::Result<Vec<Judged>> {
    let text = std::fs::read_to_string(root.join("crates/bench/golden/markush_rdkit.tsv"))?;
    let set =
        |field: &str| -> BTreeSet<String> { field.split_whitespace().map(str::to_owned).collect() };
    Ok(text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("id\t"))
        .filter_map(|l| {
            let mut cols = l.split('\t');
            let id = cols.next()?.to_owned();
            let parsed = match cols.next()? {
                "-" => None,
                flag => Some(flag == "1"),
            };
            let inputs = set(cols.next()?);
            let enumerated = set(cols.next().unwrap_or(""));
            Some(Judged {
                id,
                parsed,
                inputs,
                enumerated,
            })
        })
        .collect())
}

/// Panel-wide rates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scores {
    /// Series `RDKit` parsed.
    pub parse: Rate,
    /// Inputs recovered.
    pub recall: Rate,
    /// Enumerated molecules that are inputs.
    pub precision: Rate,
}

/// Scores the judged panel.
#[must_use]
pub fn score(judged: &[Judged]) -> Scores {
    let mut scores = Scores {
        parse: Rate::default(),
        recall: Rate::default(),
        precision: Rate::default(),
    };
    for j in judged {
        if let Some(parsed) = j.parsed {
            scores.parse.total += 1;
            scores.parse.hits += usize::from(parsed);
        }
        scores.recall.total += j.inputs.len();
        scores.recall.hits += j.hits();
        scores.precision.total += j.enumerated.len();
        scores.precision.hits += j.hits();
    }
    scores
}

/// The `docs/benchmarks/markush.md` page.
#[must_use]
pub fn render_markdown(judged: &[Judged], emitted: &str) -> String {
    let scores = score(judged);
    let mut page = String::from(
        "# Markush CX-SMILES\n\n\
         Generated by `cargo run --release -p bench --bin bench -- markush` from\n\
         `oracle/markush_series.tsv` and the `RDKit` reading in\n\
         `crates/bench/golden/markush_rdkit.tsv` (`oracle/markush.py`). Do not edit by hand.\n\n\
         `RDKit` parses each CX-SMILES `cxsmiles-core` emits and enumerates it with\n\
         `MolEnumerator`. Recall counts inputs found in that enumeration; precision\n\
         counts enumerated molecules that were inputs. The engine's own round-trip\n\
         check reads its internal model, not its text, so only this page measures\n\
         what another tool sees.\n\n\
         | Measure | Hits | Total | Rate |\n| --- | --- | --- | --- |\n",
    );
    for (name, rate) in [
        ("Parsed by RDKit", scores.parse),
        ("Recall", scores.recall),
        ("Precision", scores.precision),
    ] {
        let _ = writeln!(
            page,
            "| {name} | {} | {} | {}‰ |",
            rate.hits,
            rate.total,
            rate.permille()
        );
    }
    page.push_str(
        "\n## Series\n\n| Series | Construct | Inputs | Enumerated | Recovered | CX-SMILES |\n\
         | --- | --- | --- | --- | --- | --- |\n",
    );
    for j in judged {
        let (construct, cx) = emitted
            .lines()
            .find_map(|l| {
                let mut cols = l.splitn(3, '\t');
                (cols.next() == Some(j.id.as_str())).then(|| {
                    (
                        cols.next().unwrap_or("").to_owned(),
                        cols.next().unwrap_or("").to_owned(),
                    )
                })
            })
            .unwrap_or_default();
        let enumerated = match j.parsed {
            Some(true) => j.enumerated.len().to_string(),
            Some(false) => "not parsed".to_owned(),
            None => "refused".to_owned(),
        };
        let _ = writeln!(
            page,
            "| {} | {construct} | {} | {enumerated} | {} | `{}` |",
            j.id,
            j.inputs.len(),
            j.hits(),
            cx.replace('|', "\\|")
        );
    }
    page
}
