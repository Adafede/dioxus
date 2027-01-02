// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Natural-product motifs found in Rust: Ertl functional groups, Ertl
//! natural-product substituents and LOTUS 1 % scaffolds.
//!
//! - **Functional groups** are identified with Ertl's algorithm
//!   (`ifg`); a group is reported under a table label only when the label
//!   describes the whole group: its atoms are exactly the group's atoms, its
//!   heteroatoms (and carbonyl carbons) have exactly the label's heavy
//!   neighbours, and its charges match. Substructure hits of a smaller label
//!   inside a larger group (an ether inside an ester) are not reported.
//! - **Substituents** are the parts on the far side of a non-ring bond from a
//!   ring atom; one is reported when it is exactly a listed substituent.
//! - **LOTUS scaffolds** are reported when a listed scaffold equals, as a
//!   canonical structure, the molecule's Murcko scaffold or one of its
//!   ring-removal parents, not when it is merely a
//!   substructure.
//!
//! The atoms of each hit are returned with a colour so that `RDKit.js`, kept
//! for depiction only, can draw the highlights without matching anything.

pub(crate) mod ifg;
pub(crate) mod library;
pub(crate) mod pattern;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use chematic::core::{AtomIdx, Molecule};
use chematic::smarts::{MatchConfig, QueryMolecule, find_matches_with_config, parse_smarts};
use serde::Serialize;

use crate::evidence::verdict::is_informative_lotus_scaffold;
use crate::model::{RdkitMotifHit, SourceClass};

use ifg::{heavy_degree, index_u32};
use library::FunctionalGroup;
use pattern::{AtomKey, CompiledPattern, Role};

/// Highlight colour (RGB, 0–1) and priority of natural-product groups.
const NATURAL: ([f32; 3], u8) = ([0.09, 0.51, 0.18], 2);
/// Highlight colour and priority of groups more frequent in synthetic molecules.
const SYNTHETIC: ([f32; 3], u8) = ([0.56, 0.25, 0.03], 1);
/// Highlight colour and priority of LOTUS scaffolds.
const LOTUS: ([f32; 3], u8) = ([0.49, 0.19, 0.86], 4);

/// Everything the motif search found in one molecule.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MotifInspection {
    /// Ertl functional groups, one entry per label, in label order.
    pub motifs: Vec<RdkitMotifHit>,
    /// Ertl substituent labels, once per occurrence.
    pub substituents: Vec<String>,
    /// LOTUS 1 % scaffold SMILES equal to a scaffold of the molecule.
    pub lotus_scaffolds: Vec<String>,
    /// Atom and bond colours for the depiction.
    pub highlight: Highlight,
}

/// Atom and bond highlight colours, keyed by atom index after explicit
/// hydrogens are removed (the order `RDKit.js` uses for the same SMILES).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Highlight {
    /// Atomic number of every atom, so the depiction side can check that it
    /// numbered the atoms the same way before using the indices.
    pub elements: Vec<u8>,
    /// Highlighted atoms.
    pub atoms: Vec<AtomColour>,
    /// Highlighted bonds, as their two atom indices.
    pub bonds: Vec<BondColour>,
}

/// Colour of one highlighted atom.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AtomColour {
    /// Atom index.
    pub atom: usize,
    /// RGB colour, components in 0–1.
    pub colour: [f32; 3],
}

/// Colour of one highlighted bond.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BondColour {
    /// The bond's atom indices, lower first.
    pub atoms: [usize; 2],
    /// RGB colour, components in 0–1.
    pub colour: [f32; 3],
}

impl Highlight {
    /// JSON for the `RDKit.js` bridge.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }
}

struct LotusScaffold {
    smiles: &'static str,
    key: String,
    query: Option<QueryMolecule>,
}

struct Library {
    groups: Vec<FunctionalGroup>,
    groups_by_signature: HashMap<Vec<AtomKey>, Vec<usize>>,
    substituents: Vec<CompiledPattern>,
    substituents_by_signature: HashMap<Vec<AtomKey>, Vec<usize>>,
    lotus: Vec<LotusScaffold>,
    failed: Vec<String>,
}

fn index_by_signature<'a>(
    patterns: impl Iterator<Item = &'a CompiledPattern>,
) -> HashMap<Vec<AtomKey>, Vec<usize>> {
    let mut map: HashMap<Vec<AtomKey>, Vec<usize>> = HashMap::new();
    for (i, pattern) in patterns.enumerate() {
        map.entry(pattern.core_signature()).or_default().push(i);
    }
    map
}

static LIBRARY: LazyLock<Library> = LazyLock::new(|| {
    let (groups, mut failed) = library::functional_groups();
    let (substituents, failed_substituents) = library::substituents();
    failed.extend(failed_substituents);
    let mut lotus = Vec::new();
    // Scaffolds without a ring or under seven heavy atoms (benzene,
    // isopropyl) occur in most synthetic molecules too, so they are no
    // natural-product evidence and are neither reported nor highlighted.
    for smiles in library::lotus_scaffold_smiles().filter(|s| is_informative_lotus_scaffold(s)) {
        match chem_depict::parse_smiles_safe(smiles)
            .ok()
            .and_then(|m| scaffold_key(&m))
        {
            Some(key) => lotus.push(LotusScaffold {
                smiles,
                key,
                query: parse_smarts(smiles).ok(),
            }),
            None => failed.push(smiles.to_string()),
        }
    }
    Library {
        groups_by_signature: index_by_signature(groups.iter().map(|g| &g.pattern)),
        groups,
        substituents_by_signature: index_by_signature(substituents.iter()),
        substituents,
        lotus,
        failed,
    }
});

/// Labels and scaffold SMILES of the embedded tables that could not be
/// compiled. Empty for the shipped tables; a test keeps it that way.
#[must_use]
pub fn library_failures() -> Vec<String> {
    let mut failed = LIBRARY.failed.clone();
    if ifg::marking_pattern_count() != 4 {
        failed.push("functional-group marking SMARTS".to_string());
    }
    failed
}

/// Sizes of the embedded library: functional groups, substituents, and
/// LOTUS scaffolds kept as informative.
#[must_use]
pub fn library_sizes() -> (usize, usize, usize) {
    (
        LIBRARY.groups.len(),
        LIBRARY.substituents.len(),
        LIBRARY.lotus.len(),
    )
}

/// Canonical, stereo-free key of a scaffold, for equality tests.
fn scaffold_key(mol: &Molecule) -> Option<String> {
    if mol.atom_count() == 0 {
        return None;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut flat = chematic::chem::standardize::remove_stereo(
            &chematic::chem::hydrogen::remove_hydrogens(mol),
        );
        chematic::perception::aromatize(&mut flat);
        chematic::smiles::canonical_smiles(&flat)
    }))
    .ok()
}

/// Atom keys of `atoms`, sorted.
fn signature(mol: &Molecule, atoms: &[usize]) -> Vec<AtomKey> {
    let mut keys: Vec<AtomKey> = atoms
        .iter()
        .map(|&i| {
            let atom = mol.atom(AtomIdx(index_u32(i)));
            (atom.element.atomic_number(), atom.aromatic, atom.charge)
        })
        .collect();
    keys.sort_unstable();
    keys
}

/// Mappings of `pattern` in `mol` as vectors indexed by pattern atom.
fn embeddings(pattern: &CompiledPattern, mol: &Molecule) -> Vec<Vec<usize>> {
    let config = MatchConfig {
        uniquify: false,
        ..MatchConfig::default()
    };
    find_matches_with_config(&pattern.query, mol, &config)
        .into_iter()
        .filter_map(|mapping| {
            (0..pattern.atoms.len())
                .map(|i| mapping.get(&i).map(|a| a.0 as usize))
                .collect::<Option<Vec<usize>>>()
        })
        .collect()
}

/// Whether `embedding` covers exactly `members` with `pattern`'s core atoms
/// and gives every degree-constrained atom its label degree.
fn covers_exactly(
    pattern: &CompiledPattern,
    embedding: &[usize],
    members: &[usize],
    mol: &Molecule,
) -> bool {
    let mut core: Vec<usize> = pattern
        .atoms
        .iter()
        .zip(embedding)
        .filter(|(atom, _)| atom.role == Role::Core)
        .map(|(_, &target)| target)
        .collect();
    core.sort_unstable();
    if core != members {
        return false;
    }
    pattern.atoms.iter().zip(embedding).all(|(atom, &target)| {
        let fixed_degree = atom.role == Role::Core
            && !atom.aromatic
            && (atom.atomic_number != 6 || atom.acyl_carbon);
        !fixed_degree || heavy_degree(mol, target) == atom.degree
    })
}

fn atom_capacity(mol: &Molecule) -> usize {
    mol.atoms()
        .map(|(idx, _)| (idx.0 as usize).saturating_add(1))
        .max()
        .unwrap_or(0)
}

fn without_explicit_hydrogens(molecule: &Molecule) -> Cow<'_, Molecule> {
    let has_h = molecule
        .atoms()
        .any(|(_, atom)| atom.element.atomic_number() == 1);
    if has_h {
        Cow::Owned(chematic::chem::hydrogen::remove_hydrogens(molecule))
    } else {
        Cow::Borrowed(molecule)
    }
}

struct Painter {
    atoms: Vec<Option<([f32; 3], u8)>>,
    bonds: BTreeMap<[usize; 2], ([f32; 3], u8)>,
}

impl Painter {
    fn new(atom_cap: usize) -> Self {
        Self {
            atoms: vec![None; atom_cap],
            bonds: BTreeMap::new(),
        }
    }

    fn paint(&mut self, mol: &Molecule, atoms: &[usize], (colour, priority): ([f32; 3], u8)) {
        for &atom in atoms {
            if let Some(slot) = self.atoms.get_mut(atom) {
                match slot {
                    Some((_, current_prio)) if priority < *current_prio => {}
                    _ => *slot = Some((colour, priority)),
                }
            }
        }
        for (i, &a) in atoms.iter().enumerate() {
            for &b in atoms.iter().skip(i + 1) {
                if mol
                    .bond_between(AtomIdx(index_u32(a)), AtomIdx(index_u32(b)))
                    .is_some()
                {
                    let key = [a.min(b), a.max(b)];
                    let slot = self.bonds.entry(key).or_insert((colour, 0));
                    if priority >= slot.1 {
                        *slot = (colour, priority);
                    }
                }
            }
        }
    }
}

fn find_groups(lib: &Library, mol: &Molecule, painter: &mut Painter) -> Vec<RdkitMotifHit> {
    let mut cache: HashMap<usize, Vec<Vec<usize>>> = HashMap::new();
    let mut found: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for members in ifg::functional_groups(mol) {
        let Some(candidates) = lib.groups_by_signature.get(&signature(mol, &members)) else {
            continue;
        };
        for &g in candidates {
            let Some(pattern) = lib.groups.get(g).map(|group| &group.pattern) else {
                continue;
            };
            let hits = cache.entry(g).or_insert_with(|| embeddings(pattern, mol));
            if let Some(hit) = hits
                .iter()
                .find(|e| covers_exactly(pattern, e, &members, mol))
            {
                found.entry(g).or_default().extend(hit.iter().copied());
            }
        }
    }
    found
        .into_iter()
        .filter_map(|(g, atoms)| {
            let group = lib.groups.get(g)?;
            let atoms: Vec<usize> = atoms.into_iter().collect();
            let style = if group.source_class == SourceClass::Natural {
                NATURAL
            } else {
                SYNTHETIC
            };
            painter.paint(mol, &atoms, style);
            Some(RdkitMotifHit {
                label: group.pattern.label.clone(),
                source_class: group.source_class,
                kingdom: group.kingdom.clone(),
                kingdoms: group.kingdoms.clone(),
            })
        })
        .collect()
}

/// Counts distinct natural and synthetic Ertl functional groups in `molecule`
/// without evaluating substituents, LOTUS scaffolds, or depiction highlights.
#[must_use]
pub(crate) fn count_group_sources(molecule: &Molecule) -> (u32, u32) {
    let lib = &*LIBRARY;
    let mol = without_explicit_hydrogens(molecule);
    chematic::smarts::with_perceived_target(&mol, |view| {
        let mut cache: HashMap<usize, Vec<Vec<usize>>> = HashMap::new();
        let mut seen = vec![false; lib.groups.len()];
        let mut natural = 0_u32;
        let mut synthetic = 0_u32;
        for members in ifg::functional_groups(view) {
            let Some(candidates) = lib.groups_by_signature.get(&signature(view, &members)) else {
                continue;
            };
            for &g in candidates {
                if seen.get(g).copied().unwrap_or(true) {
                    continue;
                }
                let Some(group) = lib.groups.get(g) else {
                    continue;
                };
                let hits = cache
                    .entry(g)
                    .or_insert_with(|| embeddings(&group.pattern, view));
                if hits
                    .iter()
                    .any(|e| covers_exactly(&group.pattern, e, &members, view))
                {
                    if let Some(flag) = seen.get_mut(g) {
                        *flag = true;
                    }
                    if group.source_class == SourceClass::Natural {
                        natural += 1;
                    } else {
                        synthetic += 1;
                    }
                }
            }
        }
        (natural, synthetic)
    })
}

/// Atoms on the side of `start` after cutting its bond to `anchor`, sorted ascending.
fn far_side(mol: &Molecule, anchor: usize, start: usize, seen: &mut [bool]) -> Vec<usize> {
    seen.fill(false);
    if let Some(slot) = seen.get_mut(anchor) {
        *slot = true;
    }
    if let Some(slot) = seen.get_mut(start) {
        *slot = true;
    }
    let mut members = vec![start];
    let mut cursor = 0usize;
    while let Some(&here) = members.get(cursor) {
        cursor += 1;
        for (next, _) in mol.neighbors(AtomIdx(index_u32(here))) {
            let next = next.0 as usize;
            if mol.atom(AtomIdx(index_u32(next))).element.atomic_number() > 1
                && let Some(slot) = seen.get_mut(next)
                && !*slot
            {
                *slot = true;
                members.push(next);
            }
        }
    }
    members.sort_unstable();
    members
}

fn find_substituents(lib: &Library, mol: &Molecule, atom_cap: usize) -> Vec<String> {
    let ring_atoms = chematic::perception::ring_atom_flags(mol);
    let ring_bonds = chematic::perception::ring_bond_flags(mol);
    let mut cache: HashMap<usize, Vec<Vec<usize>>> = HashMap::new();
    let mut seen = vec![false; atom_cap];
    let mut labels = Vec::new();
    for (bond_idx, bond) in mol.bonds() {
        if ring_bonds.get(bond_idx.0 as usize).copied().unwrap_or(true) {
            continue;
        }
        let (a, b) = (bond.atom1.0 as usize, bond.atom2.0 as usize);
        for (anchor, start) in [(a, b), (b, a)] {
            if !ring_atoms.get(anchor).copied().unwrap_or(false)
                || mol.atom(AtomIdx(index_u32(start))).element.atomic_number() <= 1
            {
                continue;
            }
            let side = far_side(mol, anchor, start, &mut seen);
            let Some(candidates) = lib.substituents_by_signature.get(&signature(mol, &side)) else {
                continue;
            };
            for &s in candidates {
                let Some(pattern) = lib.substituents.get(s) else {
                    continue;
                };
                let hits = cache.entry(s).or_insert_with(|| embeddings(pattern, mol));
                let anchored = hits.iter().any(|e| {
                    pattern
                        .atoms
                        .iter()
                        .zip(e)
                        .any(|(atom, &t)| atom.role == Role::Anchor && t == anchor)
                        && covers_exactly(pattern, e, &side, mol)
                });
                if anchored {
                    labels.push(pattern.label.clone());
                    break;
                }
            }
        }
    }
    labels
}

fn find_lotus(lib: &Library, mol: &Molecule, painter: &mut Painter) -> Vec<String> {
    let network = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        chematic::chem::scaffold::scaffold_network(mol)
    }))
    .unwrap_or_default();
    let keys: BTreeSet<String> = network.iter().filter_map(scaffold_key).collect();
    let mut hits = Vec::new();
    for scaffold in &lib.lotus {
        if !keys.contains(&scaffold.key) {
            continue;
        }
        if let Some(query) = &scaffold.query {
            let config = MatchConfig {
                max_matches: Some(1),
                ..MatchConfig::default()
            };
            if let Some(mapping) = find_matches_with_config(query, mol, &config).first() {
                let mut atoms: Vec<usize> = mapping.values().map(|a| a.0 as usize).collect();
                atoms.sort_unstable();
                painter.paint(mol, &atoms, LOTUS);
            }
        }
        hits.push(scaffold.smiles.to_string());
    }
    hits
}

/// Finds Ertl functional groups, Ertl substituents and LOTUS scaffolds in
/// `molecule`, whose explicit hydrogens are removed first.
#[must_use]
pub fn inspect_molecule(molecule: &Molecule) -> MotifInspection {
    let lib = &*LIBRARY;
    let mol = without_explicit_hydrogens(molecule);
    chematic::smarts::with_perceived_target(&mol, |view| {
        let cap = atom_capacity(view);
        let mut painter = Painter::new(cap);
        let motifs = find_groups(lib, view, &mut painter);
        let substituents = find_substituents(lib, view, cap);
        let lotus_scaffolds = find_lotus(lib, view, &mut painter);
        MotifInspection {
            motifs,
            substituents,
            lotus_scaffolds,
            highlight: Highlight {
                elements: view
                    .atoms()
                    .map(|(_, a)| a.element.atomic_number())
                    .collect(),
                atoms: painter
                    .atoms
                    .into_iter()
                    .enumerate()
                    .filter_map(|(atom, entry)| {
                        entry.map(|(colour, _)| AtomColour { atom, colour })
                    })
                    .collect(),
                bonds: painter
                    .bonds
                    .into_iter()
                    .map(|(atoms, (colour, _))| BondColour { atoms, colour })
                    .collect(),
            },
        }
    })
}

/// [`inspect_molecule`] on a SMILES string.
///
/// # Errors
///
/// Returns the parser's message when `smiles` cannot be parsed.
pub fn inspect_smiles(smiles: &str) -> Result<MotifInspection, String> {
    chem_depict::parse_smiles_safe(smiles)
        .map(|mol| inspect_molecule(&mol))
        .map_err(|err| err.to_string())
}
