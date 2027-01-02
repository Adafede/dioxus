// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Ertl's functional-group identification (J. Cheminform. 2017, 9:36), as in
//! the `RDKit` contribution `Contrib/IFG/ifg.py`: mark every heteroatom and four kinds of
//! carbon, then merge connected marked atoms into one group each.

use std::sync::LazyLock;

use chematic::core::{AtomIdx, Molecule};
use chematic::smarts::{MatchConfig, QueryMolecule, find_matches_with_config, parse_smarts};

/// Carbon-marking patterns of `ifg.py`, in its order:
/// aliphatic atoms double/triple-bonded to a heteroatom, non-aromatic
/// C=C/C#C, acetal carbons, and three-membered O/N/S rings.
const MARKING_SMARTS: [&str; 4] = [
    "A=,#[!#6]",
    "C=,#C",
    "[CX4](-[O,N,S])-[O,N,S]",
    "[O,N,S]1CC1",
];

static MARKING_QUERIES: LazyLock<Vec<QueryMolecule>> = LazyLock::new(|| {
    MARKING_SMARTS
        .iter()
        .filter_map(|smarts| parse_smarts(smarts).ok())
        .collect()
});

/// Number of marking patterns that compiled; the library test checks it is
/// all of them.
pub(crate) fn marking_pattern_count() -> usize {
    MARKING_QUERIES.len()
}

/// Atoms of each functional group of `mol`, each sorted ascending, groups in
/// order of their lowest atom.
///
/// `mol` must already be the aromatic view SMARTS matching uses.
pub(crate) fn functional_groups(mol: &Molecule) -> Vec<Vec<usize>> {
    let mut cap = 0usize;
    for (idx, _) in mol.atoms() {
        cap = cap.max((idx.0 as usize).saturating_add(1));
    }
    let mut marked = vec![false; cap];
    for (idx, atom) in mol.atoms() {
        if !matches!(atom.element.atomic_number(), 1 | 6)
            && let Some(slot) = marked.get_mut(idx.0 as usize)
        {
            *slot = true;
        }
    }
    let config = MatchConfig {
        uniquify: true,
        ..MatchConfig::default()
    };
    for query in MARKING_QUERIES.iter() {
        for mapping in find_matches_with_config(query, mol, &config) {
            for target in mapping.values() {
                if let Some(slot) = marked.get_mut(target.0 as usize) {
                    *slot = true;
                }
            }
        }
    }

    // Scanning `start` ascending takes the lowest unassigned atom, so groups
    // come out in order of their lowest atom.
    let mut groups = Vec::new();
    for start in 0..marked.len() {
        let Some(slot) = marked.get_mut(start) else {
            continue;
        };
        if !*slot {
            continue;
        }
        *slot = false;
        let mut members = vec![start];
        let mut cursor = 0;
        while let Some(&here) = members.get(cursor) {
            cursor += 1;
            for (next, _) in mol.neighbors(AtomIdx(index_u32(here))) {
                let ni = next.0 as usize;
                if let Some(next_slot) = marked.get_mut(ni)
                    && *next_slot
                {
                    *next_slot = false;
                    members.push(ni);
                }
            }
        }
        members.sort_unstable();
        groups.push(members);
    }
    groups
}

/// Converts an atom index that came from a molecule back to its `u32` form.
pub(crate) fn index_u32(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

/// Number of non-hydrogen neighbours of `idx`.
pub(crate) fn heavy_degree(mol: &Molecule, idx: usize) -> usize {
    mol.neighbors(AtomIdx(index_u32(idx)))
        .filter(|(other, _)| mol.atom(*other).element.atomic_number() > 1)
        .count()
}
