// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! MSP and mzML readers on the committed fixtures.

use std::io::BufReader;

use mgf::{MgfBlock, MspLineParser, MzmlError, parse_msp, read_mzml};

fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|err| unreachable!("{}: {err}", path.display()))
}

fn peaks(block: &MgfBlock) -> Vec<(f64, Option<f64>)> {
    block.peaks.iter().map(|p| (p.mz, p.intensity)).collect()
}

#[test]
fn msp_records_fill_the_mgf_header_and_peaks() {
    let blocks = parse_msp(&fixture("library.msp"));
    assert_eq!(blocks.len(), 2);
    let [caffeine, citrate] = blocks.as_slice() else {
        unreachable!("two records");
    };
    let h = &caffeine.header;
    assert_eq!(h.title.as_deref(), Some("Caffeine"));
    assert_eq!(h.effective_adduct(), Some("[M+H]+"));
    assert_eq!(h.latest_precursor_mz, Some(195.0877));
    assert_eq!(h.formula.as_deref(), Some("C8H10N4O2"));
    assert_eq!(h.inchikey.as_deref(), Some("RYYVLZVUVIJVGH-UHFFFAOYSA-N"));
    assert_eq!(h.ms_level, Some(2));
    assert_eq!(h.rt_seconds.map(|t| (t * 10.0).round()), Some(912.0));
    assert_eq!(
        peaks(caffeine),
        [
            (110.0713, Some(20.0)),
            (138.0662, Some(80.0)),
            (195.0877, Some(100.0))
        ]
    );
    assert!(caffeine.terminated);
    assert_eq!(citrate.index, 2);
    assert_eq!(citrate.header.effective_adduct(), Some("[M-H]-"));
    assert_eq!(citrate.header.ion_mode.as_deref(), Some("Negative"));
    assert_eq!(
        peaks(citrate),
        [(111.0088, Some(100.0)), (87.0088, Some(45.0))]
    );
}

#[test]
fn msp_records_split_on_name_without_blank_lines() {
    let mut parser = MspLineParser::new();
    let mut out = Vec::new();
    for line in [
        "\u{feff}Name: A",
        "Num Peaks: 1",
        "100 1",
        "Name: B",
        "PrecursorMZ: 50",
        "Num Peaks: 1",
        "60\t2",
    ] {
        out.extend(parser.push_line(line));
    }
    out.extend(parser.finish());
    let titles: Vec<_> = out.iter().map(|b| b.header.title.clone()).collect();
    assert_eq!(titles, [Some("A".to_string()), Some("B".to_string())]);
    assert_eq!(out.get(1).map(peaks), Some(vec![(60.0, Some(2.0))]));
    assert_eq!(parser.finish(), None);
}

#[test]
fn mzml_spectra_decode_all_supported_encodings() {
    let text = fixture("caffeine.mzML");
    let spectra: Vec<Result<MgfBlock, MzmlError>> =
        read_mzml(BufReader::new(text.as_bytes())).collect();
    assert_eq!(spectra.len(), 3);
    let Some(Ok(ms1)) = spectra.first() else {
        unreachable!("first spectrum decodes");
    };
    assert_eq!(ms1.header.title.as_deref(), Some("scan=1"));
    assert_eq!(ms1.header.ms_level, Some(1));
    assert_eq!(ms1.header.ion_mode.as_deref(), Some("positive"));
    assert_eq!(ms1.header.rt_seconds, Some(90.0));
    assert_eq!(ms1.header.latest_precursor_mz, None);
    assert_eq!(
        peaks(ms1),
        [(195.0877, Some(1000.0)), (196.0911, Some(95.0))]
    );

    let Some(Ok(ms2)) = spectra.get(1) else {
        unreachable!("second spectrum decodes");
    };
    assert_eq!(ms2.index, 2);
    assert_eq!(ms2.header.ms_level, Some(2));
    assert_eq!(ms2.header.rt_seconds, Some(91.2));
    assert_eq!(ms2.header.latest_precursor_mz, Some(195.0877));
    assert_eq!(ms2.header.charge.as_deref(), Some("1+"));
    assert_eq!(
        peaks(ms2),
        [
            (110.0713, Some(20.0)),
            (138.0662, Some(80.0)),
            (195.0877, Some(100.0))
        ]
    );

    assert!(matches!(
        spectra.get(2),
        Some(Err(MzmlError::Unsupported(_)))
    ));
}

#[test]
fn malformed_mzml_is_an_error_not_a_panic() {
    let broken = "<mzML><run><spectrumList><spectrum id=\"x\"><binaryDataArrayList>\
                  <binaryDataArray><cvParam accession=\"MS:1000514\"/><binary>!!!</binary>\
                  </binaryDataArray></binaryDataArrayList></spectrum></run></mzML>";
    let out: Vec<_> = read_mzml(BufReader::new(broken.as_bytes())).collect();
    assert!(matches!(out.first(), Some(Err(MzmlError::Decode(_)))));
    let truncated: Vec<_> = read_mzml(BufReader::new(
        "<mzML><run><spectrum id=\"a\"></mzML>".as_bytes(),
    ))
    .collect();
    assert!(truncated.iter().all(Result::is_err) || truncated.is_empty());
}

#[test]
fn mzml_integer_arrays_are_refused_not_read_as_floats() {
    // m/z 100 as a 64-bit float; one 4-byte intensity, typed below.
    let doc = |intensity_type: &str| {
        format!(
            "<mzML><run><spectrumList><spectrum id=\"x\"><binaryDataArrayList>\
             <binaryDataArray><cvParam accession=\"MS:1000523\"/>\
             <cvParam accession=\"MS:1000514\"/><binary>AAAAAAAAWUA=</binary></binaryDataArray>\
             <binaryDataArray><cvParam accession=\"{intensity_type}\"/>\
             <cvParam accession=\"MS:1000515\"/><binary>AAB6RA==</binary></binaryDataArray>\
             </binaryDataArrayList></spectrum></spectrumList></run></mzML>"
        )
    };
    let read = |text: String| read_mzml(BufReader::new(text.as_bytes())).next();
    // 32-bit integer.
    assert!(matches!(
        read(doc("MS:1000519")),
        Some(Err(MzmlError::Unsupported(_)))
    ));
    // 32-bit float, and an accession that says nothing about the encoding.
    for float in ["MS:1000521", "MS:1000042"] {
        assert_eq!(
            read(doc(float)).and_then(Result::ok).as_ref().map(peaks),
            Some(vec![(100.0, Some(1000.0))])
        );
    }
}

#[test]
fn mzml_param_groups_apply_where_they_are_referenced() {
    // Spectrum and array descriptions sit in referenceableParamGroups, as
    // ProteoWizard writes them; m/z 100 and intensity 1000 as 64-bit floats.
    // The parameter after the list belongs to no group.
    let text = "<mzML><referenceableParamGroupList>\
        <referenceableParamGroup id=\"ms2\"><cvParam accession=\"MS:1000511\" value=\"2\"/>\
        <cvParam accession=\"MS:1000129\"/></referenceableParamGroup>\
        <referenceableParamGroup id=\"mz\"><cvParam accession=\"MS:1000523\"></cvParam>\
        <cvParam accession=\"MS:1000514\"/></referenceableParamGroup>\
        <referenceableParamGroup id=\"int\"><cvParam accession=\"MS:1000523\"/>\
        <cvParam accession=\"MS:1000515\"/></referenceableParamGroup>\
        </referenceableParamGroupList><softwareList><software>\
        <cvParam accession=\"MS:1000521\"/></software></softwareList>\
        <run><spectrumList><spectrum id=\"x\">\
        <referenceableParamGroupRef ref=\"ms2\"/><binaryDataArrayList>\
        <binaryDataArray><referenceableParamGroupRef ref=\"mz\"/>\
        <binary>AAAAAAAAWUA=</binary></binaryDataArray>\
        <binaryDataArray><referenceableParamGroupRef ref=\"int\"/>\
        <binary>AAAAAABAj0A=</binary></binaryDataArray>\
        </binaryDataArrayList></spectrum></spectrumList></run></mzML>";
    let Some(Ok(block)) = read_mzml(BufReader::new(text.as_bytes())).next() else {
        unreachable!("the spectrum decodes");
    };
    assert_eq!(block.header.ms_level, Some(2));
    assert_eq!(block.header.ion_mode.as_deref(), Some("negative"));
    assert_eq!(peaks(&block), [(100.0, Some(1000.0))]);
}
