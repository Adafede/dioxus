// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::np_probability::{FEATURE_NAMES, NpFeatures, ProbabilityModel, sigmoid};
use crate::np_score::NpModel;
use std::path::Path;

fn ertl() -> NpModel {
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
