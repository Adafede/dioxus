// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Exact LIPID MAPS (LMSD) lookup by structure key or `InChIKey`.
//!
//! A structure that is in LMSD has a curated class: looking it up is exact,
//! where a SMARTS rule is a guess. The index stores, for every LMSD record,
//! its class codes, its LM ID and four 64-bit keys:
//!
//! 1. the isomeric structure key ([`chem_depict::structure_keys`]);
//! 2. the connectivity structure key (stereo and charge state dropped);
//! 3. the full standard `InChIKey`;
//! 4. the first `InChIKey` block (connectivity only).
//!
//! The same `chem_depict` normalisation builds the index offline and keys the
//! query at runtime, so the two always agree. The file is written by
//! [`write_index`] and read by [`LmsdIndex::from_bytes`].
//!
//! ```rust
//! use lipid_core::lookup::{IndexRecord, LmsdIndex, MatchKind, write_index};
//!
//! let bytes = write_index(
//!     "example",
//!     &[IndexRecord {
//!         lm_id: "LMFA01010001".into(),
//!         main_class: ("FA01".into(), "Fatty Acids and Conjugates".into()),
//!         sub_class: Some(("FA0101".into(), "Straight chain fatty acids".into())),
//!         smiles: "CCCCCCCCCCCCCCCC(=O)O".into(),
//!         inchikey: "IPCSVZSSVZVIGE-UHFFFAOYSA-N".into(),
//!     }],
//! );
//! let index = LmsdIndex::from_bytes(&bytes).expect("index parses");
//! let hit = index.lookup_smiles("OC(=O)CCCCCCCCCCCCCCC").expect("palmitic acid is indexed");
//! assert_eq!((hit.lm_id.as_str(), hit.main_code.as_str()), ("LMFA01010001", "FA01"));
//! assert_eq!(hit.kind, MatchKind::Isomeric);
//! ```

use std::fmt;

use chem_depict::{
    StructureKeys, connectivity_structure_key_from_isomeric, isomeric_structure_key, key_hash,
    parse_smiles_safe, structure_keys,
};
use chematic::core::Molecule;

const MAGIC: &[u8; 8] = b"LMSDIDX1";
const NO_SUB_CLASS: u16 = u16::MAX;
const KEY_KINDS: usize = 4;

/// How a query matched an LMSD record, from most to least specific.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchKind {
    /// Same structure including stereochemistry and charge state.
    Isomeric,
    /// Same full standard `InChIKey`.
    InChIKey,
    /// Same connectivity; stereochemistry or charge state may differ.
    Connectivity,
    /// Same first `InChIKey` block; stereochemistry may differ.
    InChIKeyFirstBlock,
}

impl MatchKind {
    const ALL: [Self; KEY_KINDS] = [
        Self::Isomeric,
        Self::InChIKey,
        Self::Connectivity,
        Self::InChIKeyFirstBlock,
    ];

    /// `true` when the match is exact rather than stereo- or charge-agnostic.
    #[must_use]
    pub const fn is_exact(self) -> bool {
        matches!(self, Self::Isomeric | Self::InChIKey)
    }

    /// Short human-readable description of the match.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Isomeric => "exact structure",
            Self::InChIKey => "exact InChIKey",
            Self::Connectivity => "same connectivity, stereo or charge may differ",
            Self::InChIKeyFirstBlock => "same InChIKey skeleton, stereo may differ",
        }
    }
}

/// One LMSD record as input to [`write_index`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexRecord {
    /// LIPID MAPS identifier (e.g. `LMFA01010001`).
    pub lm_id: String,
    /// Main class `(code, name)`, e.g. `("FA01", "Fatty Acids and Conjugates")`.
    pub main_class: (String, String),
    /// Subclass `(code, name)`, when LMSD assigns one.
    pub sub_class: Option<(String, String)>,
    /// LMSD SMILES (may be empty).
    pub smiles: String,
    /// LMSD standard `InChIKey` (may be empty).
    pub inchikey: String,
}

/// An LMSD record matched by a query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LmsdHit {
    /// LIPID MAPS identifier of the first matching record.
    pub lm_id: String,
    /// LMSD main-class code (e.g. `GP01`).
    pub main_code: String,
    /// LMSD main-class name.
    pub main_name: String,
    /// LMSD subclass `(code, name)`, if any.
    pub sub_class: Option<(String, String)>,
    /// Which key matched.
    pub kind: MatchKind,
    /// Number of LMSD records sharing the matched key.
    pub records: usize,
    /// `true` when those records disagree on the main class.
    pub ambiguous: bool,
}

/// Error reading an index file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexError(String);

impl fmt::Display for IndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid LMSD index: {}", self.0)
    }
}

impl std::error::Error for IndexError {}

fn checked_arena_offset(len: usize) -> Result<u32, IndexError> {
    u32::try_from(len).map_err(|_| IndexError("LM ID arena exceeds 4 GiB".to_string()))
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    main: u16,
    sub: u16,
    lm_offset: u32,
    lm_len: u16,
}

/// In-memory LMSD lookup index.
#[derive(Clone, Debug)]
pub struct LmsdIndex {
    source: String,
    classes: Vec<(String, String)>,
    lm_ids: String,
    entries: Vec<Entry>,
    keys: [Vec<(u64, u32)>; KEY_KINDS],
}

fn inchikey_hashes(inchikey: &str) -> (u64, u64) {
    let key = inchikey.trim().to_ascii_uppercase();
    if key.len() != 27 {
        return (0, 0);
    }
    (key_hash(&key), key.get(..14).map_or(0, key_hash))
}

fn record_hashes(record: &IndexRecord) -> [u64; KEY_KINDS] {
    let keys = parse_smiles_safe(&record.smiles)
        .ok()
        .and_then(|mol| structure_keys(&mol));
    let (ik, ik14) = inchikey_hashes(&record.inchikey);
    [
        keys.as_ref().map_or(0, StructureKeys::isomeric_hash),
        ik,
        keys.as_ref().map_or(0, StructureKeys::connectivity_hash),
        ik14,
    ]
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(bytes.get(..usize::from(len)).unwrap_or(bytes));
}

fn count_u32(n: usize) -> [u8; 4] {
    u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes()
}

/// Serialises `records` into the index format read by [`LmsdIndex::from_bytes`].
///
/// `source` is a free-text provenance line (dataset, release, licence, checksum).
#[must_use]
pub fn write_index(source: &str, records: &[IndexRecord]) -> Vec<u8> {
    let mut classes: Vec<(String, String)> = Vec::new();
    let mut class_id = |code_name: &(String, String)| -> u16 {
        let pos = classes
            .iter()
            .position(|(code, _)| *code == code_name.0)
            .unwrap_or_else(|| {
                classes.push(code_name.clone());
                classes.len() - 1
            });
        u16::try_from(pos).unwrap_or(NO_SUB_CLASS - 1)
    };
    let rows: Vec<(u16, u16, &str, [u64; KEY_KINDS])> = records
        .iter()
        .map(|r| {
            let main = class_id(&r.main_class);
            let sub = r.sub_class.as_ref().map_or(NO_SUB_CLASS, &mut class_id);
            (main, sub, r.lm_id.as_str(), record_hashes(r))
        })
        .collect();

    let mut out = Vec::with_capacity(16 + rows.len() * 48);
    out.extend_from_slice(MAGIC);
    put_str(&mut out, source);
    out.extend_from_slice(&count_u32(classes.len()));
    for (code, name) in &classes {
        put_str(&mut out, code);
        put_str(&mut out, name);
    }
    out.extend_from_slice(&count_u32(rows.len()));
    for (main, sub, lm_id, hashes) in &rows {
        out.extend_from_slice(&main.to_le_bytes());
        out.extend_from_slice(&sub.to_le_bytes());
        put_str(&mut out, lm_id);
        for hash in hashes {
            out.extend_from_slice(&hash.to_le_bytes());
        }
    }
    out
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], IndexError> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.bytes.len());
        let slice = end
            .and_then(|e| self.bytes.get(self.pos..e))
            .ok_or_else(|| IndexError(format!("truncated at byte {}", self.pos)))?;
        self.pos += n;
        Ok(slice)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], IndexError> {
        self.take(N)?
            .try_into()
            .map_err(|_| IndexError("short read".to_string()))
    }

    fn u16(&mut self) -> Result<u16, IndexError> {
        self.array().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Result<usize, IndexError> {
        self.array()
            .map(u32::from_le_bytes)
            .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
    }

    fn u64(&mut self) -> Result<u64, IndexError> {
        self.array().map(u64::from_le_bytes)
    }

    fn str_slice(&mut self) -> Result<&'a str, IndexError> {
        let len = usize::from(self.u16()?);
        std::str::from_utf8(self.take(len)?)
            .map_err(|_| IndexError(format!("invalid UTF-8 near byte {}", self.pos)))
    }

    fn string(&mut self) -> Result<String, IndexError> {
        self.str_slice().map(str::to_owned)
    }
}

impl LmsdIndex {
    /// Parses an index written by [`write_index`].
    ///
    /// # Errors
    ///
    /// Returns [`IndexError`] when the magic bytes, a length or a class
    /// reference is invalid, or the data is truncated or has trailing bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, IndexError> {
        let mut r = Reader { bytes, pos: 0 };
        if r.take(MAGIC.len())? != MAGIC {
            return Err(IndexError("bad magic bytes".to_string()));
        }
        let source = r.string()?;
        let n_classes = r.u32()?;
        let classes = (0..n_classes)
            .map(|_| Ok((r.string()?, r.string()?)))
            .collect::<Result<Vec<_>, IndexError>>()?;
        let n_entries = r.u32()?;
        let cap = n_entries.min(bytes.len() / 40);
        let mut entries = Vec::with_capacity(cap);
        let mut lm_ids = String::with_capacity(cap.saturating_mul(12));
        let mut keys: [Vec<(u64, u32)>; KEY_KINDS] = Default::default();
        for i in 0..n_entries {
            let main = r.u16()?;
            let sub = r.u16()?;
            let lm_id = r.str_slice()?;
            if usize::from(main) >= classes.len()
                || (sub != NO_SUB_CLASS && usize::from(sub) >= classes.len())
            {
                return Err(IndexError(format!("entry {i} names an unknown class")));
            }
            let lm_offset = checked_arena_offset(lm_ids.len())?;
            let lm_len =
                u16::try_from(lm_id.len()).map_err(|_| IndexError("LM ID too long".to_string()))?;
            lm_ids.push_str(lm_id);
            let row = u32::try_from(i).map_err(|_| IndexError("too many entries".to_string()))?;
            for list in &mut keys {
                let hash = r.u64()?;
                if hash != 0 {
                    list.push((hash, row));
                }
            }
            entries.push(Entry {
                main,
                sub,
                lm_offset,
                lm_len,
            });
        }
        if r.pos != bytes.len() {
            return Err(IndexError(format!(
                "{} trailing bytes",
                bytes.len() - r.pos
            )));
        }
        for list in &mut keys {
            list.sort_unstable();
        }
        Ok(Self {
            source,
            classes,
            lm_ids,
            entries,
            keys,
        })
    }

    /// Provenance line recorded when the index was built.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Number of LMSD records in the index.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.entries.len()
    }

    /// `true` when the index holds no records.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn rows(&self, kind: MatchKind, hash: u64) -> &[(u64, u32)] {
        let Some(list) = MatchKind::ALL
            .iter()
            .position(|k| *k == kind)
            .and_then(|i| self.keys.get(i))
        else {
            return &[];
        };
        let start = list.partition_point(|(h, _)| *h < hash);
        let end = list.partition_point(|(h, _)| *h <= hash);
        list.get(start..end).unwrap_or(&[])
    }

    fn class(&self, id: u16) -> Option<&(String, String)> {
        self.classes.get(usize::from(id))
    }

    fn lm_id(&self, entry: &Entry) -> &str {
        let start = usize::try_from(entry.lm_offset).unwrap_or(usize::MAX);
        let end = start.saturating_add(usize::from(entry.lm_len));
        self.lm_ids.get(start..end).unwrap_or("")
    }

    fn hit(&self, kind: MatchKind, rows: &[(u64, u32)]) -> Option<LmsdHit> {
        let entry_of = |row: u32| usize::try_from(row).ok().and_then(|i| self.entries.get(i));
        let first = rows.first().and_then(|&(_, row)| entry_of(row))?;
        let (main_code, main_name) = self.class(first.main)?.clone();
        let ambiguous = rows
            .iter()
            .filter_map(|&(_, row)| entry_of(row))
            .any(|e| e.main != first.main);
        Some(LmsdHit {
            lm_id: self.lm_id(first).to_owned(),
            main_code,
            main_name,
            sub_class: self.class(first.sub).cloned(),
            kind,
            records: rows.len(),
            ambiguous,
        })
    }

    /// Looks up a structure by its keys and/or a standard `InChIKey`, most specific key first.
    #[must_use]
    pub fn lookup(&self, keys: Option<&StructureKeys>, inchikey: Option<&str>) -> Option<LmsdHit> {
        let (ik, ik14) = inchikey.map_or((0, 0), inchikey_hashes);
        let hashes = [
            keys.map_or(0, StructureKeys::isomeric_hash),
            ik,
            keys.map_or(0, StructureKeys::connectivity_hash),
            ik14,
        ];
        MatchKind::ALL
            .into_iter()
            .zip(hashes)
            .filter(|&(_, hash)| hash != 0)
            .find_map(|(kind, hash)| self.hit(kind, self.rows(kind, hash)))
    }

    /// Looks up `molecule` and optional `inchikey`, skipping connectivity key
    /// generation whenever an exact isomeric or full-`InChIKey` match succeeds.
    #[must_use]
    pub fn lookup_molecule(&self, molecule: &Molecule, inchikey: Option<&str>) -> Option<LmsdHit> {
        let iso = isomeric_structure_key(molecule);
        if let Some(ref iso_key) = iso {
            let iso_hash = key_hash(iso_key);
            if iso_hash != 0
                && let Some(hit) = self.hit(
                    MatchKind::Isomeric,
                    self.rows(MatchKind::Isomeric, iso_hash),
                )
            {
                return Some(hit);
            }
        }
        let (ik, ik14) = inchikey.map_or((0, 0), inchikey_hashes);
        if ik != 0
            && let Some(hit) = self.hit(MatchKind::InChIKey, self.rows(MatchKind::InChIKey, ik))
        {
            return Some(hit);
        }
        if let Some(ref iso_key) = iso
            && let Some(conn_key) = connectivity_structure_key_from_isomeric(molecule, iso_key)
        {
            let conn_hash = key_hash(&conn_key);
            if conn_hash != 0
                && let Some(hit) = self.hit(
                    MatchKind::Connectivity,
                    self.rows(MatchKind::Connectivity, conn_hash),
                )
            {
                return Some(hit);
            }
        }
        (ik14 != 0)
            .then(|| {
                self.hit(
                    MatchKind::InChIKeyFirstBlock,
                    self.rows(MatchKind::InChIKeyFirstBlock, ik14),
                )
            })
            .flatten()
    }

    /// Parses `smiles` and looks it up; `None` when it does not parse or is not indexed.
    #[must_use]
    pub fn lookup_smiles(&self, smiles: &str) -> Option<LmsdHit> {
        let mol = parse_smiles_safe(smiles).ok()?;
        self.lookup_molecule(&mol, None)
    }
}

#[cfg(test)]
mod tests {
    use super::checked_arena_offset;

    #[test]
    fn arena_offset_rejects_overflow_past_u32_max() {
        assert_eq!(
            checked_arena_offset(12).ok(),
            Some(12),
            "small offset succeeds"
        );
        if let Ok(too_big) = usize::try_from(u64::from(u32::MAX) + 1) {
            assert!(
                checked_arena_offset(too_big).is_err(),
                "offset past u32::MAX must fail"
            );
        }
    }
}
