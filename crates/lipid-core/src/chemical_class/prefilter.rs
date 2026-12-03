// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! O(1) structural summary and sound necessary-condition SMARTS prefiltering.

use chematic::core::{AtomIdx, BondOrder, Element, Molecule};
use chematic::smarts::{AtomPrimitive, AtomQuery, BondPrimitive, BondQuery, QueryMolecule};

/// Compact structural invariants computed in a single `O(V + E)` pass per molecule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MoleculeSummary {
    heavy_atoms: u16,
    element_counts: [u16; 128],
    cyclomatic_number: u16,
    aromatic_atoms: u16,
    double_bonds: u16,
    triple_bonds: u16,
    aromatic_bonds: u16,
}

impl MoleculeSummary {
    /// Computes structural counts and exact cyclomatic ring rank (`E + C - V`) for `molecule`.
    #[must_use]
    pub(crate) fn from_molecule(molecule: &Molecule) -> Self {
        let mut element_counts = [0u16; 128];
        let mut heavy_atoms = 0u16;
        let mut aromatic_atoms = 0u16;

        for (_, atom) in molecule.atoms() {
            let z = atom.element.atomic_number();
            if z > 1 {
                heavy_atoms = heavy_atoms.saturating_add(1);
            }
            if let Some(slot) = element_counts.get_mut(usize::from(z)) {
                *slot = slot.saturating_add(1);
            }
            if atom.aromatic {
                aromatic_atoms = aromatic_atoms.saturating_add(1);
            }
        }

        let mut double_bonds = 0u16;
        let mut triple_bonds = 0u16;
        let mut aromatic_bonds = 0u16;
        let mut bond_count = 0usize;
        for (_, bond) in molecule.bonds() {
            bond_count += 1;
            match bond.order {
                BondOrder::Double => double_bonds = double_bonds.saturating_add(1),
                BondOrder::Triple => triple_bonds = triple_bonds.saturating_add(1),
                BondOrder::Aromatic => aromatic_bonds = aromatic_bonds.saturating_add(1),
                _ => {}
            }
        }

        let atom_count = molecule.atom_count();
        let components = connected_components_mol(molecule, atom_count);
        let cyclomatic = bond_count
            .saturating_add(components)
            .saturating_sub(atom_count);

        Self {
            heavy_atoms,
            element_counts,
            cyclomatic_number: u16::try_from(cyclomatic).unwrap_or(u16::MAX),
            aromatic_atoms,
            double_bonds,
            triple_bonds,
            aromatic_bonds,
        }
    }

    /// Returns `true` when `molecule` contains zero rings (`cyclomatic_number == 0`).
    #[must_use]
    pub(crate) const fn is_acyclic(&self) -> bool {
        self.cyclomatic_number == 0
    }

    /// Returns the number of atoms with atomic number `z`.
    #[must_use]
    pub(crate) fn element_count(&self, z: u8) -> u16 {
        self.element_counts
            .get(usize::from(z))
            .copied()
            .unwrap_or(0)
    }
}

fn connected_components_mol(molecule: &Molecule, atom_count: usize) -> usize {
    if atom_count == 0 {
        return 0;
    }
    let mut visited = vec![false; atom_count];
    let mut stack = Vec::new();
    let mut components = 0usize;
    for start in 0..atom_count {
        if visited.get(start).copied() != Some(false) {
            continue;
        }
        components += 1;
        if let Some(slot) = visited.get_mut(start) {
            *slot = true;
        }
        stack.push(u32::try_from(start).unwrap_or(u32::MAX));
        while let Some(cur) = stack.pop() {
            for (nbr, _) in molecule.neighbors(AtomIdx(cur)) {
                let nu = usize::try_from(nbr.0).unwrap_or(usize::MAX);
                if let Some(slot) = visited.get_mut(nu)
                    && !*slot
                {
                    *slot = true;
                    stack.push(nbr.0);
                }
            }
        }
    }
    components
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RequiredBondOrder {
    Double,
    Triple,
    Aromatic,
}

/// Sound necessary conditions extracted once from a compiled [`QueryMolecule`].
#[derive(Clone, Debug, Default)]
pub(crate) struct QueryPrefilter {
    required_elements: Vec<(u8, u16)>,
    min_heavy_atoms: u16,
    min_cyclomatic: u16,
    min_double_bonds: u16,
    min_triple_bonds: u16,
    min_aromatic_bonds: u16,
    requires_aromatic_atom: bool,
}

impl QueryPrefilter {
    /// Extracts necessary structural bounds from `query` with zero false negatives.
    #[must_use]
    pub(crate) fn from_query(query: &QueryMolecule) -> Self {
        let mut counts = [0u16; 128];
        let mut min_heavy_atoms = 0u16;
        let mut requires_ring = false;
        let mut requires_aromatic_atom = false;

        for atom in &query.atoms {
            if let Some(z) = implied_atomic_number(&atom.query)
                && z >= 2
            {
                min_heavy_atoms = min_heavy_atoms.saturating_add(1);
                if let Some(slot) = counts.get_mut(usize::from(z)) {
                    *slot = slot.saturating_add(1);
                }
            }
            if atom_requires_ring(&atom.query) {
                requires_ring = true;
            }
            if atom_requires_aromatic(&atom.query) {
                requires_aromatic_atom = true;
            }
        }

        let mut required_elements = Vec::new();
        for (z, &count) in counts.iter().enumerate() {
            if count > 0
                && let Ok(z_u8) = u8::try_from(z)
            {
                required_elements.push((z_u8, count));
            }
        }

        let mut min_double_bonds = 0u16;
        let mut min_triple_bonds = 0u16;
        let mut min_aromatic_bonds = 0u16;
        for bond in &query.bonds {
            if bond_requires_ring(&bond.query) {
                requires_ring = true;
            }
            match implied_bond_order(&bond.query) {
                Some(RequiredBondOrder::Double) => {
                    min_double_bonds = min_double_bonds.saturating_add(1);
                }
                Some(RequiredBondOrder::Triple) => {
                    min_triple_bonds = min_triple_bonds.saturating_add(1);
                }
                Some(RequiredBondOrder::Aromatic) => {
                    min_aromatic_bonds = min_aromatic_bonds.saturating_add(1);
                }
                None => {}
            }
        }

        let q_atoms = query.atoms.len();
        let q_comps = connected_components_query(query);
        let q_cyc = query
            .bonds
            .len()
            .saturating_add(q_comps)
            .saturating_sub(q_atoms);
        let min_cyclomatic = u16::try_from(q_cyc)
            .unwrap_or(u16::MAX)
            .max(u16::from(requires_ring));

        Self {
            required_elements,
            min_heavy_atoms,
            min_cyclomatic,
            min_double_bonds,
            min_triple_bonds,
            min_aromatic_bonds,
            requires_aromatic_atom,
        }
    }

    /// Returns `false` only when `summary` proves `query` cannot match `molecule`.
    #[must_use]
    pub(crate) fn may_match(&self, summary: &MoleculeSummary) -> bool {
        if summary.heavy_atoms < self.min_heavy_atoms
            || summary.cyclomatic_number < self.min_cyclomatic
            || summary.double_bonds < self.min_double_bonds
            || summary.triple_bonds < self.min_triple_bonds
            || summary.aromatic_bonds < self.min_aromatic_bonds
            || (self.requires_aromatic_atom && summary.aromatic_atoms == 0)
        {
            return false;
        }
        self.required_elements
            .iter()
            .all(|&(z, need)| summary.element_count(z) >= need)
    }
}

fn connected_components_query(query: &QueryMolecule) -> usize {
    let n = query.atoms.len();
    if n == 0 {
        return 0;
    }
    let mut visited = vec![false; n];
    let mut stack = Vec::new();
    let mut components = 0usize;
    for start in 0..n {
        if visited.get(start).copied() != Some(false) {
            continue;
        }
        components += 1;
        if let Some(slot) = visited.get_mut(start) {
            *slot = true;
        }
        stack.push(start);
        while let Some(cur) = stack.pop() {
            if let Some(adj) = query.adj.get(cur) {
                for &(_, nbr) in adj {
                    if let Some(slot) = visited.get_mut(nbr)
                        && !*slot
                    {
                        *slot = true;
                        stack.push(nbr);
                    }
                }
            }
        }
    }
    components
}

fn implied_atomic_number(query: &AtomQuery) -> Option<u8> {
    match query {
        AtomQuery::Primitive(AtomPrimitive::AtomicNum(n)) => Some(*n),
        AtomQuery::Primitive(AtomPrimitive::Symbol(sym)) => Element::from_symbol(sym)
            .filter(|e| e.symbol() == sym.as_str())
            .map(Element::atomic_number),
        AtomQuery::And(left, right) => {
            implied_atomic_number(left).or_else(|| implied_atomic_number(right))
        }
        AtomQuery::Or(left, right) => {
            match (implied_atomic_number(left), implied_atomic_number(right)) {
                (Some(lhs), Some(rhs)) if lhs == rhs => Some(lhs),
                _ => None,
            }
        }
        AtomQuery::Primitive(_) | AtomQuery::Not(_) => None,
    }
}

fn atom_requires_ring(q: &AtomQuery) -> bool {
    match q {
        AtomQuery::Primitive(
            AtomPrimitive::RingMembership(true)
            | AtomPrimitive::RingSize(_)
            | AtomPrimitive::MinRingSize(_),
        ) => true,
        AtomQuery::Primitive(AtomPrimitive::RingBondCount(n) | AtomPrimitive::RingCount(n)) => {
            *n > 0
        }
        AtomQuery::And(a, b) => atom_requires_ring(a) || atom_requires_ring(b),
        AtomQuery::Or(a, b) => atom_requires_ring(a) && atom_requires_ring(b),
        AtomQuery::Primitive(_) | AtomQuery::Not(_) => false,
    }
}

fn atom_requires_aromatic(q: &AtomQuery) -> bool {
    match q {
        AtomQuery::Primitive(AtomPrimitive::Aromatic(true)) => true,
        AtomQuery::And(a, b) => atom_requires_aromatic(a) || atom_requires_aromatic(b),
        AtomQuery::Or(a, b) => atom_requires_aromatic(a) && atom_requires_aromatic(b),
        AtomQuery::Primitive(_) | AtomQuery::Not(_) => false,
    }
}

fn bond_requires_ring(q: &BondQuery) -> bool {
    match q {
        BondQuery::Primitive(BondPrimitive::Ring) => true,
        BondQuery::And(a, b) => bond_requires_ring(a) || bond_requires_ring(b),
        BondQuery::Or(a, b) => bond_requires_ring(a) && bond_requires_ring(b),
        BondQuery::Primitive(_) | BondQuery::Not(_) | BondQuery::Any => false,
    }
}

fn implied_bond_order(query: &BondQuery) -> Option<RequiredBondOrder> {
    match query {
        BondQuery::Primitive(BondPrimitive::Double) => Some(RequiredBondOrder::Double),
        BondQuery::Primitive(BondPrimitive::Triple) => Some(RequiredBondOrder::Triple),
        BondQuery::Primitive(BondPrimitive::Aromatic) => Some(RequiredBondOrder::Aromatic),
        BondQuery::And(left, right) => {
            implied_bond_order(left).or_else(|| implied_bond_order(right))
        }
        BondQuery::Or(left, right) => match (implied_bond_order(left), implied_bond_order(right)) {
            (Some(lhs), Some(rhs)) if lhs == rhs => Some(lhs),
            _ => None,
        },
        BondQuery::Primitive(_) | BondQuery::Not(_) | BondQuery::Any => None,
    }
}
