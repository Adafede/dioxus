// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the json-count-rs project

//! Chunk-boundary invariance checks for `ScalarDfa`, fast-prefix scanning, and `BlobLines::next_line_borrowed`.

use futures_executor::block_on;
use stream_io::{BlobLines, SliceSource};

use crate::JsonCountError;

const CHUNK_SIZES: &[usize] = &[1, 2, 3, 7, 13, 64, 511, 4096];

#[test]
fn column_counts_and_borrowed_lines_are_chunk_size_invariant() -> Result<(), String> {
    let json = r#"[
        {"id":"r1","val":null,"ok":true,"n":0,"f":-1.25e+4,"esc":"a\nb","nested":{"k":[1,"",false,{}]}},
        {"val":"x","id":"r2","extra":"\"q\"","n":42},
        {"id":"","val":1,"f":0.0,"ok":false,"esc":"\u0041"}
    ]"#;
    let baseline = super::columns(json, 4096).map_err(|e| format!("{e}"))?;
    for &chunk in CHUNK_SIZES {
        let got = super::columns(json, chunk).map_err(|e| format!("chunk={chunk}: {e}"))?;
        assert_eq!(
            got, baseline,
            "json-count-core output changed at chunk_size={chunk}"
        );
    }

    let text = "alpha\r\nbeta\ngamma\r\ndelta";
    let expected = vec!["alpha", "beta", "gamma", "delta"];
    for &chunk in CHUNK_SIZES {
        let got = block_on(async {
            let mut reader =
                BlobLines::new(SliceSource::new(text.as_bytes()), |_, _| {}).with_chunk_size(chunk);
            let mut lines = Vec::new();
            while let Some(line) = reader.next_line_borrowed().await? {
                lines.push(line.into_owned());
            }
            Ok::<_, stream_io::StreamError>(lines)
        })
        .map_err(|e| format!("chunk={chunk}: {e}"))?;
        assert_eq!(
            got, expected,
            "BlobLines::next_line_borrowed changed at chunk_size={chunk}"
        );
    }
    Ok(())
}

#[test]
fn scalar_too_long_keeps_precedence_over_invalid_bare_scalar() {
    let mut bad_long = String::from("xyz");
    bad_long.push_str(&"9".repeat(65_536));
    let doc = format!(r#"{{"k":{bad_long}}}"#);
    for &chunk in &[7_usize, 1024, 4096] {
        assert_eq!(
            super::columns(&doc, chunk),
            Err(JsonCountError::ScalarTooLong),
            "ScalarTooLong must precede InvalidBareScalar at chunk={chunk}"
        );
    }
}

#[test]
fn scalar_dfa_and_fast_prefix_error_paths() {
    for bad in [
        r#"{"a":-a}"#,
        r#"{"a":0a}"#,
        r#"{"a":1a}"#,
        r#"{"a":1e}"#,
        r#"{"a":1ea}"#,
        r#"{"a":1e+a}"#,
        r#"{"a":1.a}"#,
        r#"{"a":1.2e}"#,
        r#"{"a":1.2e-x}"#,
        r#"{"a":1,}"#,
        r#"{"a":1 "b":2}"#,
    ] {
        assert!(
            super::columns(bad, 4096).is_err(),
            "malformed JSON `{bad}` must error"
        );
    }
    for ok in [r#"{"a":1.2e3}"#, r#"{"a":1.2e-2}"#, r#"{"a":0e0}"#] {
        assert!(
            super::columns(ok, 4096).is_ok(),
            "valid exponent JSON `{ok}` must parse"
        );
    }
    let long_key = "k".repeat(1_048_577);
    let doc = format!(r#"{{"{long_key}":1}}"#);
    assert_eq!(
        super::columns(&doc, 2_000_000),
        Err(JsonCountError::KeyTooLong),
        "fast prefix must reject keys above MAX_KEY_BYTES"
    );
    let mut bufs = crate::container::ScanBuffers::default();
    assert!(
        matches!(
            crate::container::scan_container_slice(b"", &mut bufs),
            Ok(None)
        ),
        "empty slice returns Ok(None)"
    );
    assert_eq!(
        crate::container::scan_container_slice(b"x", &mut bufs),
        Err(JsonCountError::ExpectedTopLevelObject),
        "non-container prefix errors"
    );
}
