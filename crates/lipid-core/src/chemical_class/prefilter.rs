// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Compact single-pass molecular structural counts for acyclic classification.

use chematic::core::Molecule;

/// Compact structural counts computed in a single `O(V + E)` pass per molecule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MoleculeSummary {
    element_counts: [u16; 128],
    cyclomatic_number: u16,
}

impl MoleculeSummary {
    /// Computes element counts and exact cyclomatic ring rank (`E + C - V`) for `molecule`.
    #[must_use]
    pub(crate) fn from_molecule(molecule: &Molecule) -> Self {
        let mut element_counts = [0u16; 128];

        for (_, atom) in molecule.atoms() {
            let z = atom.element.atomic_number();
            if let Some(slot) = element_counts.get_mut(usize::from(z)) {
                *slot = slot.saturating_add(1);
            }
        }

        let atom_count = molecule.atom_count();
        let bond_count = molecule.bonds().count();
        let components = molecule.fragments().len();
        let cyclomatic = bond_count
            .saturating_add(components)
            .saturating_sub(atom_count);

        Self {
            element_counts,
            cyclomatic_number: u16::try_from(cyclomatic).unwrap_or(u16::MAX),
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
