// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smarts-evoliposuction project

//! Stratified k-fold held-out scoring of evolved SMARTS.
//!
//! `smarts-evolution` averages fitness over every fold it is given, so all of
//! them are training data. Held-out scores are computed here instead: for each
//! fold, a fresh evolution runs on the other folds and its best SMARTS is
//! matched against the fold it never saw.

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use smarts_evolution::fitness::mcc::{ConfusionCounts, compute_mcc_from_counts};
use smarts_evolution::{EvolutionConfig, EvolutionTask, FoldData, FoldSample, SeedCorpus};
use smarts_rs::{CompiledQuery, PreparedTarget, parse_smarts};

/// Seed used for fold assignment when the run has no `--seed`.
const DEFAULT_FOLD_SEED: u64 = 0x5eed_f01d;

/// Which pool a prepared structure came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Label {
    /// Member of the class being learned.
    Positive,
    /// Structure from another lipid class.
    Negative,
    /// Structure from the decoy file (not a lipid).
    Decoy,
}

impl Label {
    pub(crate) fn sample(self, target: PreparedTarget) -> FoldSample {
        if self == Self::Positive {
            FoldSample::positive(target)
        } else {
            FoldSample::negative(target)
        }
    }
}

/// Held-out scores from stratified k-fold cross-validation.
#[derive(Debug, Clone, PartialEq)]
pub struct HeldOut {
    /// MCC of each fold's best SMARTS on that fold's held-out structures.
    pub fold_mcc: Vec<f64>,
    /// Held-out decoys matched by the fold SMARTS, summed over folds.
    pub decoy_hits: usize,
}

impl HeldOut {
    /// Number of folds that were evaluated.
    #[must_use]
    pub const fn folds(&self) -> usize {
        self.fold_mcc.len()
    }

    /// Mean held-out MCC across folds (0 when no fold was evaluated).
    #[must_use]
    pub fn mean_mcc(&self) -> f64 {
        let sum: f64 = self.fold_mcc.iter().sum();
        u32::try_from(self.fold_mcc.len())
            .ok()
            .filter(|&n| n > 0)
            .map_or(0.0, |n| sum / f64::from(n))
    }

    /// Lowest held-out MCC across folds (0 when no fold was evaluated).
    #[must_use]
    pub fn min_mcc(&self) -> f64 {
        self.fold_mcc
            .iter()
            .copied()
            .reduce(f64::min)
            .unwrap_or(0.0)
    }
}

/// Folds that can actually be used: every held-out fold needs at least one
/// positive and one non-positive, so `k` is capped by the smaller pool.
#[must_use]
pub(crate) fn effective_folds(requested: usize, positives: usize, non_positives: usize) -> usize {
    requested.min(positives).min(non_positives)
}

/// Assign `n` items to `k` folds as evenly as possible, in seeded random order.
pub(crate) fn assign_folds(n: usize, k: usize, rng: &mut StdRng) -> Vec<usize> {
    let mut order: Vec<usize> = (0..n).collect();
    for i in (1..n).rev() {
        let j = rng.random_range(0..=i);
        order.swap(i, j);
    }
    let mut fold = vec![0; n];
    for (rank, &item) in order.iter().enumerate() {
        if let Some(slot) = fold.get_mut(item) {
            *slot = rank % k.max(1);
        }
    }
    fold
}

/// Fold index of every structure, stratified so each label is spread evenly.
pub(crate) fn stratified_folds(labels: &[Label], k: usize, seed: Option<u64>) -> Vec<usize> {
    let mut rng = StdRng::seed_from_u64(seed.unwrap_or(DEFAULT_FOLD_SEED));
    let mut fold = vec![0; labels.len()];
    for label in [Label::Positive, Label::Negative, Label::Decoy] {
        let members: Vec<usize> = labels
            .iter()
            .enumerate()
            .filter_map(|(i, &l)| (l == label).then_some(i))
            .collect();
        let assigned = assign_folds(members.len(), k, &mut rng);
        for (&item, &f) in members.iter().zip(&assigned) {
            if let Some(slot) = fold.get_mut(item) {
                *slot = f;
            }
        }
    }
    fold
}

/// Confusion counts and decoy hits of `smarts` on `held_out`.
///
/// # Errors
///
/// Returns a message when the SMARTS does not parse or compile.
pub(crate) fn score_smarts(
    smarts: &str,
    held_out: &[(&PreparedTarget, Label)],
) -> Result<(ConfusionCounts, usize), String> {
    let query = parse_smarts(smarts).map_err(|e| format!("held-out SMARTS {smarts}: {e}"))?;
    let compiled =
        CompiledQuery::new(query).map_err(|e| format!("held-out SMARTS {smarts}: {e}"))?;
    let mut counts = ConfusionCounts::default();
    let mut decoy_hits = 0;
    for &(target, label) in held_out {
        let matched = compiled.matches(target);
        counts.record_match(matched, label == Label::Positive);
        if matched && label == Label::Decoy {
            decoy_hits += 1;
        }
    }
    Ok((counts, decoy_hits))
}

/// Matthews correlation of `counts`, computed as `smarts-evolution` does.
#[must_use]
pub(crate) fn mcc(counts: ConfusionCounts) -> f64 {
    compute_mcc_from_counts(
        counts.true_positives(),
        counts.false_positives(),
        counts.true_negatives(),
        counts.false_negatives(),
    )
}

/// Inputs shared by every fold of one cross-validation run.
pub(crate) struct CrossValidation<'a> {
    pub(crate) task_id: &'a str,
    pub(crate) structures: &'a [(PreparedTarget, Label)],
    pub(crate) folds: usize,
    pub(crate) seed: Option<u64>,
    pub(crate) config: &'a EvolutionConfig,
    pub(crate) seed_corpus: &'a SeedCorpus,
}

impl CrossValidation<'_> {
    /// Evolve on each training split and score on its held-out fold.
    ///
    /// Returns `Ok(None)` when fewer than two folds can be formed.
    ///
    /// # Errors
    ///
    /// Returns a message when a fold's evolution fails or its SMARTS cannot be
    /// compiled.
    pub(crate) fn run(&self) -> Result<Option<HeldOut>, String> {
        let labels: Vec<Label> = self.structures.iter().map(|&(_, l)| l).collect();
        let positives = labels.iter().filter(|&&l| l == Label::Positive).count();
        let k = effective_folds(self.folds, positives, labels.len() - positives);
        if k < 2 {
            return Ok(None);
        }
        let fold = stratified_folds(&labels, k, self.seed);
        let mut held = HeldOut {
            fold_mcc: Vec::with_capacity(k),
            decoy_hits: 0,
        };
        for f in 0..k {
            let mut train = Vec::new();
            let mut test = Vec::new();
            for ((target, label), &g) in self.structures.iter().zip(&fold) {
                if g == f {
                    test.push((target, *label));
                } else {
                    train.push(label.sample(target.clone()));
                }
            }
            let task = EvolutionTask::new(
                format!("{}__fold{f}", self.task_id),
                vec![FoldData::new(train)],
            );
            let result = task
                .evolve(self.config, self.seed_corpus)
                .map_err(|e| format!("fold {f}: {e}"))?;
            let (counts, decoys) = score_smarts(result.best_smarts(), &test)?;
            held.fold_mcc.push(mcc(counts));
            held.decoy_hits += decoys;
        }
        Ok(Some(held))
    }
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "tests unwrap controlled fixtures to fail fast"
)]
mod tests {
    use smiles_rs::Smiles;

    use super::*;

    fn prepared(smiles: &str) -> PreparedTarget {
        PreparedTarget::new(Smiles::from_str(smiles).unwrap())
    }

    #[test]
    fn folds_are_balanced_and_seeded() {
        let mut rng = StdRng::seed_from_u64(7);
        let fold = assign_folds(11, 3, &mut rng);
        let sizes: Vec<usize> = (0..3)
            .map(|f| fold.iter().filter(|&&g| g == f).count())
            .collect();
        assert_eq!(sizes, vec![4, 4, 3], "11 items over 3 folds");
        let mut again = StdRng::seed_from_u64(7);
        assert_eq!(
            fold,
            assign_folds(11, 3, &mut again),
            "same seed, same folds"
        );
    }

    #[test]
    fn stratification_puts_every_label_in_every_fold() {
        let mut labels = vec![Label::Positive; 5];
        labels.extend([Label::Negative; 10]);
        labels.extend([Label::Decoy; 5]);
        let fold = stratified_folds(&labels, 5, Some(3));
        for f in 0..5 {
            for label in [Label::Positive, Label::Negative, Label::Decoy] {
                let n = labels
                    .iter()
                    .zip(&fold)
                    .filter(|&(&l, &g)| l == label && g == f)
                    .count();
                assert!(n >= 1, "fold {f} lacks {label:?}");
            }
        }
    }

    #[test]
    fn small_classes_cap_the_fold_count() {
        assert_eq!(effective_folds(5, 3, 100), 3, "three positives");
        assert_eq!(effective_folds(5, 100, 1), 1, "one negative");
        assert_eq!(effective_folds(5, 100, 100), 5, "enough of both");
    }

    #[test]
    fn scoring_counts_matches_and_decoy_hits() {
        let amide = prepared("CC(=O)N");
        let ester = prepared("CC(=O)OC");
        let ethanol = prepared("CCO");
        let held = [
            (&amide, Label::Positive),
            (&ester, Label::Negative),
            (&ethanol, Label::Decoy),
        ];
        let (counts, decoys) = score_smarts("[#6]=[#8]", &held).unwrap();
        assert_eq!(
            counts,
            ConfusionCounts::new(1, 1, 1, 0),
            "carbonyl matches the amide and the ester"
        );
        assert_eq!(decoys, 0, "ethanol has no carbonyl");
        let (_, decoys) = score_smarts("[#8]", &held).unwrap();
        assert_eq!(decoys, 1, "every structure has an oxygen");
        assert!(score_smarts("[#6", &held).is_err(), "unclosed bracket");
    }

    #[test]
    fn held_out_summary_handles_empty_and_mixed_folds() {
        let none = HeldOut {
            fold_mcc: Vec::new(),
            decoy_hits: 0,
        };
        assert!(none.mean_mcc().abs() < 1e-12, "no folds, mean 0");
        assert!(none.min_mcc().abs() < 1e-12, "no folds, min 0");
        let some = HeldOut {
            fold_mcc: vec![1.0, 0.5, 0.0],
            decoy_hits: 2,
        };
        assert_eq!(some.folds(), 3, "three folds");
        assert!((some.mean_mcc() - 0.5).abs() < 1e-12, "mean of 1, 0.5, 0");
        assert!(some.min_mcc().abs() < 1e-12, "min is 0");
    }

    #[test]
    fn cross_validation_scores_every_fold_on_unseen_structures() {
        let mut structures = Vec::new();
        for smi in ["CC(=O)N", "CCC(=O)N", "CCCC(=O)N", "NC(=O)c1ccccc1"] {
            structures.push((prepared(smi), Label::Positive));
        }
        for smi in ["CCO", "CCCO", "c1ccccc1", "CCOC", "CCCl", "CCN"] {
            structures.push((prepared(smi), Label::Negative));
        }
        let config = EvolutionConfig::builder()
            .population_size(8)
            .generation_limit(3)
            .stagnation_limit(3)
            .rng_seed(1)
            .build()
            .unwrap();
        let corpus = SeedCorpus::try_from(["[#6](=[#8])[#7]", "[#6]~[#7]"]).unwrap();
        let held = CrossValidation {
            task_id: "amide",
            structures: &structures,
            folds: 2,
            seed: Some(1),
            config: &config,
            seed_corpus: &corpus,
        }
        .run()
        .unwrap()
        .unwrap();
        assert_eq!(held.folds(), 2, "two folds requested and possible");
        assert!(
            held.fold_mcc
                .iter()
                .all(|m| m.is_finite() && (-1.0..=1.0).contains(m)),
            "fold MCC in range: {:?}",
            held.fold_mcc
        );
        let single = CrossValidation {
            folds: 1,
            ..CrossValidation {
                task_id: "amide",
                structures: &structures,
                folds: 2,
                seed: Some(1),
                config: &config,
                seed_corpus: &corpus,
            }
        };
        assert_eq!(
            single.run().unwrap(),
            None,
            "one fold means no held-out score"
        );
    }
}
