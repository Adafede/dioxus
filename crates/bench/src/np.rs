// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Natural-product probability: fit, scaffold-grouped validation and scoring.
//!
//! `bench np` reads `target/bench-data/np_benchmark.tsv` (LOTUS natural
//! products against `ChEMBL` molecules, built by `data/build/np_benchmark.py`),
//! assigns every molecule to one of five folds by a hash of its Bemis–Murcko
//! scaffold, so that a scaffold never sits on both sides of a split, and
//! fits [`ProbabilityModel`] on folds 1–4. Fold 0 is held out. A sample of
//! it is committed as `oracle/np_holdout.tsv`, which the `parity` tests score
//! against the `NP_AUC` and `NP_BRIER_SKILL` floors.

use std::fmt::Write as _;
use std::io;
use std::path::Path;

use chematic::core::Molecule;
use smellfish_core::np_probability::{
    Coefficient, FEATURE_NAMES, NpFeatures, ProbabilityModel, sigmoid,
};
use smellfish_core::np_score::{NpModel, parent_fragment};

/// Number of scaffold-grouped folds; fold 0 is the held-out fold.
pub const FOLDS: u64 = 5;
/// L2 penalty on the standardised weights.
const LAMBDA: f64 = 1.0;
/// Bins of the reliability table.
const BINS: usize = 10;

/// One featurised molecule.
#[derive(Clone, Debug)]
pub struct Record {
    /// Identifier from the benchmark table.
    pub id: String,
    /// SMILES from the benchmark table.
    pub smiles: String,
    /// `true` for a natural product.
    pub natural: bool,
    /// Descriptors of the parent fragment.
    pub features: NpFeatures,
    /// Scaffold-grouped fold, `0..FOLDS`.
    pub fold: u64,
}

/// FNV-1a 64-bit hash.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Canonical SMILES of the stereo-free Bemis–Murcko scaffold of the parent
/// fragment, or of the parent itself when it has no ring. Aromaticity is
/// perceived first, so Kekulé and aromatic input give the same key.
fn scaffold_key(mol: &Molecule) -> String {
    let mut parent = chematic::chem::hydrogen::remove_hydrogens(&parent_fragment(mol));
    chematic::perception::aromatize(&mut parent);
    let flat = chematic::chem::standardize::remove_stereo(&parent);
    let scaffold = chematic::chem::murcko_scaffold(&flat);
    let target = if scaffold.atom_count() == 0 {
        &flat
    } else {
        &scaffold
    };
    chematic::smiles::canonical_smiles(target)
}

/// Featurises one `(id, natural, smiles)` record.
fn featurise_one(ertl: &NpModel, id: &str, natural: bool, smiles: &str) -> Option<Record> {
    let mol = chem_depict::parse_smiles_safe(smiles).ok()?;
    let features = NpFeatures::compute(ertl, &mol).ok()?;
    Some(Record {
        id: id.to_string(),
        smiles: smiles.to_string(),
        natural,
        features,
        fold: fnv1a(scaffold_key(&mol).as_bytes()) % FOLDS,
    })
}

/// Parses `id label smiles` rows (`#` comments and the header are skipped)
/// and featurises them on all cores. Returns the rows and the count of
/// records that did not parse or score.
#[must_use]
pub fn featurise(ertl: &NpModel, text: &str) -> (Vec<Record>, usize) {
    let records: Vec<(&str, bool, &str)> = text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("id\t"))
        .filter_map(|l| {
            let mut cols = l.split('\t');
            let id = cols.next()?;
            let natural = cols.next()? == "1";
            Some((id, natural, cols.next()?))
        })
        .collect();
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let chunk = records.len().div_ceil(threads).max(1);
    let rows: Vec<Option<Record>> = std::thread::scope(|scope| {
        #[expect(clippy::needless_collect, reason = "spawn every thread before joining")]
        let handles: Vec<_> = records
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|&(id, natural, smiles)| featurise_one(ertl, id, natural, smiles))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    let failed = records.len() - rows.iter().flatten().count();
    (rows.into_iter().flatten().collect(), failed)
}

/// Solves `a x = b` for the augmented `[a | b]` rows by Gauss–Jordan
/// elimination with partial pivoting; `None` when singular.
fn solve(mut rows: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let n = rows.len();
    for k in 0..n {
        let pivot_at = (k..n).max_by(|&i, &j| {
            let a = rows.get(i).and_then(|r| r.get(k)).map_or(0.0, |v| v.abs());
            let b = rows.get(j).and_then(|r| r.get(k)).map_or(0.0, |v| v.abs());
            a.total_cmp(&b)
        })?;
        rows.swap(k, pivot_at);
        let pivot = rows.get(k)?.clone();
        let diagonal = *pivot.get(k)?;
        if diagonal.abs() < 1e-12 {
            return None;
        }
        for (i, row) in rows.iter_mut().enumerate() {
            if i == k {
                continue;
            }
            let factor = row.get(k).copied().unwrap_or(0.0) / diagonal;
            row.iter_mut()
                .zip(&pivot)
                .for_each(|(r, p)| *r -= factor * p);
        }
    }
    rows.iter()
        .enumerate()
        .map(|(i, row)| Some(row.last()? / row.get(i)?))
        .collect()
}

fn standardisation(rows: &[&Record]) -> [Coefficient; 12] {
    let n = f64::from(u32::try_from(rows.len().max(1)).unwrap_or(u32::MAX));
    let mut out = [Coefficient {
        mean: 0.0,
        scale: 1.0,
        weight: 0.0,
    }; 12];
    for (j, c) in out.iter_mut().enumerate() {
        let column = || rows.iter().filter_map(|r| r.features.values().get(j));
        let mean = column().sum::<f64>() / n;
        let var = column().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
        c.mean = mean;
        c.scale = if var > 1e-12 { var.sqrt() } else { 1.0 };
    }
    out
}

/// Fits L2-penalised logistic regression on standardised features by
/// Newton's method (the intercept is not penalised).
#[must_use]
pub fn fit(rows: &[&Record]) -> ProbabilityModel {
    let mut model = ProbabilityModel {
        intercept: 0.0,
        coefficients: standardisation(rows),
    };
    let design: Vec<(Vec<f64>, f64)> = rows
        .iter()
        .map(|r| {
            let x = std::iter::once(1.0)
                .chain(
                    model
                        .coefficients
                        .iter()
                        .zip(r.features.values())
                        .map(|(c, v)| (v - c.mean) / c.scale),
                )
                .collect();
            (x, f64::from(u8::from(r.natural)))
        })
        .collect();
    let dim = FEATURE_NAMES.len() + 1;
    let mut beta = vec![0.0; dim];
    for _ in 0..50 {
        let mut system = vec![vec![0.0; dim + 1]; dim];
        for (x, y) in &design {
            let p = sigmoid(x.iter().zip(&beta).map(|(a, b)| a * b).sum());
            let w = (p * (1.0 - p)).max(1e-9);
            for (row, xi) in system.iter_mut().zip(x) {
                for (cell, xj) in row.iter_mut().zip(x) {
                    *cell += w * xi * xj;
                }
                if let Some(g) = row.last_mut() {
                    *g += xi * (y - p);
                }
            }
        }
        for (i, (row, b)) in system.iter_mut().zip(&beta).enumerate().skip(1) {
            if let Some(cell) = row.get_mut(i) {
                *cell += LAMBDA;
            }
            if let Some(g) = row.last_mut() {
                *g -= LAMBDA * b;
            }
        }
        let Some(step) = solve(system) else { break };
        let size = step.iter().map(|s| s.abs()).fold(0.0, f64::max);
        beta.iter_mut().zip(&step).for_each(|(b, s)| *b += s);
        if size < 1e-10 {
            break;
        }
    }
    let mut weights = beta.into_iter();
    model.intercept = weights.next().unwrap_or(0.0);
    for (c, w) in model.coefficients.iter_mut().zip(weights) {
        c.weight = w;
    }
    model
}

/// Area under the ROC curve of `scored` `(score, positive)` pairs, with
/// ties counted as half (the Mann–Whitney statistic).
#[must_use]
pub fn auc(scored: &[(f64, bool)]) -> f64 {
    let mut sorted = scored.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut rank_sum = 0.0;
    let mut position = 0.0;
    for group in sorted.chunk_by(|a, b| a.0.total_cmp(&b.0).is_eq()) {
        let len = f64::from(u32::try_from(group.len()).unwrap_or(u32::MAX));
        let mid_rank = position + f64::midpoint(len, 1.0);
        let positives = group.iter().filter(|(_, p)| *p).count();
        rank_sum += mid_rank * f64::from(u32::try_from(positives).unwrap_or(u32::MAX));
        position += len;
    }
    let pos = scored.iter().filter(|(_, p)| *p).count();
    let neg = scored.len() - pos;
    if pos == 0 || neg == 0 {
        return 0.5;
    }
    let pos = f64::from(u32::try_from(pos).unwrap_or(u32::MAX));
    let neg = f64::from(u32::try_from(neg).unwrap_or(u32::MAX));
    (rank_sum - pos * (pos + 1.0) / 2.0) / (pos * neg)
}

/// Probability scores of one evaluation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Calibration {
    /// Molecules scored.
    pub count: usize,
    /// Natural products among them.
    pub natural: usize,
    /// Area under the ROC curve of the probability.
    pub auc: f64,
    /// Mean squared error of the probability.
    pub brier: f64,
    /// `1 - brier / (q (1 - q))` with `q` the natural fraction.
    pub brier_skill: f64,
    /// Per probability decile: molecules, mean probability, natural fraction.
    pub reliability: Vec<(usize, f64, f64)>,
}

impl Calibration {
    /// Scores `(probability, natural)` pairs.
    #[must_use]
    pub fn of(scored: &[(f64, bool)]) -> Self {
        let count = scored.len();
        let natural = scored.iter().filter(|(_, n)| *n).count();
        let n = f64::from(u32::try_from(count.max(1)).unwrap_or(u32::MAX));
        let q = f64::from(u32::try_from(natural).unwrap_or(u32::MAX)) / n;
        let brier = scored
            .iter()
            .map(|(p, y)| (p - f64::from(u8::from(*y))).powi(2))
            .sum::<f64>()
            / n;
        let reference = q * (1.0 - q);
        let mut bins = vec![(0_usize, 0.0, 0.0); BINS];
        for (p, y) in scored {
            let bin = (p * 10.0).floor().clamp(0.0, 9.0);
            // `bin` is an integer in 0..=9 after the clamp.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to 0..=9"
            )]
            let index = bin as usize;
            if let Some(slot) = bins.get_mut(index) {
                slot.0 += 1;
                slot.1 += p;
                slot.2 += f64::from(u8::from(*y));
            }
        }
        let reliability = bins
            .into_iter()
            .map(|(c, sum_p, sum_y)| {
                let cf = f64::from(u32::try_from(c.max(1)).unwrap_or(u32::MAX));
                (c, sum_p / cf, sum_y / cf)
            })
            .collect();
        Self {
            count,
            natural,
            auc: auc(scored),
            brier,
            brier_skill: if reference > 0.0 {
                1.0 - brier / reference
            } else {
                0.0
            },
            reliability,
        }
    }

    /// AUC in per mille, rounded down.
    #[must_use]
    pub fn auc_permille(&self) -> u32 {
        permille(self.auc)
    }

    /// Brier skill score in per mille, rounded down (0 when negative).
    #[must_use]
    pub fn brier_skill_permille(&self) -> u32 {
        permille(self.brier_skill)
    }
}

fn permille(value: f64) -> u32 {
    let scaled = (value * 1000.0).floor().clamp(0.0, 1000.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=1000"
    )]
    let out = scaled as u32;
    out
}

/// Scores `rows` with `model`.
#[must_use]
pub fn evaluate(model: &ProbabilityModel, rows: &[&Record]) -> Calibration {
    let scored: Vec<(f64, bool)> = rows
        .iter()
        .map(|r| (model.probability(&r.features), r.natural))
        .collect();
    Calibration::of(&scored)
}

/// Results of [`measure`].
#[derive(Clone, Debug)]
pub struct Benchmark {
    /// Rows read from the table.
    pub records: usize,
    /// Rows that did not parse or score.
    pub failed: usize,
    /// Per fold: (molecules, natural products).
    pub fold_sizes: Vec<(usize, usize)>,
    /// Model fitted on folds 1–4.
    pub model: ProbabilityModel,
    /// That model on fold 0.
    pub holdout: Calibration,
    /// Ertl score alone on fold 0 (AUC only; it is not a probability).
    pub ertl_auc: f64,
    /// Ertl score alone, refitted as a one-feature logistic model, on fold 0.
    pub ertl_only: Calibration,
    /// Per fold `k`: AUC on fold `k` of a model fitted on the other folds.
    pub cross_validated_auc: Vec<f64>,
    /// Fold-0 rows.
    pub holdout_rows: Vec<Record>,
}

/// Fits on folds 1–4 of `rows` and scores fold 0.
#[must_use]
pub fn measure(rows: &[Record], failed: usize) -> Benchmark {
    let in_fold = |k: u64| rows.iter().filter(move |r| r.fold == k);
    let outside = |k: u64| rows.iter().filter(move |r| r.fold != k).collect::<Vec<_>>();
    let fold_sizes = (0..FOLDS)
        .map(|k| (in_fold(k).count(), in_fold(k).filter(|r| r.natural).count()))
        .collect();
    let cross_validated_auc = (0..FOLDS)
        .map(|k| evaluate(&fit(&outside(k)), &in_fold(k).collect::<Vec<_>>()).auc)
        .collect();
    let model = fit(&outside(0));
    let holdout_refs: Vec<&Record> = in_fold(0).collect();
    let holdout = evaluate(&model, &holdout_refs);
    let ertl_scores: Vec<(f64, bool)> = holdout_refs
        .iter()
        .map(|r| (r.features.ertl_score(), r.natural))
        .collect();
    let ertl_only = ertl_only_calibration(&outside(0), &holdout_refs);
    Benchmark {
        records: rows.len() + failed,
        failed,
        fold_sizes,
        holdout,
        ertl_auc: auc(&ertl_scores),
        ertl_only,
        cross_validated_auc,
        holdout_rows: holdout_refs.into_iter().cloned().collect(),
        model,
    }
}

/// A logistic model on the Ertl score alone, as the baseline.
fn ertl_only_calibration(train: &[&Record], test: &[&Record]) -> Calibration {
    let only = |r: &Record| {
        let mut values = [0.0; 12];
        if let Some(v) = values.first_mut() {
            *v = r.features.ertl_score();
        }
        Record {
            features: NpFeatures::from_values(values),
            ..r.clone()
        }
    };
    let train: Vec<Record> = train.iter().map(|r| only(r)).collect();
    let test: Vec<Record> = test.iter().map(|r| only(r)).collect();
    let model = fit(&train.iter().collect::<Vec<_>>());
    evaluate(&model, &test.iter().collect::<Vec<_>>())
}

/// Reads the committed holdout sample under `root` and scores it with the
/// embedded model and the Ertl model at `ertl_path`.
///
/// # Errors
///
/// Returns an I/O error when a file cannot be read or the Ertl model does
/// not load.
pub fn measure_holdout(root: &Path, ertl_path: &Path) -> io::Result<(Calibration, usize)> {
    let ertl = NpModel::from_bytes(&std::fs::read(ertl_path)?).map_err(io::Error::other)?;
    let text = std::fs::read_to_string(root.join("oracle/np_holdout.tsv"))?;
    let (rows, failed) = featurise(&ertl, &text);
    let model = ProbabilityModel::embedded();
    Ok((evaluate(&model, &rows.iter().collect::<Vec<_>>()), failed))
}

/// Renders `bench` as the Markdown page `docs/benchmarks/np.md`.
#[must_use]
pub fn render_markdown(bench: &Benchmark, source: &str) -> String {
    let mut out = String::new();
    out.push_str("# Natural-product probability\n\n");
    out.push_str(
        "Generated by `cargo run --release -p bench --bin bench -- np`; do not edit by \
         hand. Positives are LOTUS natural products, one per InChIKey connectivity \
         block; negatives are `ChEMBL` records whose connectivity block is absent \
         from LOTUS, not deduplicated (`data/build/np_benchmark.py`). The classes \
         are drawn in equal numbers, so the probability assumes a 1:1 prior.\n\n",
    );
    let _ = writeln!(out, "Source: {source}.\n");
    let _ = writeln!(
        out,
        "{} records; {} did not parse or score. Molecules are split into {FOLDS} folds \
         by a hash of their Bemis–Murcko scaffold, so no scaffold is on both sides of a \
         split. The shipped model is fitted on folds 1–4; fold 0 is held out.\n",
        bench.records, bench.failed
    );
    out.push_str("| Fold | Molecules | Natural products |\n| --- | --- | --- |\n");
    for (k, (n, natural)) in bench.fold_sizes.iter().enumerate() {
        let _ = writeln!(out, "| {k} | {n} | {natural} |");
    }
    out.push_str("\n## Held-out fold\n\n");
    out.push_str("| Model | AUC | Brier | Brier skill |\n| --- | --- | --- | --- |\n");
    let _ = writeln!(
        out,
        "| Logistic regression, {} features | {:.3} | {:.3} | {:.3} |",
        FEATURE_NAMES.len(),
        bench.holdout.auc,
        bench.holdout.brier,
        bench.holdout.brier_skill
    );
    let _ = writeln!(
        out,
        "| Ertl score alone (logistic) | {:.3} | {:.3} | {:.3} |",
        bench.ertl_only.auc, bench.ertl_only.brier, bench.ertl_only.brier_skill
    );
    let _ = writeln!(
        out,
        "\nThe raw Ertl score ranks the fold with AUC {:.3}. Cross-validated AUC \
         (each fold scored by a model fitted on the other four): {}.\n",
        bench.ertl_auc,
        bench
            .cross_validated_auc
            .iter()
            .map(|a| format!("{a:.3}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    out.push_str("### Reliability\n\n");
    out.push_str("| Predicted | Molecules | Mean predicted | Observed natural |\n");
    out.push_str("| --- | --- | --- | --- |\n");
    for (i, (count, mean_p, observed)) in bench.holdout.reliability.iter().enumerate() {
        let lo = f64::from(u32::try_from(i).unwrap_or(0)) / 10.0;
        if *count == 0 {
            let _ = writeln!(out, "| {lo:.1}–{:.1} | 0 | – | – |", lo + 0.1);
        } else {
            let _ = writeln!(
                out,
                "| {lo:.1}–{:.1} | {count} | {mean_p:.3} | {observed:.3} |",
                lo + 0.1
            );
        }
    }
    out.push_str("\n## Coefficients\n\nWeights apply to standardised features.\n\n");
    out.push_str("| Feature | Mean | SD | Weight |\n| --- | --- | --- | --- |\n");
    let _ = writeln!(out, "| intercept | | | {:+.3} |", bench.model.intercept);
    for (name, c) in FEATURE_NAMES.iter().zip(&bench.model.coefficients) {
        let _ = writeln!(
            out,
            "| `{name}` | {:.3} | {:.3} | {:+.3} |",
            c.mean, c.scale, c.weight
        );
    }
    out.push_str(
        "\n## Limits\n\n\
         - Negatives are `ChEMBL` molecules, mostly synthetic drug-like compounds; \
         some `ChEMBL` molecules are natural products missing from LOTUS, which \
         lowers the measured AUC.\n\
         - The Ertl fragment table was itself trained on natural products and \
         synthetic molecules; some of these molecules may have been in its training \
         set, which would flatter both rows of the table above.\n\
         - The model sees the parent fragment only; counterions and solvents are ignored.\n\
         - Stereochemistry is not a feature: LOTUS records it more often than `ChEMBL`, \
         which would teach the model the database rather than the chemistry.\n\
         - Probabilities assume as many natural products as non-natural ones. For a \
         prior `π`, add `ln(π / (1 − π))` to the log-odds.\n",
    );
    out
}
