// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Validation test confirming single-parse `inspect_and_score_smiles` matches separate calls bit-for-bit.

use crate::motifs::inspect_smiles;
use crate::np_probability::{inspect_and_score_smiles, score_smiles};

#[test]
fn inspect_and_score_smiles_matches_separate_calls_zero_ulp() -> Result<(), String> {
    let ertl = super::np_score::load_checked_in_model();
    let cases = [
        "CN1C=NC2=C1C(=O)N(C(=O)N2C)C",
        "CN1C=NC2=C1C(=O)N(C(=O)N2C)C.Cl.O",
        "C[C@]12CC[C@H]3[C@@H](CC=C4C[C@@H](O)CC[C@@]43C)[C@@H]1CC[C@@H]2[C@H](C)CCCC(C)C",
        "O=c1cc(-c2ccc(O)cc2)oc2cc(O)cc(O)c12",
        "Cc1ccc(NC(=O)c2ccc(CN3CCN(C)CC3)cc2)cc1Nc1nccc(-c2cccnc2)n1",
    ];
    for smi in cases {
        let (insp_combined, np_combined, prob_combined) =
            inspect_and_score_smiles(&ertl, smi).map_err(|e| format!("{smi}: {e}"))?;
        let insp_sep = inspect_smiles(smi)?;
        let (np_sep, prob_sep) = score_smiles(&ertl, smi).map_err(|e| format!("{smi}: {e}"))?;
        assert_eq!(
            insp_combined, insp_sep,
            "motif inspection diverged on {smi}"
        );
        assert_eq!(
            np_combined.score.to_bits(),
            np_sep.score.to_bits(),
            "NP score bit mismatch on {smi}"
        );
        assert_eq!(
            np_combined.confidence.to_bits(),
            np_sep.confidence.to_bits(),
            "NP confidence bit mismatch on {smi}"
        );
        assert_eq!(
            prob_combined.to_bits(),
            prob_sep.to_bits(),
            "NP probability bit mismatch on {smi}"
        );
    }
    Ok(())
}

#[test]
fn explicit_hydrogens_and_invalid_smiles_paths() -> Result<(), String> {
    let ertl = super::np_score::load_checked_in_model();
    let (insp, np, prob) =
        inspect_and_score_smiles(&ertl, "[H]C([H])([H])O").map_err(|e| format!("{e}"))?;
    let (np_imp, prob_imp) = score_smiles(&ertl, "CO").map_err(|e| format!("{e}"))?;
    assert_eq!(
        np.score.to_bits(),
        np_imp.score.to_bits(),
        "explicit-H methanol matches implicit-H score"
    );
    assert_eq!(
        prob.to_bits(),
        prob_imp.to_bits(),
        "explicit-H methanol matches implicit-H probability"
    );
    assert!(
        !insp.highlight.atoms.is_empty(),
        "methanol motif inspection non-empty"
    );
    assert!(
        inspect_and_score_smiles(&ertl, "not-a-smiles!!!").is_err(),
        "invalid SMILES must return Err"
    );
    Ok(())
}
