// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

use crate::{
    MgfLineParser, extract_pepmass_from_line, is_ions_marker, parse_leading_float,
    parser::{parse_mgf_lines, parse_peak_line},
};

mod validation;

#[test]
fn strips_bom_and_parses_case_insensitive_headers() -> Result<(), &'static str> {
    let mgf =
        "\u{feff}begin ions\r\npepmass=400.5 999.0\r\nsmiles=CCO\r\n100.2 50.0\r\nend ions\r\n";
    let blocks = parse_mgf_lines(mgf.lines());
    let [block] = blocks.as_slice() else {
        return Err("expected one BOM-prefixed block");
    };
    assert_eq!(
        block.header.effective_precursor_mz(),
        Some(400.5),
        "PEPMASS should parse after BOM"
    );
    assert_eq!(
        block.header.smiles.as_deref(),
        Some("CCO"),
        "SMILES should parse case-insensitively"
    );
    assert_eq!(block.peaks.len(), 1, "one peak expected");
    Ok(())
}

#[test]
fn unterminated_drop_discards_trailing_block() {
    let mgf = "BEGIN IONS\nPEPMASS=100.0\n";
    let blocks = parse_mgf_lines(mgf.lines());
    assert!(blocks.is_empty(), "parser must drop unclosed blocks");
}

#[test]
fn peak_validation_enforces_positive_mz_and_ignores_headers() {
    assert!(
        parse_peak_line("100.0 20.0").is_some(),
        "mz + intensity should parse"
    );
    assert_eq!(
        parse_peak_line("100.0").map(|p| p.intensity),
        Some(None),
        "a bare m/z column is a peak without intensity"
    );
    assert!(
        parse_peak_line("0.0 20.0").is_none(),
        "non-positive mz should be rejected"
    );
    assert!(
        parse_peak_line("100.0 0.0").is_some(),
        "zero intensity should parse"
    );
    assert!(
        parse_peak_line("100.0 bad").is_none(),
        "non-numeric second field must be rejected"
    );
    assert!(
        parse_peak_line("100.0 -5.0").is_none(),
        "negative intensity must be rejected"
    );
    assert!(
        parse_peak_line("NaN 20.0").is_none(),
        "NaN mz must be rejected"
    );
    assert!(
        parse_peak_line("inf 20.0").is_none(),
        "infinite mz must be rejected"
    );
    assert!(
        parse_peak_line("100.0 NaN").is_none(),
        "non-finite intensity must be rejected"
    );
    assert!(
        parse_peak_line("PEPMASS=100.0").is_none(),
        "header lines must not parse as peaks"
    );
}

#[test]
fn trims_keys_values_and_rejects_non_positive_masses() -> Result<(), &'static str> {
    let mgf = "\
BEGIN IONS
  PEPMASS = 400.5 100.0
  CHARGE = 2+ 
  ADDUCT = [M+2H]2+ 
  IONMODE = POS 
  EXACTMASS = 0.0
END IONS
BEGIN IONS
  PEPMASS = 0.0
  PRECURSOR_MZ = -10.0
  MOLECULEMASS = -5.0
END IONS
";
    let blocks = parse_mgf_lines(mgf.lines());
    let [first, second] = blocks.as_slice() else {
        return Err("expected two blocks");
    };
    assert_eq!(first.header.effective_precursor_mz(), Some(400.5));
    assert_eq!(first.header.charge.as_deref(), Some("2+"));
    assert_eq!(first.header.adduct.as_deref(), Some("[M+2H]2+"));
    assert_eq!(first.header.ion_mode.as_deref(), Some("POS"));
    assert_eq!(first.header.reference_mass(), None, "EXACTMASS=0 rejected");
    assert_eq!(
        second.header.effective_precursor_mz(),
        None,
        "non-positive PEPMASS/PRECURSOR_MZ rejected"
    );
    assert_eq!(
        second.header.reference_mass(),
        None,
        "MOLECULEMASS<0 rejected"
    );
    assert_eq!(extract_pepmass_from_line(" PEPMASS = 0.0 "), None);
    assert_eq!(
        extract_pepmass_from_line(" PRECURSOR_MZ = 301.25 "),
        Some(301.25)
    );
    Ok(())
}

#[test]
fn line_helpers_match_expected_inputs() {
    assert_eq!(
        parse_leading_float("  42.5  1000  "),
        Some(42.5),
        "leading float should ignore intensity"
    );
    assert_eq!(
        extract_pepmass_from_line("PRECURSOR_MZ=301.25"),
        Some(301.25),
        "PRECURSOR_MZ should parse"
    );
    assert_eq!(
        extract_pepmass_from_line("TITLE=abc"),
        None,
        "non-pepmass key should return None"
    );
    assert!(
        is_ions_marker("  begin ions SMILES=C  ", "BEGIN IONS"),
        "word-boundary marker should match"
    );
    assert!(
        !is_ions_marker("BEGINNING", "BEGIN IONS"),
        "prefix without word boundary must not match"
    );
}

#[test]
fn deterministic_property_crlf_and_lf_produce_identical_blocks() {
    for n in 1..=6u32 {
        let mut lf = String::new();
        let mut crlf = String::new();
        for i in 0..n {
            let offset = f64::from(i);
            let block = format!(
                "BEGIN IONS\nTITLE=spec_{i}\nPEPMASS={:.3} 100.0\nSMILES=C{}O\n{:.2} 50.0\nEND IONS\n",
                100.0 + offset,
                "C".repeat(i as usize),
                50.0 + offset
            );
            lf.push_str(&block);
            crlf.push_str(&block.replace('\n', "\r\n"));
        }
        let a = parse_mgf_lines(lf.lines());
        let b = parse_mgf_lines(crlf.lines());
        assert_eq!(a, b, "CRLF and LF must parse identically for n={n}");
        assert_eq!(a.len(), n as usize, "block count must match n={n}");
    }
}

#[test]
fn exactmass_takes_precedence_over_moleculemass() -> Result<(), &'static str> {
    let mut parser = MgfLineParser::new();
    assert!(parser.push_line("BEGIN IONS").is_none());
    assert!(parser.push_line("EXACTMASS=120.0").is_none());
    assert!(parser.push_line("MOLECULEMASS=119.0").is_none());
    let Some(block) = parser.push_line("END IONS") else {
        return Err("expected closed block");
    };
    assert_eq!(
        block.header.reference_mass(),
        Some(120.0),
        "EXACTMASS should take precedence over MOLECULEMASS"
    );
    Ok(())
}

#[test]
fn non_finite_headers_and_malformed_precursor_do_not_clobber_valid_values()
-> Result<(), &'static str> {
    let mgf = "\
BEGIN IONS
PEPMASS=400.25 1000.0
PRECURSOR_MZ=invalid
EXACTMASS=NaN
MOLECULEMASS=inf
END IONS
";
    let blocks = parse_mgf_lines(mgf.lines());
    let [block] = blocks.as_slice() else {
        return Err("expected one block");
    };
    assert_eq!(
        block.header.effective_precursor_mz(),
        Some(400.25),
        "malformed PRECURSOR_MZ must not overwrite valid PEPMASS"
    );
    assert_eq!(
        block.header.reference_mass(),
        None,
        "non-finite EXACTMASS and MOLECULEMASS must be rejected"
    );
    assert_eq!(parse_leading_float("NaN"), None, "NaN must be rejected");
    assert_eq!(parse_leading_float("inf"), None, "Inf must be rejected");
    Ok(())
}

#[test]
fn golden_corpus_handles_nested_begin_ions_empty_and_multiblock() -> Result<(), &'static str> {
    assert!(
        parse_mgf_lines("".lines()).is_empty(),
        "empty MGF yields no blocks"
    );
    assert!(
        parse_mgf_lines("COM=header\n100.0 10.0\n".lines()).is_empty(),
        "header-only MGF yields no blocks"
    );

    let nested = "\
BEGIN IONS
TITLE=unclosed_first
PEPMASS=300.0
110.0 10.0
BEGIN IONS
TITLE=closed_second
PEPMASS=450.25 5000
CHARGE=2+
ADDUCT=[M+2H]2+
FORMULA=C10H12N2O
SMILES=c1ccccc1
EXACTMASS=176.09496
120.5 250.0
200.0 900.0
END IONS
";
    let blocks = parse_mgf_lines(nested.lines());
    let [first, second] = blocks.as_slice() else {
        return Err("expected two blocks from nested BEGIN IONS");
    };
    assert_eq!(
        first.header.title.as_deref(),
        Some("unclosed_first"),
        "first block title"
    );
    assert_eq!(first.peaks.len(), 1, "first block peak count");
    assert_eq!(
        second.header.title.as_deref(),
        Some("closed_second"),
        "second block title"
    );
    assert_eq!(
        second.header.effective_precursor_mz(),
        Some(450.25),
        "second block precursor mz"
    );
    assert_eq!(
        second.header.charge.as_deref(),
        Some("2+"),
        "second block charge"
    );
    assert_eq!(
        second.header.adduct.as_deref(),
        Some("[M+2H]2+"),
        "second block adduct"
    );
    assert_eq!(
        second.header.formula.as_deref(),
        Some("C10H12N2O"),
        "second block formula"
    );
    assert_eq!(second.peaks.len(), 2, "second block peak count");
    Ok(())
}

#[test]
fn block_indices_increment_and_title_fallbacks_respect_priority() -> Result<(), &'static str> {
    let mgf = "\
BEGIN IONS
TITLE=Primary
NAME=IgnoredName
SCANS=999
END IONS
BEGIN IONS
NAME=FromName
END IONS
BEGIN IONS
SCANS=42
END IONS
";
    let blocks = parse_mgf_lines(mgf.lines());
    let [first, second, third] = blocks.as_slice() else {
        return Err("expected three blocks");
    };
    assert_eq!(
        (first.index, second.index, third.index),
        (1, 2, 3),
        "block indices must increment sequentially across blocks"
    );
    assert_eq!(
        first.header.title.as_deref(),
        Some("Primary"),
        "TITLE must not be overwritten by NAME or SCANS"
    );
    assert_eq!(
        second.header.title.as_deref(),
        Some("FromName"),
        "NAME alone populates title fallback"
    );
    assert_eq!(
        third.header.title.as_deref(),
        Some("42"),
        "SCANS alone populates title fallback"
    );
    Ok(())
}

#[test]
fn molecule_mass_requires_strictly_positive_finite_value() -> Result<(), &'static str> {
    let mgf = "\
BEGIN IONS
TITLE=zero
MOLECULEMASS=0.0
END IONS
BEGIN IONS
TITLE=negative
MOLECULEMASS=-12.5
END IONS
BEGIN IONS
TITLE=positive
MOLECULEMASS=300.25
END IONS
";
    let blocks = parse_mgf_lines(mgf.lines());
    let [zero, neg, pos] = blocks.as_slice() else {
        return Err("expected three blocks");
    };
    assert_eq!(
        zero.header.molecule_mass, None,
        "MOLECULEMASS=0.0 must be rejected"
    );
    assert_eq!(
        neg.header.molecule_mass, None,
        "negative MOLECULEMASS must be rejected"
    );
    assert_eq!(
        pos.header.molecule_mass,
        Some(300.25),
        "positive MOLECULEMASS must be accepted"
    );
    Ok(())
}

#[test]
fn implicit_close_is_returned_and_flagged() {
    let mgf = "BEGIN IONS\nPEPMASS=100.0\nBEGIN IONS\nPEPMASS=200.0\nEND IONS\n";
    let blocks = parse_mgf_lines(mgf.lines());
    let flags: Vec<bool> = blocks.iter().map(|b| b.terminated).collect();
    assert_eq!(flags, vec![false, true], "first block closed implicitly");
}

#[test]
fn library_metadata_keys_are_parsed() {
    let mgf = "BEGIN IONS\nPEPMASS=301.1\nPRECURSOR_TYPE=[M+Na]+\nPOLARITY=positive\n\
MSLEVEL=2\nINCHIKEY=rzvaJINKPMORJF-uhfffaoysa-n\nRTINSECONDS=12.5 extra\nEND IONS\n";
    let blocks = parse_mgf_lines(mgf.lines());
    let header = blocks
        .first()
        .map_or_else(crate::MgfHeader::default, |b| b.header.clone());
    assert_eq!(
        header.effective_adduct(),
        Some("[M+Na]+"),
        "precursor type fallback"
    );
    assert_eq!(
        header.ion_mode.as_deref(),
        Some("positive"),
        "polarity alias"
    );
    assert_eq!(header.ms_level, Some(2), "ms level");
    assert!(!header.is_ms1(), "MS2 block");
    assert_eq!(
        header.inchikey.as_deref(),
        Some("RZVAJINKPMORJF-UHFFFAOYSA-N"),
        "upper-cased InChIKey"
    );
    assert_eq!(
        header.rt_seconds,
        Some(12.5),
        "leading float retention time"
    );
}

#[test]
fn adduct_key_wins_over_precursor_type_and_ionmode_over_polarity() {
    let mgf = "BEGIN IONS\nIONMODE=negative\nPOLARITY=positive\nPRECURSOR_TYPE=[M+H]+\n\
ADDUCT=[M-H]-\nMSLEVEL=1\nEND IONS\n";
    let blocks = parse_mgf_lines(mgf.lines());
    let header = blocks
        .first()
        .map_or_else(crate::MgfHeader::default, |b| b.header.clone());
    assert_eq!(
        header.effective_adduct(),
        Some("[M-H]-"),
        "ADDUCT preferred"
    );
    assert_eq!(
        header.ion_mode.as_deref(),
        Some("negative"),
        "IONMODE preferred"
    );
    assert!(header.is_ms1(), "MS1 block recognised");
}
