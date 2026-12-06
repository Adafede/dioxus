// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the json-count-rs project

use super::{columns, count_str};
use crate::JsonCountError;

#[test]
fn top_level_scalars_and_containers_match_expected_counts() {
    for (input, expected) in [
        ("{}", 0),
        ("[]", 0),
        ("42", 1),
        ("true", 1),
        ("false", 1),
        ("null", 0),
        (r#""""#, 0),
        (r#""hello""#, 1),
        (r#""hello\nworld""#, 1),
        (r#"{"a":1,"b":null}"#, 1),
        (r#"{"a":null,"b":null}"#, 0),
        (r#"{"a":"hello"}"#, 1),
        (r#"{"a":""}"#, 0),
        (r#"{"a":true,"b":42,"c":false}"#, 3),
        (r#"{"a":1,"e":{"f":42}}"#, 2),
        (r#"{"items":[1,2,3]}"#, 3),
        (r#"{"a":{"b":{"c":[1,null]}},"d":true}"#, 2),
        (r#"{"a":"hello\nworld"}"#, 1),
        (r#"{ "a" : 1 , "b" : null , "c" : true }"#, 2),
        (r#"{"a":1}  "#, 1),
        (r#"{"a":[[1]]}"#, 1),
    ] {
        assert_eq!(count_str(input), Ok(expected), "count failed for {input}");
    }
    assert_eq!(
        columns("", 64),
        Ok(Vec::new()),
        "empty top-level document returns empty columns"
    );
    assert!(
        matches!(count_str(""), Err(JsonCountError::UnexpectedEof(_))),
        "empty value stream returns UnexpectedEof"
    );
    assert!(
        matches!(
            count_str(r#"{"a":1"#),
            Err(JsonCountError::UnexpectedEof(_))
        ),
        "truncated container returns UnexpectedEof"
    );
}

#[test]
fn column_object_and_empty_string_rules() {
    assert_eq!(
        columns(r#"{"a":1,"b":2,"c":3}"#, 64),
        Ok(vec![
            ("a".to_string(), 1),
            ("b".to_string(), 1),
            ("c".to_string(), 1)
        ]),
        "one entry per key"
    );
    assert_eq!(
        columns(r#"{"x":[1,null,2,{"y":3},null]}"#, 64),
        Ok(vec![("x".to_string(), 3)]),
        "nested keys do not count; only non-null leaves count"
    );
    assert_eq!(
        columns("   \t\n ", 4),
        Ok(Vec::new()),
        "whitespace-only input has no columns"
    );
    assert_eq!(
        columns(r#"{"":1,"b":""}"#, 4),
        Ok(vec![(String::new(), 1), ("b".to_string(), 0)]),
        "top-level empty key allowed"
    );
    assert_eq!(
        columns(r#"{"x":[{"":1}]}"#, 64),
        Ok(vec![("x".to_string(), 1)]),
        "nested empty key counts 0, value 1"
    );
    assert_eq!(
        columns(r#"{"x":["\\"]}"#, 64),
        Ok(vec![("x".to_string(), 1)]),
        "escaped backslash string is non-empty"
    );
    assert_eq!(columns("{}", 64), Ok(Vec::new()), "empty object");
    assert_eq!(columns("[]", 64), Ok(Vec::new()), "empty array");
}

#[test]
fn row_arrays_and_duplicate_keys_count_correctly() {
    let doc = r#"[{"id":"0","qc":null,"peaks":[[91.0,0.1],[125.0,0.3]]},{},{"id":"1","qc":"ok","peaks":[]},{"id":"2","qc":"","peaks":[[100.0,1.0]]}]"#;
    let whole = Ok(vec![
        ("id".to_string(), 3),
        ("qc".to_string(), 1),
        ("peaks".to_string(), 2),
    ]);
    for chunk in [1, 2, 3, 5, 7, 13, 64, doc.len()] {
        assert_eq!(
            columns(doc, chunk),
            whole,
            "chunk size {chunk} changed row-array result"
        );
    }

    for chunk in [1, 4, 64] {
        assert_eq!(
            columns(r#"[{"a":1,"a":2},{"a":3}]"#, chunk),
            Ok(vec![("a".to_string(), 2)]),
            "at most once per row"
        );
        assert_eq!(
            columns(r#"[{"a":null,"a":2}]"#, chunk),
            Ok(vec![("a".to_string(), 1)]),
            "null then non-null in same row"
        );
        assert_eq!(
            columns(r#"{"a":1,"a":2}"#, chunk),
            Ok(vec![("a".to_string(), 2)]),
            "duplicate top-level key sums"
        );
    }
}

#[test]
fn escaped_quotes_and_backslashes_in_keys_and_values() {
    assert_eq!(
        columns(r#"{"k":"a\"b","z":"c\\","y":null}"#, 4),
        Ok(vec![
            ("k".to_string(), 1),
            ("z".to_string(), 1),
            ("y".to_string(), 0)
        ]),
        "escaped quotes and backslashes do not corrupt following columns"
    );
    assert_eq!(
        columns(r#"{"a\"b":1,"c\u0041d":2}"#, 4),
        Ok(vec![("a\"b".to_string(), 1), ("cAd".to_string(), 1)]),
        "escaped key names preserved"
    );
}

#[test]
fn malformed_json_and_limits_are_rejected() {
    assert_eq!(
        columns("[1,2,3]", 64),
        Err(JsonCountError::ExpectedTopLevelObject),
        "non-object array items rejected"
    );
    assert_eq!(
        columns(r#"{"k" 1}"#, 64),
        Err(JsonCountError::ExpectedColon),
        "missing colon rejected"
    );
    for (input, expected) in [
        (r#"{"a":1,}"#, JsonCountError::TrailingCommaInObject),
        (r#"[{"a":1},]"#, JsonCountError::TrailingCommaInArray),
        (r#"{"a":1 "b":2}"#, JsonCountError::ExpectedCommaOrBrace),
        (
            r#"[{"a":1}{"b":2}]"#,
            JsonCountError::ExpectedCommaOrBracket,
        ),
        (r#"{"a":1]}"#, JsonCountError::ExpectedCommaOrBrace),
        ("{}{}", JsonCountError::TrailingContent),
        ("[]1", JsonCountError::TrailingContent),
        (r#"{"a":]}"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":}}"#, JsonCountError::InvalidBareScalar),
        (
            r#"{"a":{"b":]}"#,
            JsonCountError::MismatchedClosingDelimiter,
        ),
        (
            r#"{"a":{"b":}}"#,
            JsonCountError::MismatchedClosingDelimiter,
        ),
        (r#"{"a":[}]}"#, JsonCountError::MismatchedClosingDelimiter),
        (r#"{"a":{]}}"#, JsonCountError::ExpectedOpeningQuote),
        (
            r#"{"a":{"b":1]}"#,
            JsonCountError::MismatchedClosingDelimiter,
        ),
        (r#"{"a":[1}"#, JsonCountError::MismatchedClosingDelimiter),
        (r#"{"a":{"b":,"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":{"b"::"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":[,"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":[:"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":nulX}"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":[nul]}"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":tr}"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":-}"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":+1}"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":1.}"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":1./}"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":1e+}"#, JsonCountError::InvalidBareScalar),
        (r#"{"a":01}"#, JsonCountError::InvalidBareScalar),
        (
            r#"{"a":[1,2,"b":3]}"#,
            JsonCountError::ExpectedCommaOrBracket,
        ),
        (r#"{"a":{"b"}}"#, JsonCountError::ExpectedColon),
        (r#"{"a":{"b":1,}}"#, JsonCountError::TrailingCommaInObject),
        (r#"{"a":[1,]}"#, JsonCountError::TrailingCommaInArray),
        (r#"{"a":[1 2]}"#, JsonCountError::ExpectedCommaOrBracket),
        (r#"{"a":{"x" "y":1}}"#, JsonCountError::ExpectedColon),
        (
            r#"{"a":{"x":1 "y":2}}"#,
            JsonCountError::ExpectedCommaOrBrace,
        ),
        (
            "{\"k\":\"bad\nchar\"}",
            JsonCountError::UnescapedControlChar,
        ),
        (r#"{"k":"bad\qescape"}"#, JsonCountError::InvalidEscape),
        (r#"{"k":"\u+041"}"#, JsonCountError::InvalidEscape),
        (
            r#"{"k":{"nested":"\u00zz"}}"#,
            JsonCountError::InvalidEscape,
        ),
    ] {
        assert_eq!(
            columns(input, 4),
            Err(expected),
            "expected exact error for {input}"
        );
    }

    for input in [
        r#"{"a":1"#,
        r#"[{"a":1}"#,
        r#"{"k":"a\"#,
        r#"{"k":"abc"#,
        r#"{"k":1"#,
    ] {
        assert!(
            matches!(columns(input, 4), Err(JsonCountError::UnexpectedEof(_))),
            "expected UnexpectedEof for {input}"
        );
    }

    assert_eq!(
        columns(r#"{"a"::"#, 4),
        Err(JsonCountError::InvalidBareScalar),
        "colon where scalar starts inside object is InvalidBareScalar"
    );
}

#[test]
fn truncated_eof_and_rfc8259_number_edge_cases() {
    for input in [r#"{"a":"#, r#"{"a""#, r#"{"a":1,"#, r#"[{"a":1},"#] {
        assert!(
            matches!(columns(input, 4), Err(JsonCountError::UnexpectedEof(_))),
            "expected UnexpectedEof for {input}"
        );
    }

    for num_input in [
        r#"{"a":-01}"#,
        r#"{"a":00}"#,
        r#"{"a":0.e1}"#,
        r#"{"a":1e++1}"#,
    ] {
        assert_eq!(
            columns(num_input, 4),
            Err(JsonCountError::InvalidBareScalar),
            "invalid RFC 8259 number rejected: {num_input}"
        );
    }
    for bad_ws in ["{\"a\"\x0B:1}", "{\"a\":\x0C1}"] {
        assert!(
            columns(bad_ws, 4).is_err(),
            "non-JSON whitespace rejected: {bad_ws:?}"
        );
    }
}

#[test]
fn deep_nesting_and_scalar_length_limits() {
    assert_eq!(
        columns(r#"{"a":{"b":{"c":[1,{"k":"v"},null,false]}}}"#, 2),
        Ok(vec![("a".to_string(), 3)]),
        "deep nested objects/arrays count only non-empty leaves (1, \"v\", and false)"
    );

    let depth_ok = format!(
        "{}1{}",
        "[".repeat(crate::container::MAX_NESTING_DEPTH),
        "]".repeat(crate::container::MAX_NESTING_DEPTH)
    );
    assert_eq!(
        count_str(&depth_ok),
        Ok(1),
        "nesting at exact MAX_NESTING_DEPTH succeeds"
    );
    let depth_over = format!(
        "{}1{}",
        "[".repeat(crate::container::MAX_NESTING_DEPTH + 1),
        "]".repeat(crate::container::MAX_NESTING_DEPTH + 1)
    );
    assert_eq!(
        count_str(&depth_over),
        Err(JsonCountError::MaxDepthExceeded),
        "nesting over MAX_NESTING_DEPTH returns MaxDepthExceeded"
    );

    let max_scalar = "1".repeat(65_536);
    assert_eq!(
        columns(&format!(r#"{{"n":{max_scalar}}}"#), 65_536),
        Ok(vec![("n".to_string(), 1)]),
        "64 KiB scalar allowed"
    );
    let over_scalar = "1".repeat(65_537);
    assert_eq!(
        columns(&format!(r#"{{"n":{over_scalar}}}"#), 65_536),
        Err(JsonCountError::ScalarTooLong),
        "scalar over 64 KiB rejected"
    );
}

#[test]
fn valid_and_invalid_utf8_in_streams() {
    assert_eq!(
        columns(r#"{"é":"€","😀":["é","€","😀"]}"#, 3),
        Ok(vec![("é".to_string(), 1), ("😀".to_string(), 3)]),
        "valid 2-, 3-, and 4-byte UTF-8 keys and values parse across chunks"
    );

    for bad_utf8 in [
        b"{\"k\":\"\xff\"}".as_slice(),
        b"{\"k\":\"\xc3\"}".as_slice(),
        b"{\"k\":\"\xc3 \"}".as_slice(),
        b"{\"k\":\"\xe0\x80\x80\"}".as_slice(),
        b"{\"k\":\"\xed\xa0\x80\"}".as_slice(),
        b"{\"k\":\"\xf4\x90\x80\x80\"}".as_slice(),
        b"{\"\xff\":1}".as_slice(),
        b"{\"\xc3 \":1}".as_slice(),
        b"{\"a\":{\"b\":\"\xf4\x90\x80\x80\"}}".as_slice(),
    ] {
        let mut cur = super::cursor(bad_utf8, 1);
        assert_eq!(
            futures_executor::block_on(crate::scanner::scan_columns(&mut cur)),
            Err(JsonCountError::InvalidUtf8),
            "invalid UTF-8 rejected at chunk_size=1: {bad_utf8:?}"
        );
    }
}
