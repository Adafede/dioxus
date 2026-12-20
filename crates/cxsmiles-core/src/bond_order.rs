// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

//! Bond numbering of a SMILES string as CX-SMILES fields use it.
//!
//! CX-SMILES refers to bonds by index. `RDKit`, the reference reader here,
//! numbers chain and branch bonds in the order their second atom is read,
//! then every ring-closure bond, by ring label and, within a label, in the
//! order the rings close. A parser may store bonds in another order, so the
//! numbering is taken from the text.

/// Atom pairs of every bond of `smiles`, in `RDKit` order. Atoms are
/// numbered in order of appearance. `None` for text this reader does not
/// handle (an unclosed ring or branch, or an unterminated bracket atom).
pub(crate) fn bonds_in_text_order(smiles: &str) -> Option<Vec<(usize, usize)>> {
    let bytes = smiles.as_bytes();
    let mut bonds = Vec::new();
    let mut atoms = 0usize;
    let mut prev: Option<usize> = None;
    let mut branches: Vec<Option<usize>> = Vec::new();
    let mut rings: Vec<(u32, usize)> = Vec::new();
    let mut closures: Vec<(u32, (usize, usize))> = Vec::new();
    let mut i = 0usize;
    while let Some(&c) = bytes.get(i) {
        i += 1;
        let ring_label = match c {
            b'[' => {
                i += bytes.get(i..)?.iter().position(|&b| b == b']')? + 1;
                None
            }
            b'B' | b'C' | b'N' | b'O' | b'P' | b'S' | b'F' | b'I' | b'b' | b'c' | b'n' | b'o'
            | b'p' | b's' | b'*' => {
                if matches!((c, bytes.get(i)), (b'C', Some(b'l')) | (b'B', Some(b'r'))) {
                    i += 1;
                }
                None
            }
            b'(' => {
                branches.push(prev);
                continue;
            }
            b')' => {
                prev = branches.pop()?;
                continue;
            }
            b'.' => {
                prev = None;
                continue;
            }
            b'0'..=b'9' => Some(u32::from(c - b'0')),
            b'%' => {
                let digits = bytes.get(i..i + 2)?;
                i += 2;
                std::str::from_utf8(digits).ok()?.parse().ok()
            }
            _ => continue,
        };
        if let Some(label) = ring_label {
            let here = prev?;
            if let Some(open) = rings.iter().position(|&(l, _)| l == label) {
                let (_, other) = rings.swap_remove(open);
                closures.push((label, (other, here)));
            } else {
                rings.push((label, here));
            }
            continue;
        }
        if let Some(p) = prev {
            bonds.push((p, atoms));
        }
        prev = Some(atoms);
        atoms += 1;
    }
    closures.sort_by_key(|&(label, _)| label);
    bonds.extend(closures.into_iter().map(|(_, pair)| pair));
    (rings.is_empty() && branches.is_empty()).then_some(bonds)
}

#[cfg(test)]
mod tests {
    use super::bonds_in_text_order;

    #[test]
    fn ring_closures_follow_the_chain_bonds_by_label() {
        // Orders checked against RDKit 2026.09.
        assert_eq!(
            bonds_in_text_order("c1ccc(cc1)CC"),
            Some(vec![
                (0, 1),
                (1, 2),
                (2, 3),
                (3, 4),
                (4, 5),
                (3, 6),
                (6, 7),
                (0, 5)
            ])
        );
        assert_eq!(
            bonds_in_text_order("C1CC1C2CC2.C1CC1"),
            Some(vec![
                (0, 1),
                (1, 2),
                (2, 3),
                (3, 4),
                (4, 5),
                (6, 7),
                (7, 8),
                (0, 2),
                (6, 8),
                (3, 5)
            ])
        );
    }

    #[test]
    fn brackets_two_letter_elements_and_percent_labels_are_atoms_or_rings() {
        assert_eq!(
            bonds_in_text_order("[NH3+]CCl.Br%10CC%10"),
            Some(vec![(0, 1), (1, 2), (3, 4), (4, 5), (3, 5)])
        );
        assert_eq!(bonds_in_text_order("C1CC"), None, "unclosed ring");
        assert_eq!(bonds_in_text_order("C(C"), None, "unclosed branch");
        assert_eq!(bonds_in_text_order("[NH4"), None, "unterminated bracket");
    }
}
