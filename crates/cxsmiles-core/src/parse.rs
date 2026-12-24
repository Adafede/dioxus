// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

//! Input parsing and single-linkage ECFP4/Tanimoto clustering.

use chematic::core::Molecule;
use chematic::fp::{BitVec2048, ecfp4};
use chematic::smiles::parse;

use crate::error::CxError;
use crate::graph::UnionFind;

pub(crate) const MAX_INPUT_SMILES: usize = 2_000;
pub(crate) const MAX_INPUT_BYTES: usize = 1_000_000;

/// Parse non-blank SMILES lines into molecules, failing on excessive input or invalid syntax.
pub(crate) fn parse_list(smiles: &[String]) -> Result<Vec<Molecule>, CxError> {
    let mut mols = Vec::new();
    let mut total_bytes = 0usize;
    for s in smiles {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            continue;
        }
        total_bytes = total_bytes.saturating_add(trimmed.len());
        if mols.len() >= MAX_INPUT_SMILES || total_bytes > MAX_INPUT_BYTES {
            return Err(CxError::InputTooLarge {
                lines: mols.len().saturating_add(1),
                bytes: total_bytes,
                max_lines: MAX_INPUT_SMILES,
                max_bytes: MAX_INPUT_BYTES,
            });
        }
        let mut mol = parse(trimmed).map_err(|err| CxError::ParseFailed {
            smiles: trimmed.to_string(),
            detail: format!("{err:?}"),
        })?;
        if mol.atom_count() > crate::roundtrip::MAX_MOLECULE_ATOMS {
            return Err(CxError::ScaffoldTooLarge {
                atoms: mol.atom_count(),
                arrangements: 1,
                limit: crate::roundtrip::MAX_MOLECULE_ATOMS,
            });
        }
        // One form for every input: series mix Kekulé and aromatic SMILES.
        chematic::perception::aromatize(&mut mol);
        mols.push(mol);
    }
    Ok(mols)
}

/// Single-linkage clustering returning index buckets into `mols`.
pub(crate) fn cluster_indices(mols: &[Molecule], threshold: f64) -> Vec<Vec<usize>> {
    let n = mols.len();
    if n == 0 {
        return Vec::new();
    }
    let fps: Vec<BitVec2048> = mols.iter().map(ecfp4).collect();
    let mut uf = UnionFind::new(n);
    for (i, fp_i) in fps.iter().enumerate() {
        for (offset, fp_j) in fps.get(i + 1..).unwrap_or_default().iter().enumerate() {
            let j = i + 1 + offset;
            if fp_i.tanimoto(fp_j) >= threshold {
                uf.union(i, j);
            }
        }
    }
    let roots: Vec<usize> = (0..n).map(|i| uf.find(i)).collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| roots.get(i).copied().unwrap_or(usize::MAX));

    let Some((&first, rest)) = order.split_first() else {
        return Vec::new();
    };
    let mut buckets: Vec<Vec<usize>> = Vec::new();
    let mut cur = roots.get(first).copied().unwrap_or(0);
    let mut bucket = vec![first];
    for &i in rest {
        let root = roots.get(i).copied().unwrap_or(0);
        if root == cur {
            bucket.push(i);
        } else {
            buckets.push(bucket);
            cur = root;
            bucket = vec![i];
        }
    }
    buckets.push(bucket);
    buckets
}

/// Single-linkage clustering by ECFP4/Tanimoto similarity above `threshold`.
#[cfg(test)]
pub(crate) fn cluster(mols: &[Molecule], threshold: f64) -> Vec<Vec<Molecule>> {
    cluster_indices(mols, threshold)
        .into_iter()
        .map(|bucket| {
            bucket
                .into_iter()
                .filter_map(|i| mols.get(i).cloned())
                .collect()
        })
        .collect()
}
