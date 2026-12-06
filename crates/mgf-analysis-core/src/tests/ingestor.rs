// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use std::collections::HashMap;

use mgf::{MgfBlock, MgfHeader};

use crate::ingestor::{ingest_lines, record_block};
use crate::{MAX_RAW_RETENTION_BYTES, PrecursorStats, WarningDetail, append_retained_line};

#[test]
fn keeps_full_precision_when_computing_error() {
    let block = MgfBlock {
        header: MgfHeader {
            latest_precursor_mz: Some(100.1234),
            exact_mass: Some(100.123_456_789),
            charge: Some("1".to_string()),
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
    let expected_error = 100.1234_f64 - 100.123_456_789_f64;
    assert!((metrics.abs_error_da_mean - expected_error.abs()).abs() < 1e-12);
}

#[test]
fn pepmass_with_intensity_and_missing_are_handled_properly() {
    let scored = ingest_lines(
        "BEGIN IONS\nPEPMASS=400.0 1234.5\nEXACTMASS=400.0\nEND IONS".lines(),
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
