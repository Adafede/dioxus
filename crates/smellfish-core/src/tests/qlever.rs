// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::qlever::enrich_sources;
use crate::sparql::{QLEVER_PUBCHEM, QLEVER_WIKIDATA, WDQS_WIKIDATA};
use futures_executor::block_on;
use lotus_search::testing::Scripted;

const ASK_OK: &str = r#"{"boolean":true}"#;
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
    let http = Scripted::new(vec![
        (200, ASK_OK),
        (200, ASK_OK),
        (200, LOTUS_BINDINGS),
        (200, PUBCHEM_BINDINGS),
    ]);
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
        3,
        "must report LOTUS, QLever Wikidata probe, and PubChem probe"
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
        http.endpoints(),
        [
            QLEVER_WIKIDATA,
            QLEVER_PUBCHEM,
            QLEVER_WIKIDATA,
            QLEVER_PUBCHEM
        ],
        "happy path must query QLever Wikidata and PubChem without touching WDQS"
    );

    let lotus = outcome.enrichment.lotus.get("RYYVLZVUVIJVGH");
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
                .contains("RYYVLZVUVIJVGH-UHFFFAOYSA-N"),
            "matched_inchikeys should record the returned InChIKey"
        );
    }

    let pubchem = outcome.enrichment.pubchem.get("RYYVLZVUVIJVGH");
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
        (200, ASK_OK),
        (404, "missing pubchem"),
        (429, "{\n  \"exception\": \"Operation timed out\"\n}"),
        (200, LOTUS_BINDINGS),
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
    assert_eq!(
        http.endpoints(),
        [
            QLEVER_WIKIDATA,
            QLEVER_PUBCHEM,
            QLEVER_WIKIDATA,
            WDQS_WIKIDATA
        ],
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
            .any(|w| w.contains("PubChem endpoint unavailable")),
        "warnings: {:?}",
        outcome.warnings
    );
    assert!(
        outcome.enrichment.pubchem.is_empty(),
        "unreachable PubChem must yield empty PubChem map"
    );
}

#[test]
fn enrich_sources_skips_qlever_lotus_when_probe_fails_and_uses_wdqs_fallback() {
    let http = Scripted::new(vec![
        (400, "qlever down"),
        (200, ASK_OK),
        (200, LOTUS_BINDINGS),
        (200, PUBCHEM_BINDINGS),
    ]);
    let outcome = block_on(enrich_sources(
        &http,
        &["RYYVLZVUVIJVGH-UHFFFAOYSA-N".to_string()],
        |_| {},
    ));

    assert_eq!(
        http.call_count(),
        4,
        "unreachable QLever probe must skip QLever LOTUS query and go straight to WDQS"
    );
    assert_eq!(
        http.endpoints(),
        [
            QLEVER_WIKIDATA,
            QLEVER_PUBCHEM,
            WDQS_WIKIDATA,
            QLEVER_PUBCHEM
        ],
        "probe failure must route LOTUS directly to WDQS fallback"
    );
    assert_eq!(
        outcome.endpoints.first().map(|ep| ep.endpoint.as_str()),
        Some(WDQS_WIKIDATA),
        "LOTUS status should record WDQS fallback endpoint"
    );
    assert!(
        outcome.endpoints.first().is_some_and(|ep| ep.reachable),
        "LOTUS should be reachable via WDQS fallback"
    );
    assert!(
        outcome
            .warnings
            .iter()
            .any(|w| w.contains("QLever Wikidata unavailable, switched to WDQS fallback")),
        "warnings: {:?}",
        outcome.warnings
    );
    assert!(
        outcome.enrichment.lotus.contains_key("RYYVLZVUVIJVGH"),
        "LOTUS data should be populated from WDQS fallback"
    );
    assert!(
        outcome.enrichment.pubchem.contains_key("RYYVLZVUVIJVGH"),
        "PubChem data should still be populated"
    );
}

#[test]
fn enrich_sources_records_warning_when_both_lotus_endpoints_fail() {
    let http = Scripted::new(vec![
        (200, ASK_OK),
        (200, ASK_OK),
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
        (200, ASK_OK),
        (200, ASK_OK),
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
    let lotus = outcome.enrichment.lotus.get("RYYVLZVUVIJVGH");
    assert!(lotus.is_some_and(|s| s.compounds.contains("Q60235")
        && !s.compounds.contains("Q")
        && !s.compounds.contains("not_a_qid")));
    let pubchem = outcome.enrichment.pubchem.get("RYYVLZVUVIJVGH");
    assert!(pubchem.is_some_and(|s| s.cids.contains("2519") && !s.cids.contains("bad_cid")));
}
