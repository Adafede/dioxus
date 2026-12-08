// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Transport-agnostic SPARQL over HTTP request encoding, retry, and error summarization.

use lotus_search::{FetchError, Http, HttpResponse, ResponseFormat, Service};
use std::fmt::Write as _;

/// `PubChem`'s public `QLever` SPARQL endpoint.
pub(crate) const QLEVER_PUBCHEM: &str = "https://qlever.dev/api/pubchem";
/// `LOTUS` / Wikidata `QLever` SPARQL endpoint.
pub(crate) const QLEVER_WIKIDATA: &str = Service::Qlever.url();
/// Wikidata Query Service SPARQL endpoint.
pub(crate) const WDQS_WIKIDATA: &str = Service::Wdqs.url();

pub(crate) const MAX_MESSAGE_CHARS: usize = 200;
const CLIENT_ID: &str = concat!(
    "smellfish-rs/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/Adafede/dioxus)"
);
const QLEVER_TIMEOUT: &str = "30s";

fn is_qlever_endpoint(url: &str) -> bool {
    url == QLEVER_WIKIDATA || url == QLEVER_PUBCHEM
}

fn is_rate_limit_message(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("too many")
        || lower.contains("rate limit")
        || lower.contains("used up their budget")
        || lower.contains("client-query-time-")
}

fn is_qlever_query_timeout(url: &str, status: u16, message: &str) -> bool {
    status == 429 && is_qlever_endpoint(url) && !is_rate_limit_message(message)
}

fn has_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn is_wdqs_query_timeout(url: &str, status: u16, body: &[u8]) -> bool {
    !is_qlever_endpoint(url)
        && ((status >= 500 && has_bytes(body, b"java.util.concurrent.TimeoutException"))
            || (status == 504
                && (has_bytes(body, b"gateway_timeout") || has_bytes(body, b"backend_timeout"))))
}

fn is_retryable_error(url: &str, err: &FetchError) -> bool {
    err.is_retryable()
        || (!is_qlever_endpoint(url) && matches!(err, FetchError::Http { status: 429, .. }))
}

/// POSTs `query` to `url`, retrying once on transient failures (and `WDQS` HTTP 429
/// rate limits) without retrying `QLever` 429 query timeouts, and returning the first error.
///
/// # Errors
///
/// Returns the first [`FetchError`] encountered on transport/HTTP/decode failure.
pub(crate) async fn run_query(
    http: &impl Http,
    url: &str,
    query: &str,
    format: ResponseFormat,
) -> Result<String, FetchError> {
    match post(http, url, query, format).await {
        Ok(body) => Ok(body),
        Err(cause) if !is_retryable_error(url, &cause) => Err(cause),
        Err(cause) => post(http, url, query, format).await.or(Err(cause)),
    }
}

async fn post(
    http: &impl Http,
    url: &str,
    query: &str,
    format: ResponseFormat,
) -> Result<String, FetchError> {
    let headers = [("api-user-agent", CLIENT_ID.to_string())];
    let response = http
        .post_form(
            url,
            format.accept(),
            form_body_for_endpoint(url, query, format),
            &headers,
        )
        .await?;
    let status = response.status();
    let body = response.bytes().await?;

    if !(200..300).contains(&status) {
        let message = summarise(&body);
        if is_qlever_query_timeout(url, status, &message) {
            return Err(FetchError::TimedOut {
                budget: Some(QLEVER_TIMEOUT.to_string()),
                message,
            });
        }
        if is_wdqs_query_timeout(url, status, &body) {
            return Err(FetchError::TimedOut {
                budget: None,
                message,
            });
        }
        return Err(FetchError::Http { status, message });
    }
    if body.is_empty() {
        return Err(FetchError::Empty);
    }

    String::from_utf8(body.to_vec())
        .map_err(|e| FetchError::Parse(format!("the response was not UTF-8: {e}")))
}

pub(crate) fn form_body_for_endpoint(url: &str, query: &str, format: ResponseFormat) -> String {
    let mut body = String::with_capacity(query.len() + 48);
    body.push_str("query=");
    for &byte in query.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                body.push(char::from(byte));
            }
            other => {
                let _ = write!(body, "%{other:02X}");
            }
        }
    }
    if is_qlever_endpoint(url) {
        body.push_str("&timeout=");
        body.push_str(QLEVER_TIMEOUT);
        if let Some(action) = format.qlever_action() {
            body.push_str("&action=");
            body.push_str(action);
        }
    }
    body
}

#[cfg(test)]
pub(crate) fn form_body(query: &str, format: ResponseFormat) -> String {
    form_body_for_endpoint(QLEVER_WIKIDATA, query, format)
}

fn json_error_message(body: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let obj = value.as_object()?;
    ["exception", "message"].iter().find_map(|key| {
        obj.get(*key)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    })
}

fn html_title(text: &str) -> Option<&str> {
    let (_, rest) = text.split_once("<title>")?;
    let (raw, _) = rest.split_once("</title>")?;
    let title = raw.trim();
    (!title.is_empty()).then_some(title)
}

pub(crate) fn summarise(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let extracted = json_error_message(body);
    let line = extracted
        .as_deref()
        .or_else(|| html_title(&text))
        .or_else(|| {
            text.lines()
                .map(str::trim)
                .find(|l| !l.is_empty() && !matches!(*l, "{" | "}"))
        })
        .unwrap_or("the endpoint gave no reason");

    match line.char_indices().nth(MAX_MESSAGE_CHARS) {
        Some((byte_idx, _)) => line
            .get(..byte_idx)
            .map_or_else(|| line.to_string(), |prefix| format!("{prefix}…")),
        None => line.to_string(),
    }
}
