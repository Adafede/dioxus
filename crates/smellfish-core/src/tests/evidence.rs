// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::evidence::assessment::{EvidenceInputs, assess_np_evidence, np_likeness_label};
use crate::evidence::chemist::{
    is_decoration_motif, is_known_np_motif, is_scaffold_motif, run_checks,
};
use crate::model::{
    CheckStatus, DatasetMotifContext, MoleculeRow, MotifContext, NpScore, RdkitDescriptors,
    RdkitMotifHit, RingFamily, SourceClass,
};
use std::collections::HashMap;

fn motif_hit(label: &str, source_class: SourceClass, kingdom: &str) -> RdkitMotifHit {
    RdkitMotifHit {
        label: label.to_string(),
        source_class,
        kingdom: kingdom.to_string(),
        kingdoms: if kingdom.is_empty() {
            Vec::new()
        } else {
            vec![kingdom.to_string()]
        },
    }
}

#[test]
fn label_thresholds_match_ertl_distribution() {
    assert_eq!(np_likeness_label(Some(5.0)), "strong natural product");
    assert_eq!(np_likeness_label(Some(2.0)), "strong natural product");
    assert_eq!(np_likeness_label(Some(1.999)), "NP-like");
    assert_eq!(np_likeness_label(Some(1.0)), "NP-like");
    assert_eq!(np_likeness_label(Some(0.999)), "NP-ambiguous");
    assert_eq!(np_likeness_label(Some(0.0)), "NP-ambiguous");
    assert_eq!(np_likeness_label(Some(-0.001)), "synthetic-leaning");
    assert_eq!(np_likeness_label(Some(-1.999)), "synthetic-leaning");
    assert_eq!(np_likeness_label(Some(-2.0)), "highly synthetic");
    assert_eq!(np_likeness_label(None), "unavailable");
    assert_eq!(np_likeness_label(Some(f64::NAN)), "unavailable");
    assert_eq!(np_likeness_label(Some(f64::INFINITY)), "unavailable");
}

#[test]
fn real_ertl_score_notes_stereocenters_and_ring_family() {
    let desc = RdkitDescriptors {
        fraction_csp3: Some(0.68),
        ring_count: Some(4.0),
        aromatic_ring_count: Some(0.0),
        aliphatic_ring_count: Some(2.0),
    };
    let ctx = DatasetMotifContext::default();
    let assessment = assess_np_evidence(&EvidenceInputs {
        descriptors: &desc,
        motif_hits: &[motif_hit(
            "Steroid-like fused ring",
            SourceClass::Unknown,
            "",
        )],
        stereo_tags: &["R/S".to_string(), "R/S".to_string()],
        np_score: Some(NpScore {
            score: 3.42,
            confidence: 0.75,
        }),
        dataset_context: &ctx,
        lotus_scaffolds: &[],
        lotus_stereo_mismatch: false,
    });
    assert_eq!(assessment.np_label, "strong natural product");
    assert_eq!(assessment.ring_family, RingFamily::Steroid);
    assert!(
        assessment
            .evidence_notes
            .iter()
            .any(|n| n.contains("stereochemical"))
    );
}

#[test]
fn model_unavailable_and_dataset_common_motif_notes() {
    let mut ctx = DatasetMotifContext {
        motif_counts: HashMap::new(),
        common_threshold: 2,
    };
    ctx.motif_counts.insert("Flavonoid core".to_string(), 3);
    let desc = RdkitDescriptors::default();
    let assessment = assess_np_evidence(&EvidenceInputs {
        descriptors: &desc,
        motif_hits: &[motif_hit("Flavonoid core", SourceClass::Unknown, "")],
        stereo_tags: &[],
        np_score: None,
        dataset_context: &ctx,
        lotus_scaffolds: &[],
        lotus_stereo_mismatch: false,
    });
    assert_eq!(assessment.np_label, "unavailable");
    assert!(
        assessment
            .evidence_notes
            .iter()
            .any(|n| n.contains("model not loaded"))
    );
    assert!(
        assessment
            .evidence_notes
            .iter()
            .any(|n| n.contains("shared with dataset"))
    );
}

#[test]
fn motif_balance_and_context_detection() {
    assert!(!is_known_np_motif("Methoxy"));
    assert!(is_decoration_motif("Methoxy"));
    assert!(!is_scaffold_motif("Methoxy"));

    let desc = RdkitDescriptors::default();
    let ctx = DatasetMotifContext::default();
    let empty = assess_np_evidence(&EvidenceInputs {
        descriptors: &desc,
        motif_hits: &[],
        stereo_tags: &[],
        np_score: Some(NpScore {
            score: 0.2,
            confidence: 0.9,
        }),
        dataset_context: &ctx,
        lotus_scaffolds: &[],
        lotus_stereo_mismatch: false,
    });
    assert_eq!(empty.motif_context, MotifContext::NoneDetected);
    assert!(!empty.motif_context.is_detected());

    let assessment = assess_np_evidence(&EvidenceInputs {
        descriptors: &desc,
        motif_hits: &[
            motif_hit("Steroid", SourceClass::Natural, "plants"),
            motif_hit("Lactone", SourceClass::Natural, ""),
            motif_hit("Sugar", SourceClass::Natural, "fungi"),
            motif_hit("Sulfonamide", SourceClass::Synthetic, ""),
        ],
        stereo_tags: &[],
        np_score: Some(NpScore {
            score: 1.5,
            confidence: 0.9,
        }),
        dataset_context: &ctx,
        lotus_scaffolds: &[],
        lotus_stereo_mismatch: false,
    });
    assert!(assessment.motif_context.is_detected());
    assert!(
        assessment
            .evidence_notes
            .iter()
            .any(|n| n.contains("(75% natural, 25% synthetic)"))
    );
}

#[test]
fn run_checks_evaluates_score_skeleton_and_databases() {
    let mut row = MoleculeRow {
        ring_family: RingFamily::Polyaromatic,
        ..MoleculeRow::default()
    };
    let checks = run_checks(&row);
    assert_eq!(
        checks.iter().map(|c| c.status).collect::<Vec<_>>(),
        vec![CheckStatus::Warn, CheckStatus::Fail, CheckStatus::Fail]
    );

    row.np_score = Some(NpScore {
        score: 1.4,
        confidence: 0.9,
    });
    row.ring_family = RingFamily::Steroid;
    row.lotus_taxa = vec!["Taxus".to_string()];
    row.pubchem_cids = vec!["441467".to_string()];
    let pass = run_checks(&row);
    assert_eq!(
        pass.iter().map(|c| c.status).collect::<Vec<_>>(),
        vec![CheckStatus::Pass, CheckStatus::Pass, CheckStatus::Pass]
    );
    assert_eq!(
        pass.get(2).map(|c| c.detail.as_str()),
        Some("LOTUS + PubChem")
    );

    let mut nan_row = MoleculeRow {
        np_score: Some(NpScore {
            score: f64::NAN,
            confidence: 0.5,
        }),
        ..MoleculeRow::default()
    };
    assert_eq!(
        run_checks(&nan_row).first().map(|c| c.status),
        Some(CheckStatus::Warn)
    );
    nan_row.np_score = None;
    assert_eq!(
        run_checks(&nan_row).first().map(|c| c.status),
        Some(CheckStatus::Warn)
    );
}

#[test]
fn motif_context_handles_mixed_kingdom_and_synthetic_majority() {
    let desc = RdkitDescriptors::default();
    let ctx = DatasetMotifContext::default();
    let kingdom_dominant = assess_np_evidence(&EvidenceInputs {
        descriptors: &desc,
        motif_hits: &[
            motif_hit("m1", SourceClass::Natural, "plants"),
            motif_hit("m2", SourceClass::Natural, ""),
            motif_hit("m3", SourceClass::Natural, ""),
            motif_hit("m4", SourceClass::Synthetic, ""),
        ],
        stereo_tags: &[],
        np_score: None,
        dataset_context: &ctx,
        lotus_scaffolds: &[],
        lotus_stereo_mismatch: false,
    });
    assert_eq!(
        kingdom_dominant.motif_context,
        MotifContext::KingdomEnriched
    );

    let synthetic_dominant = assess_np_evidence(&EvidenceInputs {
        descriptors: &desc,
        motif_hits: &[
            motif_hit("s1", SourceClass::Natural, "plants"),
            motif_hit("s2", SourceClass::Synthetic, ""),
            motif_hit("s3", SourceClass::Synthetic, ""),
        ],
        stereo_tags: &[],
        np_score: None,
        dataset_context: &ctx,
        lotus_scaffolds: &[],
        lotus_stereo_mismatch: false,
    });
    assert_eq!(
        synthetic_dominant.motif_context,
        MotifContext::SyntheticLeaning
    );
}

#[test]
fn ertl_functional_group_labels_classify_np_cores_decorations_and_synthetic_rings() {
    for deco in [
        "O[Cal]",
        "O[Car]",
        "[R]OC([R])=O",
        "[R]N([R])S([R])(=O)=O",
        "[R]Cl",
    ] {
        assert!(
            is_decoration_motif(deco),
            "{deco} should be a decoration motif"
        );
    }
    for core in [
        "[Oar]",
        "[Oar+]",
        "C1CO1",
        "C12CC1CC2",
        "[R]SC1CC(=O)N1C(=C)C(O)=O",
    ] {
        assert!(is_known_np_motif(core), "{core} should be an NP core motif");
        assert!(is_scaffold_motif(core), "{core} should be a scaffold motif");
    }
    assert!(
        is_known_np_motif("[R]OCO[R]") && !is_scaffold_motif("[R]OCO[R]"),
        "acyclic [R]OCO[R] is an NP core motif without a separate ring scaffold"
    );
    assert!(
        is_known_np_motif("[R]OCO") && !is_decoration_motif("[R]OCO"),
        "[R]OCO must not be double-counted as decoration"
    );

    let desc = RdkitDescriptors::default();
    let ctx = DatasetMotifContext::default();
    let core_only = assess_np_evidence(&EvidenceInputs {
        descriptors: &desc,
        motif_hits: &[motif_hit("[R]OCO[R]", SourceClass::Natural, "plants")],
        stereo_tags: &[],
        np_score: Some(NpScore {
            score: 2.3,
            confidence: 0.9,
        }),
        dataset_context: &ctx,
        lotus_scaffolds: &[],
        lotus_stereo_mismatch: false,
    });
    assert_eq!(core_only.motif_context, MotifContext::ErtlCore);
    let ertl_np = assess_np_evidence(&EvidenceInputs {
        descriptors: &desc,
        motif_hits: &[
            motif_hit("[R]OCO[R]", SourceClass::Natural, "plants"),
            motif_hit("C1CO1", SourceClass::Natural, "fungi"),
            motif_hit("O[Cal]", SourceClass::Natural, ""),
        ],
        stereo_tags: &[],
        np_score: Some(NpScore {
            score: 2.3,
            confidence: 0.9,
        }),
        dataset_context: &ctx,
        lotus_scaffolds: &[],
        lotus_stereo_mismatch: false,
    });
    assert_eq!(ertl_np.motif_context, MotifContext::ErtlCoreWithSupport);

    let counts = crate::evidence::chemist::count_evidence(&[
        motif_hit("[Nar]", SourceClass::Synthetic, ""),
        motif_hit("[R]Cl", SourceClass::Synthetic, ""),
    ]);
    assert_eq!(
        counts.np_core, 0,
        "synthetic [Nar] must not increment np_core"
    );
    assert_eq!(counts.synthetic, 2);

    let stereo_mismatch = assess_np_evidence(&EvidenceInputs {
        descriptors: &desc,
        motif_hits: &[],
        stereo_tags: &[],
        np_score: None,
        dataset_context: &ctx,
        lotus_scaffolds: &[],
        lotus_stereo_mismatch: true,
    });
    assert!(
        stereo_mismatch
            .evidence_notes
            .iter()
            .any(|n| n.contains("connectivity-only (14-char InChIKey)")),
        "missing stereoisomer mismatch note: {:?}",
        stereo_mismatch.evidence_notes
    );
}

#[test]
fn confidence_and_chemist_check_thresholds_enforce_exact_boundaries() {
    let desc = RdkitDescriptors::default();
    let ctx = DatasetMotifContext {
        motif_counts: std::iter::once(("common".to_string(), 3)).collect(),
        common_threshold: 2,
    };
    let check_conf = |conf: f64| {
        assess_np_evidence(&EvidenceInputs {
            descriptors: &desc,
            motif_hits: &[],
            stereo_tags: &[],
            np_score: Some(NpScore {
                score: 0.5,
                confidence: conf,
            }),
            dataset_context: &ctx,
            lotus_scaffolds: &[],
            lotus_stereo_mismatch: false,
        })
        .evidence_notes
        .iter()
        .any(|n| n.contains("Low model coverage"))
    };
    assert!(!check_conf(0.50), "50% exact confidence is sufficient");
    assert!(check_conf(0.49), "49% triggers low coverage");

    // Ertl score boundaries for run_checks (`>= 1.0` Pass, `>= 0.0` Warn, `< 0.0` Fail).
    for (score, expected) in [
        (1.0, CheckStatus::Pass),
        (0.0, CheckStatus::Warn),
        (-0.01, CheckStatus::Fail),
    ] {
        let mut r = MoleculeRow {
            np_score: Some(NpScore {
                score,
                confidence: 0.9,
            }),
            ..MoleculeRow::default()
        };
        r.lotus_taxa.push("T".to_string());
        assert_eq!(
            run_checks(&r).first().map(|c| c.status),
            Some(expected),
            "score={score}"
        );
    }

    let shared_hit = [motif_hit("common", SourceClass::Unknown, "")];
    let shared_ctx = assess_np_evidence(&EvidenceInputs {
        descriptors: &desc,
        motif_hits: &shared_hit,
        stereo_tags: &[],
        np_score: None,
        dataset_context: &ctx,
        lotus_scaffolds: &[],
        lotus_stereo_mismatch: false,
    });
    assert!(
        shared_ctx
            .evidence_notes
            .iter()
            .any(|n| n.contains("shared with dataset")),
        "missing shared motif note: {:?}",
        shared_ctx.evidence_notes
    );
    assert_eq!(shared_ctx.motif_context, MotifContext::NoneDetected);
}

#[test]
fn ring_closure_digits_and_motif_context_table_classify_accurately() {
    use crate::evidence::chemist::count_evidence;
    type ContextCase<'a> = (&'a [(&'a str, SourceClass, &'a str)], MotifContext);

    // Ring closure digit subtraction vs division: `"C1C9"` has digits 1 and 9 (not a closed ring!).
    assert!(!is_known_np_motif("C1C9"));
    assert!(is_known_np_motif("C9CC9"));
    assert!(is_scaffold_motif("my-ring"));
    assert!(is_scaffold_motif("cyclohexane"));

    let desc = RdkitDescriptors::default();
    let ctx = DatasetMotifContext::default();
    let cases: &[ContextCase<'_>] = &[
        (
            &[
                ("cyclohexane", SourceClass::Natural, "plants"),
                ("m", SourceClass::Synthetic, ""),
            ],
            MotifContext::KingdomEnrichedStructural,
        ),
        (
            &[
                ("cyclohexane", SourceClass::Natural, ""),
                ("m", SourceClass::Synthetic, ""),
            ],
            MotifContext::NaturalStructural,
        ),
        (
            &[("cyclohexane", SourceClass::Synthetic, "")],
            MotifContext::StructuralSupport,
        ),
        (
            &[("x", SourceClass::Natural, "")],
            MotifContext::NaturalLeaning,
        ),
        (
            &[("alcohol", SourceClass::Unknown, "")],
            MotifContext::DecorationOnly,
        ),
    ];
    for (spec, expected_ctx) in cases {
        let hits: Vec<_> = spec.iter().map(|(l, s, k)| motif_hit(l, *s, k)).collect();
        let ev = assess_np_evidence(&EvidenceInputs {
            descriptors: &desc,
            motif_hits: &hits,
            stereo_tags: &[],
            np_score: None,
            dataset_context: &ctx,
            lotus_scaffolds: &[],
            lotus_stereo_mismatch: false,
        });
        assert_eq!(ev.motif_context, *expected_ctx, "case={spec:?}");
    }
    assert_eq!(count_evidence(&[]).natural, 0);

    let mut mismatch_row = MoleculeRow {
        lotus_taxa: vec!["Coffea arabica".to_string()],
        lotus_stereo_mismatch: true,
        ..MoleculeRow::default()
    };
    let mismatch_checks = run_checks(&mismatch_row);
    assert_eq!(
        mismatch_checks.get(2).map(|c| c.status),
        Some(CheckStatus::Warn),
        "connectivity-only LOTUS match must warn rather than pass"
    );
    mismatch_row.lotus_stereo_mismatch = false;
    assert_eq!(
        run_checks(&mismatch_row).get(2).map(|c| c.status),
        Some(CheckStatus::Pass)
    );
    assert!(
        !is_known_np_motif("1,1-difluoro"),
        "digits not attached to SMILES ring atoms must not trigger ring-closure heuristics"
    );

    let mixed_hits = vec![
        motif_hit("indole", SourceClass::Synthetic, ""),
        motif_hit("chromone", SourceClass::Synthetic, ""),
        motif_hit("coumarin", SourceClass::Synthetic, ""),
        motif_hit("steroid", SourceClass::Natural, "plants"),
    ];
    let mixed_ev = assess_np_evidence(&EvidenceInputs {
        descriptors: &desc,
        motif_hits: &mixed_hits,
        stereo_tags: &[],
        np_score: None,
        dataset_context: &ctx,
        lotus_scaffolds: &[],
        lotus_stereo_mismatch: false,
    });
    assert!(
        mixed_ev
            .evidence_notes
            .iter()
            .any(|n| n == "1 Ertl-style NP motif(s): steroid"),
        "synthetic motifs must not appear in Ertl NP motif notes: {:?}",
        mixed_ev.evidence_notes
    );
}
