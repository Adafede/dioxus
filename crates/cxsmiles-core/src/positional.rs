// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

//! Positional-isomer CX construction (`m:` blocks).

use std::fmt::Write as _;

use chematic::core::{AtomIdx, BondOrder, Molecule};
use chematic::smarts::{QueryMolecule, find_matches, find_mcs};
use chematic::smiles::{canonical_smiles, parse};

use crate::aromatic::expand_aromatic_equiv;
use crate::error::CxError;
use crate::fragment::{
    FloatingDef, build_base_smiles_with_frags, extract_subgraph, fragment_smiles, matches_multiset,
    reorder_attachment_first, reverse_match_table,
};
use crate::graph::{
    atom_usize, best_match, components, multiset, subgraph, u32_to_usize, unmatched_components,
    usize_to_u32, write_joined_usize,
};
use crate::roundtrip::{enumerate, evaluate_construct_canons};
use crate::types::{AttachmentTarget, ConstructKind, CxResult, FloatingPart};

struct ExtractedScaffold {
    smiles: String,
    mol: Molecule,
    floating_comps: Vec<Vec<u32>>,
    keep: Vec<bool>,
}

#[cfg(test)]
pub(crate) fn build_positional_with_options(
    group: &[Molecule],
    aromatic: bool,
) -> Result<CxResult, CxError> {
    let group_canons: Vec<String> = group.iter().map(canonical_smiles).collect();
    build_positional_with_canons(group, &group_canons, aromatic)
}

pub(crate) fn build_positional_with_canons(
    group: &[Molecule],
    group_canons: &[String],
    aromatic: bool,
) -> Result<CxResult, CxError> {
    let Some(rep) = group.first() else {
        return Err(CxError::EmptyGroup("build_positional"));
    };
    let sc = extract_scaffold(rep, group)?;
    let scaffold_q = crate::graph::molecule_to_query(&sc.mol);
    let comp_defs: Vec<Vec<FloatingDef>> = sc
        .floating_comps
        .iter()
        .map(|fc| floating_defs(rep, fc, &sc.keep))
        .collect();
    let comp_positions = collect_positions(
        &sc.floating_comps,
        rep,
        group,
        &scaffold_q,
        &sc.mol,
        aromatic,
    );
    let targets = build_targets(&comp_defs, comp_positions);
    let defs: Vec<FloatingDef> = comp_defs.into_iter().flatten().collect();
    let frag_smiles: Vec<String> = defs.iter().map(fragment_smiles).collect();
    let (base_smiles, star_indices, attach_idx) =
        build_base_smiles_with_frags(&sc.smiles, &defs, &frag_smiles, sc.mol.atom_count());
    let ext = format_m_extension(&targets, &star_indices, &attach_idx);
    let enumerated = enumerate(&sc.mol, &defs, &targets)?;
    let (construct, coverage) = evaluate_construct_canons(
        &enumerated,
        group_canons,
        if defs.is_empty() {
            ConstructKind::BestEffort
        } else {
            ConstructKind::Positional
        },
    );
    let floating = build_floating_parts(&defs, frag_smiles, targets);
    Ok(CxResult {
        cx_smiles: if ext.is_empty() {
            base_smiles
        } else {
            format!("{base_smiles} |{ext}|")
        },
        construct,
        scaffold_smiles: sc.smiles,
        floating,
        repeat_unit: None,
        coverage,
        enumerated,
    })
}

fn extract_scaffold(rep: &Molecule, group: &[Molecule]) -> Result<ExtractedScaffold, CxError> {
    let mcs = find_mcs(&group.iter().collect::<Vec<_>>());
    let hit = best_match(&mcs, rep)?;
    let (matched, comps) = unmatched_components(&hit, rep);
    let (floating_comps, recovered) = split_floating_and_recovered(comps, &matched, rep);
    let mut keep = matched;
    for r in &recovered {
        if let Some(slot) = keep.get_mut(u32_to_usize(*r)) {
            *slot = true;
        }
    }
    let scaffold_mol = subgraph(rep, &keep);
    let smiles = canonical_smiles(&scaffold_mol);
    let mol = parse(&smiles).map_err(|e| CxError::ScaffoldReparse(format!("{e:?}")))?;
    Ok(ExtractedScaffold {
        smiles,
        mol,
        floating_comps,
        keep,
    })
}

fn collect_positions(
    floating_comps: &[Vec<u32>],
    rep: &Molecule,
    group: &[Molecule],
    scaffold_q: &QueryMolecule,
    scaffold: &Molecule,
    aromatic: bool,
) -> Vec<Vec<usize>> {
    let group_hits: Vec<Vec<crate::graph::Match>> = group
        .iter()
        .map(|mol| find_matches(scaffold_q, mol))
        .collect();
    floating_comps
        .iter()
        .map(|fc| {
            let pos =
                equiv_positions_from_hits(rep, fc, group, &group_hits, scaffold_q.atoms.len());
            if aromatic {
                expand_aromatic_equiv(&pos, scaffold)
            } else {
                pos
            }
        })
        .collect()
}

fn build_targets(
    comp_defs: &[Vec<FloatingDef>],
    comp_positions: Vec<Vec<usize>>,
) -> Vec<AttachmentTarget> {
    let mut targets = Vec::with_capacity(comp_defs.iter().map(Vec::len).sum());
    for (cdefs, positions) in comp_defs.iter().zip(comp_positions) {
        if cdefs.is_empty() {
            continue;
        }
        let anchor = targets.len();
        targets.push(AttachmentTarget::Variable(positions));
        for _ in 1..cdefs.len() {
            targets.push(AttachmentTarget::Fixed(anchor));
        }
    }
    targets
}

fn format_m_extension(
    targets: &[AttachmentTarget],
    star_indices: &[usize],
    attach_idx: &[usize],
) -> String {
    let mut out = String::new();
    for (idx, (target, &star)) in targets.iter().zip(star_indices).enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let _ = write!(out, "m:{star}:");
        match target {
            AttachmentTarget::Variable(positions) => {
                write_joined_usize(&mut out, positions, '.');
            }
            AttachmentTarget::Fixed(other) => {
                if let Some(&attach) = attach_idx.get(*other) {
                    let _ = write!(out, "{attach}");
                }
            }
        }
    }
    out
}

fn build_floating_parts(
    defs: &[FloatingDef],
    frag_smiles: Vec<String>,
    targets: Vec<AttachmentTarget>,
) -> Vec<FloatingPart> {
    defs.iter()
        .zip(frag_smiles)
        .zip(targets)
        .map(|((def, fragment_smiles), target)| FloatingPart {
            equiv: match target {
                AttachmentTarget::Variable(p) => p,
                AttachmentTarget::Fixed(_) => Vec::new(),
            },
            fragment_smiles,
            split: def.split,
        })
        .collect()
}

pub(crate) fn floating_defs(rep: &Molecule, frag: &[u32], keep: &[bool]) -> Vec<FloatingDef> {
    let attach = frag
        .iter()
        .copied()
        .find(|&a| {
            rep.neighbors(AtomIdx(a))
                .any(|(n, _)| is_matched(keep, n.0))
        })
        .or_else(|| frag.first().copied())
        .unwrap_or(0);
    let scaffold_order = rep
        .neighbors(AtomIdx(attach))
        .find(|(n, _)| is_matched(keep, n.0))
        .map_or(BondOrder::Single, |(_, bi)| rep.bond(bi).order);
    let is_chain = rep
        .neighbors(AtomIdx(attach))
        .filter(|(n, _)| frag.contains(&n.0) && n.0 != attach)
        .count()
        == 1;
    if !is_chain {
        let (atoms, bonds, att) = extract_subgraph(rep, frag);
        let (ra, rb, ratt) = reorder_attachment_first(atoms, bonds, att);
        return vec![FloatingDef {
            atoms: ra,
            bonds: rb,
            attachment: ratt,
            attach_order: scaffold_order,
            split: false,
        }];
    }
    let rest: Vec<u32> = frag.iter().copied().filter(|&a| a != attach).collect();
    let split_order = rep
        .neighbors(AtomIdx(attach))
        .find(|(n, _)| rest.contains(&n.0))
        .map_or(BondOrder::Single, |(_, bi)| rep.bond(bi).order);
    let (a2, b2, att2) = extract_subgraph(rep, &rest);
    let (ra2, rb2, ratt2) = reorder_attachment_first(a2, b2, att2);
    vec![
        FloatingDef {
            atoms: vec![rep.atom(AtomIdx(attach)).clone()],
            bonds: Vec::new(),
            attachment: 0,
            attach_order: scaffold_order,
            split: false,
        },
        FloatingDef {
            atoms: ra2,
            bonds: rb2,
            attachment: ratt2,
            attach_order: split_order,
            split: true,
        },
    ]
}

fn unmatched_from_rev(rev: &[Option<usize>]) -> Vec<u32> {
    rev.iter()
        .enumerate()
        .filter(|(_, slot)| slot.is_none())
        .map(|(i, _)| usize_to_u32(i))
        .collect()
}

fn best_hit_positions(
    hits: &[crate::graph::Match],
    mol: &Molecule,
    target_multiset: Option<&[u8]>,
    seen_pos: &[bool],
    scratch: &mut Vec<u8>,
) -> Option<Vec<usize>> {
    hits.iter()
        .filter_map(|hit| {
            let rev = reverse_match_table(hit, mol);
            let unf = unmatched_from_rev(&rev);
            let mut matched_component = false;
            let mut candidate = Vec::new();
            for mc in components(&unf, mol) {
                if let Some(target) = target_multiset
                    && !matches_multiset(&mc, mol, target, scratch)
                {
                    continue;
                }
                matched_component = true;
                for &u in &mc {
                    for (nbr, _) in mol.neighbors(AtomIdx(u)) {
                        if let Some(qi) = rev.get(atom_usize(nbr)).copied().flatten()
                            && seen_pos.get(qi) == Some(&false)
                        {
                            candidate.push(qi);
                        }
                    }
                }
            }
            if target_multiset.is_some() && !matched_component {
                return None;
            }
            candidate.sort_unstable();
            candidate.dedup();
            Some(candidate)
        })
        .min_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)))
}

/// Equivalent scaffold attachment positions for one floating component.
#[cfg(test)]
pub(crate) fn equiv_positions(
    rep: &Molecule,
    comp: &[u32],
    group: &[Molecule],
    scaffold_q: &QueryMolecule,
) -> Vec<usize> {
    let group_hits: Vec<Vec<crate::graph::Match>> = group
        .iter()
        .map(|mol| find_matches(scaffold_q, mol))
        .collect();
    equiv_positions_from_hits(rep, comp, group, &group_hits, scaffold_q.atoms.len())
}

fn equiv_positions_from_hits(
    rep: &Molecule,
    comp: &[u32],
    group: &[Molecule],
    group_hits: &[Vec<crate::graph::Match>],
    scaffold_len: usize,
) -> Vec<usize> {
    let target_multiset = (!comp.is_empty()).then(|| multiset(comp, rep));
    let mut seen_pos = vec![false; scaffold_len];
    let mut positions = Vec::new();
    let mut scratch = Vec::new();
    for (mol, hits) in group.iter().zip(group_hits) {
        if let Some(new_positions) = best_hit_positions(
            hits,
            mol,
            target_multiset.as_deref(),
            &seen_pos,
            &mut scratch,
        ) {
            for qi in new_positions {
                if let Some(slot) = seen_pos.get_mut(qi)
                    && !*slot
                {
                    *slot = true;
                    positions.push(qi);
                }
            }
        }
    }
    positions.sort_unstable();
    if positions.is_empty() {
        positions = (0..scaffold_len).collect();
    }
    positions
}

pub(crate) fn split_floating_and_recovered(
    comps: Vec<Vec<u32>>,
    matched: &[bool],
    mol: &Molecule,
) -> (Vec<Vec<u32>>, Vec<u32>) {
    let mut floating = Vec::new();
    let mut recovered = Vec::new();
    for comp in comps {
        if boundary_edges(&comp, matched, mol) == 1 {
            floating.push(comp);
        } else {
            recovered.extend_from_slice(&comp);
        }
    }
    (floating, recovered)
}

pub(crate) fn boundary_edges(comp: &[u32], matched: &[bool], mol: &Molecule) -> usize {
    let mut count = 0;
    for &a in comp {
        for (nbr, _) in mol.neighbors(AtomIdx(a)) {
            if !comp.contains(&nbr.0) && is_matched(matched, nbr.0) {
                count += 1;
            }
        }
    }
    count
}

pub(crate) fn is_matched(matched: &[bool], a: u32) -> bool {
    matched.get(u32_to_usize(a)) == Some(&true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_def() -> FloatingDef {
        FloatingDef {
            atoms: Vec::new(),
            bonds: Vec::new(),
            attachment: 0,
            attach_order: BondOrder::Single,
            split: false,
        }
    }

    #[test]
    fn build_targets_handles_zero_one_two_and_three_defs() {
        let comp_defs = vec![
            vec![],
            vec![dummy_def()],
            vec![dummy_def(), dummy_def()],
            vec![dummy_def(), dummy_def(), dummy_def()],
        ];
        let comp_positions = vec![vec![9], vec![0, 1], vec![2, 3], vec![4, 5]];

        let targets = build_targets(&comp_defs, comp_positions);
        let expected_len: usize = comp_defs.iter().map(Vec::len).sum();
        assert_eq!(
            targets.len(),
            expected_len,
            "target count must match total floating definitions"
        );
        assert_eq!(
            targets,
            vec![
                AttachmentTarget::Variable(vec![0, 1]),
                AttachmentTarget::Variable(vec![2, 3]),
                AttachmentTarget::Fixed(1),
                AttachmentTarget::Variable(vec![4, 5]),
                AttachmentTarget::Fixed(3),
                AttachmentTarget::Fixed(3),
            ],
            "zero defs emit nothing and N>=2 defs anchor to the component's Variable target"
        );
    }

    #[test]
    fn format_m_extension_joins_multiple_targets_with_commas() {
        let targets = [
            AttachmentTarget::Variable(vec![0, 1]),
            AttachmentTarget::Fixed(0),
        ];
        assert_eq!(
            format_m_extension(&targets, &[4, 6], &[5, 7]),
            "m:4:0.1,m:6:5",
            "two targets are separated by a single comma"
        );
    }

    #[test]
    fn best_hit_positions_prefers_fewer_then_lexicographically_smaller() -> Result<(), String> {
        let mol = parse("ClCCC").map_err(|err| format!("{err:?}"))?;
        let mut hit_two = crate::graph::Match::default();
        hit_two.insert(2, AtomIdx(1));
        hit_two.insert(1, AtomIdx(2));
        hit_two.insert(0, AtomIdx(3));

        let mut hit_zero = crate::graph::Match::default();
        hit_zero.insert(0, AtomIdx(1));
        hit_zero.insert(1, AtomIdx(2));
        hit_zero.insert(2, AtomIdx(3));

        let mut hit_longer = crate::graph::Match::default();
        hit_longer.insert(0, AtomIdx(1));
        hit_longer.insert(1, AtomIdx(2));

        let seen = [false, false, false];
        let mut scratch = Vec::new();
        assert_eq!(
            best_hit_positions(
                &[hit_two.clone(), hit_zero],
                &mol,
                None,
                &seen,
                &mut scratch
            ),
            Some(vec![0]),
            "equal length prefers lexicographically smaller candidate"
        );
        assert_eq!(
            best_hit_positions(&[hit_longer, hit_two], &mol, None, &seen, &mut scratch),
            Some(vec![2]),
            "shorter candidate beats longer lexicographically smaller candidate"
        );

        // A hit with no unmatched component matching `target_multiset` produces no candidate
        // and must NOT beat a hit that actually matched `[17]` (Cl).
        let wrong_mol = parse("ClCCC").map_err(|err| format!("{err:?}"))?;
        let mut bad_hit = crate::graph::Match::default();
        bad_hit.insert(0, AtomIdx(0));
        bad_hit.insert(1, AtomIdx(1));
        bad_hit.insert(2, AtomIdx(2));
        let mut good_hit = crate::graph::Match::default();
        good_hit.insert(0, AtomIdx(1));
        good_hit.insert(1, AtomIdx(2));
        good_hit.insert(2, AtomIdx(3));
        assert_eq!(
            best_hit_positions(
                &[bad_hit.clone(), good_hit],
                &wrong_mol,
                Some(&[17]),
                &seen,
                &mut scratch
            ),
            Some(vec![0]),
            "non-matching empty hit must not beat real Cl match"
        );
        assert_eq!(
            best_hit_positions(&[bad_hit], &wrong_mol, Some(&[17]), &seen, &mut scratch),
            None,
            "all hits missing target_multiset must return None"
        );
        Ok(())
    }
}
