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

/// Reads one spectrum whose content is `body`.
fn read_spectrum(body: &str) -> Option<Result<MgfBlock, MzmlError>> {
    let doc = format!(
        "<mzML><run><spectrumList><spectrum id=\"x\">{body}</spectrum></spectrumList></run></mzML>"
    );
    read_mzml(BufReader::new(doc.as_bytes())).next()
}

/// A binary array with the given cvParam accessions and base64 data.
fn array(accessions: &[&str], data: &str) -> String {
    let params = accessions
        .iter()
        .map(|a| format!("<cvParam accession=\"{a}\"/>"))
        .collect::<Vec<_>>()
        .concat();
    format!("<binaryDataArray>{params}<binary>{data}</binary></binaryDataArray>")
}

#[test]
fn mzml_precursor_is_the_first_selected_ion() {
    let ion = |mz: &str, charge: &str| {
        format!(
            "<precursor><selectedIonList><selectedIon>\
             <cvParam accession=\"MS:1000744\" value=\"{mz}\"/>\
             <cvParam accession=\"MS:1000041\" value=\"{charge}\"/>\
             </selectedIon></selectedIonList></precursor>"
        )
    };
    // A charge state outside a selected ion, then two precursors.
    let body = format!(
        "<cvParam accession=\"MS:1000129\"/><cvParam accession=\"MS:1000041\" value=\"3\"/>\
         <cvParam accession=\"MS:1000744\" value=\"99.5\"/>\
         <precursorList>{}{}</precursorList>",
        ion("300.5", "2"),
        ion("150.25", "1")
    );
    let block = read_spectrum(&body).and_then(Result::ok);
    let header = block.as_ref().map(|b| &b.header);
    assert_eq!(
        header.and_then(|h| h.latest_precursor_mz),
        Some(300.5),
        "the first selected ion gives the precursor m/z"
    );
    assert_eq!(
        header.and_then(|h| h.charge.as_deref()),
        Some("2-"),
        "the charge takes the sign of the scan polarity"
    );
}

#[test]
fn mzml_peaks_need_matching_arrays_and_a_positive_mz() {
    const MZ: [&str; 2] = ["MS:1000523", "MS:1000514"];
    const INTENSITY: [&str; 2] = ["MS:1000521", "MS:1000515"];
    // m/z 0 and 100 as 64-bit floats, intensities 1000 and 1000 as 32-bit.
    let two_mz = array(&MZ, "AAAAAAAAAAAAAAAAAABZQA==");
    let two_intensities = array(&INTENSITY, "AAB6RAAAekQ=");
    let one_intensity = array(&INTENSITY, "AAB6RA==");

    let read = |body: String| read_spectrum(&body);
    assert_eq!(
        read(format!("{two_mz}{two_intensities}"))
            .and_then(Result::ok)
            .as_ref()
            .map(peaks),
        Some(vec![(100.0, Some(1000.0))]),
        "a peak at m/z 0 is dropped"
    );
    assert_eq!(
        read(two_mz.clone())
            .and_then(Result::ok)
            .as_ref()
            .map(peaks),
        Some(vec![(100.0, None)]),
        "an m/z array alone is a spectrum without intensities"
    );
    let mismatch = read(format!("{two_mz}{one_intensity}")).and_then(Result::err);
    assert_eq!(
        mismatch.map(|e| e.to_string()).as_deref(),
        Some("mzML binary array: 2 m/z values but 1 intensities")
    );
    // Five bytes cannot be 32-bit values.
    assert!(matches!(
        read(format!("{two_mz}{}", array(&INTENSITY, "AAB6RAA="))),
        Some(Err(MzmlError::Decode(_)))
    ));
    // Data marked zlib that is not a zlib stream.
    assert!(matches!(
        read(array(
            &["MS:1000523", "MS:1000574", "MS:1000514"],
            "AAAAAAAAWUA="
        )),
        Some(Err(MzmlError::Decode(_)))
    ));
}

#[test]
fn mzml_compressions_other_than_zlib_are_refused() {
    // Truncation, zstd and grid encoding, over bytes that would also read as
    // 32-bit floats.
    for compression in ["MS:1003088", "MS:1003780", "MS:1003785", "MS:1003826"] {
        let spectrum = read_spectrum(&array(
            &["MS:1000521", "MS:1000514", compression],
            "AADIQg==",
        ));
        assert!(
            matches!(spectrum, Some(Err(MzmlError::Unsupported(_)))),
            "{compression}: {spectrum:?}"
        );
    }
}

#[test]
fn mzml_charge_has_no_sign_without_a_polarity() {
    let block = read_spectrum(
        "<precursor><selectedIonList><selectedIon>\
         <cvParam accession=\"MS:1000744\" value=\"300.5\"/>\
         <cvParam accession=\"MS:1000041\" value=\"2\"/>\
         </selectedIon></selectedIonList></precursor>",
    )
    .and_then(Result::ok);
    assert_eq!(block.and_then(|b| b.header.charge).as_deref(), Some("2"));
}
