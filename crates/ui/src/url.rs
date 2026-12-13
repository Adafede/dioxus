// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! URL encoding and hostname validation helpers.

use std::fmt::Write as _;

/// Percent-encodes a URL path segment or query parameter value per RFC 3986 unreserved bytes.
pub(crate) fn percent_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Validates card/link hrefs against dangerous schemes (`javascript:`, `data:`, `vbscript:`).
///
/// Permits relative paths, same-document `#fragment` anchors, and `http:`,
/// `https:`, or `mailto:` URLs; rejects empty values, ASCII control characters,
/// leading backslashes, and protocol-relative `//`, `/\`, `\/`, or `\\` URLs.
pub(crate) fn is_safe_href(href: &str) -> bool {
    let trimmed = href.trim();
    if trimmed.is_empty()
        || trimmed.bytes().any(|b| b.is_ascii_control())
        || matches!(trimmed.as_bytes().first(), Some(b'\\'))
        || matches!(
            trimmed.as_bytes().get(..2),
            Some([b'/' | b'\\', b'/' | b'\\'])
        )
    {
        return false;
    }
    let authority_end = trimmed.find(['/', '\\', '?', '#']).unwrap_or(trimmed.len());
    match trimmed
        .get(..authority_end)
        .unwrap_or(trimmed)
        .split_once(':')
    {
        Some((scheme, _)) => {
            scheme.eq_ignore_ascii_case("https")
                || scheme.eq_ignore_ascii_case("http")
                || scheme.eq_ignore_ascii_case("mailto")
        }
        None => true,
    }
}

/// Validates a DNS hostname according to RFC 1035/1123 label rules before interpolating into URLs.
pub(crate) fn is_valid_domain(domain: &str) -> bool {
    !domain.is_empty()
        && domain.len() <= 253
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encode_path_encodes_slashes_and_special_chars() {
        assert_eq!(percent_encode_path("/"), "%2F");
        assert_eq!(
            percent_encode_path("/dioxus/cxsmiles-yoga/"),
            "%2Fdioxus%2Fcxsmiles-yoga%2F"
        );
    }

    #[test]
    fn validates_hostnames_and_rejects_injection_payloads() {
        assert!(is_valid_domain("tools.example.org"));
        assert!(!is_valid_domain(""));
        assert!(!is_valid_domain("-bad"));
        assert!(!is_valid_domain("a..b"));
        assert!(!is_valid_domain("foo/bar"));
        assert!(!is_valid_domain("evil.example\" onload=\"alert(1)"));
    }

    #[test]
    fn validates_safe_hrefs_and_blocks_executable_schemes() {
        assert!(is_safe_href("https://example.org/app"));
        assert!(is_safe_href("HTTP://example.org"));
        assert!(is_safe_href("mailto:team@example.org"));
        assert!(is_safe_href("./lipid-selecto-rs/"));
        assert!(is_safe_href("/dioxus/#apps"));
        assert!(is_safe_href("#main-content"));

        assert!(!is_safe_href(""));
        assert!(!is_safe_href("   "));
        assert!(
            !is_safe_href("//evil.example/payload"),
            "blocks // protocol-relative"
        );
        assert!(
            !is_safe_href(r"\\evil.example/payload"),
            "blocks \\\\ protocol-relative"
        );
        assert!(
            !is_safe_href(r"/\evil.example/payload"),
            "blocks /\\ protocol-relative"
        );
        assert!(
            !is_safe_href(r"\/evil.example/payload"),
            "blocks \\/ protocol-relative"
        );
        assert!(!is_safe_href(r"\evil.example"), "blocks leading backslash");
        assert!(!is_safe_href("javascript:alert(1)"));
        assert!(!is_safe_href("java\tscript:alert(1)"));
        assert!(!is_safe_href("data:text/html,<script>alert(1)</script>"));
        assert!(!is_safe_href("vbscript:msgbox(1)"));
    }
}
