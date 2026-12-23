// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::np_probability::{Coefficient, FEATURE_NAMES, NpFeatures, ProbabilityModel, sigmoid};
use crate::np_score::NpModel;

fn ertl() -> NpModel {
    super::np_score::load_checked_in_model()
}

fn probability(smiles: &str) -> f64 {
    let Ok(mol) = chematic::smiles::parse(smiles) else {
        unreachable!("test SMILES must parse: {smiles}");
    };
    let Ok(features) = NpFeatures::compute(&ertl(), &mol) else {
        unreachable!("test SMILES must score: {smiles}");
    };
    ProbabilityModel::embedded().probability(&features)
}

#[test]
fn embedded_table_round_trips_through_tsv() {
    let model = ProbabilityModel::embedded();
    assert_eq!(model.coefficients.len(), FEATURE_NAMES.len());
    assert_eq!(
        ProbabilityModel::parse(&model.to_tsv(&["header"])),
        Ok(model)
    );
}

#[test]
fn parse_rejects_missing_repeated_and_degenerate_features() {
    let good = ProbabilityModel::embedded().to_tsv(&[]);
    let without_fsp3 = good
        .lines()
        .filter(|l| !l.starts_with("fsp3\t"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        ProbabilityModel::parse(&without_fsp3),
        Err("feature `fsp3` missing".to_string())
    );
    let repeated = format!("{good}fsp3\t0\t1\t0\n");
    assert_eq!(
        ProbabilityModel::parse(&repeated),
        Err("feature `fsp3` repeated".to_string())
    );
    let zero_scale = good.replace("\nrings\t", "\nrings_old\t") + "rings\t0\t0\t1\n";
    assert!(ProbabilityModel::parse(&zero_scale).is_err());
}

#[test]
fn natural_products_score_above_synthetic_drugs() {
    let natural = [
        "C[C@]12CC[C@H]3[C@@H](CC=C4C[C@@H](O)CC[C@@]43C)[C@@H]1CC[C@@H]2[C@H](C)CCCC(C)C",
        "O=c1cc(-c2ccc(O)cc2)oc2cc(O)cc(O)c12",
        "OC[C@H]1O[C@@H](O)[C@H](O)[C@@H](O)[C@@H]1O",
    ];
    let synthetic = [
        "Cc1ccc(NC(=O)c2ccc(CN3CCN(C)CC3)cc2)cc1Nc1nccc(-c2cccnc2)n1",
        "Cc1ccc(-c2cc(C(F)(F)F)nn2-c2ccc(S(N)(=O)=O)cc2)cc1",
        "CN1CCN(c2ccc3c(c2)N=C(c2ccccc2)c2ccccc2N3)CC1",
    ];
    for s in natural {
        assert!(probability(s) > 0.8, "{s}: {}", probability(s));
    }
    for s in synthetic {
        assert!(probability(s) < 0.2, "{s}: {}", probability(s));
    }
}

#[test]
fn counterions_do_not_change_the_probability() {
    let free = probability("CN1C=NC2=C1C(=O)N(C(=O)N2C)C");
    let salt = probability("CN1C=NC2=C1C(=O)N(C(=O)N2C)C.Cl.O");
    assert!((free - salt).abs() < 1e-12);
}

#[test]
fn features_are_finite_and_named() {
    let Ok(mol) = chematic::smiles::parse("OC(=O)c1ccccc1O") else {
        unreachable!("salicylic acid parses");
    };
    let Ok(features) = NpFeatures::compute(&ertl(), &mol) else {
        unreachable!("salicylic acid scores");
    };
    assert!(features.values().iter().all(|v| v.is_finite()));
    assert!((sigmoid(0.0) - 0.5).abs() < 1e-12);
}

#[test]
fn no_feature_is_derived_from_the_evaluation_positives() {
    // The LOTUS 1% scaffold list is counted over all of LOTUS, held-out
    // natural products included, so it cannot be a feature of a model whose
    // held-out score is reported.
    assert!(!FEATURE_NAMES.contains(&"lotus_scaffolds"));
}

#[test]
fn score_smiles_gives_the_ertl_score_and_the_embedded_probability() {
    let ertl = ertl();
    let caffeine = "CN1C=NC2=C1C(=O)N(C(=O)N2C)C";
    let Ok((score, p)) = crate::np_probability::score_smiles(&ertl, &format!(" {caffeine}\n"))
    else {
        unreachable!("caffeine must score");
    };
    let Ok(expected) = ertl.score_smiles(caffeine) else {
        unreachable!("caffeine must score");
    };
    assert!(
        (score.score - expected.score).abs() < 1e-12
            && (score.confidence - expected.confidence).abs() < 1e-12,
        "{score:?} is not the Ertl score {expected:?}"
    );
    assert!(
        (p - probability(caffeine)).abs() < 1e-12,
        "{p} is not the embedded model's probability"
    );
    assert!(
        matches!(
            crate::np_probability::score_smiles(&ertl, "C1CC"),
            Err(crate::SmellfishError::InvalidSmiles(_))
        ),
        "an unclosed ring is not a structure"
    );
}

#[test]
fn descriptors_are_fractions_of_the_heavy_atoms() {
    // 13 heavy atoms: seven carbons (one sp3, six in a benzene ring written
    // with alternating bonds), three oxygens, and one each of N, Cl and S.
    let Ok(mol) = chematic::smiles::parse("NCC1=CC=C(Cl)C=C1S(=O)(=O)O") else {
        unreachable!("test SMILES must parse");
    };
    let ertl = ertl();
    let Ok(features) = NpFeatures::compute(&ertl, &mol) else {
        unreachable!("test SMILES must score");
    };
    let Ok(score) = ertl.score_molecule(&mol, crate::np_score::NpScoringMode::default()) else {
        unreachable!("test SMILES must score");
    };
    assert!(score.confidence < 1.0, "the test needs an unknown fragment");
    // Natural: the primary amine and the sulfonic acid. Synthetic: the aryl chloride.
    let expected = [
        score.score,
        score.confidence,
        1.0 / 7.0,
        1.0,
        6.0 / 13.0,
        3.0 / 13.0,
        1.0 / 13.0,
        1.0 / 13.0,
        1.0 / 13.0,
        13.0_f64.ln(),
        2.0,
        1.0,
    ];
    for ((name, got), want) in FEATURE_NAMES.iter().zip(features.values()).zip(expected) {
        assert!((got - want).abs() < 1e-12, "{name}: {got} is not {want}");
    }
    assert!(
        (features.ertl_confidence() - score.confidence).abs() < 1e-12,
        "ertl_confidence() is the second feature"
    );
}

#[test]
fn log_odds_standardise_each_feature_before_weighting_it() {
    let zero = Coefficient {
        mean: 0.0,
        scale: 1.0,
        weight: 0.0,
    };
    let mut coefficients = [zero; 12];
    let mut values = [0.0; 12];
    // 3 * (5 - 1) / 2 = 6 and 2 * (10 - 2) / 4 = 4.
    for (slot, mean, scale, weight, value) in [(0, 1.0, 2.0, 3.0, 5.0), (3, 2.0, 4.0, 2.0, 10.0)] {
        if let (Some(c), Some(v)) = (coefficients.get_mut(slot), values.get_mut(slot)) {
            *c = Coefficient {
                mean,
                scale,
                weight,
            };
            *v = value;
        }
    }
    let model = ProbabilityModel {
        intercept: 0.5,
        coefficients,
    };
    let log_odds = model.log_odds(&NpFeatures::from_values(values));
    assert!(
        (log_odds - 10.5).abs() < 1e-12,
        "{log_odds} is not 0.5 + 6 + 4"
    );
}
