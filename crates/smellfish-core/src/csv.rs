// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! CSV input parsing and sanitized CSV export.

use crate::error::SmellfishError;
use crate::model::{MoleculeRow, RawRow};
use std::fmt::Write;

const SMILES_HEADERS: &[&str] = &["smiles", "smile", "structure", "canonical_smiles"];
const LABEL_HEADERS: &[&str] = &["name", "label", "id", "compound"];

/// Parse delimited text (`CSV`, `TSV`, `;`-separated) or newline-delimited SMILES into [`RawRow`] values.
///
/// # Errors
///
/// Returns [`SmellfishError::EmptyInput`], [`SmellfishError::UnterminatedCsvQuote`],
/// [`SmellfishError::MalformedCsvQuote`], or [`SmellfishError::NoDataRows`].
pub fn parse_csv_rows(text: &str) -> Result<Vec<RawRow>, SmellfishError> {
    let trimmed = text.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err(SmellfishError::EmptyInput);
    }
    if looks_like_smiles_list(trimmed) {
        return Ok(parse_smiles_lines(trimmed));
    }

    let delimiter = detect_delimiter(trimmed);
    let records = parse_delimited_records(trimmed, delimiter)?;
    if records.is_empty() {
        return Err(SmellfishError::EmptyInput);
    }
    let has_header = records
        .first()
        .is_some_and(|first| row_looks_like_header(first));

    let (smiles_idx, label_idx, skip) = if has_header {
        let headers = records.first().ok_or(SmellfishError::EmptyInput)?;
        let smiles_idx = detect_column(headers, SMILES_HEADERS).unwrap_or(0);
        let label_idx = detect_column(headers, LABEL_HEADERS);
        (smiles_idx, label_idx, 1usize)
    } else {
        // Headerless delimited SMILES+label rows: column 0 is SMILES, column 1 is label.
        let label_idx = records.first().and_then(|r| (r.len() > 1).then_some(1));
        (0, label_idx, 0usize)
    };

    let rows: Vec<RawRow> = records
        .iter()
        .skip(skip)
        .filter_map(|record| {
            let smiles = record
                .get(smiles_idx)
                .map_or("", String::as_str)
                .trim()
                .to_string();
            (!smiles.is_empty()).then_some((smiles, record))
        })
        .enumerate()
        .map(|(line, (smiles, record))| RawRow {
            index: line + 1,
            label: label_for_record(record, label_idx, line + 1),
            smiles,
        })
        .collect();

    if rows.is_empty() {
        return Err(SmellfishError::NoDataRows);
    }
    Ok(rows)
}

fn parse_delimited_records(
    text: &str,
    delimiter: char,
) -> Result<Vec<Vec<String>>, SmellfishError> {
    let mut records = Vec::new();
    let mut current_record = Vec::new();
    let mut current_field = String::new();
    let mut in_quotes = false;
    let mut after_closing_quote = false;
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' && chars.peek() == Some(&'"') {
                let _ = chars.next();
                current_field.push('"');
            } else if ch == '"' {
                in_quotes = false;
                after_closing_quote = true;
            } else {
                current_field.push(ch);
            }
            continue;
        }
        if after_closing_quote {
            match ch {
                c if c == delimiter => {
                    after_closing_quote = false;
                    current_record.push(std::mem::take(&mut current_field));
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        let _ = chars.next();
                    }
                    after_closing_quote = false;
                    finish_csv_row(&mut records, &mut current_record, &mut current_field);
                }
                '\n' => {
                    after_closing_quote = false;
                    finish_csv_row(&mut records, &mut current_record, &mut current_field);
                }
                c if c.is_whitespace() => {}
                _ => return Err(SmellfishError::MalformedCsvQuote),
            }
            continue;
        }
        match ch {
            '"' if current_field.trim().is_empty() => {
                current_field.clear();
                in_quotes = true;
            }
            '"' => return Err(SmellfishError::MalformedCsvQuote),
            c if c == delimiter => current_record.push(std::mem::take(&mut current_field)),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    let _ = chars.next();
                }
                finish_csv_row(&mut records, &mut current_record, &mut current_field);
            }
            '\n' => finish_csv_row(&mut records, &mut current_record, &mut current_field),
            _ => current_field.push(ch),
        }
    }

    if in_quotes {
        return Err(SmellfishError::UnterminatedCsvQuote);
    }
    if !current_field.is_empty() || !current_record.is_empty() {
        finish_csv_row(&mut records, &mut current_record, &mut current_field);
    }
    Ok(records)
}

fn detect_delimiter(text: &str) -> char {
    let first_line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let (mut commas, mut tabs, mut semis) = (0usize, 0usize, 0usize);
    let mut in_quotes = false;
    for ch in first_line.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => commas += 1,
            '\t' if !in_quotes => tabs += 1,
            ';' if !in_quotes => semis += 1,
            _ => {}
        }
    }
    if tabs >= commas && tabs >= semis && tabs > 0 {
        '\t'
    } else if semis > commas {
        ';'
    } else {
        ','
    }
}

/// Label words count only as a whole cell: "acetic acid" contains "id".
fn row_looks_like_header(record: &[String]) -> bool {
    detect_column(record, SMILES_HEADERS).is_some()
        || record.iter().any(|cell| {
            let cell = strip_header_prefix(cell);
            LABEL_HEADERS.iter().any(|h| cell.eq_ignore_ascii_case(h))
        })
}

fn finish_csv_row(
    records: &mut Vec<Vec<String>>,
    current_record: &mut Vec<String>,
    current_field: &mut String,
) {
    current_record.push(std::mem::take(current_field));
    if current_record.len() > 1 || current_record.first().is_some_and(|f| !f.is_empty()) {
        records.push(std::mem::take(current_record));
    } else {
        current_record.clear();
    }
}

fn looks_like_smiles_list(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let Some(first) = lines.next() else {
        return false;
    };
    is_plain_smiles_line(first) && lines.all(is_plain_smiles_line)
}

fn is_plain_smiles_line(line: &str) -> bool {
    let core = line.split_once(" |").map_or(line, |(head, _)| head);
    let norm = strip_header_prefix(line);
    !core.contains(',')
        && !core.contains('\t')
        && !core.contains(';')
        && !SMILES_HEADERS
            .iter()
            .any(|header| norm.eq_ignore_ascii_case(header))
}

fn strip_header_prefix(header: &str) -> &str {
    header
        .trim()
        .trim_start_matches('\u{feff}')
        .trim_start_matches(|c: char| ['>', '#', '"', '\'', ':', ';'].contains(&c))
        .trim()
}

fn parse_smiles_lines(text: &str) -> Vec<RawRow> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .enumerate()
        .map(|(idx, smiles)| RawRow {
            index: idx + 1,
            label: format!("Molecule {}", idx + 1),
            smiles: smiles.to_string(),
        })
        .collect()
}

fn detect_column(headers: &[String], names: &[&str]) -> Option<usize> {
    let normalized: Vec<String> = headers
        .iter()
        .map(|h| strip_header_prefix(h).to_ascii_lowercase())
        .collect();
    if let Some(idx) = normalized
        .iter()
        .position(|h| names.iter().any(|needle| h == needle))
    {
        return Some(idx);
    }
    if let Some(idx) = normalized.iter().position(|h| {
        h.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|token| names.contains(&token))
    }) {
        return Some(idx);
    }
    normalized
        .iter()
        .position(|h| names.iter().any(|needle| h.contains(needle)))
}

fn label_for_record(record: &[String], label_idx: Option<usize>, line_no: usize) -> String {
    label_idx
        .and_then(|idx| record.get(idx))
        .map(|s| s.trim())
        .filter(|value| !value.is_empty())
        .map_or_else(|| format!("Molecule {line_no}"), str::to_string)
}

/// Escapes a CSV field according to RFC 4180 and prefixes spreadsheet formula triggers.
#[cfg(test)]
#[must_use]
pub(crate) fn escape_csv(value: &str) -> String {
    let mut out = String::new();
    push_csv_escaped(&mut out, value);
    out
}

fn push_csv_escaped(out: &mut String, s: &str) {
    let formula_prefix = matches!(
        s.trim_start().as_bytes().first(),
        Some(b'=' | b'+' | b'-' | b'@' | b'\t' | b'\r')
    ) || matches!(s.as_bytes().first(), Some(b'\t' | b'\r'));
    let needs_quotes = s.bytes().any(|b| matches!(b, b',' | b'"' | b'\n' | b'\r'));
    if needs_quotes {
        out.reserve(s.len() + 2 + usize::from(formula_prefix));
        out.push('"');
        if formula_prefix {
            out.push('\'');
        }
        for ch in s.chars() {
            if ch == '"' {
                out.push_str("\"\"");
            } else {
                out.push(ch);
            }
        }
        out.push('"');
    } else {
        if formula_prefix {
            out.push('\'');
        }
        out.push_str(s);
    }
}

fn push_csv_field(out: &mut String, value: &str) {
    push_csv_escaped(out, value);
    out.push(',');
}

/// Formats assessed molecule rows into a downloadable CSV report.
#[must_use]
pub fn format_csv_rows(rows: &[MoleculeRow]) -> String {
    let mut csv = String::with_capacity(128 + rows.len() * 128);
    csv.push_str(
        "label,smiles,inchikey,np_score,np_label,np_confidence,np_probability,ring_family,substituents,lotus_qids,lotus_taxa,pubchem_cids,verdict_category,chemist_checks\n",
    );
    let mut scratch = String::new();
    for r in rows {
        push_csv_field(&mut csv, &r.label);
        push_csv_field(&mut csv, &r.smiles);
        push_csv_field(&mut csv, &r.inchikey);
        if let Some(np) = r.np_score.filter(|np| np.score.is_finite()) {
            let _ = write!(csv, "{:.3},", np.score);
            push_csv_escaped(&mut csv, &r.np_label);
            if np.confidence.is_finite() {
                let conf_pct = (np.confidence * 100.0).round();
                let _ = write!(csv, ",{conf_pct}%,");
            } else {
                csv.push_str(",,");
            }
        } else {
            csv.push(',');
            push_csv_escaped(&mut csv, &r.np_label);
            csv.push_str(",,");
        }
        if let Some(p) = r.np_probability.filter(|p| p.is_finite()) {
            let _ = write!(csv, "{p:.3}");
        }
        csv.push(',');
        // A row that failed has no ring family or verdict; the defaults of
        // both would read as findings.
        let failed = r.error.is_some();
        push_csv_field(&mut csv, if failed { "" } else { r.ring_family.as_str() });

        push_joined_csv_with(
            &mut csv,
            &mut scratch,
            &r.substituents_counts,
            |buf, (label, count)| {
                let _ = write!(buf, "{label}({count})");
            },
        );
        csv.push(',');

        push_joined_csv_with(&mut csv, &mut scratch, &r.lotus_compounds, |buf, c| {
            buf.push_str(&c.qid);
        });
        csv.push(',');
        push_joined_csv_with(&mut csv, &mut scratch, &r.lotus_taxa, |buf, taxon| {
            buf.push_str(taxon);
        });
        csv.push(',');
        push_joined_csv_with(&mut csv, &mut scratch, &r.pubchem_cids, |buf, cid| {
            buf.push_str(cid);
        });
        let category = if failed {
            "error"
        } else {
            r.verdict.category.csv_label()
        };
        let _ = write!(csv, ",{category},");

        push_joined_csv_with(&mut csv, &mut scratch, &r.chemist_checks, |buf, check| {
            buf.push_str(check.name);
            buf.push(':');
            buf.push_str(check.status.as_str());
        });
        csv.push('\n');
    }
    csv
}

fn push_joined_csv_with<T>(
    out: &mut String,
    scratch: &mut String,
    items: impl IntoIterator<Item = T>,
    mut write_item: impl FnMut(&mut String, T),
) {
    scratch.clear();
    for (idx, item) in items.into_iter().enumerate() {
        if idx > 0 {
            scratch.push(';');
        }
        write_item(scratch, item);
    }
    push_csv_escaped(out, scratch);
}
