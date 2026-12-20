// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Byte encoding of classification work, so it can run in a Web Worker.
//!
//! [`encode_request`] packs the fields that classification reads from each
//! block; [`classify_request`] (run in the worker) rebuilds the blocks,
//! classifies them and packs what classification wrote; [`apply_response`]
//! (run on the page) writes those fields back. Classifying through this round
//! trip leaves every block as [`crate::classify_blocks_with_index`] would,
//! except that the parsed molecule is not carried across: the gallery parses
//! the SMILES again for the few structures it draws.

use std::fmt;

use crate::bitset::ClassMatchSet;
use crate::chemical_class::ChemicalClass;
use crate::family::LipidFamily;
use crate::lipids::types::LipidClassification;
use crate::lookup::{LmsdHit, LmsdIndex, MatchKind};
use crate::msms::{HEAD_GROUP_RULES, HeadGroupCheck};
use crate::parser::block::SpectrumBlock;

const NONE: u32 = u32::MAX;
const CLASS_BITS: usize = 128;

/// A malformed request or response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireError(&'static str);

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "malformed classification message: {}", self.0)
    }
}

impl std::error::Error for WireError {}

struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn len(&mut self, v: usize) {
        self.u32(u32::try_from(v).unwrap_or(NONE));
    }
    fn opt_str(&mut self, v: Option<&str>) {
        match v {
            Some(s) => {
                self.len(s.len());
                self.0.extend_from_slice(s.as_bytes());
            }
            None => self.u32(NONE),
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], WireError> {
        let (head, tail) = self.0.split_at_checked(n).ok_or(WireError("truncated"))?;
        self.0 = tail;
        Ok(head)
    }
    fn u8(&mut self) -> Result<u8, WireError> {
        self.take(1)?.first().copied().ok_or(WireError("truncated"))
    }
    fn u32(&mut self) -> Result<u32, WireError> {
        let bytes = self.take(4)?.try_into().map_err(|_| WireError("u32"))?;
        Ok(u32::from_le_bytes(bytes))
    }
    fn f64(&mut self) -> Result<f64, WireError> {
        let bytes = self.take(8)?.try_into().map_err(|_| WireError("f64"))?;
        Ok(f64::from_le_bytes(bytes))
    }
    fn len(&mut self) -> Result<usize, WireError> {
        usize::try_from(self.u32()?).map_err(|_| WireError("length"))
    }
    fn opt_str(&mut self) -> Result<Option<String>, WireError> {
        let n = self.u32()?;
        if n == NONE {
            return Ok(None);
        }
        let n = usize::try_from(n).map_err(|_| WireError("length"))?;
        let bytes = self.take(n)?;
        String::from_utf8(bytes.to_vec())
            .map(Some)
            .map_err(|_| WireError("utf-8"))
    }
    fn str(&mut self) -> Result<String, WireError> {
        self.opt_str()?.ok_or(WireError("missing string"))
    }
}

/// Packs the fields classification reads from each of `blocks`.
#[must_use]
pub fn encode_request(blocks: &[SpectrumBlock]) -> Vec<u8> {
    let mut w = Writer(Vec::new());
    w.len(blocks.len());
    for b in blocks {
        w.opt_str(b.psm_smiles.as_deref());
        w.opt_str(b.inchikey.as_deref());
        w.opt_str(b.formula.as_deref());
        w.opt_str(b.adduct.as_deref());
        match b.precursor_mz {
            Some(mz) => {
                w.u8(1);
                w.f64(mz);
            }
            None => w.u8(0),
        }
        w.f64(b.exact_mass);
        w.opt_str(Some(&b.raw));
    }
    w.0
}

fn decode_request(bytes: &[u8]) -> Result<Vec<SpectrumBlock>, WireError> {
    let mut r = Reader(bytes);
    let count = r.len()?;
    let mut blocks = Vec::with_capacity(count.min(bytes.len()));
    for i in 0..count {
        let mut b = SpectrumBlock::new(i + 1);
        b.psm_smiles = r.opt_str()?;
        b.inchikey = r.opt_str()?;
        b.formula = r.opt_str()?;
        b.adduct = r.opt_str()?;
        b.precursor_mz = if r.u8()? == 1 { Some(r.f64()?) } else { None };
        b.exact_mass = r.f64()?;
        b.raw = r.str()?;
        blocks.push(b);
    }
    Ok(blocks)
}

const fn kind_code(kind: MatchKind) -> u8 {
    match kind {
        MatchKind::Isomeric => 0,
        MatchKind::InChIKey => 1,
        MatchKind::Connectivity => 2,
        MatchKind::InChIKeyFirstBlock => 3,
    }
}

const fn kind_of(code: u8) -> Result<MatchKind, WireError> {
    Ok(match code {
        0 => MatchKind::Isomeric,
        1 => MatchKind::InChIKey,
        2 => MatchKind::Connectivity,
        3 => MatchKind::InChIKeyFirstBlock,
        _ => return Err(WireError("match kind")),
    })
}

fn static_label(label: &str) -> Result<&'static str, WireError> {
    HEAD_GROUP_RULES
        .iter()
        .map(|rule| rule.label)
        .find(|l| *l == label)
        .ok_or(WireError("head-group label"))
}

fn encode_result(w: &mut Writer, b: &SpectrumBlock) {
    w.f64(b.exact_mass);
    w.u8(u8::from(b.raw.is_empty()));
    match b.classification {
        Some(c) => {
            w.u8(1);
            w.len(c.family.rank());
            w.u8(u8::from(c.derived_from_smiles));
        }
        None => w.u8(0),
    }
    let matches = b.gallery_item_matches.unwrap_or_else(ClassMatchSet::empty);
    let indices: Vec<usize> = (0..CLASS_BITS).filter(|&i| matches.contains(i)).collect();
    w.u8(u8::from(b.gallery_item_matches.is_some()));
    w.len(indices.len());
    for i in indices {
        w.len(i);
    }
    match &b.lmsd_hit {
        Some(hit) => {
            w.u8(1);
            w.opt_str(Some(&hit.lm_id));
            w.opt_str(Some(&hit.main_code));
            w.opt_str(Some(&hit.main_name));
            w.opt_str(hit.sub_class.as_ref().map(|s| s.0.as_str()));
            w.opt_str(hit.sub_class.as_ref().map(|s| s.1.as_str()));
            w.u8(kind_code(hit.kind));
            w.len(hit.records);
            w.u8(u8::from(hit.ambiguous));
        }
        None => w.u8(0),
    }
    match b.msms {
        HeadGroupCheck::NoRule => w.u8(0),
        HeadGroupCheck::Supported(label) => {
            w.u8(1);
            w.opt_str(Some(label));
        }
        HeadGroupCheck::NotObserved(label) => {
            w.u8(2);
            w.opt_str(Some(label));
        }
    }
}

/// Classifies the blocks of a request from [`encode_request`] and packs the
/// fields classification wrote, for [`apply_response`].
///
/// # Errors
///
/// Returns [`WireError`] when `request` is malformed.
pub fn classify_request(
    request: &[u8],
    classes: &[ChemicalClass],
    index: Option<&LmsdIndex>,
) -> Result<Vec<u8>, WireError> {
    let mut blocks = decode_request(request)?;
    for b in &mut blocks {
        b.classify_with_index(classes, index);
    }
    let mut w = Writer(Vec::new());
    w.len(blocks.len());
    for b in &blocks {
        encode_result(&mut w, b);
    }
    Ok(w.0)
}

fn apply_result(r: &mut Reader<'_>, b: &mut SpectrumBlock) -> Result<(), WireError> {
    b.exact_mass = r.f64()?;
    if r.u8()? == 1 {
        b.raw = String::new();
    }
    b.classification = if r.u8()? == 1 {
        let family = *LipidFamily::ALL.get(r.len()?).ok_or(WireError("family"))?;
        Some(LipidClassification {
            family,
            derived_from_smiles: r.u8()? == 1,
        })
    } else {
        None
    };
    let has_matches = r.u8()? == 1;
    let mut matches = ClassMatchSet::empty();
    for _ in 0..r.len()? {
        let i = r.len()?;
        if i >= CLASS_BITS {
            return Err(WireError("class index"));
        }
        matches.insert(i);
    }
    b.gallery_item_matches = has_matches.then_some(matches);
    if matches.is_empty() {
        b.parsed_molecule = None;
    }
    b.lmsd_hit = if r.u8()? == 1 {
        let lm_id = r.str()?;
        let main_code = r.str()?;
        let main_name = r.str()?;
        let sub_code = r.opt_str()?;
        let sub_name = r.opt_str()?;
        Some(LmsdHit {
            lm_id,
            main_code,
            main_name,
            sub_class: sub_code.zip(sub_name),
            kind: kind_of(r.u8()?)?,
            records: r.len()?,
            ambiguous: r.u8()? == 1,
        })
    } else {
        None
    };
    b.msms = match r.u8()? {
        0 => HeadGroupCheck::NoRule,
        1 => HeadGroupCheck::Supported(static_label(&r.str()?)?),
        2 => HeadGroupCheck::NotObserved(static_label(&r.str()?)?),
        _ => return Err(WireError("head-group check")),
    };
    Ok(())
}

/// Writes a response from [`classify_request`] back into `blocks`, which
/// must be the blocks the request was encoded from, in the same order.
///
/// # Errors
///
/// Returns [`WireError`] when `response` is malformed or covers a different
/// number of blocks.
pub fn apply_response(blocks: &mut [SpectrumBlock], response: &[u8]) -> Result<(), WireError> {
    let mut r = Reader(response);
    if r.len()? != blocks.len() {
        return Err(WireError("block count"));
    }
    for b in blocks {
        apply_result(&mut r, b)?;
    }
    if r.0.is_empty() {
        Ok(())
    } else {
        Err(WireError("trailing bytes"))
    }
}
