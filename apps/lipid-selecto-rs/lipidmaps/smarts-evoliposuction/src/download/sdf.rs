// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smarts-evoliposuction project

//! Streaming SDF (Structure-Data File) parser.
//!
//! An SDF file is a sequence of records, each containing a molecular structure
//! (connection table) followed by zero or more property blocks in the form:
//!
//! ```text
//! > <PROPERTY_NAME>
//! property value can span multiple lines
//!
//! > <ANOTHER_PROPERTY>
//! another value
//!
//! $$$$   (record separator)
//! ```
//!
//! This parser focuses on extracting the property blocks, since the connection
//! tables are not needed for classification by chemical class.

use std::borrow::Cow;

const NUM_COLUMNS: usize = 19;

const fn column_index(name: &str) -> Option<usize> {
    match name.as_bytes() {
        b"LM_ID" => Some(0),
        b"NAME" => Some(1),
        b"SYSTEMATIC_NAME" => Some(2),
        b"SYNONYMS" => Some(3),
        b"CATEGORY" => Some(4),
        b"MAIN_CLASS" => Some(5),
        b"SUB_CLASS" => Some(6),
        b"EXACT_MASS" => Some(7),
        b"FORMULA" => Some(8),
        b"INCHI_KEY" => Some(9),
        b"INCHI" => Some(10),
        b"SMILES" => Some(11),
        b"PUBCHEM_CID" => Some(12),
        b"CHEBI_ID" => Some(13),
        b"KEGG_ID" => Some(14),
        b"HMDB_ID" => Some(15),
        b"SWISSLIPIDS_ID" => Some(16),
        b"LIPIDBANK_ID" => Some(17),
        b"PLANTFA_ID" => Some(18),
        _ => None,
    }
}

/// One record extracted from an SDF file with fixed LMSD slots and borrowed single-line values.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Record<'a> {
    cols: [Option<Cow<'a, str>>; NUM_COLUMNS],
    has_any: bool,
}

impl Default for Record<'_> {
    fn default() -> Self {
        Self {
            cols: std::array::from_fn(|_| None),
            has_any: false,
        }
    }
}

impl<'a> Record<'a> {
    #[cfg(test)]
    #[must_use]
    fn get(&self, key: &str) -> Option<&str> {
        column_index(key)
            .and_then(|idx| self.cols.get(idx))
            .and_then(Option::as_deref)
    }

    #[must_use]
    fn slot(&self, idx: usize) -> &str {
        self.cols.get(idx).and_then(Option::as_deref).unwrap_or("")
    }

    fn set(&mut self, name: &str, value: Cow<'a, str>) {
        if let Some(idx) = column_index(name)
            && let Some(slot) = self.cols.get_mut(idx)
        {
            *slot = Some(value);
            self.has_any = true;
        }
    }
}

/// Iterator that yields [`Record`]s from an SDF text blob.
///
/// The iterator is lazy — it scans the text on each `next()` call without
/// pre-allocating a `Vec` of all records. This keeps memory bounded for
/// large files (the LMSD SDF is ~46 MB uncompressed).
#[derive(Debug)]
struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    #[must_use]
    const fn new(text: &'a str) -> Self {
        Self { text, pos: 0 }
    }
}

/// Find the byte bounds of the next `$$$$` separator line in `text`.
///
/// Returns `(record_len, next_record_offset)` where `record_len` ends at the
/// start of `$$$$` and `next_record_offset` advances past the separator line
/// itself. When no `$$$$` separator appears, spans to `text.len()`.
fn find_record_span(text: &str) -> (usize, usize) {
    let mut search_from = 0usize;
    while let Some(rel) = text.get(search_from..).and_then(|s| s.find("$$$$")) {
        let match_start = search_from + rel;
        let line_start = text
            .get(..match_start)
            .and_then(|s| s.rfind('\n'))
            .map_or(0, |nl| nl + 1);
        let line_end = text
            .get(match_start..)
            .and_then(|s| s.find('\n'))
            .map_or(text.len(), |nl| match_start + nl + 1);
        if text
            .get(line_start..line_end)
            .is_some_and(|line| line.trim() == "$$$$")
        {
            return (line_start, line_end);
        }
        search_from = match_start + 4;
    }
    (text.len(), text.len())
}

/// Byte offset where the SDF data-header section (`> <...>`) may begin.
///
/// When an `M  END` termination line exists, scanning starts strictly after it
/// so `>` inside a molfile title or comment block is ignored. Otherwise scans
/// from offset `0` to support property-only fragments.
fn properties_section_offset(record_slice: &str) -> usize {
    let mut offset = 0usize;
    for raw_line in record_slice.split_inclusive('\n') {
        offset += raw_line.len();
        if raw_line.trim_end_matches(['\r', '\n']) == "M  END" {
            return offset;
        }
    }
    0
}

fn find_line_start_gt(text: &str) -> Option<usize> {
    if text.starts_with('>') {
        Some(0)
    } else {
        text.find("\n>").map(|idx| idx + 1)
    }
}

impl<'a> Iterator for Parser<'a> {
    type Item = Record<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(rest) = self.text.get(self.pos..) {
            if rest.is_empty() {
                return None;
            }
            let (record_len, next_offset) = find_record_span(rest);
            let record_slice = rest.get(..record_len).unwrap_or(rest);
            self.pos += next_offset;

            let prop_start = properties_section_offset(record_slice);
            if let Some(section) = record_slice.get(prop_start..)
                && let Some(gt_offset) = find_line_start_gt(section)
                && let Some(prop_slice) = section.get(gt_offset..)
                && let Some(record) = parse_record_properties(prop_slice)
            {
                return Some(record);
            }
        }
        None
    }
}

fn parse_property_header(text: &str, abs_gt: usize) -> Option<(&str, usize)> {
    let after = text.get(abs_gt..)?;
    let line_end = after.find('\n').map_or(text.len(), |p| abs_gt + p);
    let header_line = text.get(abs_gt..line_end)?.trim_end_matches('\r');
    let after_gt = header_line.get(1..)?;
    let lt_idx = after_gt.find('<')?;
    if after_gt.get(..lt_idx)?.contains('>') {
        return None;
    }
    let tag_tail = after_gt.get(lt_idx + 1..)?;
    let name_end = tag_tail.find('>')?;
    let name = tag_tail.get(..name_end)?;
    (!name.is_empty()).then_some((name, line_end))
}

fn read_property_value(text: &str, value_start: usize) -> (Cow<'_, str>, usize) {
    let mut first: Option<&str> = None;
    let mut multi: Option<String> = None;
    let mut line_start = value_start;
    while let Some(after) = text.get(line_start..) {
        if after.is_empty() {
            break;
        }
        let line_end = after.find('\n').map_or(text.len(), |p| line_start + p);
        let line = text
            .get(line_start..line_end)
            .unwrap_or("")
            .trim_end_matches('\r');

        if line.trim().is_empty() || line.starts_with('>') {
            break;
        }
        let trimmed = line.trim_end();
        if let Some(buf) = multi.as_mut() {
            buf.push('\n');
            buf.push_str(trimmed);
        } else if let Some(prev) = first {
            let mut buf = String::with_capacity(prev.len() + 1 + trimmed.len());
            buf.push_str(prev);
            buf.push('\n');
            buf.push_str(trimmed);
            multi = Some(buf);
        } else {
            first = Some(trimmed);
        }
        line_start = (line_end + 1).min(text.len());
    }
    let val = multi.map_or_else(|| Cow::Borrowed(first.unwrap_or("")), Cow::Owned);
    (val, line_start)
}

fn parse_record_properties(text: &str) -> Option<Record<'_>> {
    let mut pos = 0;
    let mut record = Record::default();

    while let Some(rest) = text.get(pos..) {
        if rest.is_empty() {
            break;
        }
        let Some(gt_idx) = (if rest.starts_with('>') {
            Some(0)
        } else {
            rest.find("\n>").map(|idx| idx + 1)
        }) else {
            break;
        };

        let abs_gt = pos + gt_idx;
        let Some((name, line_end)) = parse_property_header(text, abs_gt) else {
            pos = abs_gt + 1;
            continue;
        };

        if line_end >= text.len() {
            break;
        }
        let (value, next_pos) = read_property_value(text, line_end + 1);
        record.set(name, value);
        pos = next_pos;
    }

    record.has_any.then_some(record)
}

/// `LipidMaps` LMSD-specific column definitions and TSV conversion.
const COLUMNS: &[&str; NUM_COLUMNS] = &[
    "LM_ID",
    "NAME",
    "SYSTEMATIC_NAME",
    "SYNONYMS",
    "CATEGORY",
    "MAIN_CLASS",
    "SUB_CLASS",
    "EXACT_MASS",
    "FORMULA",
    "INCHI_KEY",
    "INCHI",
    "SMILES",
    "PUBCHEM_CID",
    "CHEBI_ID",
    "KEGG_ID",
    "HMDB_ID",
    "SWISSLIPIDS_ID",
    "LIPIDBANK_ID",
    "PLANTFA_ID",
];

fn push_sanitized_tsv_field(out: &mut String, val: &str) {
    if !val.bytes().any(|b| matches!(b, b'\r' | b'\n' | b'\t')) {
        out.push_str(val);
        return;
    }
    let mut rest = val;
    while let Some(pos) = rest.find(['\r', '\n', '\t']) {
        let (prefix, tail) = rest.split_at(pos);
        out.push_str(prefix);
        if let Some(after_crlf) = tail.strip_prefix("\r\n") {
            out.push_str("; ");
            rest = after_crlf;
        } else if let Some(after_line) = tail.strip_prefix(['\r', '\n']) {
            out.push_str("; ");
            rest = after_line;
        } else if let Some(after_tab) = tail.strip_prefix('\t') {
            out.push(' ');
            rest = after_tab;
        } else {
            break;
        }
    }
    out.push_str(rest);
}

/// Read an SDF text blob and emit a TSV string with the LMSD columns.
///
/// Only records that have at least a non-empty `SMILES` and `LM_ID` are
/// included. Empty property values become empty TSV fields. Missing
/// properties also become empty fields (the column still appears).
/// Multi-line property values have newlines replaced with `"; "` to
/// preserve TSV row boundaries.
///
/// Returns `(tsv_text, record_count)`.
#[must_use]
pub(super) fn to_lmsd_tsv(sdf_text: &str) -> (String, usize) {
    let mut out = String::with_capacity(sdf_text.len() / 4);
    for (i, col) in COLUMNS.iter().enumerate() {
        if i > 0 {
            out.push('\t');
        }
        out.push_str(col);
    }
    out.push('\n');

    let mut count = 0;
    for record in Parser::new(sdf_text) {
        if record.slot(11).is_empty() || record.slot(0).is_empty() {
            continue;
        }
        for i in 0..NUM_COLUMNS {
            if i > 0 {
                out.push('\t');
            }
            push_sanitized_tsv_field(&mut out, record.slot(i));
        }
        out.push('\n');
        count += 1;
    }

    (out, count)
}

#[cfg(test)]
mod tests;
