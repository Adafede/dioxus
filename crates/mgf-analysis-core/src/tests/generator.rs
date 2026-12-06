// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

use crate::{CalibrationModel, generate_recalibrated_mgf};

#[test]
fn generate_recalibrated_mgf_no_model_returns_verbatim() {
    let input = "BEGIN IONS\nTITLE=test\nPEPMASS=500.0000\n100.0 50\nEND IONS";
    assert_eq!(
        generate_recalibrated_mgf(input, CalibrationModel::None),
        input
    );
}

#[test]
fn generate_recalibrated_mgf_with_tof_and_orbitrap() {
    let tof_in = "BEGIN IONS\nTITLE=test\nPEPMASS=500.0000\nCHARGE=1\n100.0 50\n200.0 100\n500.01 200\nEND IONS";
    let tof_out = generate_recalibrated_mgf(tof_in, CalibrationModel::tof(1.0));
    assert_ne!(tof_in, tof_out);
    assert!(tof_out.contains("99.99") && tof_out.contains("199.99"));

    let orb_in = "\
BEGIN IONS
TITLE=orb
PEPMASS=500.0000 999
500.0050 200.0 extra_col
200.0000 50.5 keep_tag
END IONS
BEGIN IONS
TITLE=no_ms2_precursor
PEPMASS=500.0000
150.0000 25.0
END IONS";
    let orb_out = generate_recalibrated_mgf(orb_in, CalibrationModel::orbitrap(1.0));
    assert!(orb_out.contains("TITLE=orb\nPEPMASS=500.0000 999\n"));
    assert!(
        orb_out
            .lines()
            .any(|line| line.starts_with("199.998") && line.ends_with(" 50.5 keep_tag")),
        "unexpected output: {orb_out:?}"
    );
    assert!(orb_out.contains("TITLE=no_ms2_precursor\nPEPMASS=500.0000\n150.0000 25.0\nEND IONS"));
}

#[test]
fn generate_recalibrated_mgf_preserves_block_boundaries_global_params_and_separators() {
    let multi = "BEGIN IONS\nTITLE=a\nPEPMASS=500.0\n100.0 5\nEND IONS\n\
                 BEGIN IONS\nTITLE=b\nPEPMASS=600.0\n100.0 5\nEND IONS\n\
                 BEGIN IONS\nTITLE=c\nPEPMASS=700.0\n100.0 5\nEND IONS";
    let out = generate_recalibrated_mgf(multi, CalibrationModel::tof(1.0));
    assert_eq!(out.matches("BEGIN IONS").count(), 3);
    assert_eq!(out.matches("END IONS").count(), 3);
    for title in ["a", "b", "c"] {
        assert!(out.contains(&format!("TITLE={title}")));
    }
    assert!(!out.contains("\n\n"));

    let with_sep = "COM=test\nBEGIN IONS\nTITLE=a\nPEPMASS=500.0\n100.0 5\nEND IONS\n\n\
                    BEGIN IONS\nTITLE=b\nPEPMASS=600.0\n100.0 5\nEND IONS";
    let sep_out = generate_recalibrated_mgf(with_sep, CalibrationModel::tof(1.0));
    assert!(sep_out.starts_with("COM=test\n"));
    assert!(sep_out.contains("END IONS\n\nBEGIN IONS"));

    let unterminated = "BEGIN IONS\nTITLE=open\nPEPMASS=500.0\n500.01 10\n100.0 5";
    let unterm_out = generate_recalibrated_mgf(unterminated, CalibrationModel::tof(1.0));
    assert!(
        !unterm_out.contains("END IONS"),
        "unterminated EOF block must not get synthetic END IONS: {unterm_out:?}"
    );
}

#[test]
fn generate_recalibrated_mgf_ignores_non_finite_or_negative_peak_lines() {
    let input = "\
BEGIN IONS
TITLE=bad_peaks
PEPMASS=500.0000
NaN 100.0
Inf 50.0
-10.0 50.0
150.0 -5.0
150.0 NaN
500.0100 200.0
200.0000 50.0
END IONS";
    let out = generate_recalibrated_mgf(input, CalibrationModel::tof(1.0));
    assert!(out.contains("NaN 100.0\n"), "NaN m/z passed through: {out}");
    assert!(out.contains("Inf 50.0\n"), "Inf m/z passed through: {out}");
    assert!(
        out.contains("-10.0 50.0\n"),
        "negative m/z passed through: {out}"
    );
    assert!(
        out.contains("150.0 -5.0\n"),
        "negative intensity passed through: {out}"
    );
    assert!(
        out.contains("150.0 NaN\n"),
        "NaN intensity passed through: {out}"
    );
    assert!(
        out.contains("199.99 50\n"),
        "valid fragment recalibrated: {out}"
    );
}

#[test]
fn generate_recalibrated_mgf_handles_bom_and_nested_unclosed_begin_ions() {
    let bom = "\u{feff}BEGIN IONS\nTITLE=bom\nPEPMASS=500.0\n500.01 100\n200.0 50\nEND IONS";
    let bom_out = generate_recalibrated_mgf(bom, CalibrationModel::tof(1.0));
    assert!(
        bom_out.contains("199.99 50\n"),
        "BOM-prefixed first block must recalibrate: {bom_out:?}"
    );

    let nested = "\
BEGIN IONS
TITLE=unclosed_first
PEPMASS=300.0
110.0 10
BEGIN IONS
TITLE=second
PEPMASS=500.0
500.01 200
200.0 50
END IONS";
    let nested_out = generate_recalibrated_mgf(nested, CalibrationModel::tof(1.0));
    assert!(
        nested_out.contains("TITLE=unclosed_first\nPEPMASS=300.0\n110.0 10\nBEGIN IONS\n"),
        "unclosed first block fragments must remain at original PEPMASS=300: {nested_out:?}"
    );
    assert!(
        nested_out.contains("199.99 50\nEND IONS"),
        "second block must recalibrate independently: {nested_out:?}"
    );

    let immediate_pepmass =
        "COM=preamble\nBEGIN IONS\nPEPMASS=500.0\n500.01 100\n200.0 50\nEND IONS";
    let immediate_out = generate_recalibrated_mgf(immediate_pepmass, CalibrationModel::tof(1.0));
    assert!(
        immediate_out.starts_with("COM=preamble\nBEGIN IONS\nPEPMASS=500.0\n"),
        "preamble before BEGIN IONS must remain verbatim: {immediate_out:?}"
    );
    assert!(
        immediate_out.contains("199.99 50\nEND IONS"),
        "block starting immediately with PEPMASS= must recalibrate: {immediate_out:?}"
    );
}
