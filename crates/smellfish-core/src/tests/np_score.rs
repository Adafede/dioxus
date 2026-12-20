// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::error::SmellfishError;
use crate::np_score::{NpModel, NpScoringMode};
use std::path::Path;

pub(super) fn load_checked_in_model() -> NpModel {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/smellfish-rs/public/np_model.bin");
    let Ok(bytes) = std::fs::read(&path) else {
        unreachable!("missing checked-in model at {}", path.display());
    };
    let Ok(model) = NpModel::from_bytes(&bytes) else {
        unreachable!("invalid checked-in np_model.bin");
    };
    model
}

fn synthetic_model_bytes(entries: &[(u32, f32)]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(entries.len() * 8);
    for &(key, score) in entries {
        bytes.extend_from_slice(&key.to_le_bytes());
        bytes.extend_from_slice(&score.to_le_bytes());
    }
    bytes
}

#[test]
fn validates_model_binary_table_invariants() {
    assert!(matches!(
        NpModel::from_bytes(&[]),
        Err(SmellfishError::InvalidNpModel(_))
    ));
    assert!(matches!(
        NpModel::from_bytes(&[1, 2, 3]),
        Err(SmellfishError::InvalidNpModel(_))
    ));
    assert!(matches!(
        NpModel::from_bytes(&synthetic_model_bytes(&[(1, f32::NAN)])),
        Err(SmellfishError::InvalidNpModel(_))
    ));
    assert!(matches!(
        NpModel::from_bytes(&synthetic_model_bytes(&[(5, 1.0), (5, 2.0)])),
        Err(SmellfishError::InvalidNpModel(_))
    ));
    assert!(matches!(
        NpModel::from_bytes(&synthetic_model_bytes(&[(5, 1.0), (3, 2.0)])),
        Err(SmellfishError::InvalidNpModel(_))
    ));

    let Ok(valid) = NpModel::from_bytes(&synthetic_model_bytes(&[(2, 1.5), (10, -2.0)])) else {
        unreachable!("valid synthetic table must parse");
    };
    assert_eq!(valid.len(), 2, "two buckets loaded");
    assert!(!valid.is_empty(), "model is non-empty");
}

#[test]
fn count_weighting_and_log_compression_match_ertl_2008() {
    let Ok(model) = NpModel::from_bytes(&synthetic_model_bytes(&[(1, 3.0), (2, -5.0)])) else {
        unreachable!("valid table");
    };

    // Unfolded count weighting: multiplicity 2 doubles contribution.
    let cw = NpScoringMode::CountWeighted;
    let Some(weighted) = model.score_counts_with_mode([(1, 2), (2, 0), (99, 2)], 2, cw) else {
        unreachable!("non-empty counts and atoms");
    };
    assert!(
        (weighted.score - 3.0).abs() < 1e-6,
        "2*3.0 / 2 heavy atoms = 3.0, got {}",
        weighted.score
    );
    assert!(
        (weighted.confidence - 0.5).abs() < 1e-6,
        "2 matched out of 4 counts = 0.5, got {}",
        weighted.confidence
    );

    // Log compression beyond +4 and -4.
    let Some(high) = model.score_counts_with_mode([(1, 10)], 2, cw) else {
        unreachable!("high score");
    };
    // raw_score / heavy = 30 / 2 = 15 -> 4 + log10(15 - 4 + 1) = 4 + log10(12)
    let expected_high = 4.0 + (12.0_f64).log10();
    assert!(
        (high.score - expected_high).abs() < 1e-6,
        "expected {expected_high}, got {}",
        high.score
    );

    let Some(low) = model.score_counts_with_mode([(2, 10)], 2, cw) else {
        unreachable!("low score");
    };
    // raw_score / heavy = -50 / 2 = -25 -> -4 - log10(25 - 4 + 1) = -4 - log10(22)
    let expected_low = -4.0 - (22.0_f64).log10();
    assert!(
        (low.score - expected_low).abs() < 1e-6,
        "expected {expected_low}, got {}",
        low.score
    );

    assert_eq!(
        model.score_counts([(1, 1)], 0),
        None,
        "zero heavy atoms yields None"
    );

    // The default DistinctBits mode collapses multiplicity >= 1 to 1, and
    // identifiers are looked up unfolded: 1 + 2^20 is not identifier 1.
    let Some(distinct) = model.score_counts([(1, 3), (99, 1), (1 + (1 << 20), 1)], 2) else {
        unreachable!("distinct bits score");
    };
    assert!(
        (distinct.score - 1.5).abs() < 1e-6,
        "distinct-bit score 3.0 / 2 = 1.5, got {}",
        distinct.score
    );
    assert!(
        (distinct.confidence - 1.0 / 3.0).abs() < 1e-6,
        "1 of 3 unique bits matched, got {}",
        distinct.confidence
    );
}

#[test]
fn golden_ertl_scores_distinguish_natural_products_and_preserve_symmetry_multiplicity() {
    let model = load_checked_in_model();
    assert_eq!(model.len(), 266_104, "every publicnp.model.gz fragment");

    // Benzene: 6 identical aromatic CH environments at r=0..2 must count with multiplicity 6,
    // not collapse to 1/6 as binary folded fingerprints do.
    let mol_benz = match chematic::smiles::parse("c1ccccc1") {
        Ok(m) => m,
        Err(err) => unreachable!("benzene parse failed: {err:?}"),
    };
    let fp_benz = match chematic::fp::rdkit_morgan_ecfp4_experimental(&mol_benz) {
        Ok(fp) => fp,
        Err(err) => unreachable!("benzene fp failed: {err}"),
    };
    assert!(
        fp_benz.sparse_counts.values().any(|&c| c == 6),
        "benzene unfolded Morgan counts must preserve 6-fold ring symmetry: {:?}",
        fp_benz.sparse_counts
    );
    let Ok(benz_count) = model.score_smiles_with_mode("c1ccccc1", NpScoringMode::CountWeighted)
    else {
        unreachable!("benzene count score");
    };
    let binary_counts = fp_benz.sparse_counts.keys().map(|&id| (id, 1u32));
    let Some(benz_binary) = model.score_counts(binary_counts, 6) else {
        unreachable!("benzene binary score");
    };
    assert!(
        (benz_count.score - benz_binary.score * 6.0).abs() < 1e-6,
        "benzene count score ({}) should equal 6x unweighted binary score ({}) before log clamp",
        benz_count.score,
        benz_binary.score
    );

    let Ok(glucose) = model.score_smiles("OC[C@H]1OC(O)[C@H](O)[C@@H](O)[C@@H]1O") else {
        unreachable!("glucose score");
    };
    let Ok(cholesterol) = model.score_smiles("CC(C)CCCC(C)C1CCC2C1(CCC3C2CC=C4C3(CCC(C4)O)C)C")
    else {
        unreachable!("cholesterol score");
    };
    let Ok(caffeine) = model.score_smiles("CN1C=NC2=C1C(=O)N(C(=O)N2C)C") else {
        unreachable!("caffeine score");
    };
    let Ok(aspirin) = model.score_smiles("CC(=O)Oc1ccccc1C(=O)O") else {
        unreachable!("aspirin score");
    };
    let Ok(synthetic_fluorinated) = model.score_smiles("FC(F)(F)c1ccc(cc1)C(=O)Nc2ccc(Cl)c(Cl)c2")
    else {
        unreachable!("synthetic fluorinated amide score");
    };

    assert!(
        glucose.score > 1.5 && glucose.confidence > 0.8,
        "D-glucose should score strongly NP-like: {glucose:?}"
    );
    assert!(
        cholesterol.score > 2.0 && cholesterol.confidence > 0.8,
        "cholesterol should score strongly NP-like: {cholesterol:?}"
    );
    assert!(
        caffeine.confidence > 0.8 && caffeine.score.is_finite(),
        "caffeine score and confidence should be high: {caffeine:?}"
    );
    assert!(
        aspirin.confidence > 0.8 && aspirin.score.is_finite(),
        "aspirin score should be finite with high coverage: {aspirin:?}"
    );
    assert!(
        synthetic_fluorinated.score < -0.5,
        "synthetic fluorinated chloro-benzamide should score synthetic-leaning: {synthetic_fluorinated:?}"
    );
    assert!(
        cholesterol.score > synthetic_fluorinated.score
            && glucose.score > synthetic_fluorinated.score,
        "natural products must outscore synthetic benchmark"
    );

    assert!(matches!(
        model.score_smiles("  "),
        Err(SmellfishError::InvalidSmiles(_))
    ));
    assert!(matches!(
        model.score_smiles("[H][H]"),
        Err(SmellfishError::InvalidSmiles(_))
    ));

    // Exercise u64_ratio scaling when the fragment total exceeds u32::MAX (`shift > 0`), plus mult == 0 skipping.
    let mut entry = Vec::with_capacity(8);
    entry.extend_from_slice(&42u32.to_le_bytes());
    entry.extend_from_slice(&1.5f32.to_le_bytes());
    let Ok(tiny) = NpModel::from_bytes(&entry) else {
        unreachable!("valid 8-byte model must load");
    };
    assert!(!tiny.is_empty());
    let big = tiny
        .score_counts_with_mode(
            [(2, 0), (42, u32::MAX), (99, u32::MAX)],
            2,
            NpScoringMode::CountWeighted,
        )
        .unwrap_or_else(|| unreachable!("non-empty counts produce score"));
    assert!(
        (big.confidence - 0.5).abs() < 1e-6,
        "half matched huge counts should yield 0.5 confidence, got {}",
        big.confidence
    );
}

#[test]
fn deuterium_counts_as_an_atom_like_npscorer() {
    let model = load_checked_in_model();
    // RDKit keeps `[2H]` as atoms, so the score of a deuterated standard is
    // divided by more atoms than its protiated form.
    let (Ok(plain), Ok(labelled)) = (
        model.score_smiles("CCCCCCCCCCCCCCCC(=O)O"),
        model.score_smiles("[2H]C([2H])([2H])CCCCCCCCCCCCCCC(=O)O"),
    ) else {
        unreachable!("both palmitic acids score");
    };
    assert!(
        (plain.score - labelled.score).abs() > 1e-6,
        "d3-palmitic acid must not score as if its deuteriums were absent"
    );
}

#[test]
fn counterions_and_solvents_do_not_change_the_score() {
    let model = load_checked_in_model();
    let score = |smiles: &str| model.score_smiles(smiles).map_or(f64::NAN, |s| s.score);
    for (salt, parent) in [
        ("O=C([O-])c1ccccc1.[Na+]", "O=C([O-])c1ccccc1"),
        ("Cn1cnc2c1c(=O)n(C)c(=O)n2C.O", "Cn1cnc2c1c(=O)n(C)c(=O)n2C"),
        // Two organic parts: the larger one (nicotine) is scored.
        (
            "CN1CCC[C@H]1c1cccnc1.O=C(O)[C@H](O)[C@@H](O)C(=O)O",
            "CN1CCC[C@H]1c1cccnc1",
        ),
        // Carbon outranks size: the chloride never wins.
        ("C.[Cl-].[Cl-]", "C"),
    ] {
        let (a, b) = (score(salt), score(parent));
        assert!(a.is_finite() && (a - b).abs() < 1e-12, "{salt}: {a} vs {b}");
    }
}
