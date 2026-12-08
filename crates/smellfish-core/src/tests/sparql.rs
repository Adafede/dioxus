// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::sparql::{
    MAX_MESSAGE_CHARS, QLEVER_PUBCHEM, QLEVER_WIKIDATA, WDQS_WIKIDATA, form_body,
    form_body_for_endpoint, run_query, summarise,
};
use futures_executor::block_on;
use lotus_search::testing::Scripted;
use lotus_search::{FetchError, ResponseFormat};

const ASK: &str = "SELECT ?s WHERE { ?s ?p ?o }";

#[test]
fn form_body_encodes_query_and_format_action() {
    assert_eq!(
        form_body(ASK, ResponseFormat::SparqlJson),
        "query=SELECT%20%3Fs%20WHERE%20%7B%20%3Fs%20%3Fp%20%3Fo%20%7D&timeout=30s&action=sparql_json_export",
        "QLever SPARQL JSON form body must include timeout and action"
    );
    assert_eq!(
        form_body("ASK", ResponseFormat::NTriples),
        "query=ASK&timeout=30s",
        "QLever NTriples form body must include timeout and omit action"
    );
    let body = form_body("SELECT ?s { ?s ?p \"a&b\" }", ResponseFormat::Csv);
    assert_eq!(
        body.matches("&action=").count(),
        1,
        "CSV form body must include one action parameter: {body}"
    );
    assert!(
        body.contains("%26b"),
        "query literal ampersand must be percent-encoded: {body}"
    );

    let pubchem_body = form_body_for_endpoint(QLEVER_PUBCHEM, ASK, ResponseFormat::SparqlJson);
    assert!(
        pubchem_body.contains("&timeout=30s&action=sparql_json_export"),
        "PubChem QLever body must include timeout and action parameter: {pubchem_body}"
    );

    let wdqs_body = form_body_for_endpoint(WDQS_WIKIDATA, ASK, ResponseFormat::SparqlJson);
    assert!(
        !wdqs_body.contains("&action=") && !wdqs_body.contains("&timeout="),
        "WDQS body must omit QLever timeout and action parameters: {wdqs_body}"
    );
    let qlever_body = form_body_for_endpoint(QLEVER_WIKIDATA, ASK, ResponseFormat::SparqlJson);
    assert!(
        qlever_body.contains("&timeout=30s&action=sparql_json_export"),
        "QLever body must include timeout and action parameter: {qlever_body}"
    );
}

#[test]
fn summarise_prefers_html_title_and_truncates() {
    let body = b"<html>\n<head><title>502 Bad Gateway</title></head>\n</html>";
    assert_eq!(
        summarise(body),
        "502 Bad Gateway",
        "HTML error body must extract <title>"
    );
    assert_eq!(
        summarise(br#"{"exception":"Variable ?s was not declared"}"#),
        "Variable ?s was not declared",
        "compact JSON must extract exception value"
    );
    assert_eq!(
        summarise(b"{\n  \"exception\": \"Operation timed out. Last operation: Sort\"\n}"),
        "Operation timed out. Last operation: Sort",
        "pretty-printed QLever JSON must extract exception instead of '{{'"
    );
    assert_eq!(
        summarise(
            br#"{"errorType":"internal_server_error","message":"io.netty.channel.ConnectTimeoutException: timed out"}"#
        ),
        "io.netty.channel.ConnectTimeoutException: timed out",
        "WDQS v2 JSON must extract message field"
    );
    assert_eq!(
        summarise(b"{\n  \"unknown\": 123\n}"),
        r#""unknown": 123"#,
        "unrecognized multi-line JSON must skip lone '{{' line"
    );
    let long = summarise("x".repeat(500).as_bytes());
    assert!(long.ends_with('…'), "{long}");
    assert_eq!(
        long.chars().count(),
        MAX_MESSAGE_CHARS + 1,
        "truncated summary must be MAX_MESSAGE_CHARS plus ellipsis"
    );
    assert_eq!(
        summarise(b""),
        "the endpoint gave no reason",
        "empty error body must use default message"
    );
}

#[test]
fn run_query_routes_url_and_handles_retries_deterministically() -> Result<(), FetchError> {
    let ok_http = Scripted::new(vec![(200, r#"{"head":{"vars":["s"]}}"#)]);
    let body = block_on(run_query(
        &ok_http,
        QLEVER_PUBCHEM,
        ASK,
        ResponseFormat::SparqlJson,
    ))?;
    assert_eq!(
        body, r#"{"head":{"vars":["s"]}}"#,
        "PubChem 200 response body must pass through unchanged"
    );
    assert_eq!(
        ok_http.endpoints(),
        [QLEVER_PUBCHEM],
        "run_query must hit the requested endpoint"
    );
    assert_eq!(ok_http.call_count(), 1, "200 response must not retry");

    let rejected = Scripted::new(vec![(400, "syntax error"), (200, "[]")]);
    let err = block_on(run_query(
        &rejected,
        WDQS_WIKIDATA,
        ASK,
        ResponseFormat::SparqlJson,
    ))
    .err();
    assert_eq!(
        err,
        Some(FetchError::Http {
            status: 400,
            message: "syntax error".into(),
        }),
        "HTTP 400 must surface Http error"
    );
    assert_eq!(rejected.call_count(), 1, "HTTP 400 must not retry");

    let recovered = Scripted::new(vec![(503, ""), (200, "[]")]);
    block_on(run_query(
        &recovered,
        QLEVER_WIKIDATA,
        ASK,
        ResponseFormat::SparqlJson,
    ))?;
    assert_eq!(
        recovered.call_count(),
        2,
        "HTTP 503 must retry once and succeed"
    );

    let gateway_down = Scripted::new(vec![(502, "<title>502 Bad Gateway</title>")]);
    gateway_down.then_always_from(0, 502, "<title>502 Bad Gateway</title>");
    let err_down = block_on(run_query(
        &gateway_down,
        QLEVER_WIKIDATA,
        ASK,
        ResponseFormat::SparqlJson,
    ))
    .err();
    assert_eq!(
        err_down,
        Some(FetchError::Http {
            status: 502,
            message: "502 Bad Gateway".into(),
        }),
        "repeated 502 must report summarised title"
    );
    assert_eq!(
        gateway_down.call_count(),
        2,
        "HTTP 502 must retry at most once"
    );

    let network_down = Scripted::new(vec![(0, "")]);
    let err_net = block_on(run_query(
        &network_down,
        WDQS_WIKIDATA,
        ASK,
        ResponseFormat::SparqlJson,
    ))
    .err();
    assert!(
        matches!(err_net, Some(FetchError::Network(_))),
        "{err_net:?}"
    );
    assert_eq!(
        network_down.call_count(),
        2,
        "network error must retry once"
    );

    let empty = Scripted::new(vec![(200, "")]);
    let err_empty = block_on(run_query(
        &empty,
        QLEVER_WIKIDATA,
        ASK,
        ResponseFormat::SparqlJson,
    ))
    .err();
    assert_eq!(
        err_empty,
        Some(FetchError::Empty),
        "empty 200 body must return FetchError::Empty"
    );
    assert_eq!(empty.call_count(), 1, "empty 200 body must not retry");
    Ok(())
}

#[test]
fn run_query_classifies_timeouts_and_wdqs_rate_limits() -> Result<(), FetchError> {
    // QLever HTTP 429 is a query timeout and must not retry.
    let qlever_timeout = Scripted::new(vec![
        (429, "{\n  \"exception\": \"Operation timed out\"\n}"),
        (200, "ok"),
    ]);
    let err_qlever_timeout = block_on(run_query(
        &qlever_timeout,
        QLEVER_WIKIDATA,
        ASK,
        ResponseFormat::SparqlJson,
    ))
    .err();
    assert_eq!(
        err_qlever_timeout,
        Some(FetchError::TimedOut {
            budget: Some("30s".into()),
            message: "Operation timed out".into(),
        }),
        "QLever 429 timeout JSON must map to FetchError::TimedOut"
    );
    assert_eq!(
        qlever_timeout.call_count(),
        1,
        "QLever 429 timeout must not retry"
    );

    // WDQS gateway/backend/Java timeouts must map to TimedOut and not retry.
    for (status, body) in [
        (504, r#"{"errorType":"gateway_timeout"}"#),
        (504, r#"{"errorType":"backend_timeout"}"#),
        (
            500,
            "java.util.concurrent.TimeoutException: query timed out",
        ),
    ] {
        let wdqs_timeout = Scripted::new(vec![(status, body), (200, "ok")]);
        let err_wdqs_timeout = block_on(run_query(
            &wdqs_timeout,
            WDQS_WIKIDATA,
            ASK,
            ResponseFormat::SparqlJson,
        ))
        .err();
        assert!(
            matches!(
                err_wdqs_timeout,
                Some(FetchError::TimedOut { budget: None, .. })
            ),
            "WDQS timeout ({status}: {body}) must map to TimedOut: {err_wdqs_timeout:?}"
        );
        assert_eq!(
            wdqs_timeout.call_count(),
            1,
            "WDQS timeout ({status}) must not retry"
        );
    }

    // WDQS HTTP 429 is a REST Gateway rate limit and must retry once.
    let rate_limited = Scripted::new(vec![(429, "rate limited"), (200, "ok")]);
    let ok_429 = block_on(run_query(
        &rate_limited,
        WDQS_WIKIDATA,
        ASK,
        ResponseFormat::SparqlJson,
    ))?;
    assert_eq!(ok_429, "ok", "WDQS 429 retry must succeed on 200");
    assert_eq!(rate_limited.call_count(), 2, "WDQS 429 must retry once");
    Ok(())
}

#[test]
fn run_query_classifies_qlever_rate_limits_and_client_budgets_without_retry() {
    for (label, body, expected_msg) in [
        ("rate limit text", "rate limit", "rate limit"),
        (
            "nginx 429 HTML",
            "<html><head><title>429 Too Many Requests</title></head></html>",
            "429 Too Many Requests",
        ),
        (
            "QLever rolling client budget JSON",
            r#"{"exception":"The query was rejected because the queries from auto-ab0a1bf4 have used up their budget of 600s of query time per 3600s"}"#,
            "The query was rejected because the queries from auto-ab0a1bf4 have used up their budget of 600s of query time per 3600s",
        ),
        (
            "QLever client-query-time runtime parameter JSON",
            r#"{"exception":"rejected by client-query-time-long-budget"}"#,
            "rejected by client-query-time-long-budget",
        ),
    ] {
        let qlever_rate_limit = Scripted::new(vec![(429, body), (200, "ok")]);
        let err_qlever_rate = block_on(run_query(
            &qlever_rate_limit,
            QLEVER_WIKIDATA,
            ASK,
            ResponseFormat::SparqlJson,
        ))
        .err();
        assert_eq!(
            err_qlever_rate,
            Some(FetchError::Http {
                status: 429,
                message: expected_msg.into(),
            }),
            "QLever 429 ({label}) must remain FetchError::Http"
        );
        assert_eq!(
            qlever_rate_limit.call_count(),
            1,
            "QLever 429 ({label}) must never retry"
        );
    }
}

#[test]
fn run_query_preserves_non_timeout_wdqs_http_errors() {
    // Non-timeout WDQS 500 and 504 (and 400 carrying timeout text) must remain FetchError::Http and retry on 5xx.
    for (status, body, expected_calls) in [
        (
            500,
            r#"{"errorType":"internal_server_error","message":"ConnectTimeoutException"}"#,
            2,
        ),
        (504, "plain 504 gateway error", 2),
        (400, "gateway_timeout", 1),
    ] {
        let wdqs_http = Scripted::new(vec![(status, body), (status, body)]);
        let err_wdqs_http = block_on(run_query(
            &wdqs_http,
            WDQS_WIKIDATA,
            ASK,
            ResponseFormat::SparqlJson,
        ))
        .err();
        assert!(
            matches!(err_wdqs_http, Some(FetchError::Http { status: s, .. }) if s == status),
            "non-timeout WDQS ({status}: {body}) must return FetchError::Http: {err_wdqs_http:?}"
        );
        assert_eq!(
            wdqs_http.call_count(),
            expected_calls,
            "WDQS ({status}) must match expected retry count"
        );
    }
}
