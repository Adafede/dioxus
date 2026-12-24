// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::evidence::verdict::{EvidenceSignals, LotusRecord, classify_np_evidence, row_verdict};
use crate::model::{MoleculeRow, NpScore, SourceClass, Verdict, VerdictCategory};

fn signals(probability: f64) -> EvidenceSignals {
    EvidenceSignals {
        probability: Some(probability),
        ertl_confidence: Some(0.9),
        ..EvidenceSignals::default()
    }
}

fn category(s: &EvidenceSignals) -> VerdictCategory {
    classify_np_evidence(s).category
}

#[test]
fn probability_bands_map_to_categories() {
    for (p, expected) in [
        (0.95, VerdictCategory::Likely),
        (0.8, VerdictCategory::Likely),
        (0.79, VerdictCategory::Neutral),
        (0.5, VerdictCategory::Neutral),
        (0.49, VerdictCategory::Caution),
        (0.2, VerdictCategory::Caution),
        (0.19, VerdictCategory::Synthetic),
        (0.01, VerdictCategory::Synthetic),
    ] {
        let verdict = classify_np_evidence(&signals(p));
        assert_eq!(verdict.category, expected, "p = {p}: {}", verdict.message);
        assert!(
            verdict.message.contains(&format!("p(NP) {p:.2}")),
            "{}",
            verdict.message
        );
    }
}

#[test]
fn verdict_rank_never_drops_as_probability_rises() {
    let rank = |cat: VerdictCategory| -> u8 {
        match cat {
            VerdictCategory::Synthetic => 0,
            VerdictCategory::Caution => 1,
            VerdictCategory::Skeptical => 2,
            VerdictCategory::Neutral => 3,
            VerdictCategory::Likely => 4,
        }
    };
    let mut previous = 0;
    for step in 0..=100 {
        let p = f64::from(step) / 100.0;
        let r = rank(category(&signals(p)));
        assert!(r >= previous, "rank dropped at p = {p}");
        previous = r;
    }
}

#[test]
fn a_lotus_record_is_reported_as_a_known_np() {
    let known = EvidenceSignals {
        lotus: LotusRecord::Exact,
        ..signals(0.6)
    };
    let verdict = classify_np_evidence(&known);
    assert_eq!(verdict.category, VerdictCategory::Likely);
    assert!(
        verdict.message.starts_with("Known NP (LOTUS record)"),
        "{}",
        verdict.message
    );

    let without_model = EvidenceSignals {
        lotus: LotusRecord::Exact,
        ..EvidenceSignals::default()
    };
    assert_eq!(category(&without_model), VerdictCategory::Likely);
    assert!(
        classify_np_evidence(&without_model)
            .message
            .contains("no NP probability")
    );
}

#[test]
fn lotus_records_to_verify_are_cautions() {
    let other_stereoisomer = EvidenceSignals {
        lotus: LotusRecord::OtherStereoisomer,
        ..signals(0.99)
    };
    let verdict = classify_np_evidence(&other_stereoisomer);
    assert_eq!(verdict.category, VerdictCategory::Caution);
    assert!(
        verdict.message.contains("another stereoisomer"),
        "{}",
        verdict.message
    );

    let synthetic_looking = EvidenceSignals {
        lotus: LotusRecord::Exact,
        ..signals(0.05)
    };
    let verdict = classify_np_evidence(&synthetic_looking);
    assert_eq!(verdict.category, VerdictCategory::Caution);
    assert!(
        verdict.message.contains("check the record"),
        "{}",
        verdict.message
    );
}

#[test]
fn low_fragment_coverage_is_outside_the_applicability_domain() {
    let low = EvidenceSignals {
        ertl_confidence: Some(0.49),
        ..signals(0.97)
    };
    let verdict = classify_np_evidence(&low);
    assert_eq!(verdict.category, VerdictCategory::Skeptical);
    assert!(
        verdict
            .message
            .contains("Outside the model's coverage (49%"),
        "{}",
        verdict.message
    );
    let enough = EvidenceSignals {
        ertl_confidence: Some(0.5),
        ..signals(0.97)
    };
    assert_eq!(category(&enough), VerdictCategory::Likely);
}

#[test]
fn missing_or_non_finite_probability_is_skeptical() {
    assert_eq!(
        category(&EvidenceSignals::default()),
        VerdictCategory::Skeptical
    );
    let row = MoleculeRow {
        np_probability: Some(f64::NAN),
        ..MoleculeRow::default()
    };
    assert_eq!(row_verdict(&row).category, VerdictCategory::Skeptical);
}

#[test]
fn pubchem_changes_wording_never_the_category() {
    for step in 0..=20 {
        let p = f64::from(step) / 20.0;
        let with = EvidenceSignals {
            has_pubchem: true,
            ..signals(p)
        };
        assert_eq!(category(&with), category(&signals(p)), "p = {p}");
        assert!(classify_np_evidence(&with).message.contains("in PubChem"));
        assert!(
            !classify_np_evidence(&signals(p))
                .message
                .contains("PubChem")
        );
    }
}

#[test]
fn row_verdict_routes_errors_and_reads_row_fields() {
    let mut row = MoleculeRow {
        error: Some("invalid SMILES".to_string()),
        ..MoleculeRow::default()
    };
    let err = row_verdict(&row);
    assert_eq!(err.category, VerdictCategory::Neutral);
    assert_eq!(err.message, "Error: invalid SMILES");

    row.error = None;
    row.np_probability = Some(0.9);
    row.np_score = Some(NpScore {
        score: 2.0,
        confidence: 0.3,
    });
    assert_eq!(row_verdict(&row).category, VerdictCategory::Skeptical);
    row.np_score = Some(NpScore {
        score: 2.0,
        confidence: 0.9,
    });
    assert_eq!(row_verdict(&row).category, VerdictCategory::Likely);
    row.lotus_taxa = vec!["Coffea arabica".to_string()];
    row.lotus_stereo_mismatch = true;
    assert_eq!(row_verdict(&row).category, VerdictCategory::Caution);
    row.pubchem_cids = vec!["2519".to_string()];
    row.lotus_taxa.clear();
    assert!(row_verdict(&row).message.contains("in PubChem"));
}

#[test]
fn verdict_displays_its_message() {
    let verdict = Verdict::new(VerdictCategory::Caution, "check review");
    assert_eq!(format!("{verdict}"), "check review");
    assert_eq!(SourceClass::default(), SourceClass::Unknown);
}

#[test]
fn classification_enums_display_and_round_trip() {
    use crate::model::{CheckStatus, InChIKey14, MotifContext, RingFamily};

    assert_eq!(
        RingFamily::default(),
        RingFamily::Acyclic,
        "default ring family is acyclic"
    );
    for fam in [
        RingFamily::Steroid,
        RingFamily::Sugar,
        RingFamily::Macrolide,
        RingFamily::Flavonoid,
        RingFamily::Heteroaromatic,
        RingFamily::Polyaromatic,
        RingFamily::MixedAromaticAliphatic,
        RingFamily::Polycyclic,
        RingFamily::CompactRing,
        RingFamily::Acyclic,
    ] {
        assert_eq!(fam.to_string(), fam.as_str(), "Display matches as_str");
    }

    for ctx in [
        MotifContext::ErtlCoreWithSupport,
        MotifContext::ErtlCore,
        MotifContext::KingdomEnrichedStructural,
        MotifContext::NaturalStructural,
        MotifContext::StructuralSupport,
        MotifContext::KingdomEnriched,
        MotifContext::NaturalLeaning,
        MotifContext::SyntheticLeaning,
        MotifContext::DecorationOnly,
        MotifContext::NoneDetected,
    ] {
        assert_eq!(ctx.to_string(), ctx.as_str(), "Display matches as_str");
        assert_eq!(
            ctx.is_detected(),
            ctx != MotifContext::NoneDetected,
            "is_detected matches NoneDetected"
        );
    }

    for cat in [
        VerdictCategory::Likely,
        VerdictCategory::Neutral,
        VerdictCategory::Caution,
        VerdictCategory::Skeptical,
        VerdictCategory::Synthetic,
    ] {
        assert!(
            cat.css_class().starts_with("verdict-"),
            "CSS class prefix for {cat:?}"
        );
    }

    for st in [CheckStatus::Pass, CheckStatus::Warn, CheckStatus::Fail] {
        assert_eq!(st.to_string(), st.as_str(), "CheckStatus Display");
    }
    for sc in [
        SourceClass::Natural,
        SourceClass::Synthetic,
        SourceClass::Unknown,
    ] {
        assert_eq!(sc.to_string(), sc.as_str(), "SourceClass Display");
        assert_eq!(
            SourceClass::from(sc.as_str()),
            sc,
            "SourceClass str roundtrip"
        );
    }
    let Some(key) = InChIKey14::from_inchikey("RYYVLZVUVIJVGH-UHFFFAOYSA-N") else {
        unreachable!("valid 27-char InChIKey must parse");
    };
    assert_eq!(key.to_string(), "RYYVLZVUVIJVGH", "InChIKey14 Display");
}

#[test]
fn tiny_or_acyclic_lotus_scaffolds_are_not_evidence() {
    use crate::evidence::verdict::is_informative_lotus_scaffold;

    for trivial in [
        "CC(C)C",
        "OC(C)C",
        "C1CCCCC1",
        "O1CCCC1",
        "c1ccccc1",
        "C(=C(C)C)C",
        "",
    ] {
        assert!(
            !is_informative_lotus_scaffold(trivial),
            "{trivial} must not count as LOTUS scaffold evidence"
        );
    }
    for specific in [
        "C1CCC2C(C1)CCC3C4CCCC4CCC23",
        "O=C1C=C(Oc2ccccc12)c3ccccc3",
        "c1ccc2[nH]ccc2c1",
    ] {
        assert!(is_informative_lotus_scaffold(specific), "{specific}");
    }
}

#[test]
fn explicit_hydrogens_do_not_count_as_lotus_scaffold_heavy_atoms() {
    use crate::evidence::verdict::is_informative_lotus_scaffold;

    // Six heavy atoms plus one explicit hydrogen stays below the threshold.
    assert!(!is_informative_lotus_scaffold("[H]C1CCCCC1"));
    // Seven heavy atoms with an explicit hydrogen is still informative.
    assert!(is_informative_lotus_scaffold("[H]C1CCCCC1C"));
}

#[test]
fn disconnected_lotus_scaffold_with_a_ring_component_is_informative() {
    use crate::evidence::verdict::is_informative_lotus_scaffold;

    // Ring in one component, chain in another: still has a ring (as RDKit's
    // `NumRings` reports), and 8 heavy atoms overall.
    assert!(is_informative_lotus_scaffold("C1CCCCC1.CC"));
    // Two acyclic components never count, whatever their size.
    assert!(!is_informative_lotus_scaffold("CCCC.CCCC"));
}
