// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

//! Aromatic ring component identification and scaffold graph-automorphism orbit expansion.

use chematic::core::{BondOrder, Molecule};

use crate::graph::{atom_idx, atom_usize};

const AUTOMORPHISM_NODE_BUDGET: usize = 10_000;

/// Assigns connected-component IDs to atoms participating in `BondOrder::Aromatic` bonds.
pub(crate) fn aromatic_components(scaffold: &Molecule) -> Vec<Option<usize>> {
    let n = scaffold.atom_count();
    let mut comp = vec![None; n];
    let mut stack = Vec::new();
    let mut next_id = 0usize;
    for start in 0..n {
        if comp.get(start).copied().flatten().is_some() {
            continue;
        }
        let has_arom = scaffold
            .neighbors(atom_idx(start))
            .any(|(_, bi)| scaffold.bond(bi).order == BondOrder::Aromatic);
        if !has_arom {
            continue;
        }
        if let Some(slot) = comp.get_mut(start) {
            *slot = Some(next_id);
        }
        stack.push(start);
        while let Some(cur) = stack.pop() {
            for (nbr, bi) in scaffold.neighbors(atom_idx(cur)) {
                let nu = atom_usize(nbr);
                if scaffold.bond(bi).order == BondOrder::Aromatic
                    && let Some(slot) = comp.get_mut(nu)
                    && slot.is_none()
                {
                    *slot = Some(next_id);
                    stack.push(nu);
                }
            }
        }
        next_id += 1;
    }
    comp
}

type AtomInvariant = (u8, bool, i8, Option<u16>, u8, usize);

fn atom_invariant(scaffold: &Molecule, pos: usize) -> AtomInvariant {
    let idx = atom_idx(pos);
    let atom = scaffold.atom(idx);
    (
        atom.element.atomic_number(),
        atom.aromatic,
        atom.charge,
        atom.isotope,
        scaffold.implicit_hydrogen_count(idx),
        scaffold.neighbors(idx).count(),
    )
}

const fn bond_order_code(order: BondOrder) -> u8 {
    match order {
        BondOrder::Single => 1,
        BondOrder::Double => 2,
        BondOrder::Triple => 3,
        BondOrder::Aromatic => 4,
        BondOrder::Up => 5,
        BondOrder::Down => 6,
        _ => 7,
    }
}

fn is_isolated_homocyclic_monocycle(
    scaffold: &Molecule,
    comp: &[Option<usize>],
    cid: usize,
) -> bool {
    let mut expected: Option<AtomInvariant> = None;
    let mut count = 0usize;
    for (idx, c) in comp.iter().enumerate() {
        if *c != Some(cid) {
            continue;
        }
        count += 1;
        let inv = atom_invariant(scaffold, idx);
        match expected {
            None => expected = Some(inv),
            Some(prev) if prev != inv => return false,
            _ => {}
        }
        if scaffold.neighbors(atom_idx(idx)).any(|(nbr, bi)| {
            comp.get(atom_usize(nbr)).copied().flatten() != Some(cid)
                || scaffold.bond(bi).order != BondOrder::Aromatic
        }) {
            return false;
        }
    }
    count > 0 && expected.is_some_and(|(_, _, _, _, _, deg)| deg == 2)
}

/// 1-WL color refinement over the entire scaffold graph.
fn wl_colors(scaffold: &Molecule) -> Vec<u32> {
    let n = scaffold.atom_count();
    let initial: Vec<AtomInvariant> = (0..n).map(|i| atom_invariant(scaffold, i)).collect();
    let mut colors = assign_dense_colors(&initial);
    let mut num_colors = colors.iter().copied().max().map_or(0, |m| m + 1);

    let mut sigs: Vec<(u32, Vec<(u8, u32)>)> = vec![(0, Vec::new()); n];
    for _ in 0..n {
        for (i, slot) in sigs.iter_mut().enumerate() {
            slot.0 = colors.get(i).copied().unwrap_or(0);
            slot.1.clear();
            for (nbr, bi) in scaffold.neighbors(atom_idx(i)) {
                let nc = colors.get(atom_usize(nbr)).copied().unwrap_or(0);
                slot.1.push((bond_order_code(scaffold.bond(bi).order), nc));
            }
            slot.1.sort_unstable();
        }
        let next = assign_dense_colors(&sigs);
        let next_num = next.iter().copied().max().map_or(0, |m| m + 1);
        colors = next;
        if next_num <= num_colors {
            break;
        }
        num_colors = next_num;
    }
    colors
}

fn assign_dense_colors<T: Ord + Clone>(keys: &[T]) -> Vec<u32> {
    let mut unique: Vec<T> = keys.to_vec();
    unique.sort_unstable();
    unique.dedup();
    keys.iter()
        .map(|k| {
            let pos = unique.binary_search(k).unwrap_or(0);
            u32::try_from(pos).unwrap_or(u32::MAX)
        })
        .collect()
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while let Some(&p) = self.parent.get(x)
            && p != x
        {
            if let Some(&gp) = self.parent.get(p)
                && let Some(slot) = self.parent.get_mut(x)
            {
                *slot = gp;
            }
            x = p;
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb
            && let Some(slot) = self.parent.get_mut(rb)
        {
            *slot = ra;
        }
    }
}

struct AutoSearch<'a> {
    scaffold: &'a Molecule,
    colors: &'a [u32],
    buckets: &'a [Vec<usize>],
    order: &'a [usize],
    map_fwd: Vec<Option<usize>>,
    used_tgt: Vec<bool>,
    budget: usize,
}

impl AutoSearch<'_> {
    fn find_mapping(&mut self, p: usize, q: usize) -> Option<Vec<usize>> {
        self.map_fwd.fill(None);
        self.used_tgt.fill(false);
        if !self.assign(p, q) {
            return None;
        }
        if self.backtrack(0) {
            Some(self.map_fwd.iter().map(|slot| slot.unwrap_or(0)).collect())
        } else {
            None
        }
    }

    fn assign(&mut self, u: usize, v: usize) -> bool {
        if self.colors.get(u) != self.colors.get(v) {
            return false;
        }
        if self.used_tgt.get(v).copied() != Some(false) {
            return false;
        }
        for (nbr_u, bu) in self.scaffold.neighbors(atom_idx(u)) {
            let nu = atom_usize(nbr_u);
            if let Some(mv) = self.map_fwd.get(nu).copied().flatten() {
                let want = self.scaffold.bond(bu).order;
                let has_edge = self.scaffold.neighbors(atom_idx(v)).any(|(nbr_v, bv)| {
                    atom_usize(nbr_v) == mv && self.scaffold.bond(bv).order == want
                });
                if !has_edge {
                    return false;
                }
            }
        }
        if let Some(slot) = self.map_fwd.get_mut(u) {
            *slot = Some(v);
        }
        if let Some(slot) = self.used_tgt.get_mut(v) {
            *slot = true;
        }
        true
    }

    fn unassign(&mut self, u: usize, v: usize) {
        if let Some(slot) = self.map_fwd.get_mut(u) {
            *slot = None;
        }
        if let Some(slot) = self.used_tgt.get_mut(v) {
            *slot = false;
        }
    }

    fn backtrack(&mut self, step: usize) -> bool {
        if self.budget == 0 {
            return false;
        }
        self.budget -= 1;
        let mut cursor = step;
        while let Some(&u) = self.order.get(cursor) {
            if self.map_fwd.get(u).copied().flatten().is_some() {
                cursor += 1;
            } else {
                let c = usize::try_from(self.colors.get(u).copied().unwrap_or(0)).unwrap_or(0);
                let Some(candidates) = self.buckets.get(c) else {
                    return false;
                };
                for &v in candidates {
                    if self.assign(u, v) {
                        if self.backtrack(cursor + 1) {
                            return true;
                        }
                        self.unassign(u, v);
                    }
                }
                return false;
            }
        }
        true
    }
}

/// Expand `positions` with automorphism-equivalent atoms in the same aromatic component.
pub(crate) fn expand_aromatic_equiv(positions: &[usize], scaffold: &Molecule) -> Vec<usize> {
    let comp = aromatic_components(scaffold);
    let mut out = Vec::new();
    let mut arom_positions = Vec::new();
    let mut fast_cids = Vec::new();

    for &p in positions {
        match comp.get(p) {
            Some(Some(cid)) => {
                if !fast_cids.contains(cid)
                    && is_isolated_homocyclic_monocycle(scaffold, &comp, *cid)
                {
                    fast_cids.push(*cid);
                }
                if fast_cids.contains(cid) {
                    for (q, qc) in comp.iter().enumerate() {
                        if *qc == Some(*cid) {
                            out.push(q);
                        }
                    }
                } else {
                    arom_positions.push((p, *cid));
                }
            }
            Some(None) => out.push(p),
            None => {}
        }
    }

    if !arom_positions.is_empty() {
        let n = scaffold.atom_count();
        let colors = wl_colors(scaffold);
        let num_colors = colors.iter().copied().max().map_or(0, |m| m + 1) as usize;
        let mut buckets = vec![Vec::new(); num_colors];
        for (idx, &c) in colors.iter().enumerate() {
            if let Some(bucket) = buckets.get_mut(usize::try_from(c).unwrap_or(0)) {
                bucket.push(idx);
            }
        }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&u| {
            let c = usize::try_from(colors.get(u).copied().unwrap_or(0)).unwrap_or(0);
            (buckets.get(c).map_or(usize::MAX, Vec::len), u)
        });

        let mut uf = UnionFind::new(n);
        let mut search = AutoSearch {
            scaffold,
            colors: &colors,
            buckets: &buckets,
            order: &order,
            map_fwd: vec![None; n],
            used_tgt: vec![false; n],
            budget: AUTOMORPHISM_NODE_BUDGET,
        };

        for (p, cid) in arom_positions {
            out.push(p);
            let p_color = colors.get(p).copied().unwrap_or(u32::MAX);
            for (q, qc) in comp.iter().enumerate() {
                if *qc != Some(cid) || colors.get(q).copied() != Some(p_color) {
                    continue;
                }
                if uf.find(p) == uf.find(q) {
                    out.push(q);
                    continue;
                }
                search.budget = AUTOMORPHISM_NODE_BUDGET;
                if let Some(mapping) = search.find_mapping(p, q) {
                    for (u, &v) in mapping.iter().enumerate() {
                        uf.union(u, v);
                    }
                    out.push(q);
                }
            }
        }
    }

    out.sort_unstable();
    out.dedup();
    out
}
