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

const fn is_retryable_error(err: &FetchError) -> bool {
    err.is_retryable() || matches!(err, FetchError::Http { status: 429, .. })
}

/// POSTs `query` to `url`, retrying once on retryable failures (including HTTP 429)
/// and returning the first error.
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
        Err(cause) if !is_retryable_error(&cause) => Err(cause),
        Err(cause) => post(http, url, query, format).await.or(Err(cause)),
    }
}

async fn post(
    http: &impl Http,
    url: &str,
    query: &str,
    format: ResponseFormat,
) -> Result<String, FetchError> {
    let response = http
        .post(
            url,
            format.accept(),
            form_body_for_endpoint(url, query, format),
        )
        .await?;
    let status = response.status();
    let body = response.bytes().await?;

    if !(200..300).contains(&status) {
        return Err(FetchError::Http {
            status,
            message: summarise(&body),
        });
    }
    if body.is_empty() {
        return Err(FetchError::Empty);
    }

    String::from_utf8(body.to_vec())
        .map_err(|e| FetchError::Parse(format!("the response was not UTF-8: {e}")))
}

pub(crate) fn form_body_for_endpoint(url: &str, query: &str, format: ResponseFormat) -> String {
    let mut body = String::with_capacity(query.len() + 32);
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
    if url != WDQS_WIKIDATA
        && let Some(action) = format.qlever_action()
    {
        body.push_str("&action=");
        body.push_str(action);
    }
    body
}

#[cfg(test)]
pub(crate) fn form_body(query: &str, format: ResponseFormat) -> String {
    form_body_for_endpoint(QLEVER_WIKIDATA, query, format)
}

fn html_title(text: &str) -> Option<&str> {
    let (_, rest) = text.split_once("<title>")?;
    let (raw, _) = rest.split_once("</title>")?;
    let title = raw.trim();
    (!title.is_empty()).then_some(title)
}

pub(crate) fn summarise(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let line = html_title(&text)
        .or_else(|| text.lines().map(str::trim).find(|l| !l.is_empty()))
        .unwrap_or("the endpoint gave no reason");

    match line.char_indices().nth(MAX_MESSAGE_CHARS) {
        Some((byte_idx, _)) => line
            .get(..byte_idx)
            .map_or_else(|| line.to_string(), |prefix| format!("{prefix}…")),
        None => line.to_string(),
    }
}
