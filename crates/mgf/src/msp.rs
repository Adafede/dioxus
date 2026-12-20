// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Streaming reader for NIST MSP spectral libraries (also written by
//! `MassBank`, MS-DIAL and matchms).
//!
//! A record is a run of `Key: value` lines, then a `Num Peaks:` line and
//! peak lines. A record ends at a blank line, at the next `Name:` line or at
//! the end of input ([`MspLineParser::finish`]). Peak lines hold one or more
//! `m/z intensity` pairs separated by `;`, with an optional quoted annotation
//! after each pair. Keys are case-insensitive and the common aliases of each
//! field are accepted.

use crate::parser::parse_leading_float;
use crate::types::{MgfBlock, MgfHeader, MgfPeak};

fn key_is(key: &str, names: &[&str]) -> bool {
    let normalised: String = key
        .chars()
        .filter(|c| !matches!(c, '_' | ' ' | '-'))
        .map(|c| c.to_ascii_lowercase())
        .collect();
    names.contains(&normalised.as_str())
}

fn assign(header: &mut MgfHeader, key: &str, value: &str) {
    let value = value.trim();
    let text = || Some(value.to_string()).filter(|v| !v.is_empty());
    if key_is(key, &["name", "title"]) {
        header.title = text();
    } else if key_is(key, &["precursormz", "pepmass", "precursor"]) {
        header.latest_precursor_mz = parse_leading_float(value);
    } else if key_is(key, &["precursortype", "adduct", "ionizationtype"]) {
        header.precursor_type = text();
    } else if key_is(key, &["charge"]) {
        header.charge = text();
    } else if key_is(key, &["ionmode", "polarity"]) {
        header.ion_mode = text();
    } else if key_is(key, &["formula"]) {
        header.formula = text();
    } else if key_is(key, &["inchikey"]) {
        header.inchikey = text().map(|v| v.to_ascii_uppercase());
    } else if key_is(key, &["smiles"]) {
        header.smiles = text();
    } else if key_is(key, &["exactmass"]) {
        header.exact_mass = parse_leading_float(value);
    } else if key_is(key, &["mw", "molecularweight"]) {
        header.molecule_mass = parse_leading_float(value);
    } else if key_is(key, &["retentiontime", "rt"]) {
        header.rt_seconds = parse_retention_seconds(value);
    } else if key_is(key, &["spectrumtype", "mslevel"]) {
        header.ms_level = value
            .trim_start_matches(|c: char| c.is_ascii_alphabetic())
            .parse()
            .ok();
    }
}

/// MSP retention times are minutes unless a unit says otherwise.
fn parse_retention_seconds(value: &str) -> Option<f64> {
    let number = parse_leading_float(value)?;
    let unit = value.to_ascii_lowercase();
    let seconds = !unit.contains("min") && (unit.contains("sec") || unit.trim_end().ends_with('s'));
    Some(if seconds { number } else { number * 60.0 })
}

/// `m/z intensity` pairs of one peak line.
fn parse_peaks(line: &str, out: &mut Vec<MgfPeak>) -> bool {
    let mut any = false;
    for pair in line.split(';') {
        let unquoted = pair.split('"').next().unwrap_or("");
        let mut fields = unquoted
            .split(|c: char| c.is_whitespace() || c == ',' || c == ':')
            .filter(|f| !f.is_empty());
        let Some(mz) = fields.next().and_then(|f| f.parse::<f64>().ok()) else {
            continue;
        };
        if !mz.is_finite() || mz <= 0.0 {
            continue;
        }
        let intensity = fields
            .next()
            .and_then(|f| f.parse::<f64>().ok())
            .filter(|v| v.is_finite());
        out.push(MgfPeak { mz, intensity });
        any = true;
    }
    any
}

/// Incremental line-by-line MSP parser producing [`MgfBlock`] records.
#[derive(Debug, Default)]
pub struct MspLineParser {
    seen_first_line: bool,
    block_index: usize,
    current: Option<MgfBlock>,
    in_peaks: bool,
}

impl MspLineParser {
    /// Creates a new streaming MSP parser.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            seen_first_line: false,
            block_index: 0,
            current: None,
            in_peaks: false,
        }
    }

    fn close(&mut self) -> Option<MgfBlock> {
        self.in_peaks = false;
        self.current.take().map(|mut block| {
            block.terminated = true;
            block
        })
    }

    fn open(&mut self) {
        self.block_index += 1;
        self.current = Some(MgfBlock {
            index: self.block_index,
            ..MgfBlock::default()
        });
    }

    /// Feeds one line, returning the record it completes, if any.
    pub fn push_line(&mut self, line: &str) -> Option<MgfBlock> {
        let line = if self.seen_first_line {
            line
        } else {
            self.seen_first_line = true;
            line.trim_start_matches('\u{feff}')
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return self.close();
        }
        if self.in_peaks
            && let Some(block) = self.current.as_mut()
            && parse_peaks(trimmed, &mut block.peaks)
        {
            return None;
        }
        let (key, value) = trimmed.split_once(':')?;
        let finished = if key_is(key, &["name"]) && self.current.is_some() {
            self.close()
        } else {
            None
        };
        if key_is(key, &["numpeaks"]) {
            if self.current.is_some() {
                self.in_peaks = true;
            }
            return finished;
        }
        if self.current.is_none() {
            self.open();
        }
        let Some(block) = self.current.as_mut() else {
            return finished;
        };
        assign(&mut block.header, key, value);
        finished
    }

    /// Returns the last record when the input does not end with a blank line.
    pub fn finish(&mut self) -> Option<MgfBlock> {
        self.close()
    }
}

/// Parses MSP `text` into records.
#[must_use]
pub fn parse_msp(text: &str) -> Vec<MgfBlock> {
    let mut parser = MspLineParser::new();
    let mut blocks: Vec<MgfBlock> = text.lines().filter_map(|l| parser.push_line(l)).collect();
    blocks.extend(parser.finish());
    blocks
}
