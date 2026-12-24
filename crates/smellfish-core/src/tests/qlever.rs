// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::model::{CheckStatus, MoleculeRow, RawRow, parse_rdkit_inspect_json};
use crate::pipeline::{RowInspection, finalize_pass2, prepare_pass1};
use crate::qlever::enrich_sources;
use crate::sparql::{QLEVER_PUBCHEM, QLEVER_WIKIDATA, WDQS_WIKIDATA};
use futures_executor::block_on;
use lotus_search::testing::Scripted;

const LOTUS_BINDINGS: &str = r#"{
  "results": {
    "bindings": [
      {
        "inchikey": {"value": "RYYVLZVUVIJVGH-UHFFFAOYSA-N"},
        "related_item": {"value": "http://www.wikidata.org/entity/Q60235"},
        "source_taxon": {"value": "Coffea arabica"},
        "matched_inchikey": {"value": "RYYVLZVUVIJVGH-UHFFFAOYSA-N"}
      },
      {
        "inchikey": {"value": "RYYVLZVUVIJVGH-UHFFFAOYSA-N"},
        "related_item": {"value": "http://www.wikidata.org/entity/Q999999"}
      }
    ]
  }
}"#;
const PUBCHEM_BINDINGS: &str = r#"{
  "results": {
    "bindings": [
      {
        "inchikey": {"value": "RYYVLZVUVIJVGH-UHFFFAOYSA-N"},
        "related_cid": {"value": "2519"}
      }
    ]
  }
}"#;

#[test]
fn enrich_sources_parses_qlever_and_pubchem_hits() {
    let http = Scripted::new(vec![(200, LOTUS_BINDINGS), (200, PUBCHEM_BINDINGS)]);
    let mut statuses = Vec::new();
    let outcome = block_on(enrich_sources(
        &http,
        &["RYYVLZVUVIJVGH-UHFFFAOYSA-N".to_string()],
        |msg| statuses.push(msg.to_string()),
    ));

    assert!(
        outcome.warnings.is_empty(),
        "warnings: {:?}",
        outcome.warnings
    );
    assert_eq!(
        outcome.endpoints.len(),
        2,
        "must report LOTUS and PubChem endpoints without extra ASK probes"
    );
    assert!(
        outcome.endpoints.iter().all(|ep| ep.reachable),
        "all endpoints should be marked reachable: {:?}",
        outcome.endpoints
    );
    assert_eq!(
        outcome.endpoints.first().map(|ep| ep.endpoint.as_str()),
        Some(QLEVER_WIKIDATA),
        "LOTUS primary endpoint must be QLever Wikidata"
    );
    assert_eq!(
        outcome.endpoints.get(1).map(|ep| ep.endpoint.as_str()),
        Some(QLEVER_PUBCHEM),
        "PubChem endpoint must be QLever PubChem"
    );
    assert_eq!(
        http.endpoints(),
        [QLEVER_WIKIDATA, QLEVER_PUBCHEM],
        "happy path must query QLever Wikidata and PubChem sequentially without ASK probes or WDQS"
    );

    let lotus = outcome
        .enrichment
        .lotus
        .as_ref()
        .and_then(|m| m.get("RYYVLZVUVIJVGH"));
    assert!(
        lotus.is_some(),
        "LOTUS connectivity key should be populated"
    );
    if let Some(summary) = lotus {
        assert!(
            summary.taxa.contains("Coffea arabica"),
            "LOTUS taxa should include Coffea arabica"
        );
        assert!(
            summary.compounds.contains("Q60235"),
            "LOTUS compounds should include Q60235"
        );
        assert!(
            summary.compounds.contains("Q999999"),
            "LOTUS compounds should include Q999999"
        );
        assert!(
            summary.compounds_with_taxa.contains("Q60235"),
            "Q60235 has a source taxon"
        );
        assert!(
            !summary.compounds_with_taxa.contains("Q999999"),
            "Q999999 has no source taxon"
        );
        assert!(
            summary
                .matched_inchikeys
                .contains_key("RYYVLZVUVIJVGH-UHFFFAOYSA-N"),
            "matched_inchikeys should record the returned InChIKey"
        );
    }

    let pubchem = outcome
        .enrichment
        .pubchem
        .as_ref()
        .and_then(|m| m.get("RYYVLZVUVIJVGH"));
    assert!(
        pubchem.is_some_and(|s| s.cids.contains("2519")),
        "PubChem CID 2519 should be populated"
    );
    assert_ne!(
        statuses,
        [] as [std::string::String; 0],
        "status callback should receive progress updates"
    );
}

#[test]
fn enrich_sources_falls_back_to_wdqs_when_qlever_fails_and_reports_unreachable_pubchem() {
    let http = Scripted::new(vec![
        (429, "{\n  \"exception\": \"Operation timed out\"\n}"),
        (200, LOTUS_BINDINGS),
        (404, "missing pubchem"),
    ]);
    let outcome = block_on(enrich_sources(
        &http,
        &["RYYVLZVUVIJVGH-UHFFFAOYSA-N".to_string()],
        |_| {},
    ));

    assert_eq!(
        outcome.endpoints.first().map(|ep| ep.endpoint.as_str()),
        Some(WDQS_WIKIDATA),
        "LOTUS endpoint should report WDQS fallback URL"
    );
    assert!(
        outcome.endpoints.first().is_some_and(|ep| ep.reachable),
        "LOTUS should be marked reachable after WDQS fallback succeeds"
    );
    assert_eq!(
        outcome.endpoints.first().map(|ep| ep.detail.as_str()),
        Some("online (WDQS fallback)"),
        "LOTUS detail should indicate WDQS fallback"
    );
    assert!(
        outcome.endpoints.get(1).is_some_and(|ep| !ep.reachable),
        "PubChem must be marked unreachable when its query fails"
    );
    assert_eq!(
        http.endpoints(),
        [QLEVER_WIKIDATA, WDQS_WIKIDATA, QLEVER_PUBCHEM],
        "QLever 429 timeout must fall back immediately to WDQS without retry"
    );
    assert!(
        outcome
            .warnings
            .iter()
            .any(|w| w.contains("switched to WDQS fallback")),
        "warnings: {:?}",
        outcome.warnings
    );
    assert!(
        outcome
            .warnings
            .iter()
            .any(|w| w.contains("PubChem search failed")),
        "warnings: {:?}",
        outcome.warnings
    );
    assert!(
        outcome.enrichment.pubchem.is_none(),
        "unreachable PubChem must yield empty PubChem map"
    );
}

#[test]
fn enrich_sources_reports_qlever_client_budget_429_as_http_not_30s_timeout() {
    let http = Scripted::new(vec![
        (
            429,
            r#"{"exception":"The query was rejected because the queries from auto-ab0a1bf4 have used up their budget of 600s of query time per 3600s"}"#,
        ),
        (200, LOTUS_BINDINGS),
        (200, PUBCHEM_BINDINGS),
    ]);
    let outcome = block_on(enrich_sources(
        &http,
        &["RYYVLZVUVIJVGH-UHFFFAOYSA-N".to_string()],
        |_| {},
    ));

    assert_eq!(
        http.endpoints(),
        [QLEVER_WIKIDATA, WDQS_WIKIDATA, QLEVER_PUBCHEM],
        "QLever client budget 429 must fall back immediately to WDQS without retrying QLever"
    );
    assert!(
        outcome
            .warnings
            .iter()
            .any(|w| w.contains("switched to WDQS fallback")
                && w.contains("HTTP 429")
                && !w.contains("time limit (30s)")),
        "client-budget 429 warning must report HTTP 429 rather than 30s timeout: {:?}",
        outcome.warnings
    );
    assert!(
        outcome
            .enrichment
            .lotus
            .as_ref()
            .is_some_and(|m| m.contains_key("RYYVLZVUVIJVGH")),
        "LOTUS data should be populated from WDQS fallback"
    );
    assert!(
        outcome
            .enrichment
            .pubchem
            .as_ref()
            .is_some_and(|m| m.contains_key("RYYVLZVUVIJVGH")),
        "PubChem data should still be populated"
    );
}

#[test]
fn enrich_sources_records_warning_when_both_lotus_endpoints_fail() {
    let http = Scripted::new(vec![
        (429, r#"{"exception":"Operation timed out"}"#),
        (400, "wdqs bad"),
        (200, r#"{"results":{"bindings":[]}}"#),
    ]);
    let outcome = block_on(enrich_sources(
        &http,
        &["RYYVLZVUVIJVGH-UHFFFAOYSA-N".to_string()],
        |_| {},
    ));

    assert!(
        outcome.endpoints.first().is_some_and(|ep| !ep.reachable),
        "LOTUS must be marked unreachable when both QLever and WDQS fail"
    );
    assert!(
        outcome
            .endpoints
            .first()
            .is_some_and(|ep| ep.detail.contains("QLever:") && ep.detail.contains("WDQS:")),
        "LOTUS failure detail must include both QLever and WDQS reasons: {:?}",
        outcome.endpoints.first()
    );
    assert!(
        outcome
            .warnings
            .iter()
            .any(|w| w.contains("LOTUS WDQS also failed")),
        "warnings: {:?}",
        outcome.warnings
    );
}

#[test]
fn enrich_sources_short_circuits_empty_inchikeys_and_validates_qids_cids() {
    let empty_http = Scripted::new(vec![]);
    let empty_outcome = block_on(enrich_sources(&empty_http, &[], |_| {}));
    assert_eq!(empty_http.call_count(), 0, "empty batch must skip network");
    assert_eq!(empty_outcome.endpoints.len(), 0, "no endpoints queried");
    assert_eq!(
        empty_outcome.warnings.len(),
        0,
        "no warnings on empty batch"
    );

    let http = Scripted::new(vec![
        (
            200,
            r#"{"results":{"bindings":[
              {"inchikey":{"value":"RYYVLZVUVIJVGH-UHFFFAOYSA-N"},"related_item":{"value":"https://www.wikidata.org/entity/Q60235"},"source_taxon":{"value":"Coffea arabica"}},
              {"inchikey":{"value":"RYYVLZVUVIJVGH-UHFFFAOYSA-N"},"related_item":{"value":"https://www.wikidata.org/entity/Q"}},
              {"inchikey":{"value":"RYYVLZVUVIJVGH-UHFFFAOYSA-N"},"related_item":{"value":"https://www.wikidata.org/entity/not_a_qid"}}
            ]}}"#,
        ),
        (
            200,
            r#"{"results":{"bindings":[
              {"inchikey":{"value":"RYYVLZVUVIJVGH-UHFFFAOYSA-N"},"related_cid":{"value":"2519"}},
              {"inchikey":{"value":"RYYVLZVUVIJVGH-UHFFFAOYSA-N"},"related_cid":{"value":"bad_cid"}}
            ]}}"#,
        ),
    ]);
    let outcome = block_on(enrich_sources(
        &http,
        &["RYYVLZVUVIJVGH-UHFFFAOYSA-N".to_string()],
        |_| {},
    ));
    let lotus = outcome
        .enrichment
        .lotus
        .as_ref()
        .and_then(|m| m.get("RYYVLZVUVIJVGH"));
    assert!(lotus.is_some_and(|s| s.compounds.contains("Q60235")
        && !s.compounds.contains("Q")
        && !s.compounds.contains("not_a_qid")));
    let pubchem = outcome
        .enrichment
        .pubchem
        .as_ref()
        .and_then(|m| m.get("RYYVLZVUVIJVGH"));
    assert!(pubchem.is_some_and(|s| s.cids.contains("2519") && !s.cids.contains("bad_cid")));
}

/// Screens one molecule with `inchikey` against scripted endpoint answers.
fn screen(inchikey: &str, answers: Vec<(u16, &'static str)>) -> MoleculeRow {
    let inspect = parse_rdkit_inspect_json(&format!(
        r#"{{"inchikey":"{inchikey}","np_score":2.0,"np_confidence":0.9,"np_probability":0.9}}"#
    ))
    .unwrap_or_else(|err| unreachable!("valid JSON: {err}"));
    let batch = prepare_pass1(vec![RowInspection {
        raw: RawRow {
            index: 1,
            label: "x".to_string(),
            smiles: "C".to_string(),
        },
        outcome: Ok(inspect),
    }]);
    let http = Scripted::new(answers);
    let enrichment = block_on(enrich_sources(&http, &batch.unique_inchikeys, |_| {}));
    finalize_pass2(batch, enrichment).rows.remove(0)
}

fn database_check(row: &MoleculeRow) -> Option<(CheckStatus, &str)> {
    row.chemist_checks
        .iter()
        .find(|c| c.name == "Database")
        .map(|c| (c.status, c.detail.as_str()))
}

#[test]
fn a_failed_lookup_is_not_reported_as_absence() {
    const KEY: &str = "RYYVLZVUVIJVGH-UHFFFAOYSA-N";
    const NONE: &str = r#"{"results":{"bindings":[]}}"#;
    const CID: &str = r#"{"results":{"bindings":[{"inchikey":{"value":"RYYVLZVUVIJVGH-UHFFFAOYSA-N"},"related_cid":{"value":"2519"}}]}}"#;

    let absent = screen(KEY, vec![(200, NONE), (200, NONE)]);
    assert_eq!(
        database_check(&absent),
        Some((CheckStatus::Fail, "Not in LOTUS or PubChem"))
    );
    assert!(absent.verdict.message.contains("no organism record"));

    let lotus_down = screen(KEY, vec![(400, "bad"), (400, "bad"), (200, NONE)]);
    assert_eq!(
        database_check(&lotus_down),
        Some((CheckStatus::Warn, "Not in PubChem, LOTUS not checked"))
    );
    assert!(
        lotus_down.verdict.message.contains("LOTUS not checked"),
        "{}",
        lotus_down.verdict
    );

    let pubchem_down = screen(KEY, vec![(200, NONE), (400, "bad")]);
    assert_eq!(
        database_check(&pubchem_down),
        Some((CheckStatus::Warn, "Not in LOTUS, PubChem not checked"))
    );

    for (answers, detail) in [
        (vec![(200, NONE), (200, CID)], "PubChem only"),
        (
            vec![(400, "bad"), (400, "bad"), (200, CID)],
            "In PubChem, LOTUS not checked",
        ),
    ] {
        assert_eq!(
            database_check(&screen(KEY, answers)),
            Some((CheckStatus::Warn, detail))
        );
    }

    let no_key = screen("", vec![]);
    assert_eq!(
        database_check(&no_key),
        Some((CheckStatus::Warn, "LOTUS and PubChem not checked"))
    );
}

#[test]
fn an_exact_match_lists_its_own_taxa_and_compounds_only() {
    let row = screen(
        "RYYVLZVUVIJVGH-UHFFFAOYSA-N",
        vec![
            (
                200,
                r#"{"results":{"bindings":[
                  {"inchikey":{"value":"RYYVLZVUVIJVGH-UHFFFAOYSA-N"},"matched_inchikey":{"value":"RYYVLZVUVIJVGH-UHFFFAOYSA-N"},"related_item":{"value":"http://www.wikidata.org/entity/Q1"},"source_taxon":{"value":"Coffea arabica"}},
                  {"inchikey":{"value":"RYYVLZVUVIJVGH-UHFFFAOYSA-N"},"matched_inchikey":{"value":"RYYVLZVUVIJVGH-OTHERISOME-N"},"related_item":{"value":"http://www.wikidata.org/entity/Q2"},"source_taxon":{"value":"Bacillus"}}
                ]}}"#,
            ),
            (200, r#"{"results":{"bindings":[]}}"#),
        ],
    );
    assert!(!row.lotus_stereo_mismatch, "the exact structure matched");
    assert_eq!(row.lotus_taxa, ["Coffea arabica"]);
    let qids: Vec<&str> = row.lotus_compounds.iter().map(|c| c.qid.as_str()).collect();
    assert_eq!(qids, ["Q1"]);
}
