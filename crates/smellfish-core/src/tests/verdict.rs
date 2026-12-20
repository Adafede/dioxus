// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::evidence::chemist::{EvidenceCounts, count_evidence};
use crate::evidence::verdict::{EvidenceSignals, classify_np_evidence, row_verdict};
use crate::model::{MoleculeRow, NpScore, RdkitMotifHit, SourceClass, VerdictCategory};

fn counts(
    np_core: usize,
    scaffold: usize,
    decoration: usize,
    natural: usize,
    synthetic: usize,
    kingdom_enriched: usize,
) -> EvidenceCounts {
    EvidenceCounts {
        np_core,
        scaffold,
        decoration,
        natural,
        synthetic,
        unknown: 0,
        kingdom_enriched,
    }
}

fn ev(
    score: f64,
    lotus: bool,
    pubchem: bool,
    lotus_scaffolds: usize,
    c: EvidenceCounts,
) -> EvidenceSignals {
    EvidenceSignals {
        np_score: Some(score),
        has_lotus: lotus,
        lotus_stereo_mismatch: false,
        has_pubchem: pubchem,
        lotus_scaffolds,
        counts: c,
    }
}

fn ev_none(
    lotus: bool,
    pubchem: bool,
    lotus_scaffolds: usize,
    c: EvidenceCounts,
) -> EvidenceSignals {
    EvidenceSignals {
        np_score: None,
        has_lotus: lotus,
        lotus_stereo_mismatch: false,
        has_pubchem: pubchem,
        lotus_scaffolds,
        counts: c,
    }
}

fn assert_category_agreement(cases: &[(EvidenceSignals, VerdictCategory)]) {
    for (signals, expected_category) in cases {
        let verdict = classify_np_evidence(signals);
        assert_eq!(
            verdict.category, *expected_category,
            "verdict: {}",
            verdict.message
        );
    }
}

#[test]
fn classifies_unloaded_synthetic_and_lotus_verdicts() {
    assert_category_agreement(&[
        (
            ev_none(false, false, 0, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        (
            ev_none(false, false, 1, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        (
            ev_none(false, false, 1, counts(2, 1, 0, 3, 0, 1)),
            VerdictCategory::Likely,
        ),
        (
            ev_none(true, false, 0, counts(1, 1, 0, 1, 0, 0)),
            VerdictCategory::Likely,
        ),
        (
            ev_none(true, false, 0, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Likely,
        ),
        (
            ev(-2.5, false, false, 0, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Fishy,
        ),
        (
            ev(-2.0, true, false, 0, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Caution,
        ),
        (
            ev(-2.5, true, true, 0, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Caution,
        ),
        (
            ev(2.5, false, false, 0, counts(0, 0, 0, 0, 3, 0)),
            VerdictCategory::Caution,
        ),
        (
            ev(2.5, false, false, 0, counts(0, 0, 1, 0, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        (
            ev(-1.0, false, false, 0, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Caution,
        ),
        (
            ev(2.5, true, false, 0, counts(2, 1, 0, 3, 0, 1)),
            VerdictCategory::Likely,
        ),
        (
            ev(1.2, true, false, 0, counts(1, 1, 0, 1, 0, 0)),
            VerdictCategory::Likely,
        ),
        (
            ev(1.2, true, true, 0, counts(0, 0, 0, 1, 0, 0)),
            VerdictCategory::Likely,
        ),
    ]);
}

#[test]
fn classifies_scaffolds_pubchem_and_unbacked_verdicts() {
    assert_category_agreement(&[
        (
            ev(2.5, false, false, 1, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        (
            ev(2.5, false, false, 1, counts(2, 1, 0, 3, 0, 1)),
            VerdictCategory::Likely,
        ),
        (
            ev(4.76, false, false, 9, counts(0, 0, 0, 12, 0, 7)),
            VerdictCategory::Likely,
        ),
        (
            ev(1.2, false, false, 1, counts(0, 0, 0, 1, 0, 0)),
            VerdictCategory::Likely,
        ),
        (
            ev(1.2, false, false, 1, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        (
            ev(0.8, false, false, 1, counts(0, 0, 0, 1, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        (
            ev(2.6, false, true, 0, counts(2, 1, 0, 3, 0, 1)),
            VerdictCategory::Likely,
        ),
        (
            ev(2.2, false, true, 0, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        // A PubChem hit is not NP evidence: it follows the unbacked ladder.
        (
            ev(1.2, false, true, 0, counts(1, 1, 0, 1, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        (
            ev(1.2, false, true, 0, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        (
            ev(0.6, false, true, 0, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        (
            ev(2.6, false, false, 0, counts(2, 1, 0, 4, 0, 1)),
            VerdictCategory::Likely,
        ),
        (
            ev(2.6, false, false, 0, counts(2, 1, 0, 4, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        (
            ev(1.4, false, false, 0, counts(1, 1, 0, 1, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        (
            ev(0.6, false, false, 0, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Skeptical,
        ),
        (
            ev(0.3, false, false, 0, counts(0, 0, 0, 0, 0, 0)),
            VerdictCategory::Skeptical,
        ),
    ]);
}

#[test]
fn row_verdict_routes_errors_and_database_evidence() {
    let mut err_row = MoleculeRow {
        error: Some("invalid SMILES".to_string()),
        ..MoleculeRow::default()
    };
    let err_v = row_verdict(&err_row);
    assert_eq!(err_v.category, VerdictCategory::Neutral);
    assert_eq!(err_v.message, "Error: invalid SMILES");

    err_row.error = None;
    err_row.lotus_taxa = vec!["Plantae".to_string()];
    assert!(
        row_verdict(&err_row)
            .message
            .contains("LOTUS organism record (Ertl unavailable or low coverage)")
    );

    err_row.np_score = Some(NpScore {
        score: 2.4,
        confidence: 0.9,
    });
    err_row.motif_hits = vec![RdkitMotifHit {
        label: "Steroid".to_string(),
        source_class: SourceClass::Natural,
        kingdom: "plants".to_string(),
        kingdoms: vec!["plants".to_string()],
    }];
    let strong = row_verdict(&err_row);
    assert_eq!(strong.category, VerdictCategory::Likely);
    assert!(strong.message.contains("LOTUS + strong NP evidence"));

    err_row.np_score = Some(NpScore {
        score: -2.5,
        confidence: 0.9,
    });
    let contaminant = row_verdict(&err_row);
    assert_eq!(contaminant.category, VerdictCategory::Caution);
    assert!(
        contaminant.message.contains("contaminant review"),
        "expected contaminant review message, got: {}",
        contaminant.message
    );
}

#[test]
fn count_evidence_feeds_classifier_for_novel_np() {
    let hits = [
        RdkitMotifHit {
            label: "Flavone ring".to_string(),
            source_class: SourceClass::Natural,
            kingdom: "plants".to_string(),
            kingdoms: vec!["plants".to_string()],
        },
        RdkitMotifHit {
            label: "Steroid fused ring".to_string(),
            source_class: SourceClass::Natural,
            kingdom: "plants".to_string(),
            kingdoms: vec!["plants".to_string()],
        },
    ];
    let counts = count_evidence(&hits);
    assert_eq!(counts.np_core, 2);
    assert_eq!(counts.scaffold, 2);
    assert_eq!(counts.natural, 2);
    assert_eq!(counts.kingdom_enriched, 2);
    let verdict = classify_np_evidence(&ev(2.6, false, false, 0, counts));
    assert!(
        verdict.message.contains("Likely novel NP"),
        "{}",
        verdict.message
    );
}

#[test]
fn non_finite_scores_do_not_classify_as_fishy_and_decorations_do_not_penalize_natural_glycosides() {
    assert_eq!(
        classify_np_evidence(&ev(f64::NAN, false, false, 0, counts(0, 0, 0, 0, 0, 0))).category,
        VerdictCategory::Skeptical
    );
    assert_eq!(
        classify_np_evidence(&ev(
            f64::INFINITY,
            false,
            false,
            0,
            counts(0, 0, 0, 0, 0, 0)
        ))
        .category,
        VerdictCategory::Skeptical
    );
    assert_eq!(
        classify_np_evidence(&ev(2.8, false, false, 0, counts(2, 1, 6, 3, 0, 1))).category,
        VerdictCategory::Likely
    );
}

#[test]
fn classification_enums_and_verdict_monotonicity_hold() {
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
        VerdictCategory::Fishy,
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

    let rank = |cat: VerdictCategory| -> u8 {
        match cat {
            VerdictCategory::Fishy => 0,
            VerdictCategory::Caution => 1,
            VerdictCategory::Skeptical => 2,
            VerdictCategory::Neutral => 3,
            VerdictCategory::Likely => 4,
        }
    };
    let mut prev = 0u8;
    for score in [-3.0, -2.0, -0.5, 0.5, 1.5, 2.5] {
        let v = classify_np_evidence(&ev(score, false, false, 0, counts(2, 1, 0, 4, 0, 1)));
        let r = rank(v.category);
        assert!(
            r >= prev,
            "verdict rank regressed at score={score}: {prev} -> {r}"
        );
        prev = r;
    }
}

#[test]
fn verdict_classifier_covers_model_less_lotus_scaffold_pubchem_and_unbacked_edges() {
    use crate::model::{InChIKey14, RingFamily, Verdict};

    assert!(!RingFamily::CompactRing.is_np_skeleton());
    assert_eq!(
        InChIKey14::from_inchikey("SHORT-UHFFFAOYSA-N"),
        None,
        "non-14-char first block rejected"
    );

    let v_fmt = Verdict::new(VerdictCategory::Caution, "check review");
    assert_eq!(format!("{v_fmt}"), "check review");

    // Without-model matrix: scaffold + support vs lotus + support vs lotus-only vs empty.
    assert_eq!(
        classify_np_evidence(&ev(f64::NAN, false, false, 1, counts(1, 1, 0, 1, 0, 0))).message,
        "LOTUS-prevalent scaffold + NP structure — supporting evidence (Ertl unavailable or low coverage)"
    );
    assert_eq!(
        classify_np_evidence(&ev(f64::NAN, true, false, 0, counts(1, 1, 0, 1, 0, 0))).message,
        "LOTUS + NP structure (Ertl unavailable or low coverage)"
    );
    assert_eq!(
        classify_np_evidence(&ev(f64::NAN, true, false, 0, counts(0, 0, 0, 0, 0, 0))).message,
        "LOTUS organism record (Ertl unavailable or low coverage)"
    );

    // Boundary tests on exact threshold values (0.0 ambiguous, 1.0 moderate, 2.0 strong).
    assert_eq!(
        classify_np_evidence(&ev(0.0, false, false, 0, counts(0, 0, 0, 0, 0, 0))).category,
        VerdictCategory::Skeptical,
        "exact ERTL_AMBIGUOUS (0.0) must not trip `< 0.0` caution"
    );
    assert_eq!(
        classify_np_evidence(&ev(1.0, true, false, 0, counts(1, 1, 0, 1, 1, 0))).message,
        "LOTUS-backed NP evidence (Ertl +1.00)"
    );

    // LOTUS scaffold corroboration flags (each flag individually suffices when score >= 2.0).
    for c in [
        counts(0, 0, 0, 1, 0, 0),
        counts(0, 0, 0, 1, 0, 1),
        counts(0, 1, 0, 1, 0, 0),
        counts(1, 0, 0, 0, 0, 0),
    ] {
        assert_eq!(
            classify_np_evidence(&ev(2.0, false, false, 1, c)).category,
            VerdictCategory::Likely,
            "corroborating count {c:?} at ERTL_STRONG"
        );
    }

    // Unbacked threshold boundaries (`strong` = 2.0, `moderate` = 1.0, `np_core >= 2`, `scaffold > 0`).
    let unbacked_msg = |score, c| classify_np_evidence(&ev(score, false, false, 0, c)).message;
    assert!(unbacked_msg(2.0, counts(1, 1, 0, 1, 0, 1)).contains("strong NP-likeness, no DB"));
    assert!(unbacked_msg(2.0, counts(1, 0, 0, 1, 0, 1)).contains("unsupported structure"));
    assert!(unbacked_msg(1.0, counts(1, 1, 0, 1, 0, 0)).contains("moderate NP-likeness, no DB"));
    assert!(unbacked_msg(1.0, counts(0, 0, 0, 1, 0, 0)).contains("ambiguous NP-likeness"));

    // LOTUS + negative Ertl (-1.5) must flag Caution, eliminating the -2.0 -> -1.99 cliff.
    assert_eq!(
        classify_np_evidence(&ev(-1.5, true, false, 0, counts(0, 0, 0, 0, 0, 0))).category,
        VerdictCategory::Caution,
        "LOTUS hit with negative Ertl score must not be Likely"
    );
    // Connectivity-only stereoisomer mismatch with weak score must flag Caution.
    let stereo_weak = EvidenceSignals {
        lotus_stereo_mismatch: true,
        ..ev(0.5, true, false, 0, counts(0, 0, 0, 0, 0, 0))
    };
    assert_eq!(
        classify_np_evidence(&stereo_weak).category,
        VerdictCategory::Caution,
        "connectivity-only LOTUS match without strong NP evidence must be Caution"
    );
    // Full 27-char InChIKey validation rejects truncated suffixes.
    assert_eq!(
        InChIKey14::from_inchikey("RYYVLZVUVIJVGH-BAD-N"),
        None,
        "malformed second block must be rejected"
    );

    // Exact boundary `ERTL_AMBIGUOUS == 0.0` with LOTUS must not trigger `< 0.0` caution.
    let boundary_lotus = classify_np_evidence(&ev(0.0, true, false, 0, counts(0, 0, 0, 0, 0, 0)));
    assert_eq!(
        boundary_lotus.category,
        VerdictCategory::Likely,
        "exact 0.0 Ertl with LOTUS must remain Likely: {}",
        boundary_lotus.message
    );
    // Connectivity-only mismatch requires BOTH strong Ertl AND structural support to pass.
    let stereo_strong_unsupported = EvidenceSignals {
        lotus_stereo_mismatch: true,
        ..ev(2.5, true, false, 0, counts(0, 0, 0, 0, 0, 0))
    };
    assert_eq!(
        classify_np_evidence(&stereo_strong_unsupported).category,
        VerdictCategory::Caution,
        "connectivity-only LOTUS match without structural support must remain Caution"
    );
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
fn synthetic_molecule_with_only_ubiquitous_lotus_fragments_is_not_likely() {
    let steroid_hit = RdkitMotifHit {
        label: "Steroid fused ring".to_string(),
        source_class: SourceClass::Natural,
        kingdom: "plants".to_string(),
        kingdoms: vec!["plants".to_string()],
    };
    let mut row = MoleculeRow {
        motif_hits: vec![steroid_hit],
        lotus_scaffolds: ["CC(C)C", "OC(C)C", "C1CCCCC1", "O1CCCC1"]
            .map(str::to_owned)
            .to_vec(),
        ..MoleculeRow::default()
    };
    // Without an Ertl model: isopropyl/cyclohexane/THF hits must not give `Likely`.
    let verdict = row_verdict(&row);
    assert_ne!(
        verdict.category,
        VerdictCategory::Likely,
        "{}",
        verdict.message
    );

    // With a moderate Ertl score and natural motifs, the same trivial hits
    // must not route through the LOTUS-scaffold branch either.
    row.np_score = Some(NpScore {
        score: 1.5,
        confidence: 0.9,
    });
    let verdict = row_verdict(&row);
    assert!(
        !verdict.message.contains("LOTUS scaffold") && !verdict.message.contains("LOTUS-prevalent"),
        "{}",
        verdict.message
    );

    // A specific polycyclic LOTUS scaffold still counts as supporting evidence.
    row.np_score = None;
    row.lotus_scaffolds = vec!["C1CCC2C(C1)CCC3C4CCCC4CCC23".to_owned()];
    let verdict = row_verdict(&row);
    assert_eq!(
        verdict.category,
        VerdictCategory::Likely,
        "{}",
        verdict.message
    );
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
fn row_verdict_routes_pubchem_backing_only_when_cids_present() {
    let mut row = MoleculeRow {
        np_score: Some(NpScore {
            score: 0.5,
            confidence: 0.9,
        }),
        ..MoleculeRow::default()
    };
    assert!(
        !row_verdict(&row).message.contains("PubChem"),
        "a row without PubChem CIDs must not be treated as PubChem-backed"
    );

    row.pubchem_cids = vec!["2244".to_string()];
    let backed = row_verdict(&row);
    assert!(backed.message.contains("PubChem"), "{}", backed.message);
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

#[test]
fn pubchem_hit_never_changes_the_verdict_category() {
    for score in [-1.5, 0.3, 0.6, 1.2, 2.2, 2.6] {
        for c in [
            counts(0, 0, 0, 0, 0, 0),
            counts(1, 1, 0, 1, 0, 0),
            counts(2, 1, 0, 3, 0, 1),
        ] {
            assert_eq!(
                classify_np_evidence(&ev(score, false, true, 0, c)).category,
                classify_np_evidence(&ev(score, false, false, 0, c)).category,
                "PubChem presence changed the category at score {score} counts {c:?}"
            );
        }
    }
}

#[test]
fn low_ertl_fragment_coverage_is_treated_as_no_score() {
    let mut row = MoleculeRow {
        np_score: Some(NpScore {
            score: 3.5,
            confidence: 0.49,
        }),
        ..MoleculeRow::default()
    };
    let low = row_verdict(&row);
    let unscored = row_verdict(&MoleculeRow::default());
    assert_eq!(
        low, unscored,
        "a 49% coverage score must not drive the verdict"
    );
    row.np_score = Some(NpScore {
        score: 3.5,
        confidence: 0.5,
    });
    assert!(row_verdict(&row).message.contains("Ertl +3.50"));
}
