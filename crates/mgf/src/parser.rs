// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Streaming MGF line parser implementation.

use crate::types::{MgfBlock, MgfHeader, MgfPeak};

#[inline]
fn parse_finite_f64(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Parses the first whitespace-separated finite float from an MGF header or peak field.
#[must_use]
pub fn parse_leading_float(text: &str) -> Option<f64> {
    parse_finite_f64(text.split_whitespace().next()?)
}

#[inline]
fn is_ions_marker_trimmed(trimmed: &str, marker: &str) -> bool {
    trimmed
        .get(..marker.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(marker))
        && trimmed
            .get(marker.len()..)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
}

/// Returns `true` when `line` begins with `marker` (`"BEGIN IONS"` or `"END IONS"`)
/// on a word boundary (case-insensitive).
#[must_use]
pub fn is_ions_marker(line: &str, marker: &str) -> bool {
    is_ions_marker_trimmed(line.trim(), marker)
}

/// Extracts a precursor `m/z` value from a `PEPMASS=` or `PRECURSOR_MZ=` line.
#[must_use]
pub fn extract_pepmass_from_line(line: &str) -> Option<f64> {
    let (key, value) = line.trim().split_once('=')?;
    let key = key.trim();
    if key.eq_ignore_ascii_case("PRECURSOR_MZ") || key.eq_ignore_ascii_case("PEPMASS") {
        parse_leading_float(value).filter(|&v| v > 0.0)
    } else {
        None
    }
}

#[inline]
fn parse_peak_line_trimmed(trimmed: &str) -> Option<MgfPeak> {
    let mut fields = trimmed.split_whitespace();
    let mz = parse_finite_f64(fields.next()?).filter(|&v| v > 0.0)?;
    // A bare `m/z` column is valid MGF (centroid lists without intensities);
    // a present but malformed second column rejects the line.
    let intensity = match fields.next() {
        None => None,
        Some(text) => Some(parse_finite_f64(text).filter(|&v| v >= 0.0)?),
    };
    Some(MgfPeak { mz, intensity })
}

/// Parses a single MS2 peak line: a finite positive `m/z`, then an optional
/// finite non-negative intensity.
#[cfg(test)]
#[must_use]
pub(crate) fn parse_peak_line(line: &str) -> Option<MgfPeak> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.contains('=') {
        return None;
    }
    parse_peak_line_trimmed(trimmed)
}

fn assign_header_field(header: &mut MgfHeader, key: &str, value: &str) {
    let key = key.trim();
    let trimmed = value.trim();
    if key.eq_ignore_ascii_case("PEPMASS") || key.eq_ignore_ascii_case("PRECURSOR_MZ") {
        if let Some(parsed) = parse_leading_float(trimmed).filter(|&v| v > 0.0) {
            header.latest_precursor_mz = Some(parsed);
        }
    } else if key.eq_ignore_ascii_case("EXACTMASS") {
        if let Some(parsed) = parse_finite_f64(trimmed).filter(|&v| v > 0.0) {
            header.exact_mass = Some(parsed);
        }
    } else if key.eq_ignore_ascii_case("MOLECULEMASS") {
        if let Some(parsed) = parse_finite_f64(trimmed).filter(|&v| v > 0.0) {
            header.molecule_mass = Some(parsed);
        }
    } else if key.eq_ignore_ascii_case("CHARGE") {
        header.charge = Some(trimmed.to_string());
    } else if key.eq_ignore_ascii_case("ADDUCT") {
        header.adduct = Some(trimmed.to_string());
    } else if key.eq_ignore_ascii_case("PRECURSOR_TYPE")
        || key.eq_ignore_ascii_case("PRECURSORTYPE")
    {
        header.precursor_type = Some(trimmed.to_string());
    } else if key.eq_ignore_ascii_case("IONMODE") || key.eq_ignore_ascii_case("POLARITY") {
        if header.ion_mode.is_none() || key.eq_ignore_ascii_case("IONMODE") {
            header.ion_mode = Some(trimmed.to_string());
        }
    } else if key.eq_ignore_ascii_case("MSLEVEL") {
        header.ms_level = trimmed.parse::<u8>().ok();
    } else if key.eq_ignore_ascii_case("INCHIKEY") {
        header.inchikey = Some(trimmed.to_ascii_uppercase());
    } else if key.eq_ignore_ascii_case("RTINSECONDS") {
        header.rt_seconds = parse_leading_float(trimmed);
    } else if key.eq_ignore_ascii_case("SMILES") {
        header.smiles = Some(trimmed.to_string());
    } else if key.eq_ignore_ascii_case("FORMULA") {
        header.formula = Some(trimmed.to_string());
    } else if key.eq_ignore_ascii_case("TITLE")
        || ((key.eq_ignore_ascii_case("NAME") || key.eq_ignore_ascii_case("SCANS"))
            && header.title.is_none())
    {
        header.title = Some(trimmed.to_string());
    }
}

/// Incremental line-by-line parser producing [`MgfBlock`] records.
#[derive(Debug, Default)]
pub struct MgfLineParser {
    seen_first_line: bool,
    block_index: usize,
    current: Option<MgfBlock>,
}

impl MgfLineParser {
    /// Creates a new streaming MGF parser.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            seen_first_line: false,
            block_index: 0,
            current: None,
        }
    }

    /// Feeds one line into the parser, returning a completed [`MgfBlock`] when
    /// `END IONS` closes the current block or a new `BEGIN IONS` supersedes an
    /// unclosed block. The second case returns the block with
    /// [`MgfBlock::terminated`] set to `false`, so callers can count it rather
    /// than mistake it for a well-formed record or drop it.
    pub fn push_line(&mut self, line: &str) -> Option<MgfBlock> {
        let normalized = if self.seen_first_line {
            line
        } else {
            self.seen_first_line = true;
            line.trim_start_matches('\u{feff}')
        };

        let trimmed = normalized.trim();
        if trimmed.is_empty() {
            return None;
        }

        if is_ions_marker_trimmed(trimmed, "BEGIN IONS") {
            let previous = self.current.take();
            self.block_index += 1;
            self.current = Some(MgfBlock {
                index: self.block_index,
                ..MgfBlock::default()
            });
            return previous;
        }

        let block = self.current.as_mut()?;

        if is_ions_marker_trimmed(trimmed, "END IONS") {
            block.terminated = true;
            return self.current.take();
        }

        if let Some((key, value)) = trimmed.split_once('=') {
            assign_header_field(&mut block.header, key, value);
        } else if let Some(peak) = parse_peak_line_trimmed(trimmed) {
            block.peaks.push(peak);
        }
        None
    }
}

/// Parses an iterator of lines into a `Vec<MgfBlock>`.
#[cfg(test)]
#[must_use]
pub(crate) fn parse_mgf_lines<'a>(lines: impl IntoIterator<Item = &'a str>) -> Vec<MgfBlock> {
    let mut parser = MgfLineParser::new();
    let mut blocks = Vec::new();
    for line in lines {
        if let Some(block) = parser.push_line(line) {
            blocks.push(block);
        }
    }
    blocks
}
