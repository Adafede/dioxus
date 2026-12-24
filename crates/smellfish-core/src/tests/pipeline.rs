// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::model::{
    EndpointStatus, Enrichment, EnrichmentOutcome, MotifContext, RawRow, SourceSummary,
    VerdictCategory, parse_bridge_diagnostics_json, parse_rdkit_inspect_json,
};
use crate::pipeline::{RowInspection, finalize_pass2, prepare_pass1};
use std::collections::{BTreeMap, BTreeSet, HashMap};

fn fixture_inspections() -> Vec<RowInspection> {
    let valid_json = r#"{
        "inchikey": "RYYVLZVUVIJVGH-UHFFFAOYSA-N",
        "svg": "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
        "motifs": [
            {"label": "Purine ring", "source_class": "natural", "kingdom": "plants", "kingdoms": ["plants"]},
            {"label": "Shared motif", "source_class": "unknown", "kingdom": "", "kingdoms": []}
        ],
        "descriptors": {"ring_count": 2.0, "aromatic_ring_count": 2.0, "aliphatic_ring_count": 0.0, "fraction_csp3": 0.25},
        "stereo_tags": ["tetrahedral"],
        "np_score": 2.4,
        "np_confidence": 0.9,
        "num_atoms": 14,
        "substituents": ["methyl", "methyl"],
        "lotus_scaffolds": ["c1cnc2[nH]cnc2n1"]
    }"#;
    let Ok(parsed_ok) = parse_rdkit_inspect_json(valid_json) else {
        unreachable!("valid JSON fixture must parse");
    };

    let unsafe_svg_json = r#"{
        "inchikey": "AAAAAAAAAAAAAA-BBBBBBBBBB-N",
        "svg": "<svg onload=\"alert(1)\"></svg>",
        "motifs": [{"label": "Shared motif", "source_class": "unknown", "kingdom": "", "kingdoms": []}],
        "np_score": 0.3,
        "np_confidence": 0.5,
        "num_atoms": 6
    }"#;
    let Ok(parsed_second) = parse_rdkit_inspect_json(unsafe_svg_json) else {
        unreachable!("valid JSON fixture must parse");
    };

    vec![
        RowInspection {
            raw: RawRow {
                index: 1,
                label: "Caffeine".to_string(),
                smiles: "CN1C=NC2=C1C(=O)N(C(=O)N2C)C".to_string(),
            },
            outcome: Ok(parsed_ok),
        },
        RowInspection {
            raw: RawRow {
                index: 2,
                label: "UnsafeSvg".to_string(),
                smiles: "c1ccccc1".to_string(),
            },
            outcome: Ok(parsed_second),
        },
        RowInspection {
            raw: RawRow {
                index: 3,
                label: "BadSmiles".to_string(),
                smiles: "not_smiles".to_string(),
            },
            outcome: Err("parse error".to_string()),
        },
    ]
}

fn fixture_enrichment() -> EnrichmentOutcome {
    let mut lotus_map = HashMap::new();
    lotus_map.insert(
        "RYYVLZVUVIJVGH".to_string(),
        SourceSummary {
            taxa: BTreeSet::from(["Coffea arabica".to_string()]),
            compounds: BTreeSet::from(["Q60235".to_string(), "Q999999".to_string()]),
            cids: BTreeSet::new(),
            compounds_with_taxa: BTreeSet::from(["Q60235".to_string()]),
            matched_inchikeys: BTreeMap::from([(
                "RYYVLZVUVIJVGH-DIFFERENTSA-N".to_string(),
                BTreeSet::new(),
            )]),
            ..SourceSummary::default()
        },
    );
    lotus_map.insert(
        "AAAAAAAAAAAAAA".to_string(),
        SourceSummary {
            taxa: BTreeSet::from(["Bacillus".to_string()]),
            compounds: BTreeSet::new(),
            cids: BTreeSet::new(),
            compounds_with_taxa: BTreeSet::new(),
            matched_inchikeys: BTreeMap::new(),
            ..SourceSummary::default()
        },
    );
    let pubchem_map = HashMap::from([(
        "RYYVLZVUVIJVGH".to_string(),
        SourceSummary {
            cids: BTreeSet::from(["2519".to_string()]),
            ..SourceSummary::default()
        },
    )]);
    EnrichmentOutcome {
        enrichment: Enrichment {
            lotus: Some(lotus_map),
            pubchem: Some(pubchem_map),
        },
        endpoints: vec![EndpointStatus::default()],
        warnings: Vec::new(),
    }
}

#[test]
fn pass1_and_pass2_aggregate_motifs_sanitize_svgs_and_merge_enrichment() {
    let batch = prepare_pass1(fixture_inspections());
    assert_eq!(batch.unique_inchikeys.len(), 2);
    assert_eq!(batch.dataset_context.common_threshold, 2);

    let outcome = finalize_pass2(batch, fixture_enrichment());
    assert_eq!(outcome.unique_inchikeys, 2);
    assert_eq!(outcome.unique_substituents, 1);
    assert_eq!(outcome.rows.len(), 3);

    if let Some(first) = outcome.rows.first() {
        assert_eq!(first.index, 1);
        assert_eq!(first.label, "Caffeine");
        assert_eq!(first.smiles, "CN1C=NC2=C1C(=O)N(C(=O)N2C)C");
        assert_eq!(first.num_atoms, 14);
        assert_eq!(first.stereo_tags, vec!["tetrahedral"]);
        assert_eq!(first.lotus_scaffolds, vec!["c1cnc2[nH]cnc2n1"]);
        assert!(first.descriptors.ring_count.is_some());
        assert_eq!(first.np_score.map(|s| s.score), Some(2.4));
        assert_eq!(first.substituents_counts.get("methyl"), Some(&2));
        assert_eq!(first.pubchem_cids, vec!["2519"]);
        assert!(first.svg.is_some(), "safe SVG should survive ingest");
        // LOTUS matched only a different stereoisomer: a record to verify.
        assert_eq!(first.verdict.category, VerdictCategory::Caution);
        assert!(first.verdict.message.contains("another stereoisomer"));
        assert!(
            first
                .lotus_compounds
                .iter()
                .any(|c| c.qid == "Q60235" && c.has_taxa)
        );
        assert!(
            first
                .lotus_compounds
                .iter()
                .any(|c| c.qid == "Q999999" && !c.has_taxa)
        );
        assert!(
            first
                .evidence_notes
                .iter()
                .any(|n| n.contains("shared with dataset")),
            "notes: {:?}",
            first.evidence_notes
        );
        assert!(
            first.lotus_stereo_mismatch,
            "different stereoisomer InChIKey must flag lotus_stereo_mismatch"
        );
        assert!(
            first
                .evidence_notes
                .iter()
                .any(|n| n.contains("connectivity-only (14-char InChIKey)")),
            "notes missing stereo mismatch warning: {:?}",
            first.evidence_notes
        );
    }
    if let Some(second) = outcome.rows.get(1) {
        assert_eq!(second.index, 2);
        assert_eq!(second.label, "UnsafeSvg");
        assert_eq!(second.smiles, "c1ccccc1");
        assert!(!second.lotus_stereo_mismatch);
        assert!(
            second.svg.is_none(),
            "unsafe SVG must be stripped during Pass 1"
        );
        assert_eq!(second.motif_context, MotifContext::NoneDetected);
        assert!(!second.motif_context.is_detected());
    }
    if let Some(third) = outcome.rows.get(2) {
        assert_eq!(third.index, 3);
        assert_eq!(third.label, "BadSmiles");
        assert_eq!(third.smiles, "not_smiles");
        assert_eq!(third.np_label, "—");
        assert_eq!(third.error.as_deref(), Some("parse error"));
        assert_eq!(third.verdict.category, VerdictCategory::Neutral);
        assert_eq!(third.verdict.message, "Error: parse error");
    }
}

#[test]
fn prepare_pass1_filters_invalid_inchikeys_and_non_finite_scores() {
    let json = r#"{
        "inchikey": "not-valid-key",
        "np_score": null
    }"#;
    let Ok(parsed) = parse_rdkit_inspect_json(json) else {
        unreachable!("valid JSON fixture must parse");
    };
    let batch = prepare_pass1(vec![RowInspection {
        raw: RawRow {
            index: 1,
            label: "InvalidKey".to_string(),
            smiles: "CC".to_string(),
        },
        outcome: Ok(parsed),
    }]);
    assert_eq!(batch.unique_inchikeys, Vec::<String>::new());
}

#[test]
fn bridge_diagnostics_parses_and_reports_model_load_failure() {
    let clean = parse_bridge_diagnostics_json(r#"{"modelLoaded":true}"#)
        .unwrap_or_else(|err| unreachable!("valid JSON: {err}"));
    assert!(
        clean.into_warnings().is_empty(),
        "no error must emit no warning"
    );

    let broken = parse_bridge_diagnostics_json(r#"{"modelLoadError": "corrupt"}"#)
        .unwrap_or_else(|err| unreachable!("valid JSON: {err}"));
    assert_eq!(
        broken.into_warnings(),
        ["Ertl NP model asset failed to load: corrupt"]
    );
}

#[test]
fn taxa_matched_inchikeys_preserves_stereo_mismatch_when_other_isomer_has_taxa() {
    let inspect = parse_rdkit_inspect_json(r#"{"inchikey":"RYYVLZVUVIJVGH-UHFFFAOYSA-N"}"#)
        .unwrap_or_else(|err| unreachable!("valid JSON: {err}"));
    let batch = prepare_pass1(vec![RowInspection {
        raw: RawRow {
            index: 1,
            label: "IsomerA".to_string(),
            smiles: "CCO".to_string(),
        },
        outcome: Ok(inspect),
    }]);
    let mut lotus = HashMap::new();
    lotus.insert(
        "RYYVLZVUVIJVGH".to_string(),
        SourceSummary {
            taxa: BTreeSet::from(["Coffea arabica".to_string()]),
            compounds: BTreeSet::from(["Q1".to_string(), "Q2".to_string()]),
            compounds_with_taxa: BTreeSet::from(["Q2".to_string()]),
            matched_inchikeys: BTreeMap::from([
                (
                    "RYYVLZVUVIJVGH-UHFFFAOYSA-N".to_string(),
                    BTreeSet::from(["Q1".to_string()]),
                ),
                (
                    "RYYVLZVUVIJVGH-OTHERISOME-N".to_string(),
                    BTreeSet::from(["Q2".to_string()]),
                ),
            ]),
            taxa_matched_inchikeys: BTreeMap::from([(
                "RYYVLZVUVIJVGH-OTHERISOME-N".to_string(),
                BTreeSet::from(["Coffea arabica".to_string()]),
            )]),
            ..SourceSummary::default()
        },
    );
    let outcome = finalize_pass2(
        batch,
        EnrichmentOutcome {
            enrichment: Enrichment {
                lotus: Some(lotus),
                pubchem: Some(HashMap::new()),
            },
            ..EnrichmentOutcome::default()
        },
    );
    assert!(
        outcome
            .rows
            .first()
            .is_some_and(|r| r.lotus_stereo_mismatch),
        "taxa coming solely from another stereoisomer must flag lotus_stereo_mismatch"
    );
}
