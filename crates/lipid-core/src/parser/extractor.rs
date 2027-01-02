// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Streaming MGF and SMILES line state machine producing [`SpectrumBlock`]
//! records (retaining verbatim raw text for filtered MGF export).

use chematic::core::Molecule;
use mgf::is_ions_marker;

use super::block::SpectrumBlock;
use crate::format::LipidFormat;

/// Streaming state machine turning MGF or SMILES lines into [`SpectrumBlock`]
/// records with verbatim `raw` text preserved for lipid-positive blocks.
#[derive(Debug, Default)]
pub struct BlockExtractor {
    blocks: Vec<SpectrumBlock>,
    index: usize,
    current: Option<SpectrumBlock>,
    format: Option<LipidFormat>,
    saw_mgf: bool,
    seen_first_line: bool,
}

impl BlockExtractor {
    /// Construct an extractor optionally constrained to a known [`LipidFormat`].
    #[must_use]
    pub fn with_format(format: Option<LipidFormat>) -> Self {
        Self {
            format,
            ..Self::default()
        }
    }

    /// Extractor for a later slice of SMILES-per-line input whose first
    /// `records_before` records were read by another extractor.
    ///
    /// No column header is looked for, and record indices continue from
    /// `records_before`, so slices of one file can be extracted in parallel
    /// and give the indices a single extractor would. Count the records of
    /// each slice with [`is_smiles_record`].
    #[must_use]
    pub fn smiles_continuing(records_before: usize) -> Self {
        Self {
            format: Some(LipidFormat::Smiles),
            index: records_before,
            seen_first_line: true,
            ..Self::default()
        }
    }

    /// Records read so far, including ones whose SMILES did not parse and
    /// excluding a skipped column header.
    #[must_use]
    pub const fn records_seen(&self) -> usize {
        self.index
    }

    /// Resolve detected format after ingesting lines.
    #[must_use]
    pub fn detected_format(&self) -> Option<LipidFormat> {
        self.format
            .or_else(|| (!self.blocks.is_empty()).then_some(LipidFormat::Smiles))
    }

    /// Feed a single line into the extractor.
    pub fn push_line(&mut self, line: &str) {
        let line = if self.seen_first_line {
            line
        } else {
            self.seen_first_line = true;
            line.trim_start_matches('\u{feff}')
        };
        if self.format == Some(LipidFormat::Smiles) {
            self.push_smiles_line(line);
            return;
        }
        if is_ions_marker(line, "BEGIN IONS") {
            self.begin_mgf_block(line);
            return;
        }
        if let Some(block) = self.current.as_mut() {
            if is_ions_marker(line, "END IONS") {
                block.raw.push_str(line);
                block.raw.push('\n');
                if let Some(finished) = self.current.take() {
                    self.blocks.push(finished);
                }
                return;
            }
            block.consume_metadata(line);
            block.raw.push_str(line);
            block.raw.push('\n');
        } else if self.format.is_none() && !is_ions_marker(line, "END IONS") {
            self.push_smiles_line(line);
        }
    }

    fn push_smiles_line(&mut self, line: &str) {
        if !is_smiles_record(line) {
            return;
        }
        let trimmed = line.trim();
        // Only the first record can be a column header.
        if self.index == 0
            && let Some((first, second)) = split_smiles_columns(trimmed)
        {
            let looks_like_smiles_header = first.eq_ignore_ascii_case("smiles")
                || second.is_some_and(|s| s.eq_ignore_ascii_case("smiles"));
            if looks_like_smiles_header
                && try_parse_smiles(first).is_none()
                && second.and_then(try_parse_smiles).is_none()
            {
                return;
            }
        }
        self.index += 1;
        if let Some(block) = parse_smiles_line(self.index, trimmed) {
            self.blocks.push(block);
        }
    }

    fn begin_mgf_block(&mut self, line: &str) {
        if !self.saw_mgf {
            self.saw_mgf = true;
            if self.format.is_none() {
                self.blocks.clear();
                self.index = 0;
                self.format = Some(LipidFormat::Mgf);
            }
        }
        if let Some(block) = self.current.take() {
            self.blocks.push(block);
        }
        self.index += 1;
        let mut block = SpectrumBlock::new(self.index);
        block.consume_inline_header(line);
        block.raw.push_str(line);
        block.raw.push('\n');
        self.current = Some(block);
    }

    /// Number of finished records not yet taken.
    #[must_use]
    pub const fn pending_blocks(&self) -> usize {
        self.blocks.len()
    }

    /// Takes the finished records so far, for streaming large inputs.
    ///
    /// Format detection is frozen at the first call: the input is treated as
    /// whatever [`detected_format`](Self::detected_format) says at that point.
    /// Record indices keep counting across calls.
    pub fn take_blocks(&mut self) -> Vec<SpectrumBlock> {
        if self.format.is_none() && !self.blocks.is_empty() {
            self.format = self.detected_format();
        }
        std::mem::take(&mut self.blocks)
    }

    /// Flush any open block and return all parsed records.
    #[must_use]
    pub fn finish(mut self) -> Vec<SpectrumBlock> {
        if let Some(block) = self.current.take() {
            self.blocks.push(block);
        }
        self.blocks
    }
}

/// Whether `line` is a record in SMILES-per-line input: not blank and not a
/// `#` comment.
#[must_use]
pub fn is_smiles_record(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty() && !trimmed.starts_with('#')
}

fn try_parse_smiles(s: &str) -> Option<Molecule> {
    (!s.contains(char::is_whitespace))
        .then(|| chem_depict::parse_smiles_safe(s).ok())
        .flatten()
}

fn looks_like_id(s: &str) -> bool {
    s.chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

fn parse_smiles_line(index: usize, trimmed: &str) -> Option<SpectrumBlock> {
    let (first, second) = split_smiles_columns(trimmed)?;
    let (smiles_str, id_str, parsed) = second.map_or_else(
        || (first, "", try_parse_smiles(first)),
        |sec| {
            if looks_like_id(first)
                && !looks_like_id(sec)
                && let Some(sec_mol) = try_parse_smiles(sec)
            {
                return (sec, first, Some(sec_mol));
            }
            let Some(first_mol) = try_parse_smiles(first) else {
                return try_parse_smiles(sec)
                    .map_or((first, sec, None), |mol| (sec, first, Some(mol)));
            };
            (first, sec, Some(first_mol))
        },
    );

    let mut block = SpectrumBlock::new(index);
    block.psm_smiles = Some(smiles_str.to_string());
    block.parsed_molecule = parsed;
    if !id_str.is_empty() {
        block.title = Some(id_str.to_string());
    }
    block.raw = format!("{trimmed}\n");
    Some(block)
}

fn split_smiles_columns(trimmed: &str) -> Option<(&str, Option<&str>)> {
    let (first, second) = if let Some((left, right)) = trimmed.split_once('\t') {
        let right_col = right
            .split('\t')
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        (left.trim(), right_col)
    } else if let Some((left, right)) = trimmed.split_once(char::is_whitespace) {
        (left.trim(), Some(right.trim()).filter(|s| !s.is_empty()))
    } else {
        (trimmed.trim(), None)
    };
    (!first.is_empty()).then_some((first, second))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_smiles_line_prefers_second_column_when_first_looks_like_id() -> Result<(), &'static str>
    {
        let block =
            parse_smiles_line(1, "LMFA01010001\tCCCCCCCC(=O)O").ok_or("expected parsed block")?;
        assert_eq!(
            block.psm_smiles.as_deref(),
            Some("CCCCCCCC(=O)O"),
            "second column should be selected as SMILES when first column looks like an ID"
        );
        assert_eq!(
            block.title.as_deref(),
            Some("LMFA01010001"),
            "first column should be retained as block title"
        );
        assert!(
            block.parsed_molecule.is_some(),
            "parsed molecule should be populated for valid SMILES"
        );
        Ok(())
    }
}
