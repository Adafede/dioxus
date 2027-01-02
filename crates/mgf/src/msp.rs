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

fn normalize_key<'a>(key: &str, buf: &'a mut [u8; 32]) -> Option<&'a [u8]> {
    let mut len = 0_usize;
    for b in key.bytes() {
        if matches!(b, b'_' | b' ' | b'-') {
            continue;
        }
        let slot = buf.get_mut(len)?;
        *slot = b.to_ascii_lowercase();
        len += 1;
    }
    buf.get(..len)
}

fn assign(header: &mut MgfHeader, norm_key: &[u8], value: &str) {
    let value = value.trim();
    let text = || Some(value.to_string()).filter(|v| !v.is_empty());
    match norm_key {
        b"name" | b"title" => header.title = text(),
        b"precursormz" | b"pepmass" | b"precursor" => {
            header.latest_precursor_mz = parse_leading_float(value);
        }
        b"precursortype" | b"adduct" | b"ionizationtype" => header.precursor_type = text(),
        b"charge" => header.charge = text(),
        b"ionmode" | b"polarity" => header.ion_mode = text(),
        b"formula" => header.formula = text(),
        b"inchikey" => header.inchikey = text().map(|v| v.to_ascii_uppercase()),
        b"smiles" => header.smiles = text(),
        b"exactmass" => header.exact_mass = parse_leading_float(value),
        b"retentiontime" | b"rt" => header.rt_seconds = parse_retention_seconds(value),
        b"spectrumtype" | b"mslevel" => {
            header.ms_level = value
                .trim_start_matches(|c: char| c.is_ascii_alphabetic())
                .parse()
                .ok();
        }
        _ => {}
    }
}

/// MSP retention times are minutes unless a unit says otherwise.
/// Supports both whitespace-separated (`"12.5 s"`) and unit-attached (`"12.5s"`, `"1.5min"`).
fn parse_retention_seconds(value: &str) -> Option<f64> {
    let trimmed = value.trim();
    let bytes = trimmed.as_bytes();
    let mut end = 0_usize;
    while let Some(&b) = bytes.get(end) {
        if b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E') {
            end += 1;
        } else {
            break;
        }
    }
    let num_str = trimmed.get(..end)?;
    let number = num_str.parse::<f64>().ok().filter(|v| v.is_finite())?;
    let tail = trimmed.get(end..).unwrap_or("").trim().to_ascii_lowercase();
    let seconds = !tail.contains("min") && (tail.contains("sec") || tail.ends_with('s'));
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
        let mut key_buf = [0_u8; 32];
        let Some(norm_key) = normalize_key(key, &mut key_buf) else {
            if self.current.is_none() {
                self.open();
            }
            return None;
        };
        let finished = if norm_key == b"name" && self.current.is_some() {
            self.close()
        } else {
            None
        };
        if norm_key == b"numpeaks" {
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
        assign(&mut block.header, norm_key, value);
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
