// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::SmellfishError;
use crate::csv::{escape_csv, format_csv_rows, parse_csv_rows};
use crate::model::{
    CheckStatus, ChemistCheck, LotusCompound, MoleculeRow, NpScore, RingFamily, Verdict,
    VerdictCategory,
};
use std::collections::BTreeMap;

#[test]
fn detects_smiles_and_label_columns() -> Result<(), SmellfishError> {
    let rows = parse_csv_rows("name,smiles\nalpha,C1CCCCC1\n")?;
    assert_eq!(rows.len(), 1);
    let row = rows.first().ok_or(SmellfishError::NoDataRows)?;
    assert_eq!(row.index, 1);
    assert_eq!(row.label, "alpha");
    assert_eq!(row.smiles, "C1CCCCC1");
    Ok(())
}

#[test]
fn falls_back_to_generated_labels_and_plain_smiles() -> Result<(), SmellfishError> {
    let single = parse_csv_rows("smiles\nCCO\n")?;
    assert_eq!(single.first().map(|r| r.label.as_str()), Some("Molecule 1"));

    let plain = parse_csv_rows("CCO\nC1CCCCC1\n")?;
    assert_eq!(plain.len(), 2);
    assert_eq!(plain.first().map(|r| r.smiles.as_str()), Some("CCO"));
    assert_eq!(plain.get(1).map(|r| r.smiles.as_str()), Some("C1CCCCC1"));
    Ok(())
}

#[test]
fn parses_quoted_fields_bom_and_multiline_cells() -> Result<(), SmellfishError> {
    let rows = parse_csv_rows("name,smiles\r\n\"alpha, \"\"1\"\"\",C1CCCCC1\r\n")?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.first().map(|r| r.label.as_str()), Some("alpha, \"1\""));

    let bom = parse_csv_rows("\u{feff}>smiles,name\nCCO,\"Line 1\nLine 2\"\n")?;
    assert_eq!(bom.first().map(|r| r.smiles.as_str()), Some("CCO"));
    assert_eq!(
        bom.first().map(|r| r.label.as_str()),
        Some("Line 1\nLine 2")
    );
    Ok(())
}

#[test]
fn rejects_empty_header_only_and_unterminated_quote() {
    assert!(matches!(
        parse_csv_rows("   \n\t "),
        Err(SmellfishError::EmptyInput)
    ));
    assert!(matches!(
        parse_csv_rows("name,smiles\n"),
        Err(SmellfishError::NoDataRows)
    ));
    assert!(matches!(
        parse_csv_rows("name,smiles\n\"unterminated,CCO"),
        Err(SmellfishError::UnterminatedCsvQuote)
    ));
}

#[test]
fn detect_column_prefers_exact_id_and_falls_back_to_col_zero() -> Result<(), SmellfishError> {
    let rows = parse_csv_rows("lipid,id,smiles\nx,ID1,CCO\n")?;
    assert_eq!(rows.first().map(|r| r.label.as_str()), Some("ID1"));

    let fallback = parse_csv_rows("structure_col,other\nCCN,foo\n")?;
    assert_eq!(fallback.first().map(|r| r.smiles.as_str()), Some("CCN"));
    assert_eq!(
        fallback.first().map(|r| r.label.as_str()),
        Some("Molecule 1")
    );
    Ok(())
}

#[test]
fn escape_csv_handles_rfc4180_and_line_breaks() {
    assert_eq!(escape_csv("hello"), "hello");
    assert_eq!(escape_csv("hello, world"), "\"hello, world\"");
    assert_eq!(escape_csv("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(escape_csv("two\nlines"), "\"two\nlines\"");
    assert_eq!(escape_csv("old\rmac"), "\"old\rmac\"");
}

#[test]
fn format_csv_rows_formats_rows_and_neutralizes_formulas() {
    let row = MoleculeRow {
        index: 1,
        label: "Caffeine, test".to_string(),
        smiles: "CN1C=NC2=C1C(=O)N(C(=O)N2C)C".to_string(),
        inchikey: "RYYVLZVUVIJVGH-UHFFFAOYSA-N".to_string(),
        substituents_counts: BTreeMap::from([("methyl".to_string(), 3), ("ethyl".to_string(), 1)]),
        lotus_taxa: vec!["Coffea arabica".to_string()],
        lotus_compounds: vec![LotusCompound {
            qid: "Q60235".to_string(),
            has_taxa: false,
        }],
        pubchem_cids: vec!["2519".to_string()],
        np_score: Some(NpScore {
            score: 1.25,
            confidence: 0.85,
        }),
        np_label: "NP-like".to_string(),
        ring_family: RingFamily::Heteroaromatic,
        chemist_checks: vec![ChemistCheck {
            name: "NP-likeness",
            status: CheckStatus::Pass,
            detail: "ok".to_string(),
        }],
        verdict: Verdict::new(VerdictCategory::Likely, "LOTUS-backed (Ertl score +1.25)."),
        num_atoms: 14,
        ..MoleculeRow::default()
    };

    let csv = format_csv_rows(&[row]);
    assert!(csv.starts_with(
        "label,smiles,inchikey,np_score,np_label,np_confidence,np_probability,ring_family,substituents,lotus_qids,lotus_taxa,pubchem_cids,verdict_category,chemist_checks\n"
    ));
    assert!(
        csv.contains("\"Caffeine, test\",CN1C=NC2=C1C(=O)N(C(=O)N2C)C,RYYVLZVUVIJVGH-UHFFFAOYSA-N,1.250,NP-like,85%,,fused heteroaromatic scaffold,ethyl(1);methyl(3),Q60235,Coffea arabica,2519,likely,NP-likeness:pass"),
        "unexpected CSV row: {csv}"
    );

    let formula_row = MoleculeRow {
        label: "=cmd|'/C calc'!A0".to_string(),
        smiles: "+CCO".to_string(),
        inchikey: "LFQSCWFLJHTTHZ-UHFFFAOYSA-N".to_string(),
        lotus_compounds: vec![LotusCompound {
            qid: "@evil".to_string(),
            has_taxa: false,
        }],
        np_score: Some(NpScore {
            score: -1.25,
            confidence: 0.90,
        }),
        np_label: "synthetic, label".to_string(),
        ring_family: RingFamily::Acyclic,
        chemist_checks: vec![ChemistCheck {
            name: "\tCheck",
            status: CheckStatus::Pass,
            detail: "ok".to_string(),
        }],
        verdict: Verdict::new(VerdictCategory::Synthetic, "synthetic-like"),
        ..MoleculeRow::default()
    };
    let exported = format_csv_rows(&[formula_row]);
    let data_line = exported.lines().nth(1).unwrap_or("");
    assert!(
        data_line.starts_with(
            "'=cmd|'/C calc'!A0,'+CCO,LFQSCWFLJHTTHZ-UHFFFAOYSA-N,-1.250,\"synthetic, label\",90%,,acyclic,"
        ),
        "text cells neutralized while numeric score stays numeric: {data_line}"
    );
    assert!(data_line.contains(",'@evil,,"), "{data_line}");
    assert!(data_line.contains(",'\tCheck:pass"), "{data_line}");

    let missing_score_row = MoleculeRow {
        label: "NoModel".to_string(),
        smiles: "CCO".to_string(),
        np_score: None,
        np_label: "unavailable".to_string(),
        ring_family: RingFamily::Acyclic,
        ..MoleculeRow::default()
    };
    let exported_missing = format_csv_rows(&[missing_score_row]);
    assert!(
        exported_missing.contains("NoModel,CCO,,,unavailable,,,acyclic,,,,,neutral,"),
        "missing score must export empty numeric cells: {exported_missing}"
    );
}

#[test]
fn parses_tsv_semicolon_and_headerless_tsv() -> Result<(), SmellfishError> {
    let tsv = parse_csv_rows("name\tsmiles\nethanol\tCCO\n")?;
    assert_eq!(tsv.len(), 1);
    assert_eq!(tsv.first().map(|r| r.label.as_str()), Some("ethanol"));
    assert_eq!(tsv.first().map(|r| r.smiles.as_str()), Some("CCO"));

    let semi = parse_csv_rows("name;smiles\nbenzene;c1ccccc1\n")?;
    assert_eq!(semi.len(), 1);
    assert_eq!(semi.first().map(|r| r.label.as_str()), Some("benzene"));
    assert_eq!(semi.first().map(|r| r.smiles.as_str()), Some("c1ccccc1"));

    let headerless_tsv = parse_csv_rows("CCO\tethanol\nCC\tethane\n")?;
    assert_eq!(headerless_tsv.len(), 2);
    assert_eq!(
        headerless_tsv
            .first()
            .map(|r| (r.smiles.as_str(), r.label.as_str())),
        Some(("CCO", "ethanol"))
    );
    Ok(())
}

#[test]
fn handles_crlf_bare_cr_quoted_delimiters_and_formula_escaping() -> Result<(), SmellfishError> {
    // Bare `\r` splits rows, `""` unescapes inside quotes, quoted delimiters do not win detection.
    let raw = "name\tsmiles\r\"a,b;c\"\t\"CC(\"\"O\"\")\"\r\"d,e\"\tCCC\r";
    let parsed = parse_csv_rows(raw)?;
    let [p0, p1] = parsed.as_slice() else {
        return Err(SmellfishError::NoDataRows);
    };
    assert_eq!(p0.label, "a,b;c");
    assert_eq!(p0.smiles, "CC(\"O\")");
    assert_eq!(p1.label, "d,e");

    // Quoted comma inside first header cell must not trigger comma delimiter over semicolon.
    let quoted_delim = parse_csv_rows("\"a,b\";smiles\nL1;CCO\n")?;
    let [q0] = quoted_delim.as_slice() else {
        return Err(SmellfishError::NoDataRows);
    };
    assert_eq!(q0.smiles, "CCO");

    // Multiple non-empty plain SMILES lines assign 1-based indices cleanly.
    let lines = parse_csv_rows("CCO\nCC\nCCC\n")?;
    assert_eq!(
        lines.iter().map(|r| r.index).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );

    // Token-split header match vs substring fallback.
    let tok = parse_csv_rows("canonical-smiles,my_id\nCCO,x1\n")?;
    let [t0] = tok.as_slice() else {
        return Err(SmellfishError::NoDataRows);
    };
    assert_eq!(t0.smiles, "CCO");

    // Formula escaping + empty outcome CSV export emits header only.
    assert_eq!(escape_csv("=A,B\nC"), "\"'=A,B\nC\"");
    assert_eq!(escape_csv(" =1+1"), "' =1+1");
    assert_eq!(format_csv_rows(&[]).lines().count(), 1);

    // Single-column canonical_smiles header, headerless comma CSV, mixed TSV, CXSMILES, malformed quote.
    let single_canon = parse_csv_rows("canonical_smiles\nCCO\n")?;
    assert_eq!(single_canon.len(), 1);
    assert_eq!(single_canon.first().map(|r| r.smiles.as_str()), Some("CCO"));

    let headerless_comma = parse_csv_rows("CCO,ethanol\nCCC,propane\n")?;
    assert_eq!(headerless_comma.len(), 2);
    assert_eq!(
        headerless_comma.first().map(|r| r.smiles.as_str()),
        Some("CCO")
    );

    let mixed_tsv = parse_csv_rows("name, alias\tsmiles\nethanol\tCCO\n")?;
    assert_eq!(mixed_tsv.len(), 1);
    assert_eq!(mixed_tsv.first().map(|r| r.smiles.as_str()), Some("CCO"));

    let cx = parse_csv_rows("CCO |a:1,2|\n")?;
    assert_eq!(cx.len(), 1);
    assert_eq!(cx.first().map(|r| r.smiles.as_str()), Some("CCO |a:1,2|"));

    assert!(matches!(
        parse_csv_rows("name,smiles\n\"abc\"def,CCO\n"),
        Err(SmellfishError::MalformedCsvQuote)
    ));
    assert!(matches!(
        parse_csv_rows("name,smiles\nabc\"def,CCO\n"),
        Err(SmellfishError::MalformedCsvQuote)
    ));

    // LF immediately after a closing quote and spaces after closing quotes must both parse.
    let lf_quoted = parse_csv_rows("smiles,name\n\"CCO\",L1\n\"CCC\" ,\"L2\" \n\"CC\",L3\n")?;
    assert_eq!(lf_quoted.len(), 3, "three LF rows after quoted values");
    assert_eq!(
        lf_quoted
            .get(1)
            .map(|r| (r.smiles.as_str(), r.label.as_str())),
        Some(("CCC", "L2")),
        "spaces around delimiter/LF after closing quote preserved row boundaries"
    );

    // Zero-delimiter first line falls back to comma rather than tab; commas outnumbering
    // a single tab keep comma; tie between commas and semicolons prefers comma.
    let zero_delim_header = parse_csv_rows("unknown_col\nCCO,ethanol\n")?;
    assert_eq!(
        zero_delim_header
            .get(1)
            .map(|r| (r.smiles.as_str(), r.label.as_str())),
        Some(("CCO", "Molecule 2")),
        "headerless comma row after single-token line uses comma fallback"
    );
    let commas_beat_tab = parse_csv_rows("col1,smiles,col3\tignored\n1,CCO,3\t4\n")?;
    assert_eq!(
        commas_beat_tab.first().map(|r| r.smiles.as_str()),
        Some("CCO"),
        "multiple commas must win over fewer tabs"
    );
    let comma_semi_tie = parse_csv_rows("name,smiles;tag\neth,CCO;x\n")?;
    assert_eq!(
        comma_semi_tie.first().map(|r| r.smiles.as_str()),
        Some("CCO;x"),
        "equal commas and semicolons must prefer comma"
    );
    Ok(())
}

#[test]
fn strips_leading_utf8_bom_across_csv_and_smiles_inputs() -> Result<(), SmellfishError> {
    let quoted_bom = parse_csv_rows("\u{feff}\"smiles\",\"name\"\nCCO,ethanol\n")?;
    assert_eq!(quoted_bom.len(), 1, "BOM before quoted CSV header parses");
    assert_eq!(
        quoted_bom
            .first()
            .map(|r| (r.smiles.as_str(), r.label.as_str())),
        Some(("CCO", "ethanol")),
        "quoted CSV with BOM extracts SMILES and label"
    );

    let headerless_bom = parse_csv_rows("\u{feff}CCO,ethanol\n")?;
    assert_eq!(
        headerless_bom
            .first()
            .map(|r| (r.smiles.as_str(), r.label.as_str())),
        Some(("CCO", "ethanol")),
        "headerless CSV with BOM strips BOM from SMILES"
    );

    let list_bom = parse_csv_rows("\u{feff}CCO\nCCC\n")?;
    assert_eq!(list_bom.len(), 2, "plain SMILES list with BOM parses");
    assert_eq!(
        list_bom.first().map(|r| r.smiles.as_str()),
        Some("CCO"),
        "BOM stripped from first line of SMILES list"
    );

    assert!(
        matches!(
            parse_csv_rows("\u{feff}  \n"),
            Err(SmellfishError::EmptyInput)
        ),
        "BOM-only whitespace input must return EmptyInput"
    );
    Ok(())
}

#[test]
fn error_rows_are_not_exported_as_assessed_molecules() {
    let row = MoleculeRow {
        label: "BadSmiles".to_string(),
        smiles: "not_smiles".to_string(),
        np_label: "—".to_string(),
        verdict: Verdict::new(VerdictCategory::Neutral, "Error: parse error"),
        error: Some("parse error".to_string()),
        ..MoleculeRow::default()
    };
    let csv = format_csv_rows(&[row]);
    assert_eq!(
        csv.lines().nth(1),
        Some("BadSmiles,not_smiles,,,—,,,,,,,,error,")
    );
}

#[test]
fn a_first_molecule_whose_name_contains_a_header_word_is_kept() -> Result<(), SmellfishError> {
    for text in [
        "CC(=O)O,acetic acid\nCCO,ethanol\n",
        "CCO,Compound 1\nCCC,Compound 2\n",
    ] {
        let rows = parse_csv_rows(text)?;
        assert_eq!(rows.len(), 2, "{text}: the first row is data");
    }
    Ok(())
}
