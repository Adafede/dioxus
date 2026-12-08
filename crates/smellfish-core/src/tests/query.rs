// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::query::{LotusDialect, build_lotus_query, build_pubchem_sparql, escape_sparql_literal};

fn keys(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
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
    assert_eq!(
        wdqs.matches("VALUES ?inchikey").count(),
        1,
        "WDQS query must have one VALUES clause: {wdqs}"
    );
    assert!(
        wdqs.contains("wdt:P3364")
            && wdqs.contains("wdt:P6185")
            && wdqs.contains("wdt:P279")
            && wdqs.contains("xsd:boolean"),
        "WDQS query must include structure relation paths and xsd:boolean: {wdqs}"
    );
    assert!(
        !wdqs.contains("?prefix_inchikey") && !wdqs.contains("UNION"),
        "WDQS query must omit QLever prefix UNION branches: {wdqs}"
    );
    assert!(
        wdqs.contains("OPTIONAL") && wdqs.contains("wdt:P703"),
        "wdqs missing OPTIONAL wdt:P703"
    );
    for col in [
        "?inchikey",
        "?related_item",
        "?source_taxon",
        "?matched_inchikey",
    ] {
        assert!(wdqs.contains(col), "wdqs missing {col}");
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
fn qlever_lotus_query_uses_deduplicated_literal_prefixes_and_tautomer_lookup() {
    let qlever = build_lotus_query(
        &keys(&[
            "RYYVLZVUVIJVGH-UHFFFAOYSA-N",
            "RYYVLZVUVIJVGH-XXXXXXXXXX-N",
            "BSYNRYMUTXBXSQ-UHFFFAOYSA-N",
        ]),
        LotusDialect::Qlever,
    );
    assert_eq!(
        qlever.matches("UNION").count(),
        2,
        "QLever query must deduplicate stereoisomers sharing a 14-char prefix into 2 UNION branches:\n{qlever}"
    );
    assert!(
        qlever.contains("?item wdt:P6185 ?related_item"),
        "QLever query must retain direct tautomer lookup:\n{qlever}"
    );
    assert!(
        !qlever.contains("wdt:P279")
            && !qlever.contains("wdt:P3364")
            && !qlever.contains("PREFIX xsd:")
            && !qlever.contains("STRSTARTS(?prefix_inchikey, ?connectivity)"),
        "QLever query must omit redundant P279/P3364 closures, xsd prefix, and ?connectivity scans:\n{qlever}"
    );
    let union_pos = qlever.find("UNION").unwrap_or(0);
    let values_pos = qlever.find("VALUES ?inchikey").unwrap_or(usize::MAX);
    let p235_pos = qlever
        .find("?item wdt:P235 ?inchikey")
        .unwrap_or(usize::MAX);
    let first_branch_open = qlever
        .find("SELECT DISTINCT ?inchikey ?related_item ?matched_inchikey WHERE {")
        .and_then(|start| qlever[start..].find("{\n").map(|rel| start + rel))
        .unwrap_or(usize::MAX);
    assert!(
        first_branch_open < values_pos && values_pos < p235_pos && p235_pos < union_pos,
        "VALUES and exact P235 triple must stay inside first UNION branch:\n{qlever}"
    );
    for expected in [
        r#"FILTER(STRSTARTS(?prefix_inchikey, "RYYVLZVUVIJVGH"))"#,
        r#"BIND("RYYVLZVUVIJVGH-UHFFFAOYSA-N" AS ?inchikey)"#,
        r#"FILTER(STRSTARTS(?prefix_inchikey, "BSYNRYMUTXBXSQ"))"#,
        r#"BIND("BSYNRYMUTXBXSQ-UHFFFAOYSA-N" AS ?inchikey)"#,
    ] {
        let pos = qlever.find(expected).unwrap_or(0);
        assert!(
            pos > union_pos,
            "missing literal prefix clause {expected} after UNION:\n{qlever}"
        );
    }

    let escaped = build_lotus_query(
        &keys(&[r#"ABCD"EFGH\IJKL-MNOPQRSTUV-N"#]),
        LotusDialect::Qlever,
    );
    assert!(
        escaped.contains(r#"FILTER(STRSTARTS(?prefix_inchikey, "ABCD\"EFGH\\IJKL"))"#)
            && escaped.contains(r#"BIND("ABCD\"EFGH\\IJKL-MNOPQRSTUV-N" AS ?inchikey)"#),
        "QLever prefix and BIND literals must escape quotes and backslashes:\n{escaped}"
    );
    assert!(
        qlever.contains("OPTIONAL") && qlever.contains("wdt:P703"),
        "qlever missing OPTIONAL wdt:P703"
    );
    for col in [
        "?inchikey",
        "?related_item",
        "?source_taxon",
        "?matched_inchikey",
    ] {
        assert!(qlever.contains(col), "qlever missing {col}");
    }
}
