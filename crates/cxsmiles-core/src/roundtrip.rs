// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

//! Round-trip enumeration and coverage evaluation for confidence scoring.

use chematic::core::{AtomIdx, BondOrder, Chirality, Molecule, MoleculeBuilder};
use chematic::smiles::canonical_smiles;

use crate::error::CxError;
use crate::fragment::{FloatingDef, add_atoms_and_bonds, set_fragment_stereo};
use crate::graph::{atom_idx, atom_usize};
use crate::splice::splice_repeat;
use crate::types::{AttachmentTarget, ConstructKind, Coverage, RepeatUnit};

pub(crate) const MAX_ARRANGEMENTS: usize = 10_000;
pub(crate) const MAX_MOLECULE_ATOMS: usize = 512;

struct BuildScratch {
    rem_h: Vec<u8>,
    added_cost: Vec<u8>,
    resolved_edges: Vec<(usize, usize)>,
    sc: Vec<AtomIdx>,
    parts: Vec<Vec<AtomIdx>>,
}

impl BuildScratch {
    fn new(atom_count: usize, def_count: usize) -> Self {
        Self {
            rem_h: Vec::with_capacity(atom_count),
            added_cost: vec![0u8; atom_count],
            resolved_edges: Vec::with_capacity(def_count),
            sc: Vec::with_capacity(atom_count),
            parts: Vec::with_capacity(def_count),
        }
    }
}

/// Enumerate every distinct molecule implied by a positional CX-SMILES.
pub(crate) fn enumerate(
    scaffold: &Molecule,
    defs: &[FloatingDef],
    targets: &[AttachmentTarget],
) -> Result<Vec<String>, CxError> {
    let ranges: Vec<&[usize]> = targets.iter().map(|t| t.0.as_slice()).collect();
    let mut scratch = BuildScratch::new(scaffold.atom_count(), defs.len());
    let base_rem_h: Vec<u8> = (0..scaffold.atom_count())
        .map(|i| scaffold.implicit_hydrogen_count(atom_idx(i)))
        .collect();
    if ranges.is_empty() {
        return Ok(dedup_sort(
            build_one(scaffold, defs, targets, &[], &base_rem_h, &mut scratch)
                .into_iter()
                .map(|m| canonical_smiles(&m))
                .collect(),
        ));
    }
    let total = check_positional_bounds(scaffold, defs, &ranges)?;
    let mut combo = vec![0usize; ranges.len()];
    let mut out = Vec::with_capacity(total.min(MAX_ARRANGEMENTS));
    for _ in 0..total.min(MAX_ARRANGEMENTS) {
        for (&digit, range) in combo.iter().zip(&ranges) {
            if digit >= range.len() {
                return Err(CxError::InvalidPosition {
                    pos: digit,
                    group_len: range.len(),
                });
            }
        }
        if let Some(mol) = build_one(scaffold, defs, targets, &combo, &base_rem_h, &mut scratch) {
            out.push(canonical_smiles(&mol));
        }
        if !next_combo(&mut combo, &ranges) {
            break;
        }
    }
    Ok(dedup_sort(out))
}

fn check_positional_bounds(
    scaffold: &Molecule,
    defs: &[FloatingDef],
    ranges: &[&[usize]],
) -> Result<usize, CxError> {
    if ranges.iter().any(|range| range.is_empty()) {
        return Err(CxError::NoVariablePositions);
    }
    let total = ranges
        .iter()
        .fold(1usize, |acc, range| acc.saturating_mul(range.len()));
    if total > MAX_ARRANGEMENTS {
        return Err(CxError::TooManyArrangements {
            total,
            group_count: ranges.len(),
            group_sizes: ranges.iter().map(|r| r.len()).collect(),
            limit: MAX_ARRANGEMENTS,
        });
    }
    let extra_atoms: usize = defs.iter().map(|d| d.atoms.len()).sum();
    let expanded_atoms = scaffold.atom_count().saturating_add(extra_atoms);
    if expanded_atoms > MAX_MOLECULE_ATOMS {
        return Err(CxError::ScaffoldTooLarge {
            atoms: expanded_atoms,
            arrangements: total,
            limit: MAX_MOLECULE_ATOMS,
        });
    }
    for range in ranges {
        for &pos in *range {
            if pos >= scaffold.atom_count() {
                return Err(CxError::InvalidPosition {
                    pos,
                    group_len: scaffold.atom_count(),
                });
            }
        }
    }
    Ok(total)
}

/// Advance `combo` to the next mixed-radix choice, returning `false` on wrap.
pub(crate) fn next_combo(combo: &mut [usize], ranges: &[&[usize]]) -> bool {
    for (value, range) in combo.iter_mut().zip(ranges).rev() {
        *value += 1;
        if *value < range.len() {
            return true;
        }
        *value = 0;
    }
    false
}

/// Build one concrete molecule for a given variable-position choice.
fn build_one(
    scaffold: &Molecule,
    defs: &[FloatingDef],
    targets: &[AttachmentTarget],
    combo: &[usize],
    base_rem_h: &[u8],
    scratch: &mut BuildScratch,
) -> Option<Molecule> {
    scratch.rem_h.clear();
    scratch.rem_h.extend_from_slice(base_rem_h);
    scratch.added_cost.fill(0);
    scratch.resolved_edges.clear();
    let mut choices = combo.iter();
    for (idx, target) in targets.iter().enumerate().take(defs.len()) {
        let pos = *choices.next().and_then(|&c| target.0.get(c))?;
        let slot = scratch.rem_h.get_mut(pos)?;
        if *slot == 0 {
            return None;
        }
        *slot -= 1;
        if let Some(acc) = scratch.added_cost.get_mut(pos) {
            *acc = acc.saturating_add(1);
        }
        scratch.resolved_edges.push((idx, pos));
    }

    let mut b = MoleculeBuilder::new();
    scratch.sc.clear();
    for (i, (_, atom)) in scaffold.atoms().enumerate() {
        let mut atom = atom.clone();
        let attached = scratch.added_cost.get(i).copied().unwrap_or(0);
        if attached > 0 {
            atom.chirality = Chirality::None;
            atom.cip_code = None;
            if let Some(h) = atom.hydrogen_count {
                atom.hydrogen_count = Some(h.saturating_sub(attached));
            }
        }
        scratch.sc.push(b.add_atom(atom));
    }
    for (_, be) in scaffold.bonds() {
        if let (Some(&ma), Some(&mc)) = (
            scratch.sc.get(atom_usize(be.atom1)),
            scratch.sc.get(atom_usize(be.atom2)),
        ) {
            let _ = b.add_bond(ma, mc, be.order);
        }
    }
    for (i, &idx) in scratch.sc.iter().enumerate() {
        if let Some(order) = scaffold.stereo_neighbor_order(atom_idx(i))
            && scratch.added_cost.get(i) == Some(&0)
        {
            b.set_stereo_neighbor_order(idx, order.to_vec());
        }
    }
    scratch.parts.clear();
    for def in defs {
        scratch
            .parts
            .push(add_atoms_and_bonds(&mut b, &def.atoms, &def.bonds));
    }
    for &(idx, pos) in &scratch.resolved_edges {
        let (def, part) = (defs.get(idx)?, scratch.parts.get_mut(idx)?);
        let p = *scratch.sc.get(pos)?;
        let _ = b.add_bond(*part.get(def.attachment)?, p, BondOrder::Single);
        part.push(p);
        set_fragment_stereo(&mut b, def, part);
    }
    Some(b.build())
}

/// Enumerate all repeat counts from `unit.min` through `unit.max`.
pub(crate) fn enumerate_repeating(
    scaffold: &Molecule,
    unit: &RepeatUnit,
) -> Result<Vec<String>, CxError> {
    if unit.min > unit.max {
        return Err(CxError::InvalidRepeatRange {
            min: unit.min,
            max: unit.max,
        });
    }
    let total = (unit.max - unit.min).saturating_add(1);
    if total > MAX_ARRANGEMENTS {
        return Err(CxError::RepeatRangeTooLarge {
            total,
            min: unit.min,
            max: unit.max,
            limit: MAX_ARRANGEMENTS,
        });
    }
    let nonrepeat = scaffold.atom_count().saturating_sub(unit.atoms.len());
    let widest = unit
        .max
        .checked_mul(unit.atoms.len())
        .and_then(|expanded| nonrepeat.checked_add(expanded))
        .ok_or(CxError::ExpansionOverflow {
            min: unit.min,
            max: unit.max,
            unit_len: unit.atoms.len(),
        })?;
    if !(..=MAX_MOLECULE_ATOMS).contains(&widest) {
        return Err(CxError::ExpansionTooLarge {
            widest,
            copies: unit.max,
            unit_len: unit.atoms.len(),
            limit: MAX_MOLECULE_ATOMS,
        });
    }
    let mut out = Vec::with_capacity(total);
    for n in unit.min..=unit.max {
        out.push(canonical_smiles(&splice_repeat(scaffold, &unit.atoms, n)));
    }
    Ok(dedup_sort(out))
}

/// Evaluate sorted canonical round-trip coverage from precomputed canonical SMILES.
#[must_use]
pub(crate) fn evaluate_construct_canons(
    enumerated_sorted: &[String],
    group_canons: &[String],
    clean_kind: ConstructKind,
) -> (ConstructKind, Coverage) {
    let covered = group_canons
        .iter()
        .filter(|smi| enumerated_sorted.binary_search(smi).is_ok())
        .count();
    let coverage = Coverage {
        covered,
        total: group_canons.len(),
    };
    let kind = if coverage.is_clean() {
        clean_kind
    } else {
        ConstructKind::BestEffort
    };
    (kind, coverage)
}

/// Evaluate sorted canonical round-trip coverage via `O(log M)` binary search.
#[cfg(test)]
#[must_use]
pub(crate) fn roundtrip_coverage(enumerated_sorted: &[String], group: &[Molecule]) -> Coverage {
    let group_canons: Vec<String> = group.iter().map(canonical_smiles).collect();
    evaluate_construct_canons(enumerated_sorted, &group_canons, ConstructKind::BestEffort).1
}

/// Sort and deduplicate a list of SMILES strings.
#[must_use]
pub(crate) fn dedup_sort(mut v: Vec<String>) -> Vec<String> {
    v.sort_unstable();
    v.dedup();
    v
}
