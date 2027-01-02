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

use std::borrow::Cow;
use std::panic::{AssertUnwindSafe, catch_unwind};

use chematic::chem::hydrogen::remove_hydrogens;
use chematic::chem::standardize::{
    largest_fragment, neutralize_charges, remove_isotopes, remove_stereo,
};
use chematic::core::{BondOrder, Chirality, Element, Molecule};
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

#[derive(Clone, Copy, Debug)]
struct MolFlags(u8);

impl MolFlags {
    const HAS_H: u8 = 1 << 0;
    const HAS_ISOTOPE: u8 = 1 << 1;
    const HAS_AROMATIC: u8 = 1 << 2;
    const HAS_CHARGE: u8 = 1 << 3;
    const NEEDS_NEUTRALIZE: u8 = 1 << 4;
    const HAS_STEREO: u8 = 1 << 5;
    const SINGLE_COMPONENT: u8 = 1 << 6;
    const IS_ACYCLIC: u8 = 1 << 7;

    const fn has(self, mask: u8) -> bool {
        (self.0 & mask) != 0
    }
}

fn scan_features(mol: &Molecule) -> MolFlags {
    let atom_count = mol.atom_count();
    let mut has_h = false;
    let mut has_isotope = false;
    let mut has_aromatic = false;
    let mut has_charge = false;
    let mut needs_neutralize = false;
    let mut has_stereo = !mol.stereo_groups().is_empty();
    let mut max_idx = 0usize;

    for (idx, atom) in mol.atoms() {
        max_idx = max_idx.max(idx.0 as usize);
        let z = atom.element.atomic_number();
        has_h |= z == 1;
        has_isotope |= atom.isotope.is_some()
            || mol.atom_tag(idx).is_some()
            || mol.r_group_label(idx).is_some();
        has_aromatic |= atom.aromatic;
        has_charge |= atom.charge != 0;
        has_stereo |= atom.chirality != Chirality::None || mol.stereo_neighbor_order(idx).is_some();
        if !needs_neutralize {
            let h = atom.hydrogen_count.unwrap_or(0);
            needs_neutralize = match (atom.element, atom.charge) {
                (Element::O, -1) => mol
                    .neighbors(idx)
                    .any(|(nb, _)| mol.atom(nb).element == Element::C),
                (Element::N | Element::O, 1) => h > 0,
                _ => false,
            };
        }
    }

    let mut bond_count = 0usize;
    for (bidx, bond) in mol.bonds() {
        bond_count += 1;
        has_aromatic |= bond.order == BondOrder::Aromatic;
        has_stereo |= matches!(bond.order, BondOrder::Up | BondOrder::Down)
            || mol.bond_direction(bidx).is_some();
    }

    let single_component = match mol.atoms().next() {
        Some((start, _)) if atom_count > 1 => {
            let mut seen = vec![false; max_idx.saturating_add(1)];
            let mut stack = vec![start];
            if let Some(slot) = seen.get_mut(start.0 as usize) {
                *slot = true;
            }
            let mut visited = 1usize;
            while let Some(here) = stack.pop() {
                for (next, _) in mol.neighbors(here) {
                    let ni = next.0 as usize;
                    if let Some(slot) = seen.get_mut(ni)
                        && !*slot
                    {
                        *slot = true;
                        visited += 1;
                        stack.push(next);
                    }
                }
            }
            visited == atom_count
        }
        _ => true,
    };

    let is_acyclic = single_component && bond_count.saturating_add(1) == atom_count;
    let mut bits = 0u8;
    if has_h {
        bits |= MolFlags::HAS_H;
    }
    if has_isotope {
        bits |= MolFlags::HAS_ISOTOPE;
    }
    if has_aromatic {
        bits |= MolFlags::HAS_AROMATIC;
    }
    if has_charge {
        bits |= MolFlags::HAS_CHARGE;
    }
    if needs_neutralize {
        bits |= MolFlags::NEEDS_NEUTRALIZE;
    }
    if has_stereo {
        bits |= MolFlags::HAS_STEREO;
    }
    if single_component {
        bits |= MolFlags::SINGLE_COMPONENT;
    }
    if is_acyclic {
        bits |= MolFlags::IS_ACYCLIC;
    }
    MolFlags(bits)
}

fn normalize_isomeric(molecule: &Molecule, flags: MolFlags) -> Cow<'_, Molecule> {
    let mut current: Cow<'_, Molecule> = if flags.has(MolFlags::HAS_H) {
        Cow::Owned(remove_hydrogens(molecule))
    } else {
        Cow::Borrowed(molecule)
    };
    let mut post_flags = if flags.has(MolFlags::HAS_H) {
        scan_features(&current)
    } else {
        flags
    };
    if !post_flags.has(MolFlags::SINGLE_COMPONENT) {
        current = Cow::Owned(largest_fragment(&current));
        post_flags = scan_features(&current);
    }
    if post_flags.has(MolFlags::HAS_ISOTOPE) {
        current = Cow::Owned(remove_isotopes(&current));
    }
    if !post_flags.has(MolFlags::IS_ACYCLIC) || post_flags.has(MolFlags::HAS_AROMATIC) {
        let mut owned = current.into_owned();
        chematic::perception::aromatize(&mut owned);
        current = Cow::Owned(owned);
    }
    current
}

fn connectivity_from_normalized(mol: &Molecule, isomeric: &str, flags: MolFlags) -> String {
    let has_stereo_chars = isomeric.bytes().any(|b| matches!(b, b'@' | b'/' | b'\\'));
    if !flags.has(MolFlags::NEEDS_NEUTRALIZE)
        && !flags.has(MolFlags::HAS_STEREO)
        && !has_stereo_chars
    {
        return isomeric.to_owned();
    }
    let mut stripped = if flags.has(MolFlags::HAS_STEREO) || has_stereo_chars {
        remove_stereo(mol)
    } else {
        mol.clone()
    };
    if flags.has(MolFlags::NEEDS_NEUTRALIZE) {
        stripped = neutralize_charges(&stripped);
    }
    if !flags.has(MolFlags::IS_ACYCLIC)
        || flags.has(MolFlags::HAS_AROMATIC)
        || flags.has(MolFlags::NEEDS_NEUTRALIZE)
    {
        chematic::perception::aromatize(&mut stripped);
    }
    canonical_smiles(&stripped)
}

/// Computes the normalised [`StructureKeys`] of `molecule`.
///
/// Uses a single-pass `O(|V| + |E|)` feature scan to skip identity-preserving
/// rebuilds (`remove_hydrogens`, `largest_fragment`, `remove_isotopes`,
/// `aromatize`, `remove_stereo`, and `neutralize_charges`) while remaining
/// byte-identical to running every normalisation stage unconditionally.
///
/// Returns `None` for an empty molecule or if canonicalisation panics on an
/// unwinding target.
#[must_use]
pub fn structure_keys(molecule: &Molecule) -> Option<StructureKeys> {
    if molecule.atom_count() == 0 {
        return None;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let flags = scan_features(molecule);
        let mol = normalize_isomeric(molecule, flags);
        let post_flags = if matches!(mol, Cow::Borrowed(_)) {
            flags
        } else {
            scan_features(&mol)
        };
        let isomeric = canonical_smiles(&mol);
        let connectivity = connectivity_from_normalized(&mol, &isomeric, post_flags);
        StructureKeys {
            isomeric,
            connectivity,
        }
    }))
    .ok()
}

/// Computes only the normalised isomeric structure key of `molecule`.
///
/// Callers performing exact-first lookup can pair this with
/// [`connectivity_structure_key_from_isomeric`] so an exact isomeric hit never
/// builds the neutralised, stereo-free connectivity key.
#[must_use]
pub fn isomeric_structure_key(molecule: &Molecule) -> Option<String> {
    if molecule.atom_count() == 0 {
        return None;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let flags = scan_features(molecule);
        let mol = normalize_isomeric(molecule, flags);
        canonical_smiles(&mol)
    }))
    .ok()
}

/// Computes the normalised connectivity structure key from `molecule` and its
/// already-computed `isomeric_key`.
///
/// Returns `isomeric_key.to_owned()` without cloning or rebuilding `molecule`
/// when it has no stereochemistry and no neutralisable formal charges.
#[must_use]
pub fn connectivity_structure_key_from_isomeric(
    molecule: &Molecule,
    isomeric_key: &str,
) -> Option<String> {
    if molecule.atom_count() == 0 {
        return None;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let flags = scan_features(molecule);
        let has_stereo_chars = isomeric_key
            .bytes()
            .any(|b| matches!(b, b'@' | b'/' | b'\\'));
        if !flags.has(MolFlags::HAS_CHARGE)
            && !flags.has(MolFlags::NEEDS_NEUTRALIZE)
            && !flags.has(MolFlags::HAS_STEREO)
            && !has_stereo_chars
        {
            return isomeric_key.to_owned();
        }
        let mol = normalize_isomeric(molecule, flags);
        let post_flags = if matches!(mol, Cow::Borrowed(_)) {
            flags
        } else {
            scan_features(&mol)
        };
        connectivity_from_normalized(&mol, isomeric_key, post_flags)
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
