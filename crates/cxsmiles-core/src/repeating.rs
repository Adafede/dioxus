// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

//! Repeating-unit CX construction (`Sg:n:`) using zero-clone backtracking DFS.

use std::fmt::Write as _;

use chematic::core::{AtomIdx, BondOrder, Molecule};
use chematic::smarts::{QueryMolecule, find_matches};
use chematic::smiles::{canonical_smiles, parse};

use crate::bond_order::bonds_in_text_order;
use crate::error::CxError;
use crate::graph::{
    atom_idx, molecule_to_query, u32_to_usize, unmatched_components, usize_to_u32,
    write_joined_usize,
};
use crate::roundtrip::{dedup_sort, enumerate_repeating, evaluate_construct_canons};
use crate::types::{ConstructKind, CxResult, RepeatUnit};

const MAX_FRAGMENTS: usize = 200_000;

/// Build an `Sg:n:` repeating CX-SMILES from an atom-count homologous series.
#[cfg(test)]
pub(crate) fn build_repeating(group: &[Molecule]) -> Result<CxResult, CxError> {
    let group_canons: Vec<String> = group.iter().map(canonical_smiles).collect();
    build_repeating_with_canons(group, &group_canons)
}

pub(crate) fn build_repeating_with_canons(
    group: &[Molecule],
    group_canons: &[String],
) -> Result<CxResult, CxError> {
    let mut ordered: Vec<&Molecule> = group.iter().collect();
    ordered.sort_by_key(|m| m.atom_count());
    let (Some(&shortest), Some(&longest)) = (ordered.first(), ordered.last()) else {
        return Err(CxError::EmptyGroup("build_repeating"));
    };
    if shortest.atom_count() == longest.atom_count() {
        return Err(CxError::UniformAtomCounts);
    }
    let unit_size = compute_unit_size(&ordered, shortest.atom_count());
    let first_attempt = try_build_with_scaffold(shortest, &ordered, group_canons, unit_size);
    match first_attempt {
        Ok(res) => Ok(res),
        Err(
            err @ (CxError::RepeatNotFound
            | CxError::NoRepeatScaffoldMatch
            | CxError::NoHomologueReproduced),
        ) if ordered.len() >= 3
            && ordered
                .get(1)
                .is_some_and(|second| second.atom_count() == shortest.atom_count() + unit_size) =>
        {
            let Some(&second) = ordered.get(1) else {
                return Err(err);
            };
            try_build_with_scaffold(second, &ordered, group_canons, unit_size)
        }
        Err(err) => Err(err),
    }
}

fn try_build_with_scaffold(
    scaffold_mol: &Molecule,
    ordered: &[&Molecule],
    group_canons: &[String],
    unit_size: usize,
) -> Result<CxResult, CxError> {
    let (Some(&shortest), Some(&longest)) = (ordered.first(), ordered.last()) else {
        return Err(CxError::EmptyGroup("build_repeating"));
    };
    let scaffold_smiles = canonical_smiles(scaffold_mol);
    let scaffold =
        parse(&scaffold_smiles).map_err(|e| CxError::ScaffoldReparse(format!("{e:?}")))?;
    let scaffold_q = molecule_to_query(&scaffold);
    let unit_ms = match repeat_pattern(longest, unit_size, &scaffold_q) {
        Ok(pattern) => unit_multiset(&pattern, longest, unit_size),
        Err(CxError::NoRepeatScaffoldMatch) => {
            formula_diff_unit_multiset(scaffold_mol, longest, unit_size)
                .ok_or(CxError::NoRepeatScaffoldMatch)?
        }
        Err(err) => return Err(err),
    };
    let candidates = locate_repeat_candidates(&scaffold, &unit_ms, unit_size)?;
    let nonrepeat = scaffold.atom_count().saturating_sub(unit_size);
    let count_min = shortest.atom_count().saturating_sub(nonrepeat) / unit_size;
    let count_max = longest.atom_count().saturating_sub(nonrepeat) / unit_size;

    let mut best: Option<(usize, CxResult)> = None;
    for repeat_atoms in candidates {
        let repeat_unit = RepeatUnit {
            atoms: repeat_atoms,
            min: count_min,
            max: count_max,
        };
        let cx_smiles = format_repeat_cx(&scaffold_smiles, &repeat_unit);
        let enumerated = enumerate_repeating(&scaffold, &repeat_unit)?;
        let (construct, coverage) =
            evaluate_construct_canons(&enumerated, group_canons, ConstructKind::Repeating);
        let distinct_reproduced = dedup_sort(
            group_canons
                .iter()
                .filter(|smi| enumerated.binary_search(smi).is_ok())
                .cloned()
                .collect(),
        )
        .len();
        if distinct_reproduced >= 2
            && best
                .as_ref()
                .is_none_or(|(best_rep, _)| distinct_reproduced > *best_rep)
        {
            let res = CxResult {
                cx_smiles,
                construct,
                scaffold_smiles: scaffold_smiles.clone(),
                floating: Vec::new(),
                repeat_unit: Some(repeat_unit),
                coverage,
                enumerated,
            };
            let is_clean = res.coverage.is_clean();
            best = Some((distinct_reproduced, res));
            if is_clean {
                break;
            }
        }
    }

    best.map(|(_, res)| res)
        .ok_or(CxError::NoHomologueReproduced)
}

fn compute_unit_size(ordered: &[&Molecule], shortest_atoms: usize) -> usize {
    ordered
        .iter()
        .skip(1)
        .fold(0usize, |acc, m| gcd(acc, m.atom_count() - shortest_atoms))
        .max(1)
}

/// `RDKit` indices (see [`bonds_in_text_order`]) of the bonds of
/// `scaffold_smiles` with exactly one atom in `unit`; `None` when the text
/// cannot be numbered.
fn crossing_bonds(scaffold_smiles: &str, unit: &[usize]) -> Option<Vec<usize>> {
    let crossing: Vec<usize> = bonds_in_text_order(scaffold_smiles)?
        .iter()
        .enumerate()
        .filter(|(_, (a, b))| unit.contains(a) != unit.contains(b))
        .map(|(i, _)| i)
        .collect();
    (crossing.len() == 2).then_some(crossing)
}

/// `scaffold_smiles` with an `Sg:n` block: unit atoms, repeat-count label,
/// head-to-tail connection and, when the text can be numbered, the two
/// crossing bonds, so a reader need not infer them.
fn format_repeat_cx(scaffold_smiles: &str, unit: &RepeatUnit) -> String {
    let mut out = String::with_capacity(scaffold_smiles.len() + 32 + unit.atoms.len() * 3);
    out.push_str(scaffold_smiles);
    out.push_str(" |Sg:n:");
    write_joined_usize(&mut out, &unit.atoms, ',');
    if unit.min == unit.max {
        let _ = write!(out, ":{}:ht", unit.min);
    } else {
        let _ = write!(out, ":{}-{}:ht", unit.min, unit.max);
    }
    if let Some(bonds) = crossing_bonds(scaffold_smiles, &unit.atoms) {
        out.push(':');
        write_joined_usize(&mut out, &bonds, ',');
        out.push_str("::");
    }
    out.push('|');
    out
}

/// Derives the repeat-unit atomic-number multiset from element-count differences when
/// terminal caps prevent direct subgraph embedding of `scaffold` into `longest`.
pub(crate) fn formula_diff_unit_multiset(
    scaffold: &Molecule,
    longest: &Molecule,
    unit_size: usize,
) -> Option<Vec<u8>> {
    let diff = longest.atom_count().checked_sub(scaffold.atom_count())?;
    if diff == 0 || unit_size == 0 || !diff.is_multiple_of(unit_size) {
        return None;
    }
    let k = diff / unit_size;
    let mut counts_s = [0usize; 128];
    let mut counts_l = [0usize; 128];
    for (_, atom) in scaffold.atoms() {
        if let Some(slot) = counts_s.get_mut(usize::from(atom.element.atomic_number())) {
            *slot += 1;
        }
    }
    for (_, atom) in longest.atoms() {
        if let Some(slot) = counts_l.get_mut(usize::from(atom.element.atomic_number())) {
            *slot += 1;
        }
    }
    let mut unit = Vec::with_capacity(unit_size);
    for (el, (&cs, &cl)) in counts_s.iter().zip(&counts_l).enumerate() {
        if cl < cs {
            return None;
        }
        let delta = cl - cs;
        if !delta.is_multiple_of(k) {
            return None;
        }
        let reps = delta / k;
        if let Ok(el_u8) = u8::try_from(el) {
            unit.extend(std::iter::repeat_n(el_u8, reps));
        }
    }
    (unit.len() == unit_size).then_some(unit)
}

/// Extra component from aligning `scaffold_q` into `longest` that represents repeats.
pub(crate) fn repeat_pattern(
    longest: &Molecule,
    unit_size: usize,
    scaffold_q: &QueryMolecule,
) -> Result<Vec<u32>, CxError> {
    let hit = find_matches(scaffold_q, longest)
        .into_iter()
        .next()
        .ok_or(CxError::NoRepeatScaffoldMatch)?;
    let (_, mut comps) = unmatched_components(&hit, longest);
    let best_idx = (0..comps.len())
        .filter(|&i| {
            comps
                .get(i)
                .is_some_and(|c| c.len().is_multiple_of(unit_size) && c.len() >= unit_size)
        })
        .min_by_key(|&i| comps.get(i).map_or(usize::MAX, Vec::len))
        .or_else(|| (0..comps.len()).min_by_key(|&i| comps.get(i).map_or(usize::MAX, Vec::len)))
        .ok_or(CxError::NoRepeatPattern)?;
    Ok(comps.swap_remove(best_idx))
}

/// Sorted atomic-number multiset of one repeat unit derived from `pattern`.
pub(crate) fn unit_multiset(pattern: &[u32], longest: &Molecule, unit_size: usize) -> Vec<u8> {
    let k = pattern.len().saturating_div(unit_size).max(1);
    let mut counts = [0usize; 128];
    for &i in pattern {
        let el = longest.atom(AtomIdx(i)).element.atomic_number();
        if let Some(slot) = counts.get_mut(usize::from(el)) {
            *slot += 1;
        }
    }
    let mut v = Vec::new();
    for (el, &c) in counts.iter().enumerate() {
        let reps = c / k;
        if let Ok(el_u8) = u8::try_from(el) {
            v.extend(std::iter::repeat_n(el_u8, reps));
        }
    }
    v
}

struct SearchCtx<'a> {
    scaffold: &'a Molecule,
    atom_z: Vec<u8>,
    unit_size: usize,
    atom_count: usize,
}

struct SearchState {
    budget: usize,
    visited: Vec<bool>,
    remaining: [u32; 256],
    frag: Vec<u32>,
    ext_stack: Vec<u32>,
    candidates: Vec<Vec<u32>>,
}

/// Locate the centered internal connected subgraph matching `target` via ESU enumeration.
#[cfg(test)]
pub(crate) fn locate_repeat_in_scaffold(
    scaffold: &Molecule,
    target: &[u8],
    unit_size: usize,
) -> Result<Vec<usize>, CxError> {
    locate_repeat_candidates(scaffold, target, unit_size)?
        .into_iter()
        .next()
        .ok_or(CxError::RepeatNotFound)
}

fn build_repeat_search_state<'a>(
    scaffold: &'a Molecule,
    target: &[u8],
    unit_size: usize,
) -> (SearchCtx<'a>, SearchState) {
    let n = scaffold.atom_count();
    let atom_z: Vec<u8> = (0..n)
        .map(|i| scaffold.atom(atom_idx(i)).element.atomic_number())
        .collect();
    let mut remaining = [0u32; 256];
    for &z in target {
        if let Some(slot) = remaining.get_mut(usize::from(z)) {
            *slot += 1;
        }
    }
    let mut visited = vec![false; n];
    for (i, &z) in atom_z.iter().enumerate() {
        if remaining.get(usize::from(z)).copied().unwrap_or(0) == 0
            && let Some(slot) = visited.get_mut(i)
        {
            *slot = true;
        }
    }
    let ctx = SearchCtx {
        scaffold,
        atom_z,
        unit_size,
        atom_count: n,
    };
    let state = SearchState {
        budget: MAX_FRAGMENTS,
        visited,
        remaining,
        frag: Vec::with_capacity(unit_size),
        ext_stack: Vec::with_capacity(n),
        candidates: Vec::new(),
    };
    (ctx, state)
}

/// Locate all internal connected subgraphs matching `target`, ordered closest-to-center first.
pub(crate) fn locate_repeat_candidates(
    scaffold: &Molecule,
    target: &[u8],
    unit_size: usize,
) -> Result<Vec<Vec<usize>>, CxError> {
    let n = scaffold.atom_count();
    if unit_size == 0 || unit_size > n {
        return Err(CxError::RepeatTooLarge {
            unit_size,
            scaffold_atoms: n,
        });
    }
    if target.len() != unit_size {
        return Err(CxError::RepeatNotFound);
    }
    let (ctx, mut state) = build_repeat_search_state(scaffold, target, unit_size);
    let n_u32 = usize_to_u32(n);
    for start in 0..n_u32 {
        let su = u32_to_usize(start);
        if state.visited.get(su).copied() != Some(false) {
            continue;
        }
        let z_start = ctx.atom_z.get(su).copied().unwrap_or(0);
        if state
            .remaining
            .get(usize::from(z_start))
            .copied()
            .unwrap_or(0)
            == 0
        {
            continue;
        }
        if let Some(slot) = state.remaining.get_mut(usize::from(z_start)) {
            *slot -= 1;
        }
        state.frag.push(start);
        if let Some(slot) = state.visited.get_mut(su) {
            *slot = true;
        }
        if unit_size == 1 {
            evaluate_candidate(&ctx, &mut state);
        } else {
            state.ext_stack.clear();
            extend_neighbors(
                scaffold,
                &mut state.visited,
                start,
                start,
                &mut state.ext_stack,
            );
            let ext_end = state.ext_stack.len();
            let res = esu_repeat(&ctx, &mut state, start, 0, ext_end);
            clear_visited(
                &mut state.visited,
                state.ext_stack.get(..ext_end).unwrap_or_default(),
            );
            res?;
        }
        state.frag.pop();
        if let Some(slot) = state.remaining.get_mut(usize::from(z_start)) {
            *slot += 1;
        }
        if let Some(slot) = state.visited.get_mut(su) {
            *slot = false;
        }
    }
    if state.candidates.is_empty() {
        return Err(CxError::RepeatNotFound);
    }
    state.candidates.sort_unstable_by(|a, b| {
        center_dist(a, n)
            .cmp(&center_dist(b, n))
            .then_with(|| a.cmp(b))
    });
    Ok(state
        .candidates
        .into_iter()
        .map(|v| v.into_iter().map(u32_to_usize).collect())
        .collect())
}

fn extend_neighbors(
    scaffold: &Molecule,
    visited: &mut [bool],
    atom: u32,
    start: u32,
    out: &mut Vec<u32>,
) {
    for (nbr, _) in scaffold.neighbors(AtomIdx(atom)) {
        let nu = u32_to_usize(nbr.0);
        if nbr.0 > start && visited.get(nu).copied() == Some(false) {
            if let Some(slot) = visited.get_mut(nu) {
                *slot = true;
            }
            out.push(nbr.0);
        }
    }
}

fn clear_visited(visited: &mut [bool], vertices: &[u32]) {
    for &v in vertices {
        let vu = u32_to_usize(v);
        if let Some(slot) = visited.get_mut(vu) {
            *slot = false;
        }
    }
}

fn esu_repeat(
    ctx: &SearchCtx<'_>,
    state: &mut SearchState,
    start: u32,
    ext_start: usize,
    ext_end: usize,
) -> Result<(), CxError> {
    for i in ext_start..ext_end {
        let Some(&w) = state.ext_stack.get(i) else {
            break;
        };
        let z = ctx.atom_z.get(u32_to_usize(w)).copied().unwrap_or(0);
        if state.remaining.get(usize::from(z)).copied().unwrap_or(0) == 0 {
            continue;
        }
        state.budget = state.budget.saturating_sub(1);
        if state.budget == 0 {
            return Err(CxError::RepeatBudgetExceeded {
                unit_size: ctx.unit_size,
                scaffold_atoms: ctx.atom_count,
                limit: MAX_FRAGMENTS,
            });
        }
        if let Some(slot) = state.remaining.get_mut(usize::from(z)) {
            *slot -= 1;
        }
        state.frag.push(w);
        if state.frag.len() == ctx.unit_size {
            evaluate_candidate(ctx, state);
        } else {
            let next_start = state.ext_stack.len();
            state.ext_stack.extend_from_within((i + 1)..ext_end);
            let new_nbrs_start = state.ext_stack.len();
            extend_neighbors(
                ctx.scaffold,
                &mut state.visited,
                w,
                start,
                &mut state.ext_stack,
            );
            let next_end = state.ext_stack.len();
            let res = esu_repeat(ctx, state, start, next_start, next_end);
            clear_visited(
                &mut state.visited,
                state
                    .ext_stack
                    .get(new_nbrs_start..next_end)
                    .unwrap_or_default(),
            );
            state.ext_stack.truncate(next_start);
            if let Err(err) = res {
                state.frag.pop();
                if let Some(slot) = state.remaining.get_mut(usize::from(z)) {
                    *slot += 1;
                }
                return Err(err);
            }
        }
        state.frag.pop();
        if let Some(slot) = state.remaining.get_mut(usize::from(z)) {
            *slot += 1;
        }
    }
    Ok(())
}

fn evaluate_candidate(ctx: &SearchCtx<'_>, state: &mut SearchState) {
    if !is_internal(&state.frag, ctx.scaffold) {
        return;
    }
    let mut sorted = state.frag.clone();
    sorted.sort_unstable();
    state.candidates.push(sorted);
}

pub(crate) fn is_internal(atoms: &[u32], mol: &Molecule) -> bool {
    let mut anchors: [Option<u32>; 2] = [None, None];
    for &a in atoms {
        for (nbr, bond_idx) in mol.neighbors(AtomIdx(a)) {
            if !atoms.contains(&nbr.0) && nbr.0 != a {
                if mol.bond(bond_idx).order != BondOrder::Single {
                    return false;
                }
                match anchors {
                    [None, _] => anchors[0] = Some(nbr.0),
                    [Some(x), None] if x != nbr.0 => anchors[1] = Some(nbr.0),
                    _ => return false,
                }
            }
        }
    }
    anchors[1].is_some()
}

pub(crate) fn center_dist(atoms: &[u32], n: usize) -> i64 {
    let center = (i64::try_from(n).unwrap_or(i64::MAX) - 1) / 2;
    atoms
        .iter()
        .map(|&a| i64::from(a) - center)
        .sum::<i64>()
        .abs()
}

#[cfg(test)]
pub(crate) fn gcd_vec(xs: &[usize]) -> usize {
    xs.iter().copied().fold(0, gcd)
}

pub(crate) const fn gcd(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

#[cfg(test)]
mod tests {
    use chematic::smiles::parse;

    use super::extend_neighbors;

    #[test]
    fn extend_neighbors_only_adds_unvisited_atoms_above_start() -> Result<(), String> {
        let c3 = parse("CCC").map_err(|err| format!("{err:?}"))?;
        let mut visited = [false, true, false];
        let mut out = Vec::new();
        extend_neighbors(&c3, &mut visited, 1, 1, &mut out);
        assert_eq!(out, vec![2], "neighbor 2 > start 1 is added");

        let mut visited2 = [false, false, true];
        let mut out2 = Vec::new();
        extend_neighbors(&c3, &mut visited2, 2, 1, &mut out2);
        assert!(
            out2.is_empty(),
            "neighbor 1 == start 1 is excluded by strict >"
        );
        Ok(())
    }
}
