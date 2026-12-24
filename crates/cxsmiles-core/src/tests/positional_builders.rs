// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

use super::mol;
use crate::error::CxError;
use crate::fragment::{
    FloatingDef, build_base_smiles, extract_subgraph, fragment_smiles, reorder_attachment_first,
};
use crate::graph::molecule_to_query;
use crate::positional::{build_positional_with_options, equiv_positions, floating_def};

#[test]
fn a_floating_group_is_one_fragment_with_its_attachment_first() {
    for (smiles, frag, keep, expected) in [
        ("CCO", vec![1u32], vec![true, false, true], "[*]C"),
        ("CCCO", vec![0, 1], vec![false, false, true, true], "[*]CC"),
        (
            "CC(C)CO",
            vec![0, 1, 2],
            vec![false, false, false, true, true],
            "[*]C(C)C",
        ),
        (
            "O=CCC",
            vec![0, 1],
            vec![false, false, true, true],
            "[*]C=O",
        ),
    ] {
        let def = floating_def(&mol(smiles), &frag, &keep);
        let Ok(def) = def else {
            unreachable!(
                "{smiles}: single-bonded group must build, got {:?}",
                def.err()
            )
        };
        assert_eq!(fragment_smiles(&def), expected, "{smiles}");
    }
}

#[test]
fn a_group_joined_by_a_double_bond_is_refused() {
    let def = floating_def(&mol("CC(=O)C"), &[2], &[true, true, false, true]);
    assert!(
        matches!(def, Err(CxError::MultipleBondAttachment { .. })),
        "m: cannot express =O at a variable position: {:?}",
        def.err()
    );
}

#[test]
fn an_unmatched_scaffold_offers_every_position() {
    let c = mol("CC");
    let scaffold_q = molecule_to_query(&c);
    let positions = equiv_positions(&c, &[], std::slice::from_ref(&c), &scaffold_q);
    assert_eq!(
        positions,
        vec![0, 1],
        "with no evidence, every scaffold atom is a candidate"
    );
}

#[test]
fn a_fragment_is_written_with_a_star_and_the_attachment_first() {
    let m = mol("CCO");
    let (atoms, bonds, attach) = extract_subgraph(&m, &[2, 1]);
    let (atoms, bonds, attach) = reorder_attachment_first(atoms, bonds, attach);
    let def = FloatingDef {
        atoms,
        bonds,
        attachment: attach,
        stereo: Vec::new(),
    };
    let smi = fragment_smiles(&def);
    assert!(
        smi.starts_with("[*]CO"),
        "the attachment (carbon atom 1, attached to kept atom 0) is placed first: {smi}"
    );
}

#[test]
fn base_smiles_offsets_the_star_indices_by_the_scaffold_length() {
    let m = mol("CO");
    let (atoms, bonds, attach) = extract_subgraph(&m, &[1]);
    let def = FloatingDef {
        atoms,
        bonds,
        attachment: attach,
        stereo: Vec::new(),
    };
    let (_smiles, star_idx, attach_idx) = build_base_smiles("CO", &[def], 2);
    assert_eq!(star_idx, vec![2], "the star follows the scaffold");
    assert_eq!(attach_idx, vec![3], "and the attachment follows the star");
}

#[test]
fn two_defs_skip_past_each_fragments_star_and_atoms() {
    let m = mol("CO");
    let (atoms, bonds, attach) = extract_subgraph(&m, &[1]);
    let one = FloatingDef {
        atoms,
        bonds,
        attachment: attach,
        stereo: Vec::new(),
    };
    let two = one.clone();
    let (_smiles, star_idx, attach_idx) = build_base_smiles("C", &[one, two], 1);
    assert_eq!(
        star_idx,
        vec![1, 3],
        "each def consumes a star and its atoms"
    );
    assert_eq!(
        attach_idx,
        vec![2, 4],
        "and the attachment is the atom just after each star"
    );
}

#[test]
fn an_empty_group_is_an_error_and_not_a_panic() {
    let err =
        build_positional_with_options(&[], false).expect_err("there is nothing to build from");
    assert!(
        err.to_string().contains("group is empty"),
        "the error says which precondition failed: {err}"
    );
}

#[test]
fn reorder_and_write_fragment_handle_empty_and_out_of_range_attachment() {
    let empty_def = FloatingDef {
        atoms: Vec::new(),
        bonds: Vec::new(),
        attachment: 0,
        stereo: Vec::new(),
    };
    assert_eq!(
        fragment_smiles(&empty_def),
        "[*]",
        "empty fragment writes a bare star without panicking"
    );
    let (a, b, att) = reorder_attachment_first(Vec::new(), Vec::new(), 2);
    assert_eq!(a.len(), 0);
    assert_eq!(b.len(), 0);
    assert_eq!(att, 2);

    let m = mol("CCO");
    let (atoms, bonds, _) = extract_subgraph(&m, &[1, 2]);
    let oob_def = FloatingDef {
        atoms: atoms.clone(),
        bonds: bonds.clone(),
        attachment: 99,
        stereo: Vec::new(),
    };
    assert_eq!(
        fragment_smiles(&oob_def),
        "[*]CO",
        "out-of-range attachment still writes safely without panicking"
    );
    let (a2, b2, att2) = reorder_attachment_first(atoms, bonds, 99);
    assert_eq!(a2.len(), 2);
    assert_eq!(b2.len(), 1);
    assert_eq!(att2, 99);
}

#[test]
fn fragment_smiles_remaps_nonzero_in_range_attachment() {
    let m = mol("CCO");
    let (atoms, bonds, _) = extract_subgraph(&m, &[1, 2]);
    let def = FloatingDef {
        atoms,
        bonds,
        attachment: 1,
        stereo: Vec::new(),
    };
    assert_eq!(
        fragment_smiles(&def),
        "[*]OC",
        "attachment index 1 (oxygen) is placed first before carbon"
    );
}
