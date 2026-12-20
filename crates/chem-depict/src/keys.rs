// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Toolkit-independent structure keys for exact database lookup.
//!
//! `chematic`'s `InChI` writer does not produce standard `InChI`, so its
//! `InChIKey` cannot be matched against LIPID MAPS or LOTUS. Lookup instead
//! uses `chematic`'s own canonical SMILES after a fixed normalisation, built
//! with the same code for the offline index and the runtime query.
//!
//! Normalisation for both keys: explicit hydrogens removed, aromaticity
//! perceived, largest organic fragment kept, isotope labels dropped. The
//! connectivity key also drops stereochemistry and neutralises carboxylates
//! and protonated amines, so it groups stereoisomers and charge states the
//! way the first `InChIKey` block does.

use std::panic::{AssertUnwindSafe, catch_unwind};

use chematic::chem::hydrogen::remove_hydrogens;
use chematic::chem::standardize::{
    largest_fragment, neutralize_charges, remove_isotopes, remove_stereo,
};
use chematic::core::Molecule;
use chematic::smiles::canonical_smiles;

/// Canonical SMILES keys of one structure.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StructureKeys {
    /// Canonical SMILES that keeps stereochemistry and formal charges.
    pub isomeric: String,
    /// Canonical SMILES without stereochemistry, after charge neutralisation.
    pub connectivity: String,
}

impl StructureKeys {
    /// Stable 64-bit hash of [`StructureKeys::isomeric`].
    #[must_use]
    pub fn isomeric_hash(&self) -> u64 {
        key_hash(&self.isomeric)
    }

    /// Stable 64-bit hash of [`StructureKeys::connectivity`].
    #[must_use]
    pub fn connectivity_hash(&self) -> u64 {
        key_hash(&self.connectivity)
    }
}

/// Computes the normalised [`StructureKeys`] of `molecule`.
///
/// Returns `None` for an empty molecule or if canonicalisation panics on an
/// unwinding target.
#[must_use]
pub fn structure_keys(molecule: &Molecule) -> Option<StructureKeys> {
    if molecule.atom_count() == 0 {
        return None;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let mut mol = remove_isotopes(&largest_fragment(&remove_hydrogens(molecule)));
        chematic::perception::aromatize(&mut mol);
        let isomeric = canonical_smiles(&mol);
        let mut flat = neutralize_charges(&remove_stereo(&mol));
        chematic::perception::aromatize(&mut flat);
        StructureKeys {
            isomeric,
            connectivity: canonical_smiles(&flat),
        }
    }))
    .ok()
}

/// FNV-1a 64-bit hash, fixed across platforms and releases.
///
/// Index files store these hashes, so the function must never change.
#[must_use]
pub fn key_hash(key: &str) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    key.bytes().fold(OFFSET, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(PRIME)
    })
}
