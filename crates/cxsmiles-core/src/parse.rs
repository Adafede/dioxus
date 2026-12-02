// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

//! Input parsing and single-linkage ECFP4/Tanimoto clustering.

use chematic::core::Molecule;
use chematic::fp::{BitVec2048, ecfp4};
use chematic::smiles::parse;

use crate::error::CxError;

/// Parse non-blank SMILES lines into molecules, failing on the first invalid line.
pub(crate) fn parse_list(smiles: &[String]) -> Result<Vec<Molecule>, CxError> {
    let mut mols = Vec::new();
    for s in smiles {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mol = parse(trimmed).map_err(|err| CxError::ParseFailed {
            smiles: trimmed.to_string(),
            detail: format!("{err:?}"),
        })?;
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
    let mut parent: Vec<usize> = (0..n).collect();
    for (i, fp_i) in fps.iter().enumerate() {
        for (offset, fp_j) in fps.get(i + 1..).unwrap_or_default().iter().enumerate() {
            let j = i + 1 + offset;
            if fp_i.tanimoto(fp_j) >= threshold {
                let (ri, rj) = (find_root(&mut parent, i), find_root(&mut parent, j));
                if ri != rj
                    && let Some(slot) = parent.get_mut(ri)
                {
                    *slot = rj;
                }
            }
        }
    }
    let roots: Vec<usize> = (0..n).map(|i| find_root(&mut parent, i)).collect();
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

/// Union-find path-compressing root lookup bounded by `p.len()`.
pub(crate) fn find_root(p: &mut [usize], x: usize) -> usize {
    let mut r = x;
    for _ in 0..p.len() {
        let Some(&next) = p.get(r) else {
            break;
        };
        if next == r {
            break;
        }
        r = next;
    }
    let mut cur = x;
    for _ in 0..p.len() {
        let Some(slot) = p.get_mut(cur) else {
            break;
        };
        if *slot == r {
            break;
        }
        let next = *slot;
        *slot = r;
        cur = next;
    }
    r
}
