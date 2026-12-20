// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! SVG allowlist validation for molecule depictions injected into the DOM.

use std::borrow::Cow;

const ALLOWED_ELEMENTS: [&str; 14] = [
    "svg", "g", "path", "rect", "circle", "ellipse", "line", "polygon", "polyline", "text",
    "tspan", "defs", "clippath", "title",
];

const BLOCKED_ATTRS: [&str; 5] = ["href", "xlink:href", "src", "action", "formaction"];

const BLOCKED_VALUE_SCHEMES: [&str; 4] = [
    "javascript:",
    "vbscript:",
    "data:text/html",
    "data:image/svg+xml",
];

/// Returns `true` when `svg` is a plain `<svg>` document free of active scripts,
/// external references, `<style>` elements, or inline event handlers.
#[must_use]
pub(crate) fn is_safe_svg(svg: &str) -> bool {
    let trimmed = svg.trim();
    let Some(body) = strip_optional_xml_decl(trimmed) else {
        return false;
    };
    if !body
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("<svg"))
    {
        return false;
    }

    let bytes = body.as_bytes();
    let mut pos = 0usize;
    let mut stack: Vec<String> = Vec::new();
    let mut root_closed = false;

    while pos < bytes.len() {
        let Some(rel_lt) = body.get(pos..).and_then(|s| s.find('<')) else {
            // Trailing text after root `</svg>` must be whitespace only.
            return root_closed && body.get(pos..).is_some_and(|s| s.trim().is_empty());
        };
        if root_closed {
            // Any tag after root `</svg>` is rejected.
            return false;
        }
        if let Some(after_open) = body
            .get(pos..)
            .and_then(|s| s.get(rel_lt..))
            .and_then(|s| s.strip_prefix("<!--"))
        {
            let Some((comment_body, after_close)) = after_open.split_once("-->") else {
                return false;
            };
            if comment_body.contains('<')
                || comment_body.contains('>')
                || comment_body.contains("--")
                || comment_body.ends_with('-')
            {
                return false;
            }
            pos = body.len().saturating_sub(after_close.len());
            continue;
        }
        let tag_start = pos + rel_lt + 1;
        let Some(tag_end) = find_tag_end(bytes, tag_start) else {
            return false;
        };
        let Some(tag_inner) = body.get(tag_start..tag_end) else {
            return false;
        };
        if !validate_tag(tag_inner, &mut stack) {
            return false;
        }
        pos = tag_end + 1;
        if stack.is_empty() {
            root_closed = true;
        }
    }

    root_closed
}

/// Filters an optional raw SVG string, dropping unsafe or malformed markup.
#[must_use]
pub(crate) fn sanitize_svg(svg: Option<String>) -> Option<String> {
    svg.and_then(|markup| {
        is_safe_svg(&markup)
            .then(|| strip_optional_xml_decl(markup.trim()).map(str::to_owned))
            .flatten()
    })
}

fn strip_optional_xml_decl(trimmed: &str) -> Option<&str> {
    if trimmed
        .get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case("<?xml"))
    {
        let rest = trimmed.get(5..)?;
        let (decl, after) = rest.split_once("?>")?;
        if decl.contains(['<', '>']) {
            return None;
        }
        Some(after.trim_start())
    } else {
        Some(trimmed)
    }
}

fn find_tag_end(bytes: &[u8], mut idx: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    while let Some(&b) = bytes.get(idx) {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else {
            match b {
                b'\'' | b'"' => quote = Some(b),
                b'<' => return None,
                b'>' => return Some(idx),
                _ => {}
            }
        }
        idx += 1;
    }
    None
}

fn validate_tag(tag_inner: &str, stack: &mut Vec<String>) -> bool {
    let inner = tag_inner.trim();
    if inner.is_empty() {
        return false;
    }

    if let Some(close_name) = inner.strip_prefix('/') {
        let name = close_name.trim().to_ascii_lowercase();
        if !ALLOWED_ELEMENTS.contains(&name.as_str()) {
            return false;
        }
        return stack.pop().is_some_and(|open| open == name);
    }

    let (attr_region, self_closing) = inner
        .strip_suffix('/')
        .map_or((inner, false), |prefix| (prefix.trim_end(), true));

    let name_end = attr_region
        .find(|c: char| c.is_ascii_whitespace())
        .unwrap_or(attr_region.len());
    let Some(raw_name) = attr_region.get(..name_end) else {
        return false;
    };
    let elem = raw_name.to_ascii_lowercase();
    if stack.is_empty() && elem != "svg" {
        return false;
    }
    if !ALLOWED_ELEMENTS.contains(&elem.as_str()) {
        return false;
    }

    let attrs_str = attr_region.get(name_end..).unwrap_or("");
    if !validate_attributes(attrs_str) {
        return false;
    }

    if !self_closing {
        stack.push(elem);
    }
    true
}

fn validate_attributes(attrs_str: &str) -> bool {
    let bytes = attrs_str.as_bytes();
    let mut i = 0usize;
    loop {
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }

        let name_start = i;
        while bytes
            .get(i)
            .is_some_and(|&b| !b.is_ascii_whitespace() && b != b'=')
        {
            i += 1;
        }
        let Some(raw_attr) = attrs_str.get(name_start..i) else {
            return false;
        };
        if !is_safe_attr_name(raw_attr) {
            return false;
        }

        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        if bytes.get(i) != Some(&b'=') {
            continue;
        }
        i += 1;
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }

        let Some(&quote_or_val) = bytes.get(i) else {
            return false;
        };
        let val = if quote_or_val == b'\'' || quote_or_val == b'"' {
            i += 1;
            let val_start = i;
            while bytes.get(i).is_some_and(|&b| b != quote_or_val) {
                i += 1;
            }
            if bytes.get(i) != Some(&quote_or_val) {
                return false;
            }
            let slice = attrs_str.get(val_start..i).unwrap_or("");
            i += 1;
            slice
        } else {
            let val_start = i;
            while bytes.get(i).is_some_and(|&b| !b.is_ascii_whitespace()) {
                i += 1;
            }
            attrs_str.get(val_start..i).unwrap_or("")
        };

        if !is_safe_attr_value(val) {
            return false;
        }
    }
    true
}

fn is_safe_attr_name(raw_attr: &str) -> bool {
    let bytes = raw_attr.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == b'_')
        || !rest
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':' | b'.'))
    {
        return false;
    }
    let cleaned = raw_attr.to_ascii_lowercase();
    let local = cleaned
        .rsplit_once(':')
        .map_or(cleaned.as_str(), |(_, local)| local);
    for candidate in [cleaned.as_str(), local] {
        if BLOCKED_ATTRS.contains(&candidate) {
            return false;
        }
        if let Some(suffix) = candidate.strip_prefix("on")
            && !suffix.is_empty()
            && suffix.bytes().all(|b| b.is_ascii_alphabetic())
        {
            return false;
        }
    }
    true
}

fn is_safe_attr_value(raw_val: &str) -> bool {
    let decoded = decode_numeric_entities(raw_val);
    let compact: String = decoded
        .chars()
        .filter(|c| !c.is_control() && !c.is_ascii_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    !BLOCKED_VALUE_SCHEMES
        .iter()
        .any(|scheme| compact.contains(scheme))
}

fn decode_numeric_entities(input: &str) -> Cow<'_, str> {
    if !input.contains('&') {
        return Cow::Borrowed(input);
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        if let Some(after_hash) = after.strip_prefix('#') {
            let (is_hex, digits_src) = after_hash
                .strip_prefix(['x', 'X'])
                .map_or((false, after_hash), |hex| (true, hex));
            let digit_count = digits_src
                .bytes()
                .take_while(|&b| {
                    if is_hex {
                        b.is_ascii_hexdigit()
                    } else {
                        b.is_ascii_digit()
                    }
                })
                .count();
            if digit_count > 0
                && let Some(digits) = digits_src.get(..digit_count)
                && let Some(ch) = u32::from_str_radix(digits, if is_hex { 16 } else { 10 })
                    .ok()
                    .and_then(char::from_u32)
            {
                out.push(ch);
                let tail = digits_src.get(digit_count..).unwrap_or("");
                rest = tail.strip_prefix(';').unwrap_or(tail);
                continue;
            }
        } else if let Some((name, tail)) = after.split_once(';') {
            let decoded = if name.eq_ignore_ascii_case("colon") {
                Some(':')
            } else if name.eq_ignore_ascii_case("tab") {
                Some('\t')
            } else if name.eq_ignore_ascii_case("newline") {
                Some('\n')
            } else {
                None
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = tail;
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    Cow::Owned(out)
}
