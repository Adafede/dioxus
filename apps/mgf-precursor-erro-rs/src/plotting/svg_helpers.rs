// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! SVG legend injection, XML escaping, and responsive `viewBox` normalization.

use std::fmt::Write as _;

use mgf_analysis_core::{floor_to_usize, usize_to_f64};

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

pub(super) fn inject_before_closing_svg(
    mut svg: String,
    render: impl FnOnce(&mut String),
) -> String {
    let Some(pos) = svg.rfind("</svg>") else {
        return svg;
    };
    let closing = svg.split_off(pos);
    render(&mut svg);
    svg.push_str(&closing);
    svg
}

pub(super) fn embed_svg_legend<L: AsRef<str>, C: AsRef<str>>(
    svg: String,
    items: &[(L, C)],
    title: &str,
    width: f64,
    height: f64,
) -> String {
    if items.is_empty() || !svg.contains("</svg>") {
        return svg;
    }

    let row_h = 13.5;
    let inset: f64 = 8.0;
    let title_w = 64.0;
    let max_chars = items
        .iter()
        .map(|(lbl, _)| lbl.as_ref().len())
        .max()
        .unwrap_or(0);
    let col_w = (usize_to_f64(max_chars) * 5.6).clamp(72.0, 140.0) + 44.0;
    let avail_w = width.mul_add(0.9, -(title_w + 50.0));
    let per_row = floor_to_usize((avail_w / col_w).floor().max(1.0));
    let rows = items.len().div_ceil(per_row);

    let panel_width = usize_to_f64(per_row.min(items.len()))
        .mul_add(col_w, title_w + 34.0)
        .min(inset.mul_add(-2.0, width));
    let panel_height = usize_to_f64(rows).mul_add(row_h, 32.0);
    let left_x = ((width - panel_width) / 2.0)
        .max(inset)
        .min(width - panel_width - inset);
    let top_y = (height - panel_height - inset).max(inset);
    let hdr_x = left_x + 10.0;
    let hdr_y = top_y + 17.0;
    let items_x = hdr_x + title_w + 10.0;
    let bg_y = top_y - 2.0;
    let title_xml = xml_escape(title);

    inject_before_closing_svg(svg, |out| {
        let _ = write!(
            out,
            "\n<g><rect x=\"{left_x}\" y=\"{bg_y}\" width=\"{panel_width}\" height=\"{panel_height}\" fill=\"#ffffff\" /><text x=\"{hdr_x}\" y=\"{hdr_y}\" font-family=\"Inter, sans-serif\" font-size=\"10.5\" font-weight=\"500\" fill=\"#111827\">{title_xml}</text>"
        );
        for (idx, (lbl, col)) in items.iter().enumerate() {
            let lbl_xml = xml_escape(lbl.as_ref());
            let col_xml = xml_escape(col.as_ref());
            let cell_x = usize_to_f64(idx % per_row).mul_add(col_w, items_x);
            let cell_y = usize_to_f64(idx / per_row).mul_add(row_h, top_y + 15.0);
            let _ = write!(
                out,
                "<g><circle cx=\"{}\" cy=\"{}\" r=\"3.2\" fill=\"{col_xml}\" /><text x=\"{}\" y=\"{}\" font-family=\"Inter, sans-serif\" font-size=\"10\" fill=\"#233548\">{lbl_xml}</text></g>",
                cell_x + 8.0,
                cell_y - 2.0,
                cell_x + 18.0,
                cell_y + 2.0
            );
        }
        out.push_str("</g>\n");
    })
}

fn find_attr_span(tag: &str, attr: &str) -> Option<(usize, usize, usize)> {
    let prefix = format!("{attr}=\"");
    let bytes = tag.as_bytes();
    let mut cursor = 0usize;
    while let Some(offset) = tag.get(cursor..)?.find(&prefix) {
        let start = cursor + offset;
        if start > 0 && bytes.get(start - 1).is_some_and(u8::is_ascii_whitespace) {
            let val_start = start + prefix.len();
            let rel_end = tag.get(val_start..)?.find('"')?;
            return Some((start, val_start, val_start + rel_end + 1));
        }
        cursor = start + prefix.len();
    }
    None
}

fn rewrite_attr(tag: &str, attr: &str, new_value: Option<&str>) -> String {
    let Some((start, val_start, end)) = find_attr_span(tag, attr) else {
        return tag.to_owned();
    };
    let mut out = String::with_capacity(tag.len());
    if let Some(val) = new_value {
        out.push_str(tag.get(..val_start).unwrap_or(""));
        out.push_str(val);
        out.push_str(tag.get(end - 1..).unwrap_or(""));
    } else {
        out.push_str(tag.get(..start.saturating_sub(1)).unwrap_or(""));
        out.push_str(tag.get(end..).unwrap_or(""));
    }
    out
}

#[must_use]
pub(crate) fn make_svg_responsive(mut svg: String) -> String {
    let Some(open) = svg.find("<svg") else {
        return svg;
    };
    let close = svg
        .get(open..)
        .and_then(|rest| rest.find('>').map(|rel| open + rel + 1))
        .unwrap_or(svg.len());
    let Some(tag) = svg.get(open..close) else {
        return svg;
    };

    let dim = |name: &str, fallback: &str| -> String {
        find_attr_span(tag, name)
            .and_then(|(_, vs, end)| tag.get(vs..end - 1))
            .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
            .unwrap_or(fallback)
            .to_owned()
    };
    let vw = dim("width", "900");
    let vh = dim("height", "520");

    let mut updated = rewrite_attr(tag, "width", Some("100%"));
    updated = rewrite_attr(&updated, "height", None);
    for (needle, snippet) in [
        ("viewBox=", format!("<svg viewBox=\"0 0 {vw} {vh}\"")),
        (
            "preserveAspectRatio=",
            "<svg preserveAspectRatio=\"xMidYMid meet\"".to_owned(),
        ),
        (
            "style=",
            "<svg style=\"max-width:100%; display:block; overflow:visible;\"".to_owned(),
        ),
    ] {
        if !updated.contains(needle) {
            updated = updated.replacen("<svg", &snippet, 1);
        }
    }
    svg.replace_range(open..close, &updated);
    svg
}

/// Height of the strip [`with_export_title`] adds above the plot.
#[cfg(any(target_arch = "wasm32", test))]
const EXPORT_TITLE_HEIGHT: u32 = 36;

/// Adds `title` above a plot for a standalone file. On the page the card
/// heading names the plot instead.
#[cfg(any(target_arch = "wasm32", test))]
#[must_use]
pub(crate) fn with_export_title(svg: &str, title: &str) -> String {
    let Some((_, start, end)) = find_attr_span(svg, "viewBox") else {
        return svg.to_owned();
    };
    let dims: Vec<u32> = svg
        .get(start..end - 1)
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|v| v.parse().ok())
        .collect();
    let [0, 0, width, height] = dims.as_slice() else {
        return svg.to_owned();
    };
    let view_box = format!(
        "0 -{EXPORT_TITLE_HEIGHT} {width} {}",
        height + EXPORT_TITLE_HEIGHT
    );
    let title_xml = xml_escape(title);
    inject_before_closing_svg(rewrite_attr(svg, "viewBox", Some(&view_box)), |out| {
        let _ = write!(
            out,
            "<rect x=\"0\" y=\"-{EXPORT_TITLE_HEIGHT}\" width=\"{width}\" height=\"{EXPORT_TITLE_HEIGHT}\" fill=\"#ffffff\" /><text x=\"{}\" y=\"-12\" text-anchor=\"middle\" font-family=\"Inter, sans-serif\" font-size=\"18\" fill=\"#111827\">{title_xml}</text>",
            width / 2
        );
    })
}

#[cfg(test)]
mod tests {
    use super::{embed_svg_legend, make_svg_responsive, with_export_title};

    #[test]
    fn export_title_extends_the_view_box_upwards_and_escapes_text() {
        let page = make_svg_responsive(r#"<svg width="900" height="560"></svg>"#.to_string());
        let out = with_export_title(&page, "Error < 5 ppm");
        assert!(out.contains(r#"viewBox="0 -36 900 596""#), "got: {out}");
        assert!(out.contains("Error &lt; 5 ppm</text>"), "got: {out}");
        assert!(out.ends_with("</svg>"), "got: {out}");

        let bare = "<svg></svg>";
        assert_eq!(
            with_export_title(bare, "T"),
            bare,
            "a plot without a viewBox is returned unchanged"
        );
    }

    #[test]
    fn make_svg_responsive_preserves_1200px_dimensions_in_viewbox() {
        let raw = r#"<svg width="1200" height="400" xmlns="http://www.w3.org/2000/svg"></svg>"#;
        let out = make_svg_responsive(raw.to_string());
        assert!(out.contains(r#"width="100%""#), "got: {out}");
        assert!(out.contains(r#"viewBox="0 0 1200 400""#), "got: {out}");
        assert!(!out.contains(r#"height="400""#), "got: {out}");

        let with_stroke = r#"<svg width="2" stroke-width="2" height="4" data-height="4"></svg>"#;
        let out_stroke = make_svg_responsive(with_stroke.to_string());
        assert!(out_stroke.contains(r#"width="100%""#), "got: {out_stroke}");
        assert!(
            out_stroke.contains(r#"stroke-width="2""#),
            "got: {out_stroke}"
        );
        assert!(
            out_stroke.contains(r#"data-height="4""#),
            "got: {out_stroke}"
        );
        assert!(!out_stroke.contains(r#" height="4""#), "got: {out_stroke}");
    }

    #[test]
    fn embed_svg_legend_xml_escapes_labels_and_title() {
        let escaped = embed_svg_legend(
            "<svg width=\"900\" height=\"520\"></svg>".to_string(),
            &[("A & <B>", "#000")],
            "T<1>",
            900.0,
            520.0,
        );
        assert!(escaped.contains("A &amp; &lt;B&gt;"), "got: {escaped}");
        assert!(escaped.contains("T&lt;1&gt;"), "got: {escaped}");
    }
}
