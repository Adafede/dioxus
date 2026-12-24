// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use std::collections::HashMap;
use std::fmt::Write as _;

use mgf::{MgfBlock, MgfHeader};

use crate::ingestor::{ingest_lines, record_block};
use crate::{MAX_RAW_RETENTION_BYTES, PrecursorStats, WarningDetail, append_retained_line};

#[test]
fn keeps_full_precision_when_computing_error() {
    let block = MgfBlock {
        header: MgfHeader {
            latest_precursor_mz: Some(101.130_7),
            exact_mass: Some(100.123_456_789),
            charge: Some("1+".to_string()),
            ..Default::default()
        },
        ..Default::default()
    };

    let mut smiles_cache = HashMap::new();
    let mut formula_cache = HashMap::new();
    let mut adduct_cache = HashMap::new();
    let mut metrics = PrecursorStats::default();
    record_block(
        &mut metrics,
        &block,
        &mut smiles_cache,
        &mut formula_cache,
        &mut adduct_cache,
    );

    assert_eq!(metrics.spectra, 1);
    // Positive polarity without an adduct means [M+H]+: M + H - e.
    let expected_mz = 100.123_456_789_f64 + 1.007_825_032_2 - 0.000_548_579_909_044_1;
    let expected_error = 101.130_7_f64 - expected_mz;
    assert!((metrics.abs_error_da_mean - expected_error.abs()).abs() < 1e-12);
}

#[test]
fn unknown_polarity_without_adduct_is_unresolved_not_m_over_z() {
    let stats = ingest_lines(
        "BEGIN IONS\nPEPMASS=401.0\nEXACTMASS=400.0\nCHARGE=1\nEND IONS".lines(),
        |_| {},
    );
    assert_eq!(stats.spectra, 0, "no expected m/z can be computed");
    assert_eq!(stats.unresolved_ionization, 1, "counted as unresolved");
    assert_eq!(stats.skipped_spectra, 1, "and skipped");
}

#[test]
fn precharged_structure_without_adduct_is_not_protonated_again() {
    // Choline and acetate are drawn as the ions observed: C5H14NO+ at
    // m/z 104.10699 and C2H3O2- at m/z 59.01385.
    let stats = ingest_lines(
        "BEGIN IONS\nPEPMASS=104.10699\nSMILES=C[N+](C)(C)CCO\nCHARGE=1+\nEND IONS\n\
         BEGIN IONS\nPEPMASS=59.01385\nSMILES=CC(=O)[O-]\nCHARGE=1-\nEND IONS"
            .lines(),
        |_| {},
    );
    assert_eq!(stats.spectra, 2);
    assert!(
        stats.abs_error_da_mean < 1.0e-4,
        "{} Da: a proton was moved on an ion that carries its own charge",
        stats.abs_error_da_mean
    );
    assert_eq!(
        stats.assumed_proton_adducts, 2,
        "the missing adduct is reported"
    );
}

#[test]
fn charge_header_contradicting_adduct_is_reported_not_divided() {
    let stats = ingest_lines(
        "BEGIN IONS\nPEPMASS=201.0\nEXACTMASS=400.0\nADDUCT=[M+H]+\nCHARGE=2+\nEND IONS".lines(),
        |_| {},
    );
    assert_eq!(stats.spectra, 0, "inconsistent record not scored");
    assert_eq!(
        stats.sorted_charge_mismatches(),
        vec![("[M+H]+ | CHARGE=2+", 1)],
        "mismatch reported with both labels"
    );
}

#[test]
fn unsigned_bracketed_adduct_infers_polarity_and_charge_from_terms() {
    // [M+2H] without a sign: two protons, positive, z = 2, electrons removed.
    let m = 500.0_f64;
    let h = 1.007_825_032_2_f64;
    let e = 0.000_548_579_909_044_1_f64;
    let expected = 2.0f64.mul_add(h - e, m) / 2.0;
    let text = format!("BEGIN IONS\nPEPMASS={expected}\nEXACTMASS={m}\nADDUCT=[M+2H]\nEND IONS");
    let stats = ingest_lines(text.lines(), |_| {});
    assert_eq!(stats.spectra, 1, "scored");
    assert!(
        stats.abs_error_da_mean < 1e-9,
        "error {}",
        stats.abs_error_da_mean
    );
}

#[test]
fn nested_begin_ions_block_is_analysed_and_counted() {
    let text = "BEGIN IONS\nPEPMASS=401.0\nEXACTMASS=400.0\nIONMODE=positive\n\
BEGIN IONS\nPEPMASS=301.0\nEXACTMASS=300.0\nIONMODE=positive\nEND IONS";
    let stats = ingest_lines(text.lines(), |_| {});
    assert_eq!(stats.total_spectra, 2, "both blocks seen");
    assert_eq!(stats.spectra, 2, "both blocks scored");
    assert_eq!(stats.unterminated_blocks, 1, "implicit close counted");
}

#[test]
fn ms1_blocks_are_skipped_and_counted() {
    let text = "BEGIN IONS\nMSLEVEL=1\nPEPMASS=401.0\nEXACTMASS=400.0\nIONMODE=positive\nEND IONS";
    let stats = ingest_lines(text.lines(), |_| {});
    assert_eq!(stats.spectra, 0, "MS1 not scored");
    assert_eq!(stats.ms1_blocks_skipped, 1, "MS1 counted");
}

#[test]
fn precursor_type_key_is_used_when_adduct_is_absent() {
    let text = "BEGIN IONS\nPEPMASS=422.98923\nEXACTMASS=400.0\nPRECURSOR_TYPE=[M+Na]+\nEND IONS";
    let stats = ingest_lines(text.lines(), |_| {});
    assert_eq!(stats.spectra, 1, "scored with the MS-DIAL key");
    assert!(
        stats.abs_error_da_mean < 1e-4,
        "error {}",
        stats.abs_error_da_mean
    );
}

#[test]
fn disagreeing_reference_masses_are_reported() {
    // Caffeine is C8H10N4O2 (194.0804); an EXACTMASS of 195.0 contradicts it.
    let text = "BEGIN IONS\nPEPMASS=196.0\nEXACTMASS=195.0\nFORMULA=C8H10N4O2\n\
ADDUCT=[M+H]+\nEND IONS";
    let stats = ingest_lines(text.lines(), |_| {});
    assert_eq!(
        stats.sorted_reference_mass_conflicts(),
        vec![("C8H10N4O2", 1)],
        "conflict keyed by formula when no SMILES"
    );
    assert_eq!(stats.spectra, 1, "still scored using EXACTMASS precedence");
}

#[test]
fn signed_bias_summary_reports_systematic_offset() {
    let mut text = String::new();
    for i in 0..101 {
        let m = 300.0 + f64::from(i);
        let offset_ppm = 3.0 + f64::from(i % 3) - 1.0;
        let expected = m + 1.007_825_032_2 - 0.000_548_579_909_044_1;
        let observed = expected * (1.0 + offset_ppm * 1e-6);
        let _ = writeln!(
            text,
            "BEGIN IONS\nPEPMASS={observed}\nEXACTMASS={m}\nADDUCT=[M+H]+\nEND IONS"
        );
    }
    let stats = ingest_lines(text.lines(), |_| {});
    assert!(
        (stats.signed_error_ppm.mean - 3.0).abs() < 0.05,
        "mean bias {}",
        stats.signed_error_ppm.mean
    );
    assert!(
        (stats.signed_error_ppm.median - 3.0).abs() < 1e-6,
        "median bias {}",
        stats.signed_error_ppm.median
    );
    assert!(
        stats.signed_error_ppm.robust_sigma > 0.0,
        "spread is positive"
    );
    assert_eq!(stats.signed_error_ppm.count, 101, "all scored");
}

#[test]
fn pepmass_with_intensity_and_missing_are_handled_properly() {
    let scored = ingest_lines(
        "BEGIN IONS\nPEPMASS=400.0 1234.5\nEXACTMASS=400.0\nIONMODE=positive\nEND IONS".lines(),
        |_| {},
    );
    assert_eq!(scored.spectra, 1);
    assert_eq!(scored.observed_precursor_mean, 400.0);

    let non_numeric = ingest_lines("BEGIN IONS\nPEPMASS=unknown\nEND IONS".lines(), |_| {});
    assert_eq!(non_numeric.total_spectra, 1);
    assert_eq!(non_numeric.skipped_spectra, 1);
    assert_eq!(non_numeric.spectra, 0);

    let non_positive_pepmass = ingest_lines(
        "BEGIN IONS\nPEPMASS=0.0\nEXACTMASS=100.0\nEND IONS".lines(),
        |_| {},
    );
    assert_eq!(non_positive_pepmass.total_spectra, 1);
    assert_eq!(non_positive_pepmass.skipped_spectra, 1);
    assert_eq!(non_positive_pepmass.spectra, 0);
}

#[test]
fn a_leading_byte_order_mark_does_not_wipe_out_the_scan() {
    let stats = ingest_lines(
        "\u{feff}BEGIN IONS\nPEPMASS=500.0\nEND IONS".lines(),
        |_| {},
    );
    assert_eq!(stats.total_spectra, 1);
}

#[test]
fn lines_outside_a_block_are_ignored_and_only_terminated_blocks_count() {
    let stats = ingest_lines(
        "COM=some header\nPEPMASS=1.0\nBEGIN IONS\nPEPMASS=500.0\nEND IONS\nBEGIN IONS\nPEPMASS=600.0\n".lines(),
        |_| {},
    );
    assert_eq!(stats.total_spectra, 1);
}

#[test]
fn a_crlf_document_is_scored_the_same_as_a_lf_one() {
    let lf = ingest_lines("BEGIN IONS\nPEPMASS=500.0\nEND IONS".lines(), |_| {});
    let crlf = ingest_lines(
        "BEGIN IONS\r\nPEPMASS=500.0\r\nEND IONS\r\n".lines(),
        |_| {},
    );
    assert_eq!(crlf.total_spectra, 1);
    assert_eq!(lf.total_spectra, crlf.total_spectra);
}

#[test]
fn duplicate_unparsed_smiles_and_unrecognized_adducts_accumulate_in_place() {
    let input = "\
BEGIN IONS
PEPMASS=500.0
SMILES=not_a_smiles
FORMULA=C6H12O6_bad
END IONS
BEGIN IONS
PEPMASS=500.0
SMILES=not_a_smiles
END IONS
BEGIN IONS
PEPMASS=500.0
EXACTMASS=500.0
ADDUCT=[M+Bogus]+
END IONS
BEGIN IONS
PEPMASS=500.0
EXACTMASS=500.0
ADDUCT=[M+Bogus]+
END IONS";
    let stats = ingest_lines(input.lines(), |_| {});
    assert_eq!(stats.total_spectra, 4);
    assert_eq!(stats.skipped_spectra, 4);
    assert_eq!(stats.unparsed_smiles, 2);
    assert_eq!(
        stats.unparsed_smiles_warnings.get("not_a_smiles"),
        Some(&WarningDetail {
            count: 2,
            formula: Some("C6H12O6_bad".to_string()),
        })
    );
    assert_eq!(stats.unrecognized_adducts.get("[M+Bogus]+"), Some(&2));
}

#[test]
fn append_retained_line_caps_buffer_and_clears_when_limit_exceeded() {
    assert_eq!(MAX_RAW_RETENTION_BYTES, 64 * 1024 * 1024);
    let mut buf = String::new();
    let mut capped = false;
    append_retained_line(&mut buf, &mut capped, "BEGIN IONS", 32);
    append_retained_line(&mut buf, &mut capped, "TITLE=ok", 32);
    assert!(!capped);
    assert_eq!(buf, "BEGIN IONS\nTITLE=ok\n");

    // Reaching exact byte limit (`20 + 12 == 32`) retains buffer cleanly.
    append_retained_line(&mut buf, &mut capped, "12345678901", 32);
    assert!(!capped);
    assert_eq!(buf.len(), 32);

    append_retained_line(&mut buf, &mut capped, "x", 32);
    assert!(capped);
    assert_eq!(buf, "");

    append_retained_line(&mut buf, &mut capped, "after_cap", 32);
    assert!(capped);
    assert_eq!(buf, "");
}

#[test]
fn lowercase_mgf_delimiters_and_keys_are_parsed() {
    let input = "\
begin ions
pepmass=501.007276
exactmass=500.0
charge=1+
adduct=[M+H]+
120.5 100.0
end ions";
    let stats = ingest_lines(input.lines(), |_| {});
    assert_eq!(stats.total_spectra, 1);
    assert_eq!(stats.spectra, 1);
}

#[test]
fn non_positive_expected_mass_and_missing_structure_do_not_poison_stats() {
    let input = "\
BEGIN IONS
PEPMASS=500.0
EXACTMASS=0.0
END IONS
BEGIN IONS
PEPMASS=500.0
EXACTMASS=-5.0
END IONS
BEGIN IONS
PEPMASS=500.0
END IONS";
    let stats = ingest_lines(input.lines(), |_| {});
    assert_eq!(stats.total_spectra, 3);
    assert_eq!(stats.skipped_spectra, 3);
    assert_eq!(stats.spectra, 0);
    assert_eq!(stats.unparsed_smiles, 0);
    assert!(stats.abs_error_ppm_mean.is_finite());

    let zero_with_adduct = ingest_lines(
        "BEGIN IONS\nPEPMASS=100.0\nEXACTMASS=0.0\nADDUCT=[M+H]+\nEND IONS".lines(),
        |_| {},
    );
    assert_eq!(zero_with_adduct.total_spectra, 1);
    assert_eq!(zero_with_adduct.skipped_spectra, 1);
    assert_eq!(zero_with_adduct.spectra, 0);
}

#[test]
fn doubly_charged_adducts_and_ionmode_fa_compute_exact_mz() {
    for (adduct, expected_mz) in [
        (
            "M+2H",
            (400.0 + 2.0 * 1.007_825_032 - 2.0 * 0.000_548_58) / 2.0,
        ),
        (
            "[M+2H]",
            (400.0 + 2.0 * 1.007_825_032 - 2.0 * 0.000_548_58) / 2.0,
        ),
        (
            "M+2Na",
            (400.0 + 2.0 * 22.989_769_282 - 2.0 * 0.000_548_58) / 2.0,
        ),
        (
            "M-2H",
            f64::midpoint(400.0 - 2.0 * 1.007_825_032, 2.0 * 0.000_548_58),
        ),
    ] {
        let input = format!(
            "BEGIN IONS\nPEPMASS={expected_mz:.8}\nEXACTMASS=400.0\nADDUCT={adduct}\nEND IONS"
        );
        let stats = ingest_lines(input.lines(), |_| {});
        assert_eq!(stats.spectra, 1, "adduct={adduct}");
        assert!(
            stats.abs_error_da_mean < 1e-6,
            "adduct={adduct}, error={}",
            stats.abs_error_da_mean
        );
    }

    let fa_neg = ingest_lines(
        "BEGIN IONS\nPEPMASS=444.9982029\nEXACTMASS=400.0\nADDUCT=[M+FA]\nIONMODE=Negative\nEND IONS"
            .lines(),
        |_| {},
    );
    assert_eq!(fa_neg.spectra, 1);
    assert!(
        fa_neg.abs_error_da_mean < 1e-5,
        "formate error={}",
        fa_neg.abs_error_da_mean
    );
}

#[test]
fn record_block_skips_non_positive_and_non_finite_masses() {
    for bad_precursor in [0.0, -1.0, f64::NAN] {
        let block = MgfBlock {
            header: MgfHeader {
                latest_precursor_mz: Some(bad_precursor),
                exact_mass: Some(500.0),
                ..Default::default()
            },
            ..Default::default()
        };
        let mut metrics = PrecursorStats::default();
        let mut smiles_cache = HashMap::new();
        let mut formula_cache = HashMap::new();
        let mut adduct_cache = HashMap::new();
        record_block(
            &mut metrics,
            &block,
            &mut smiles_cache,
            &mut formula_cache,
            &mut adduct_cache,
        );
        assert_eq!(
            (metrics.spectra, metrics.skipped_spectra),
            (0, 1),
            "bad precursor {bad_precursor:?} must be skipped"
        );
    }

    for bad_ref in [0.0, -1.0, f64::NAN] {
        let block = MgfBlock {
            header: MgfHeader {
                latest_precursor_mz: Some(500.0),
                exact_mass: Some(bad_ref),
                adduct: Some("[M+H]+".to_string()),
                ..Default::default()
            },
            ..Default::default()
        };
        let mut metrics = PrecursorStats::default();
        let mut smiles_cache = HashMap::new();
        let mut formula_cache = HashMap::new();
        let mut adduct_cache = HashMap::new();
        record_block(
            &mut metrics,
            &block,
            &mut smiles_cache,
            &mut formula_cache,
            &mut adduct_cache,
        );
        assert_eq!(
            (metrics.spectra, metrics.skipped_spectra),
            (0, 1),
            "bad reference mass {bad_ref:?} must be skipped"
        );
    }
}

#[test]
fn composite_negative_acid_adducts_ingest_with_zero_error_and_cache_respects_charge() {
    let input = "\
BEGIN IONS
PEPMASS=337.0612
SMILES=O=C1C[C@H](n2nnn(-c3cccc(O)c3)c2=S)[C@H]2CO[C@@H]1O2
FORMULA=C13H12N4O4S
ADDUCT=[M+FA-CO]-
END IONS
BEGIN IONS
PEPMASS=177.0405
SMILES=O=C(O)CC(CC(=O)O)C(=O)O
FORMULA=C6H8O6
ADDUCT=[M+FA-CO2]-
END IONS
BEGIN IONS
PEPMASS=269.0528
SMILES=O=c1cc[nH]c(=O)[nH]1
FORMULA=C4H4N2O2
ADDUCT=[2M+FA]-
END IONS
BEGIN IONS
PEPMASS=195.0510
SMILES=CC(O)CC(=O)O
FORMULA=C4H8O3
ADDUCT=[M+2FA]-
END IONS
BEGIN IONS
PEPMASS=195.0510
FORMULA=C4H8O3
ADDUCT=[M+2FA]
CHARGE=1-
IONMODE=Negative
END IONS
BEGIN IONS
PEPMASS=97.02186
FORMULA=C4H8O3
ADDUCT=[M+2FA]
CHARGE=2-
IONMODE=Negative
END IONS";
    let stats = ingest_lines(input.lines(), |_| {});
    assert_eq!(stats.spectra, 6, "all 6 composite acid spectra must score");
    assert!(
        stats.abs_error_da_mean < 1e-4,
        "composite negative acid adducts should match within 0.1 mDa, got {}",
        stats.abs_error_da_mean
    );
    assert!(
        stats.high_error_smiles.is_empty(),
        "none of the composite acid spectra should exceed 0.01 Da"
    );

    let high_err_mg = ingest_lines(
        "\
BEGIN IONS
PEPMASS=535.1602
SMILES=Nc1ncn([C@H]2C[C@H](O)[C@@H](CO)O2)c(=O)n1
FORMULA=C8H12N4O4
ADDUCT=[2M+Mg+MeOH-H]+
END IONS"
            .lines(),
        |_| {},
    );
    let detail = high_err_mg
        .high_error_smiles
        .get("Nc1ncn([C@H]2C[C@H](O)[C@@H](CO)O2)c(=O)n1");
    assert!(
        detail.is_some(),
        "high-error Mg spectrum should be recorded"
    );
    assert_eq!(
        detail.and_then(|d| d.adduct.as_deref()),
        Some("[2M+Mg+MeOH-H]+"),
        "high-error detail must retain adduct label"
    );
}

#[test]
fn bare_m_adducts_respect_negative_charge_and_ionmode() {
    let neutral = 300.0_f64;
    let expected_mz =
        crate::adduct::expected_precursor_mz(neutral, Some("[M]"), Some("1-"), Some("Negative"));
    let expected_radical_anion = neutral + crate::adduct::parse::ELECTRON_MASS;
    assert!(
        (expected_mz - expected_radical_anion).abs() < 1e-12,
        "expected_precursor_mz for [M] 1- Negative should add electron mass: got {expected_mz}"
    );

    let input = format!(
        "BEGIN IONS\nPEPMASS={expected_radical_anion:.10}\nEXACTMASS={neutral:.1}\nADDUCT=[M]\nCHARGE=1-\nIONMODE=Negative\nEND IONS\n\
         BEGIN IONS\nPEPMASS={expected_radical_anion:.10}\nEXACTMASS={neutral:.1}\nADDUCT=M\nCHARGE=1-\nIONMODE=Negative\nEND IONS\n"
    );
    let stats = ingest_lines(input.lines(), |_| {});
    assert_eq!(stats.spectra, 2, "both bare M negative spectra must score");
    assert!(
        stats.abs_error_da_mean < 1e-9,
        "bare [M]/M with CHARGE=1- IONMODE=Negative must match neutral + m_e (got mean error {})",
        stats.abs_error_da_mean
    );
}

#[test]
fn msp_ingestor_scores_records_including_the_last_unterminated_one() {
    let mut ingestor = crate::LineIngestor::msp();
    for line in [
        "Name: caffeine",
        "Precursor_type: [M+H]+",
        "PrecursorMZ: 195.0877",
        "Formula: C8H10N4O2",
        "Num Peaks: 1",
        "138.0662 80",
        "",
        "Name: caffeine again",
        "Precursor_type: [M+H]+",
        "PrecursorMZ: 195.0882",
        "Formula: C8H10N4O2",
        "Num Peaks: 1",
        "138.0662 80",
    ] {
        ingestor.feed_line(line);
    }
    let stats = ingestor.finish();
    assert_eq!(stats.total_spectra, 2);
    assert_eq!(stats.spectra, 2);
    assert_eq!(stats.unterminated_blocks, 0);
}

#[test]
fn msp_nominal_molecular_weight_is_not_the_reference_mass() {
    let mut ingestor = crate::LineIngestor::msp();
    for line in [
        "Name: caffeine",
        "Precursor_type: [M+H]+",
        "PrecursorMZ: 195.0877",
        "Formula: C8H10N4O2",
        "MW: 194",
        "Num Peaks: 1",
        "138.0662 80",
    ] {
        ingestor.feed_line(line);
    }
    let stats = ingestor.finish();
    assert_eq!(stats.spectra, 1);
    assert!(
        stats.abs_error_ppm_mean < 1.0,
        "error must be measured against the formula, got {} ppm",
        stats.abs_error_ppm_mean
    );
}

#[test]
fn moleculemass_disagreeing_with_the_formula_is_reported() {
    let stats = ingest_lines(
        "BEGIN IONS\nPEPMASS=195.0877\nADDUCT=[M+H]+\nFORMULA=C8H10N4O2\nMOLECULEMASS=194.19\nEND IONS"
            .lines(),
        |_| {},
    );
    assert_eq!(stats.sorted_reference_mass_conflicts(), [("C8H10N4O2", 1)]);
}

#[test]
fn adduct_without_a_resolvable_polarity_is_unresolved() {
    // [M+FA] is [M+HCOO]- or [M+HCOOH+H]+, and [M] is M+ or M-.
    let stats = ingest_lines(
        "BEGIN IONS\nPEPMASS=444.9982\nEXACTMASS=400.0\nADDUCT=[M+FA]\nEND IONS\n\
         BEGIN IONS\nPEPMASS=399.9995\nEXACTMASS=400.0\nADDUCT=[M]\nEND IONS\n\
         BEGIN IONS\nPEPMASS=399.9995\nEXACTMASS=400.0\nADDUCT=[M+Xx]\nEND IONS"
            .lines(),
        |_| {},
    );
    assert_eq!(stats.spectra, 0, "no expected m/z can be computed");
    assert_eq!(stats.unresolved_ionization, 2, "the ion charge is unknown");
    assert_eq!(
        stats.unrecognized_adducts.get("[M+Xx]"),
        Some(&1),
        "an unknown term is still reported as such"
    );
}
