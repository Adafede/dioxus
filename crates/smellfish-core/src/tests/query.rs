// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::query::{LotusDialect, build_lotus_query, build_pubchem_sparql, escape_sparql_literal};

fn keys(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

const GOLDEN_KEYS: [&str; 3] = [
    "RYYVLZVUVIJVGH-UHFFFAOYSA-N",
    "RYYVLZVUVIJVGH-XXXXXXXXXX-N",
    "BSYNRYMUTXBXSQ-UHFFFAOYSA-N",
];

/// The exact query text is reviewed as a file: a change to it changes which
/// compounds count as known natural products.
#[test]
fn lotus_queries_match_their_golden_files() {
    for (dialect, golden) in [
        (LotusDialect::Qlever, include_str!("golden/lotus_qlever.rq")),
        (LotusDialect::Wdqs, include_str!("golden/lotus_wdqs.rq")),
    ] {
        let query = build_lotus_query(&keys(&GOLDEN_KEYS), dialect);
        if std::env::var_os("SMELLFISH_WRITE_GOLDEN").is_some() {
            let name = match dialect {
                LotusDialect::Qlever => "lotus_qlever.rq",
                LotusDialect::Wdqs => "lotus_wdqs.rq",
            };
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tests/golden/");
            std::fs::write(format!("{path}{name}"), &query)
                .unwrap_or_else(|err| unreachable!("write golden: {err}"));
            continue;
        }
        assert_eq!(query, golden.trim_end_matches('\n'), "{dialect:?}");
    }
}

#[test]
fn both_dialects_require_a_referenced_non_deprecated_occurrence() {
    for dialect in [LotusDialect::Qlever, LotusDialect::Wdqs] {
        let query = build_lotus_query(&keys(&GOLDEN_KEYS), dialect);
        let occurrence = query
            .find("OPTIONAL {\n    ?related_item p:P703")
            .unwrap_or_else(|| unreachable!("{dialect:?} has no occurrence block:\n{query}"));
        let block = &query[occurrence..];
        for required in [
            "prov:wasDerivedFrom ?reference",
            "?reference pr:P248 ?source",
            "FILTER(?rank != wikibase:DeprecatedRank)",
            "?taxon wdt:P225 ?source_taxon",
        ] {
            assert!(
                block.contains(required),
                "{dialect:?} lacks {required}:\n{query}"
            );
        }
        assert!(
            !query.contains("wdt:P703"),
            "{dialect:?} reads unreferenced P703:\n{query}"
        );
    }
}

#[test]
fn escapes_sparql_literals_in_correct_order() {
    assert_eq!(
        escape_sparql_literal("ABCDEFGHIJKLMN-abcdefghij-1"),
        "ABCDEFGHIJKLMN-abcdefghij-1"
    );
    assert_eq!(escape_sparql_literal(r#"a"b"#), r#"a\"b"#);
    assert_eq!(escape_sparql_literal(r"a\b"), r"a\\b");
    assert_eq!(escape_sparql_literal(r#"a\"b"#), r#"a\\\"b"#);
    assert_eq!(escape_sparql_literal("a\nb\rc\td"), r"a\nb\rc\td");
    assert_eq!(
        escape_sparql_literal("a\0b\x1bc"),
        "abc",
        "non-whitespace ASCII control chars must be stripped from SPARQL literals"
    );
}

#[test]
fn empty_batches_produce_syntactically_valid_empty_queries() {
    for batch in [keys(&[]), keys(&["", ""])] {
        let pubchem = build_pubchem_sparql(&batch);
        assert!(
            pubchem.contains("WHERE {}") && pubchem.contains("# empty"),
            "{pubchem}"
        );
        assert!(!pubchem.contains("VALUES ?inchikey {"), "{pubchem}");

        let wdqs = build_lotus_query(&batch, LotusDialect::Wdqs);
        assert!(
            wdqs.contains("WHERE {}") && wdqs.contains("# empty"),
            "{wdqs}"
        );
        assert!(!wdqs.contains("VALUES ?inchikey {"), "{wdqs}");

        let qlever = build_lotus_query(&batch, LotusDialect::Qlever);
        assert!(
            qlever.contains("WHERE {}") && qlever.contains("# empty"),
            "{qlever}"
        );
        assert!(!qlever.contains("VALUES ?inchikey {"), "{qlever}");
    }
}

#[test]
fn formats_values_clause_escapes_quotes_and_selects_expected_columns() {
    let wdqs = build_lotus_query(&keys(&["K1", "", "K2", r#"a"b"#]), LotusDialect::Wdqs);
    assert!(
        wdqs.contains(r#"VALUES ?inchikey { "K1" "K2" "a\"b" }"#),
        "{wdqs}"
    );
    for dialect in [LotusDialect::Qlever, LotusDialect::Wdqs] {
        let query = build_lotus_query(&keys(&["K1"]), dialect);
        assert!(
            query.contains(
                "SELECT DISTINCT ?inchikey ?related_item ?source_taxon ?matched_inchikey"
            ),
            "{query}"
        );
    }

    let pubchem = build_pubchem_sparql(&keys(&["RYYVLZVUVIJVGH-UHFFFAOYSA-N"]));
    assert!(
        pubchem.contains("SELECT DISTINCT ?inchikey ?related_cid"),
        "{pubchem}"
    );
    assert!(
        pubchem.contains("CHEMINF_000461"),
        "PubChem query must include stereoisomers (CHEMINF_000461): {pubchem}"
    );
    assert!(
        !pubchem.contains("CHEMINF_000462"),
        "PubChem query must not include isotopologue/connectivity flooding (CHEMINF_000462): {pubchem}"
    );
}

#[test]
fn qlever_prefix_branches_are_deduplicated_and_escaped() {
    let qlever = build_lotus_query(&keys(&GOLDEN_KEYS), LotusDialect::Qlever);
    assert_eq!(
        qlever.matches("UNION").count(),
        2,
        "stereoisomers sharing a 14-char prefix must share one UNION branch:\n{qlever}"
    );
    let escaped = build_lotus_query(
        &keys(&[r#"ABCD"EFGH\IJKL-MNOPQRSTUV-N"#]),
        LotusDialect::Qlever,
    );
    assert!(
        escaped.contains(r#"FILTER(STRSTARTS(?matched_inchikey, "ABCD\"EFGH\\IJKL"))"#)
            && escaped.contains(r#"BIND("ABCD\"EFGH\\IJKL-MNOPQRSTUV-N" AS ?inchikey)"#),
        "QLever prefix and BIND literals must escape quotes and backslashes:\n{escaped}"
    );
}
