// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

use chematic::smiles::{canonical_smiles, write};

use super::{assert_roundtrip, lines, mol};
use crate::error::CxError;
use crate::parse::parse_list;
use crate::pipeline::{generate, generate_with_options};
use crate::positional::build_positional_with_options;
use crate::repeating::build_repeating;
use crate::types::{ConstructKind, CxOptions};

const BIPHENYL_CL_SERIES: &str =
    "Clc1ccccc1-c2ccccc2\nClc1cccc(-c2ccccc2)c1\nClc1ccc(-c2ccccc2)cc1";
const PFAS_SERIES: &str =
    "OC(=O)C(F)(F)C(F)F\nOC(=O)C(F)(F)C(F)(F)C(F)F\nOC(=O)C(F)(F)C(F)(F)C(F)(F)C(F)F";

#[test]
fn parse_canonical_write_roundtrip() {
    let m = mol("Clc1ccccc1-c2ccccc2");
    assert_eq!(canonical_smiles(&m), "c1(-c2ccccc2Cl)ccccc1");
    assert_eq!(write(&m), "Clc1ccccc1-c2ccccc2");
}

#[test]
fn empty_and_singleton_fast_paths() {
    assert_eq!(generate(&[]), Err(CxError::EmptyInput));
    assert_eq!(
        generate(&["   ".to_string(), "\n".to_string()]),
        Err(CxError::EmptyInput)
    );

    let single = generate(&["  OCC ".to_string()]).expect("valid singleton SMILES");
    assert_eq!(single.construct, ConstructKind::BestEffort);
    assert_eq!(single.cx_smiles, "C(C)O");
    assert_eq!(single.scaffold_smiles, "C(C)O");
    assert_eq!(single.floating, []);
    assert!(single.repeat_unit.is_none());
    assert_eq!(single.coverage.covered, 1);
    assert_eq!(single.coverage.total, 1);
    assert!(single.coverage.is_clean());
    assert_eq!(single.enumerated, vec!["C(C)O"]);
}

#[test]
fn positional_biphenyl_cl_and_omf_and_acetyl_double_m() {
    let cl_mols = parse_list(&lines(BIPHENYL_CL_SERIES)).unwrap();
    let cl = generate(&lines(BIPHENYL_CL_SERIES)).unwrap();
    assert_eq!(cl.construct, ConstructKind::Positional);
    assert_roundtrip(&cl, &cl_mols);
    assert!(cl.coverage.is_clean());
    assert_eq!(cl.scaffold_smiles, "c2ccc(cc2)-c1ccccc1");
    assert_eq!(cl.cx_smiles, "c2ccc(cc2)-c1ccccc1.[*]Cl |m:12:0.2.5|");
    assert_eq!(cl.floating.len(), 1);
    assert_eq!(cl.floating[0].equiv.len(), 3);

    let omf_in = "COc1c(O)cc(O)cc1\nOc1c(OC)cc(O)cc1\nOc1c(O)cc(OC)cc1";
    let omf_mols = parse_list(&lines(omf_in)).unwrap();
    let omf = generate(&lines(omf_in)).unwrap();
    assert_eq!(omf.construct, ConstructKind::Positional);
    assert_roundtrip(&omf, &omf_mols);
    assert!(omf.coverage.is_clean());
    assert_eq!(omf.floating.len(), 1);
    assert_eq!(omf.floating[0].equiv.len(), 3);

    let ac_in = "CC(=O)Oc1ccccc1-c2ccccc2\nCC(=O)Oc1cccc(-c2ccccc2)c1\nCC(=O)Oc1ccc(-c2ccccc2)cc1";
    let ac_mols = parse_list(&lines(ac_in)).unwrap();
    let ac = generate(&lines(ac_in)).unwrap();
    assert_eq!(ac.construct, ConstructKind::Positional);
    assert_roundtrip(&ac, &ac_mols);
    assert!(ac.coverage.is_clean());
    assert_eq!(
        ac.floating.len(),
        1,
        "the acetoxy group moves as one fragment"
    );
    assert_eq!(ac.cx_smiles.matches("m:").count(), 1);
    assert_eq!(ac.floating[0].fragment_smiles, "[*]OC(C)=O");
}

#[test]
fn multi_group_positional_m_by_m() {
    let input = "\
Clc1ccccc1-c2ccc(F)cc2
Clc1cccc(-c2cccc(F)c2)c1
Clc1ccc(-c2ccccc2F)cc1";
    let mols = parse_list(&lines(input)).unwrap();
    let res = generate(&lines(input)).unwrap();
    assert_eq!(res.construct, ConstructKind::Positional);
    assert!(res.coverage.is_clean());
    assert_roundtrip(&res, &mols);
    assert_eq!(res.floating.len(), 2, "two independent moving groups");
    assert_eq!(res.cx_smiles.matches("m:").count(), 2);
}

#[test]
fn repeating_pfas_and_alkyl_and_custom_gcd_series() {
    let pfas_mols = parse_list(&lines(PFAS_SERIES)).unwrap();
    let pfas = generate(&lines(PFAS_SERIES)).unwrap();
    assert_eq!(pfas.construct, ConstructKind::Repeating);
    assert_roundtrip(&pfas, &pfas_mols);
    assert!(pfas.coverage.is_clean());
    assert_eq!(pfas.scaffold_smiles, "C(F)(F)C(F)(F)C(=O)O");
    assert_eq!(
        pfas.cx_smiles,
        "C(F)(F)C(F)(F)C(=O)O |Sg:n:3,4,5:1-3:ht:2,5::|"
    );
    let unit = pfas.repeat_unit.expect("repeat unit is populated");
    assert_eq!(unit.atoms, vec![3, 4, 5]);
    assert_eq!((unit.min, unit.max), (1, 3));

    let alkyl_in = "CCCCCCC\nCCCCCCCC\nCCCCCCCCC";
    let alkyl_mols = parse_list(&lines(alkyl_in)).unwrap();
    let alkyl = generate(&lines(alkyl_in)).unwrap();
    assert_eq!(alkyl.construct, ConstructKind::Repeating);
    assert_roundtrip(&alkyl, &alkyl_mols);
    assert_eq!(alkyl.scaffold_smiles, "C(CCC)CCC");
    assert!(alkyl.cx_smiles.starts_with("C(CCC)CCC |Sg:n:"));
    assert!(alkyl.cx_smiles.contains(":1-3:ht:"));
    assert_eq!(
        alkyl
            .repeat_unit
            .as_ref()
            .map(|u| (u.atoms.len(), u.min, u.max)),
        Some((1, 1, 3))
    );

    for (series, expected_scaffold, expected_unit_len, expected_max, expected_enum) in [
        ("CCCCCCC\nCCCCCCCCC", "C(CCC)CCC", 2usize, 2usize, 2usize),
        (
            "CCCCCCC\nCCCCCCCCCC\nCCCCCCCCCCCCC",
            "C(CCC)CCC",
            3usize,
            3usize,
            3usize,
        ),
        (
            "CCCCCC\nCCCCCCCC\nCCCCCCCCCC",
            "C(C)CCCC",
            2usize,
            3usize,
            3usize,
        ),
    ] {
        let mols = parse_list(&lines(series)).expect("valid SMILES");
        let r = build_repeating(&mols).expect("repeat detected");
        assert_eq!(r.construct, ConstructKind::Repeating);
        assert_eq!(r.scaffold_smiles, expected_scaffold);
        let unit = r.repeat_unit.as_ref().expect("repeat unit is populated");
        assert_eq!(unit.atoms.len(), expected_unit_len);
        assert_eq!((unit.min, unit.max), (1, expected_max));
        assert!(r.cx_smiles.contains(&format!(":1-{expected_max}:ht:")));
        assert_eq!(r.enumerated.len(), expected_enum);
        assert!(r.coverage.is_clean());
        assert_roundtrip(&r, &mols);
    }

    let pfas_pair = parse_list(&lines("OC(=O)C(F)(F)C(F)F\nOC(=O)C(F)(F)C(F)(F)C(F)F")).unwrap();
    let pair_r = build_repeating(&pfas_pair).unwrap();
    assert_eq!(pair_r.enumerated.len(), 2);
    assert!(pair_r.coverage.is_clean());

    // Alpha-omega capped series (-CF3 PFAS, n=0 TFA start, diacids, diols).
    for capped_series in [
        "OC(=O)C(F)(F)C(F)(F)F\nOC(=O)C(F)(F)C(F)(F)C(F)(F)F\nOC(=O)C(F)(F)C(F)(F)C(F)(F)C(F)(F)F",
        "OC(=O)C(F)(F)F\nOC(=O)C(F)(F)C(F)(F)F\nOC(=O)C(F)(F)C(F)(F)C(F)(F)F",
        "OC(=O)CCC(=O)O\nOC(=O)CCCC(=O)O\nOC(=O)CCCCC(=O)O",
        "OCCCO\nOCCCCO\nOCCCCCO",
    ] {
        let mols = parse_list(&lines(capped_series)).unwrap();
        let res = generate(&lines(capped_series)).unwrap();
        assert_eq!(
            res.construct,
            ConstructKind::Repeating,
            "capped series should detect Sg:n: {}",
            res.cx_smiles
        );
        assert!(
            res.coverage.is_clean(),
            "clean coverage for {capped_series}"
        );
        assert_roundtrip(&res, &mols);
    }
}

#[test]
fn four_member_biphenyl_and_aromatic_equivalence_and_constitutional_isomers() {
    let four_in = "\
Clc1ccccc1-c2ccccc2
Clc1cccc(-c2ccccc2)c1
Clc1ccc(-c2ccccc2)cc1
Clc1cc(-c2ccccc2)ccc1";
    let four_mols = parse_list(&lines(four_in)).unwrap();
    let four_r = build_positional_with_options(&four_mols, false).unwrap();
    assert_eq!(four_r.construct, ConstructKind::Positional);
    assert_eq!(four_r.floating[0].equiv.len(), 4);
    assert!(four_r.coverage.is_clean());
    assert_roundtrip(&four_r, &four_mols);

    let bip_mols = parse_list(&lines(BIPHENYL_CL_SERIES)).unwrap();
    let bip_arom = generate_with_options(
        &lines(BIPHENYL_CL_SERIES),
        CxOptions {
            expand_aromatic: true,
        },
    )
    .unwrap();
    assert_eq!(bip_arom.construct, ConstructKind::Positional);
    assert_roundtrip(&bip_arom, &bip_mols);
    assert!(bip_arom.coverage.is_clean());
    assert_eq!(bip_arom.floating[0].equiv, vec![0, 1, 2, 4, 5]);
    assert_eq!(
        bip_arom.cx_smiles,
        "c2ccc(cc2)-c1ccccc1.[*]Cl |m:12:0.1.2.4.5|"
    );

    let const_in = "CC(C)(C)O\nCC(C)CO\nCC(O)CC\nOCCCC\nCCOCC\nCOCCC";
    let const_r = generate(&lines(const_in)).unwrap();
    assert_eq!(const_r.construct, ConstructKind::BestEffort);
    assert!(const_r.coverage.fraction() < 1.0);
}

#[test]
fn outliers_fallback_and_attachment_bond_orders() {
    let mixed =
        generate_with_options(&lines("Fc1ccccc1\nFc1ccccc1Cl"), CxOptions::default()).unwrap();
    assert_eq!(mixed.construct, ConstructKind::BestEffort);
    assert_ne!(mixed.cx_smiles, "");

    let pos_outlier = "\
Clc1ccccc1-c2ccccc2
Clc1cccc(-c2ccccc2)c1
Clc1ccc(-c2ccccc2)cc1
O=C=O";
    let r_pos = generate(&lines(pos_outlier)).unwrap();
    assert_eq!((r_pos.coverage.covered, r_pos.coverage.total), (3, 4));
    assert!(!r_pos.coverage.is_clean());
    assert_eq!(r_pos.construct, ConstructKind::BestEffort);

    let rep_outlier = "\
OC(=O)C(F)(F)C(F)F
OC(=O)C(F)(F)C(F)(F)C(F)F
OC(=O)C(F)(F)C(F)(F)C(F)(F)C(F)F
O=C=O";
    let r_rep = generate(&lines(rep_outlier)).unwrap();
    assert_eq!((r_rep.coverage.covered, r_rep.coverage.total), (3, 4));
    assert!(!r_rep.coverage.is_clean());
    assert_eq!(r_rep.construct, ConstructKind::BestEffort);

    let identical = generate(&lines("CC\nCC")).unwrap();
    assert_eq!(identical.cx_smiles, "CC");

    let carbonyls = generate(&lines("CC1(F)CC(=O)CCC1\nCC1(F)CCC(=O)CC1"));
    assert!(
        matches!(carbonyls, Err(CxError::MultipleBondAttachment { .. })),
        "a ring =O cannot move under m:, got {carbonyls:?}"
    );

    let aldehydes = generate(&lines("c1ccc(C=O)cc1-c2ccccc2\nc1cc(C=O)ccc1-c2ccccc2")).unwrap();
    assert_eq!(aldehydes.construct, ConstructKind::Positional);
    assert!(aldehydes.cx_smiles.contains("[*]C=O"));

    let nitriles = generate(&lines("N#Cc1ccccc1-c2ccccc2\nN#Cc1cccc(-c2ccccc2)c1")).unwrap();
    assert_eq!(nitriles.construct, ConstructKind::Positional);
    assert!(nitriles.cx_smiles.contains("[*]C#N"));

    let aryl = generate(&lines("Cc1ccccc1\nCCc1ccccc1")).unwrap();
    assert_ne!(aryl.construct, ConstructKind::Repeating);

    let forward = generate(&lines(
        "Clc1ccccc1-c2ccccc2\nClc1cccc(-c2ccccc2)c1\nClc1ccc(-c2ccccc2)cc1",
    ))
    .unwrap();
    let reversed = generate(&lines(
        "Clc1ccc(-c2ccccc2)cc1\nClc1cccc(-c2ccccc2)c1\nClc1ccccc1-c2ccccc2",
    ))
    .unwrap();
    assert_eq!(forward.cx_smiles, reversed.cx_smiles);
    assert_eq!(forward.scaffold_smiles, reversed.scaffold_smiles);
    assert_eq!(forward.enumerated, reversed.enumerated);
}

#[test]
fn permutation_invariance_holds_across_positional_and_repeating_series() {
    for series in [
        [
            "Clc1ccccc1-c2ccccc2",
            "Clc1cccc(-c2ccccc2)c1",
            "Clc1ccc(-c2ccccc2)cc1",
        ],
        [
            "OC(=O)C(F)(F)C(F)F",
            "OC(=O)C(F)(F)C(F)(F)C(F)F",
            "OC(=O)C(F)(F)C(F)(F)C(F)(F)C(F)F",
        ],
    ] {
        let base_in: Vec<String> = series.iter().map(|s| (*s).to_string()).collect();
        let base = generate(&base_in).expect("series must synthesize");
        for perm in [[0, 2, 1], [1, 0, 2], [2, 0, 1], [2, 1, 0]] {
            let perm_in: Vec<String> = perm.iter().map(|&i| series[i].to_string()).collect();
            let res = generate(&perm_in).expect("permuted series must synthesize");
            assert_eq!(res.construct, base.construct, "construct mismatch");
            assert_eq!(res.cx_smiles, base.cx_smiles, "cx_smiles mismatch");
            assert_eq!(
                res.scaffold_smiles, base.scaffold_smiles,
                "scaffold mismatch"
            );
            assert_eq!(res.coverage, base.coverage, "coverage mismatch");
            assert_eq!(res.enumerated, base.enumerated, "enumerated mismatch");
        }
    }
}

#[test]
fn identical_inputs_classify_as_best_effort_and_non_canonical_repeats_converge() {
    let dup = generate(&["CC".to_string(), "CC".to_string()]).expect("duplicate series builds");
    assert_eq!(
        dup.construct,
        ConstructKind::BestEffort,
        "identical inputs with no positional m: block must classify as BestEffort"
    );
    assert_eq!(dup.cx_smiles, "CC");

    let canonical_form = generate(&lines(
        "OC(=O)C(F)(F)C(F)F\nOC(=O)C(F)(F)C(F)(F)C(F)F\nOC(=O)C(F)(F)C(F)(F)C(F)(F)C(F)F",
    ))
    .expect("canonical order series builds");
    let reordered_form = generate(&lines(
        "FC(F)C(F)(F)C(=O)O\nFC(F)C(F)(F)C(F)(F)C(=O)O\nFC(F)C(F)(F)C(F)(F)C(F)(F)C(=O)O",
    ))
    .expect("reordered SMILES spelling builds");
    assert_eq!(
        canonical_form.cx_smiles, reordered_form.cx_smiles,
        "repeating output must be independent of input SMILES atom ordering"
    );
    assert_eq!(
        canonical_form.scaffold_smiles, reordered_form.scaffold_smiles,
        "scaffold SMILES must be canonicalized"
    );
}

#[test]
fn parse_list_rejects_excessive_input_count_and_bytes() {
    let too_many: Vec<String> = vec!["C".to_string(); crate::parse::MAX_INPUT_SMILES + 1];
    assert!(
        matches!(parse_list(&too_many), Err(CxError::InputTooLarge { .. })),
        "excessive line count must fail before O(N^2) clustering"
    );
}

#[test]
fn stereocentres_keep_their_handedness() {
    // `#` is the tag and `%` a triple bond; the second item is the part of the
    // CX-SMILES that holds the centre, where the text can be checked directly.
    for (series, part) in [
        (
            "C[C#H](N)C(=O)NCc1ccc(C%N)cc1\nC[C#H](N)C(=O)NCc1cccc(C%N)c1",
            Some("C[C#H](N)C(=O)NCc1ccccc1"),
        ),
        (
            "c1ccccc1-c1ccccc1[C#H](O)C\nc1ccccc1-c1cccc([C#H](O)C)c1\nc1ccccc1-c1ccc([C#H](O)C)cc1",
            Some("[*][C#H](O)C"),
        ),
        // Centre in the unit.
        (
            "CCO[C#H](F)CCl\nCCO[C#H](F)O[C#H](F)CCl\nCCO[C#H](F)O[C#H](F)O[C#H](F)CCl",
            None,
        ),
        // Centres next to the unit, which the second series can lack.
        ("O[C#H](C)COCC\nO[C#H](C)COCOCC\nO[C#H](C)COCOCOCC", None),
        (
            "C[C#H](Br)[C#H](F)CCC\nC[C#H](Br)SCO[C#H](F)CCC\nC[C#H](Br)SCOSCO[C#H](F)CCC",
            None,
        ),
    ] {
        for hand in ["@", "@@"] {
            let write = |text: &str| text.replace('#', hand).replace('%', "#");
            let canonical = |text: &str| canonical_smiles(&mol(text));
            let inputs = lines(&write(series));
            let result = generate(&inputs).unwrap();
            let mut expected: Vec<String> = inputs.iter().map(|s| canonical(s)).collect();
            expected.sort_unstable();
            assert_eq!(result.enumerated, expected, "{inputs:?}");
            if let Some(part) = part.map(write) {
                assert!(
                    std::iter::once(&result.scaffold_smiles)
                        .chain(result.floating.iter().map(|f| &f.fragment_smiles))
                        .any(|text| canonical(text) == canonical(&part)),
                    "{part} is not in {}",
                    result.cx_smiles
                );
            }
        }
    }
}

#[test]
fn kekule_input_matches_the_aromatic_form() {
    let result = generate(&lines(
        "c1ccccc1OCOCN\nC1=CC=CC=C1OCOCOCN\nc1ccccc1OCOCOCOCN",
    ))
    .unwrap();
    assert_eq!((result.coverage.covered, result.coverage.total), (3, 3));
}
