// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Validation tests for mzML empty elements, deferred polarity, zlib cap, and MSP RT units.

use std::io::Cursor;

use base64::Engine as _;

use crate::{parse_msp, read_mzml};

fn encode_f64_zlib_b64(values: &[f64]) -> String {
    let mut raw = Vec::with_capacity(values.len() * 8);
    for &v in values {
        raw.extend_from_slice(&v.to_le_bytes());
    }
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 1);
    base64::engine::general_purpose::STANDARD.encode(compressed)
}

#[test]
fn mzml_handles_empty_elements_and_deferred_negative_polarity() -> Result<(), String> {
    let mz_b64 = encode_f64_zlib_b64(&[111.0088, 191.0197]);
    let int_b64 = encode_f64_zlib_b64(&[1000.0, 250.0]);
    let xml = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<mzML>
  <run>
    <spectrumList count="2">
      <spectrum id="empty_spec" index="0" defaultArrayLength="0"/>
      <spectrum id="neg_spec" index="1" defaultArrayLength="2">
        <cvParam accession="MS:1000511" name="ms level" value="2"/>
        <precursorList count="1">
          <precursor>
            <selectedIonList count="1">
              <selectedIon>
                <cvParam accession="MS:1000744" name="selected ion m/z" value="191.0197"/>
                <cvParam accession="MS:1000041" name="charge state" value="1"/>
              </selectedIon>
            </selectedIonList>
          </precursor>
        </precursorList>
        <scanList count="1">
          <scan>
            <cvParam accession="MS:1000129" name="negative scan"/>
          </scan>
        </scanList>
        <binaryDataArrayList count="3">
          <binaryDataArray>
            <cvParam accession="MS:1000523" name="64-bit float"/>
            <cvParam accession="MS:1000514" name="m/z array"/>
            <binary/>
          </binaryDataArray>
          <binaryDataArray>
            <cvParam accession="MS:1000523" name="64-bit float"/>
            <cvParam accession="MS:1000574" name="zlib compression"/>
            <cvParam accession="MS:1000514" name="m/z array"/>
            <binary>{mz_b64}</binary>
          </binaryDataArray>
          <binaryDataArray>
            <cvParam accession="MS:1000523" name="64-bit float"/>
            <cvParam accession="MS:1000574" name="zlib compression"/>
            <cvParam accession="MS:1000515" name="intensity array"/>
            <binary>{int_b64}</binary>
          </binaryDataArray>
        </binaryDataArrayList>
      </spectrum>
    </spectrumList>
  </run>
</mzML>"#
    );
    let mut blocks = Vec::new();
    for item in read_mzml(Cursor::new(xml.as_bytes())) {
        blocks.push(item.map_err(|e| e.to_string())?);
    }
    assert_eq!(
        blocks.len(),
        2,
        "both empty and populated spectra must emit"
    );
    let first = blocks.first().ok_or("missing first block")?;
    assert!(
        first.peaks.is_empty(),
        "empty <spectrum/> must have no peaks"
    );
    let second = blocks.get(1).ok_or("missing second block")?;
    assert_eq!(
        second.header.charge.as_deref(),
        Some("1-"),
        "MS:1000041 charge must pick up negative polarity emitted later in <scanList>"
    );
    assert_eq!(second.peaks.len(), 2, "second spectrum must decode 2 peaks");
    Ok(())
}

#[test]
fn msp_parses_unit_attached_retention_times() {
    let text = "\
Name: rt_seconds
PrecursorMZ: 200.1
RT: 12.5s
Num Peaks: 1
100.0 50.0

Name: rt_minutes
PrecursorMZ: 200.1
RT: 1.5min
Num Peaks: 1
100.0 50.0
";
    let blocks = parse_msp(text);
    assert_eq!(blocks.len(), 2, "expected 2 MSP blocks");
    let rt_s = blocks.first().and_then(|b| b.header.rt_seconds);
    let rt_m = blocks.get(1).and_then(|b| b.header.rt_seconds);
    assert_eq!(rt_s, Some(12.5), "12.5s must parse as 12.5 seconds");
    assert_eq!(rt_m, Some(90.0), "1.5min must parse as 90.0 seconds");
}

#[test]
fn mzml_rejects_oversized_zlib_payload() {
    let raw = vec![0u8; 256 * 1024 * 1024 + 64];
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 1);
    drop(raw);
    let b64 = base64::engine::general_purpose::STANDARD.encode(compressed);
    let xml = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<mzML>
  <run>
    <spectrumList count="1">
      <spectrum id="bomb" index="0" defaultArrayLength="1">
        <binaryDataArrayList count="2">
          <binaryDataArray>
            <cvParam accession="MS:1000523" name="64-bit float"/>
            <cvParam accession="MS:1000574" name="zlib compression"/>
            <cvParam accession="MS:1000514" name="m/z array"/>
            <binary>{b64}</binary>
          </binaryDataArray>
          <binaryDataArray>
            <cvParam accession="MS:1000523" name="64-bit float"/>
            <cvParam accession="MS:1000515" name="intensity array"/>
            <binary>AAAAAAAA8D8=</binary>
          </binaryDataArray>
        </binaryDataArrayList>
      </spectrum>
    </spectrumList>
  </run>
</mzML>"#
    );
    let mut reader = read_mzml(Cursor::new(xml.as_bytes()));
    let result = reader.next();
    assert!(
        matches!(result, Some(Err(_))),
        "mzML zlib payload exceeding 256 MiB must fail cleanly, got {result:?}"
    );
}

#[test]
fn msp_and_mzml_cover_header_error_and_param_group_paths() {
    let msp = "\
THIS_HEADER_KEY_EXCEEDS_THIRTY_TWO_BYTES_LIMIT: ignored
PrecursorMZ: 200.1
Charge: 2+
ExactMass: 398.18
RT: 15.0
100.0 50.0
";
    let blocks = parse_msp(msp);
    assert_eq!(
        blocks.len(),
        1,
        "block starting without Name must still parse"
    );
    let first = blocks.first();
    assert_eq!(
        first.and_then(|b| b.header.charge.as_deref()),
        Some("2+"),
        "Charge header must be parsed"
    );
    assert_eq!(
        first.and_then(|b| b.header.exact_mass),
        Some(398.18),
        "ExactMass header must be parsed"
    );

    // Mismatched m/z vs intensity array lengths + Display/Debug impls.
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<mzML>
  <referenceableParamGroupList count="1">
    <referenceableParamGroup id="grp1">
      <cvParam accession="MS:1000511" name="ms level" value="2"/>
    </referenceableParamGroup>
  </referenceableParamGroupList>
  <run>
    <spectrumList count="1">
      <spectrum id="mismatch" index="0" defaultArrayLength="2">
        <referenceableParamGroupRef ref="grp1"/>
        <binaryDataArrayList count="2">
          <binaryDataArray>
            <cvParam accession="MS:1000523" name="64-bit float"/>
            <cvParam accession="MS:1000514" name="m/z array"/>
            <binary>AAAAAAAA8D8AAAAAAAAAQA==</binary>
          </binaryDataArray>
          <binaryDataArray>
            <cvParam accession="MS:1000523" name="64-bit float"/>
            <cvParam accession="MS:1000515" name="intensity array"/>
            <binary>AAAAAAAA8D8=</binary>
          </binaryDataArray>
        </binaryDataArrayList>
      </spectrum>
    </spectrumList>
  </run>
</mzML>"#;
    let mut reader = read_mzml(Cursor::new(xml.as_bytes()));
    let dbg = format!("{reader:?}");
    assert!(
        dbg.contains("MzmlReader"),
        "Debug output must name MzmlReader"
    );
    let err = reader.next().and_then(Result::err);
    assert!(
        err.is_some_and(|e| e.to_string().contains("m/z values")),
        "mismatched binary arrays must report decode error"
    );
    assert!(
        crate::MzmlError::Xml("bad".to_string())
            .to_string()
            .contains("XML"),
        "Xml error Display"
    );
    assert!(
        crate::MzmlError::Unsupported("numpress".to_string())
            .to_string()
            .contains("not supported"),
        "Unsupported error Display"
    );
}
