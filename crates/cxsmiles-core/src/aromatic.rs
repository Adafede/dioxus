// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

//! Aromatic ring component identification and scaffold graph-automorphism orbit expansion.

use chematic::core::{BondOrder, Chirality, Molecule};

use crate::graph::{UnionFind, atom_idx, atom_usize};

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

type AtomInvariant = (u8, bool, i8, Option<u16>, Option<u8>, u8, bool, u8, usize);

const fn chirality_code(chirality: Chirality) -> u8 {
    match chirality {
        Chirality::None => 0,
        Chirality::CounterClockwise => 1,
        Chirality::Clockwise => 2,
        Chirality::SquarePlanarUnnumbered => 3,
        Chirality::SquarePlanar(_) => 4,
        Chirality::TrigonalBipyramidal(_) => 5,
        Chirality::Octahedral(_) => 6,
    }
}

fn atom_invariant(scaffold: &Molecule, pos: usize) -> AtomInvariant {
    let idx = atom_idx(pos);
    let atom = scaffold.atom(idx);
    (
        atom.element.atomic_number(),
        atom.aromatic,
        atom.charge,
        atom.isotope,
        atom.hydrogen_count,
        chirality_code(atom.chirality),
        atom.wildcard,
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
    for (idx, c) in comp.iter().enumerate() {
        if *c != Some(cid) {
            continue;
        }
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
    expected.is_some_and(|inv| inv.8 == 2)
}

/// 1-WL color refinement over the entire scaffold graph.
fn wl_colors(scaffold: &Molecule) -> (Vec<u32>, usize) {
    let n = scaffold.atom_count();
    let initial: Vec<AtomInvariant> = (0..n).map(|i| atom_invariant(scaffold, i)).collect();
    let (mut colors, mut num_colors) = assign_dense_colors(&initial);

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
        let (next, next_num) = assign_dense_colors(&sigs);
        colors = next;
        if next_num <= num_colors {
            break;
        }
        num_colors = next_num;
    }
    (colors, num_colors)
}

fn assign_dense_colors<T: Ord + Clone>(keys: &[T]) -> (Vec<u32>, usize) {
    let mut unique: Vec<T> = keys.to_vec();
    unique.sort_unstable();
    unique.dedup();
    let colors = keys
        .iter()
        .map(|k| {
            let pos = unique.binary_search(k).unwrap_or(0);
            u32::try_from(pos).unwrap_or(u32::MAX)
        })
        .collect();
    (colors, unique.len())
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
        if self.backtrack() {
            self.map_fwd.iter().copied().collect()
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

    fn next_unassigned(&self) -> Option<usize> {
        let mut fallback = None;
        for &atom in self.order {
            if self.map_fwd.get(atom).copied().flatten().is_some() {
                continue;
            }
            if fallback.is_none() {
                fallback = Some(atom);
            }
            let has_assigned_nbr = self.scaffold.neighbors(atom_idx(atom)).any(|(nbr, _)| {
                self.map_fwd
                    .get(atom_usize(nbr))
                    .copied()
                    .flatten()
                    .is_some()
            });
            if has_assigned_nbr {
                return Some(atom);
            }
        }
        fallback
    }

    fn backtrack(&mut self) -> bool {
        if self.budget == 0 {
            return false;
        }
        self.budget -= 1;
        let Some(u) = self.next_unassigned() else {
            return true;
        };
        let c = usize::try_from(self.colors.get(u).copied().unwrap_or(0)).unwrap_or(0);
        let Some(candidates) = self.buckets.get(c) else {
            return false;
        };
        for &v in candidates {
            if self.assign(u, v) {
                if self.backtrack() {
                    return true;
                }
                self.unassign(u, v);
            }
        }
        false
    }
}

/// Expand `positions` with automorphism-equivalent atoms in the same aromatic component.
pub(crate) fn expand_aromatic_equiv(positions: &[usize], scaffold: &Molecule) -> Vec<usize> {
    let comp = aromatic_components(scaffold);
    let mut out = Vec::new();
    let mut arom_positions = Vec::new();

    for &p in positions {
        match comp.get(p) {
            Some(Some(cid)) => {
                if is_isolated_homocyclic_monocycle(scaffold, &comp, *cid) {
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
        let (colors, num_colors) = wl_colors(scaffold);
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

#[cfg(test)]
mod tests {
    use chematic::core::{Atom, BondOrder, Element, Molecule, MoleculeBuilder};
    use chematic::smiles::parse;

    use super::{
        AUTOMORPHISM_NODE_BUDGET, AutoSearch, UnionFind, aromatic_components, atom_idx,
        bond_order_code, expand_aromatic_equiv, is_isolated_homocyclic_monocycle, wl_colors,
    };

    fn build_double_diamond() -> Molecule {
        let mut b = MoleculeBuilder::new();
        let mut atom = Atom::new(Element::C);
        atom.aromatic = true;
        let nodes: Vec<_> = (0..8).map(|_| b.add_atom(atom.clone())).collect();
        for &(u, v) in &[
            (0usize, 1usize),
            (0, 2),
            (0, 3),
            (1, 2),
            (2, 3),
            (4, 5),
            (4, 6),
            (4, 7),
            (5, 6),
            (6, 7),
            (1, 5),
            (3, 7),
        ] {
            if let (Some(&nu), Some(&nv)) = (nodes.get(u), nodes.get(v)) {
                let _ = b.add_bond(nu, nv, BondOrder::Aromatic);
            }
        }
        b.build()
    }

    #[test]
    fn bond_order_codes_are_distinct() {
        let codes = [
            bond_order_code(BondOrder::Single),
            bond_order_code(BondOrder::Double),
            bond_order_code(BondOrder::Triple),
            bond_order_code(BondOrder::Aromatic),
            bond_order_code(BondOrder::Up),
            bond_order_code(BondOrder::Down),
        ];
        assert_eq!(
            codes,
            [1, 2, 3, 4, 5, 6],
            "each bond order maps to its own code distinct from fallback 7"
        );
    }

    fn parse_fixture(smiles: &str) -> Result<Molecule, String> {
        parse(smiles).map_err(|err| format!("{smiles}: {err:?}"))
    }

    #[test]
    fn isolated_homocyclic_monocycle_checks_ring_and_bond_invariants() -> Result<(), String> {
        let benzene = parse_fixture("c1ccccc1")?;
        let comp = aromatic_components(&benzene);
        assert!(
            is_isolated_homocyclic_monocycle(&benzene, &comp, 0),
            "benzene is an isolated homocyclic monocycle"
        );
        assert!(
            !is_isolated_homocyclic_monocycle(&benzene, &comp, 99),
            "missing component id returns false"
        );
        let split = [Some(0), Some(0), Some(0), Some(0), Some(0), Some(1)];
        assert!(
            !is_isolated_homocyclic_monocycle(&benzene, &split, 0),
            "ring crossing component boundary returns false"
        );

        let two_comp = parse_fixture("c1ccccc1.C")?;
        let comp = aromatic_components(&two_comp);
        assert!(
            is_isolated_homocyclic_monocycle(&two_comp, &comp, 0),
            "disconnected aliphatic atom does not disqualify benzene"
        );

        let pyridine = parse_fixture("c1ccncc1")?;
        let comp = aromatic_components(&pyridine);
        assert!(
            !is_isolated_homocyclic_monocycle(&pyridine, &comp, 0),
            "heterocycle is not homocyclic"
        );

        let toluene = parse_fixture("Cc1ccccc1")?;
        let comp = aromatic_components(&toluene);
        assert!(
            !is_isolated_homocyclic_monocycle(&toluene, &comp, 0),
            "substituted ring has non-aromatic exocyclic bond"
        );

        let naphthalene = parse_fixture("c1ccc2ccccc2c1")?;
        let comp = aromatic_components(&naphthalene);
        assert!(
            !is_isolated_homocyclic_monocycle(&naphthalene, &comp, 0),
            "fused bicyclic ring has degree 3 bridgehead atoms"
        );

        let cyclohexane = parse_fixture("C1CCCCC1")?;
        let fake_comp = [Some(0); 6];
        assert!(
            !is_isolated_homocyclic_monocycle(&cyclohexane, &fake_comp, 0),
            "aliphatic ring has Single bonds, not Aromatic"
        );
        Ok(())
    }

    #[test]
    fn wl_colors_and_union_find_refine_across_hops() -> Result<(), String> {
        let chain = parse_fixture("CCCCCO")?;
        let (colors, num_colors) = wl_colors(&chain);
        assert_eq!(num_colors, 6, "six-atom asymmetric chain separates all 6");
        assert_eq!(colors.len(), 6, "one color per atom");

        // Opposite stereocenters attached to aromatic bridge must remain distinct colors.
        let stereo_pair = parse_fixture("c1(C([C@@H](C)O))ccc(C([C@H](C)O))cc1")?;
        let (stereo_colors, _) = wl_colors(&stereo_pair);
        let chiral_indices: Vec<usize> = (0..stereo_pair.atom_count())
            .filter(|&i| stereo_pair.atom(atom_idx(i)).chirality != chematic::core::Chirality::None)
            .collect();
        let [c0, c1] = chiral_indices.as_slice() else {
            return Err(format!("expected 2 chiral centers, got {chiral_indices:?}"));
        };
        assert_ne!(
            stereo_colors.get(*c0),
            stereo_colors.get(*c1),
            "chirality must distinguish opposite stereocenters in 1-WL"
        );

        let mut uf = UnionFind::new(6);
        uf.union(0, 1);
        uf.union(1, 2);
        uf.union(2, 3);
        uf.union(4, 5);
        assert_eq!(uf.find(3), uf.find(0), "path 3->2->1->0 shares root");
        assert_eq!(uf.find(4), uf.find(5), "4 and 5 share root");
        assert_ne!(uf.find(0), uf.find(4), "disjoint components stay distinct");
        Ok(())
    }

    #[test]
    fn double_diamond_orbits_exercise_automorphism_backtracking_and_budget() {
        let dd = build_double_diamond();
        assert_eq!(
            expand_aromatic_equiv(&[0, 2], &dd),
            vec![0, 2, 4, 6],
            "degree-3 central-neighborhood orbit"
        );
        assert_eq!(
            expand_aromatic_equiv(&[1], &dd),
            vec![1, 3, 5, 7],
            "bridge-head orbit stays disjoint from 0"
        );

        let (colors, num_colors) = wl_colors(&dd);
        assert_eq!(num_colors, 1, "all 8 double-diamond atoms share 1-WL color");
        let buckets = vec![(0..8).collect::<Vec<_>>()];
        let order: Vec<usize> = (0..8).collect();
        let mut search = AutoSearch {
            scaffold: &dd,
            colors: &colors,
            buckets: &buckets,
            order: &order,
            map_fwd: vec![None; 8],
            used_tgt: vec![false; 8],
            budget: 1,
        };
        assert!(
            search.find_mapping(0, 2).is_none(),
            "budget of 1 exhausts before completing 8-atom mapping"
        );
        search.budget = AUTOMORPHISM_NODE_BUDGET;
        assert!(
            search.find_mapping(0, 2).is_some(),
            "full budget finds automorphism 0 -> 2"
        );
        assert!(
            search.find_mapping(0, 1).is_none(),
            "no automorphism maps 0 -> 1"
        );
    }
}
