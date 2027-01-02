// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Byte-exact equivalence of MolFlags-gated structure keys against the unconditional reference.

use chematic::chem::hydrogen::remove_hydrogens;
use chematic::chem::standardize::{
    largest_fragment, neutralize_charges, remove_isotopes, remove_stereo,
};
use chematic::core::{Molecule, MoleculeBuilder};
use chematic::smiles::canonical_smiles;

use crate::{
    StructureKeys, connectivity_structure_key_from_isomeric, isomeric_structure_key,
    parse_smiles_safe, structure_keys,
};

fn reference_structure_keys(molecule: &Molecule) -> StructureKeys {
    let mut mol = remove_isotopes(&largest_fragment(&remove_hydrogens(molecule)));
    chematic::perception::aromatize(&mut mol);
    let isomeric = canonical_smiles(&mol);
    let mut stripped = neutralize_charges(&remove_stereo(&mol));
    chematic::perception::aromatize(&mut stripped);
    StructureKeys {
        isomeric,
        connectivity: canonical_smiles(&stripped),
    }
}

#[test]
fn optimized_structure_keys_match_unconditional_reference_byte_for_byte() -> Result<(), String> {
    let cases = [
        "CCO",
        "CCCCCCCCCCCCCCCC(=O)O",
        "CCCCCCCCCCCCCCCC(=O)[O-].[Na+]",
        "C[C@H](O)C(=O)O",
        "C/C=C/C",
        "C/C=C\\C",
        "[13CH3]CC(=O)O",
        "[2H]C([2H])([2H])O",
        "[CH3:1]CC",
        "NCC(=O)O",
        "[NH3+]CC(=O)[O-]",
        "C[N+](C)(C)CCO.[Cl-]",
        "c1ccccc1",
        "C1=CC=CC=C1",
        "c1ccc2[nH]ccc2c1",
        "C1=CC2=C(C=C1)NC=C2",
        "CN1C=NC2=C1C(=O)N(C(=O)N2C)C",
        "CN1C=NC2=C1C(=O)N(C(=O)N2C)C.O.Cl",
    ];
    for smi in cases {
        let mol = parse_smiles_safe(smi).map_err(|e| format!("{smi}: {e}"))?;
        let want = reference_structure_keys(&mol);
        let got = structure_keys(&mol).ok_or_else(|| format!("{smi}: missing keys"))?;
        assert_eq!(got, want, "structure_keys mismatch for {smi}");
        let iso = isomeric_structure_key(&mol).ok_or_else(|| format!("{smi}: missing iso"))?;
        assert_eq!(
            iso, want.isomeric,
            "isomeric_structure_key mismatch for {smi}"
        );
        let conn = connectivity_structure_key_from_isomeric(&mol, &iso)
            .ok_or_else(|| format!("{smi}: missing conn"))?;
        assert_eq!(
            conn, want.connectivity,
            "connectivity_structure_key_from_isomeric mismatch for {smi}"
        );
    }
    Ok(())
}

#[test]
fn kekule_and_aromatic_forms_produce_identical_keys() -> Result<(), String> {
    let pairs = [
        ("c1ccccc1", "C1=CC=CC=C1"),
        ("c1ccc2[nH]ccc2c1", "C1=CC2=C(C=C1)NC=C2"),
        ("OC(=O)CCCCCCCCCCCCCCC", "CCCCCCCCCCCCCCCC(=O)O"),
    ];
    for (a, b) in pairs {
        let ka = structure_keys(&parse_smiles_safe(a).map_err(|e| e.to_string())?);
        let kb = structure_keys(&parse_smiles_safe(b).map_err(|e| e.to_string())?);
        assert_eq!(ka, kb, "keys must match for equivalent forms {a} vs {b}");
    }
    Ok(())
}

#[test]
fn empty_single_atom_and_rgroup_molecules() -> Result<(), String> {
    let empty = MoleculeBuilder::new().build();
    assert!(
        structure_keys(&empty).is_none(),
        "empty molecule yields no structure_keys"
    );
    assert!(
        isomeric_structure_key(&empty).is_none(),
        "empty molecule yields no isomeric key"
    );
    assert!(
        connectivity_structure_key_from_isomeric(&empty, "").is_none(),
        "empty molecule yields no connectivity key"
    );
    let methane = parse_smiles_safe("C").map_err(|e| e.to_string())?;
    assert_eq!(
        isomeric_structure_key(&methane).as_deref(),
        Some("C"),
        "single-atom molecule yields C"
    );
    assert_eq!(
        structure_keys(&methane).map(|k| k.isomeric),
        Some("C".to_string()),
        "single-atom structure_keys yields C"
    );
    let dummy = parse_smiles_safe("[1*]CC").map_err(|e| e.to_string())?;
    let want = reference_structure_keys(&dummy);
    let got = structure_keys(&dummy).ok_or("dummy key missing")?;
    assert_eq!(got, want, "dummy/isotope molecule matches reference");
    Ok(())
}
