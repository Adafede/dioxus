// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

use std::collections::HashSet;

use chematic::core::{Atom, AtomIdx, BondIdx, Element, MoleculeBuilder};
use chematic::depict::depict_svg_highlighted;

use crate::parse::{MAX_SMILES_LEN, panic_payload_message};
use crate::svg::{MAX_DEPICT_ATOMS, empty_svg, render_molecule_guarded, validate_svg_or};
use crate::{
    ChemParseError, empty_compact_svg, parse_smiles_safe, render_molecule_svg_compact,
    render_smiles_svg, render_smiles_svg_compact, render_smiles_svg_highlighted,
};

mod validation;

#[test]
fn parse_smiles_safe_handles_valid_empty_and_invalid_inputs() {
    assert!(
        parse_smiles_safe("  CCO  ").is_ok(),
        "trimmed valid SMILES should parse"
    );
    assert!(
        matches!(parse_smiles_safe("   "), Err(ChemParseError::Empty)),
        "blank SMILES should return Empty"
    );
    assert!(
        matches!(
            parse_smiles_safe("C1CC"),
            Err(ChemParseError::InvalidSmiles { .. })
        ),
        "unclosed ring should return InvalidSmiles"
    );
}

#[test]
fn valid_smiles_render_non_fallback_svg() -> Result<(), ChemParseError> {
    let ethanol_svg = render_smiles_svg("CCO");
    assert!(
        ethanol_svg.trim_start().starts_with("<svg"),
        "rendered SVG must start with <svg"
    );
    assert_ne!(
        ethanol_svg,
        empty_svg(),
        "valid SMILES should not return fallback"
    );

    let compact_svg = render_smiles_svg_compact("c1ccccc1");
    assert!(
        compact_svg.trim_start().starts_with("<svg"),
        "compact SVG must start with <svg"
    );
    assert_ne!(
        compact_svg,
        empty_compact_svg(),
        "valid compact SMILES should not return fallback"
    );

    let mol = parse_smiles_safe("CCO")?;
    assert_eq!(
        render_molecule_svg_compact(&mol),
        render_smiles_svg_compact("CCO"),
        "molecule and SMILES compact renderers must agree"
    );
    Ok(())
}

#[test]
fn invalid_smiles_and_highlighted_atoms_behave_safely() {
    assert_eq!(
        render_smiles_svg("not_a_smiles"),
        empty_svg(),
        "invalid SMILES should fall back to empty_svg"
    );
    assert_eq!(
        render_smiles_svg_compact(""),
        empty_compact_svg(),
        "empty compact SMILES should fall back to empty_compact_svg"
    );

    let highlighted = render_smiles_svg_highlighted("CCO", &[0, 1, 999]);
    assert!(
        highlighted.trim_start().starts_with("<svg"),
        "out-of-range highlight index must still yield valid SVG"
    );
    assert_ne!(
        highlighted,
        empty_svg(),
        "highlighted valid SMILES should render"
    );
}

#[test]
fn guards_reject_oversized_and_empty_inputs_and_check_svg_closing_tag() {
    let empty_mol = chematic::core::MoleculeBuilder::new().build();
    assert_eq!(render_molecule_svg_compact(&empty_mol), empty_compact_svg());
    assert!(
        empty_compact_svg().contains("width=\"80\" height=\"24\""),
        "empty_compact_svg must specify intrinsic width and height"
    );
    assert!(
        empty_compact_svg().contains("viewBox=\"0 0 80 24\""),
        "empty_compact_svg must specify viewBox"
    );

    let huge_smiles = "C".repeat(MAX_SMILES_LEN + 1);
    assert!(matches!(
        parse_smiles_safe(&huge_smiles),
        Err(ChemParseError::InvalidSmiles { .. })
    ));
    assert_eq!(render_smiles_svg(&huge_smiles), empty_svg());

    let over_atoms = "C".repeat(MAX_DEPICT_ATOMS + 1);
    assert_eq!(render_smiles_svg(&over_atoms), empty_svg());
    assert_eq!(render_smiles_svg_compact(&over_atoms), empty_compact_svg());
    assert!(render_smiles_svg("CCO").trim().ends_with("</svg>"));
}

#[test]
fn mutation_boundaries_and_fallback_helpers_hold() -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(panic_payload_message(&"str panic"), "str panic");
    assert_eq!(
        panic_payload_message(&String::from("owned panic")),
        "owned panic"
    );
    assert_eq!(panic_payload_message(&42_i32), "unknown panic payload");

    let exact_max = "(".repeat(MAX_SMILES_LEN);
    let Err(ChemParseError::InvalidSmiles { message, .. }) = parse_smiles_safe(&exact_max) else {
        return Err("expected InvalidSmiles at exact limit".into());
    };
    assert!(
        !message.contains("exceeds maximum"),
        "MAX_SMILES_LEN bytes must still reach parser: {message}"
    );
    let Err(ChemParseError::InvalidSmiles { message, .. }) =
        parse_smiles_safe(&"(".repeat(MAX_SMILES_LEN + 1))
    else {
        return Err("expected InvalidSmiles over limit".into());
    };
    assert!(
        message.contains("exceeds maximum"),
        "MAX_SMILES_LEN + 1 must fail pre-guard: {message}"
    );

    let fallback = empty_svg();
    assert!(
        fallback.trim_start().starts_with("<svg")
            && fallback.trim_end().ends_with("</svg>")
            && fallback.contains("width=\"220\" height=\"60\"")
            && fallback.contains("could not render"),
        "empty_svg must carry expected dimensions and fallback text: {fallback}"
    );
    assert_eq!(
        validate_svg_or(Ok("<svg>unclosed".to_string()), empty_compact_svg),
        empty_compact_svg()
    );
    assert_eq!(
        validate_svg_or(Ok("prefix</svg>".to_string()), empty_compact_svg),
        empty_compact_svg()
    );
    assert_eq!(
        validate_svg_or(Ok(" <svg></svg> ".to_string()), empty_compact_svg),
        " <svg></svg> "
    );

    let build_mol = |count: usize| {
        let mut builder = MoleculeBuilder::new();
        for _ in 0..count {
            builder.add_atom(Atom::new(Element::C));
        }
        builder.build()
    };
    let exact_mol = build_mol(MAX_DEPICT_ATOMS);
    assert_eq!(
        render_molecule_guarded(&exact_mol, empty_compact_svg, |_| "<svg></svg>".to_string()),
        "<svg></svg>"
    );
    let over_mol = build_mol(MAX_DEPICT_ATOMS + 1);
    assert_eq!(
        render_molecule_guarded(&over_mol, empty_compact_svg, |_| "<svg></svg>".to_string()),
        empty_compact_svg()
    );

    let cc = parse_smiles_safe("CC")?;
    let single_atom_highlight = render_smiles_svg_highlighted("CC", &[0]);
    let expected_no_bond_highlight = depict_svg_highlighted(
        &cc,
        &HashSet::from([AtomIdx(0)]),
        &HashSet::<BondIdx>::new(),
    );
    assert_eq!(
        single_atom_highlight, expected_no_bond_highlight,
        "single highlighted endpoint must not highlight incident C-C bond"
    );

    let cco = parse_smiles_safe("CCO")?;
    let pair_highlight = render_smiles_svg_highlighted("CCO", &[0, 1]);
    let c_c_bond = cco
        .bonds()
        .find(|(_, b)| {
            (b.atom1 == AtomIdx(0) && b.atom2 == AtomIdx(1))
                || (b.atom1 == AtomIdx(1) && b.atom2 == AtomIdx(0))
        })
        .map(|(idx, _)| idx)
        .ok_or("expected C-C bond")?;
    let expected_bond_highlight = depict_svg_highlighted(
        &cco,
        &HashSet::from([AtomIdx(0), AtomIdx(1)]),
        &HashSet::from([c_c_bond]),
    );
    assert_eq!(
        pair_highlight, expected_bond_highlight,
        "highlighting both endpoints must also highlight the connecting bond"
    );
    Ok(())
}

#[test]
fn structure_keys_are_invariant_to_spelling_and_split_stereo_from_connectivity()
-> Result<(), ChemParseError> {
    use crate::structure_keys;
    let keys = |s: &str| parse_smiles_safe(s).map(|m| structure_keys(&m));
    // Kekulé vs aromatic benzoic acid, explicit H, counter-ion, carboxylate.
    let reference = keys("OC(=O)c1ccccc1")?;
    assert!(reference.is_some());
    for spelling in [
        "C1=CC=CC=C1C(=O)O",
        "[H]OC(=O)c1ccccc1",
        "[O-]C(=O)c1ccccc1.[Na+]",
    ] {
        let other = keys(spelling)?;
        assert_eq!(
            other.as_ref().map(|k| &k.connectivity),
            reference.as_ref().map(|k| &k.connectivity),
            "{spelling}"
        );
    }
    let l_ala = keys("C[C@H](N)C(=O)O")?;
    let d_ala = keys("C[C@@H](N)C(=O)O")?;
    assert_ne!(
        l_ala.as_ref().map(|k| &k.isomeric),
        d_ala.as_ref().map(|k| &k.isomeric)
    );
    assert_eq!(
        l_ala.as_ref().map(|k| &k.connectivity),
        d_ala.as_ref().map(|k| &k.connectivity)
    );
    assert_eq!(
        keys("[13CH3]C(=O)O")?.map(|k| k.isomeric),
        keys("CC(=O)O")?.map(|k| k.isomeric)
    );
    Ok(())
}

#[test]
fn key_hash_is_fixed_fnv1a() {
    use crate::key_hash;
    assert_eq!(key_hash(""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(key_hash("a"), 0xaf63_dc4c_8601_ec8c);
    assert_ne!(key_hash("CCO"), key_hash("OCC"));
}
