// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

use std::collections::HashMap;

use crate::LipidFamily;
use crate::chemical_class::prefilter::MoleculeSummary;
use crate::lipids::classify::{
    classify_acyclic_molecule_with_summary, classify_formula_map, formula_counts,
};

fn classify_smiles(smiles: &str) -> Option<crate::LipidClassification> {
    let mut block = crate::parser::block::SpectrumBlock::new(1);
    block.psm_smiles = Some(smiles.to_string());
    block.classify_and_match(crate::lmsd_classes());
    block.classification
}

fn classify_formula(formula: &str) -> Option<LipidFamily> {
    let trimmed = formula.trim();
    if trimmed.is_empty() {
        return None;
    }
    let map = chematic::chem::parse_formula(trimmed).ok()?;
    classify_formula_map(&map)
}

fn class_of(smiles: &str) -> Option<LipidFamily> {
    classify_smiles(smiles).map(|c| c.family)
}

#[test]
fn acyclic_lipids_are_recognized() {
    assert_eq!(
        class_of("CCCCCCCCCCCCCCCC(=O)O"),
        Some(LipidFamily::FattyAcyls)
    );
    assert_eq!(
        class_of("CCCC=CC=CC=CC=CC=CC(=O)O"),
        Some(LipidFamily::FattyAcyls)
    );
    assert_eq!(
        class_of("CCCCCCCCCCCCCCCC(=O)OCC(O)CO"),
        Some(LipidFamily::Glycerolipids)
    );
    assert_ne!(
        class_of("CCCCCCCCCCCCCCC(=O)OC"),
        Some(LipidFamily::Glycerolipids),
        "methyl palmitate is a fatty ester, not a glycerolipid"
    );
    assert_eq!(
        class_of("CCCCCCCCCCCCC=CC(C(CO)N)O"),
        Some(LipidFamily::Sphingolipids)
    );
    assert_eq!(
        class_of("CCCCCCCCCCCCCCC(=O)N[C@@H](CO)[C@H](O)/C=C/CCCCCCCCCCCCC"),
        Some(LipidFamily::Sphingolipids),
        "N-palmitoyl sphingosine is a ceramide"
    );
    assert_ne!(
        class_of("CCCCCCCCCCCCCCC(=O)N[C@H](CO)CCCCCCCCCC"),
        Some(LipidFamily::Sphingolipids),
        "an N-acyl amino alcohol without the 1,3-diol is not a sphingoid base"
    );
    assert_eq!(
        class_of("CCCCCCCCCCCCCCCC(=O)OCC(O)COP(=O)([O-])OCC[N+](C)(C)C"),
        Some(LipidFamily::Glycerophospholipids)
    );

    // Exercise every Q_* static pattern directly via classify_acyclic_molecule_with_summary.
    for (smi, expected) in [
        (
            "CCCCCCCCCCCCCCCC(=O)OCC(OC(=O)CCCCCCCCCCCCCCC)COC(=O)CCCCCCCCCCCCCCC",
            LipidFamily::Glycerolipids,
        ),
        (
            "CCCCCCCCCCCCCCCC(=O)OCC(OC(=O)CCCCCCCCCCCCCCC)CO",
            LipidFamily::Glycerolipids,
        ),
        (
            "CCCCCCCCCCCCCCCC(=O)OCC(O)COC(=O)CCCCCCCCCCCCCCC",
            LipidFamily::Glycerolipids,
        ),
        ("CCCCCCCCCCCCCCCC(=O)OCC(O)CO", LipidFamily::Glycerolipids),
        ("OCC(OC(=O)CCCCCCCCCCCCCCC)CO", LipidFamily::Glycerolipids),
        (
            "CCCCCCCCCCCCCCCC(=O)OCC(O)COP(=O)(O)O",
            LipidFamily::Glycerophospholipids,
        ),
        ("CCCCCCCCCCCCC=CC(C(CO)N)O", LipidFamily::Sphingolipids),
        ("CCCCCCCCCCCCCCCC(=O)O", LipidFamily::FattyAcyls),
    ] {
        let mol = chem_depict::parse_smiles_safe(smi).ok();
        let fam = mol.as_ref().and_then(|m| {
            let summary = MoleculeSummary::from_molecule(m);
            classify_acyclic_molecule_with_summary(m, &summary)
        });
        assert_eq!(fam, Some(expected), "failed broad acyclic check for {smi}");
    }
}

#[test]
fn cofactors_and_metabolites_are_rejected() {
    for smi in [
        "C(C1C(C(C(C(O1)O)O)O)O)O",
        "CN1C=NC2=C1C(=O)N(C)C(=O)N2C",
        "CC1C(C(C(O1)OP(=O)(O)O)OP(=O)(O)O)N2C=NC3=C2N=CN=C3N",
        "C[N+](C)(C)CCO",
        "CC1=C(C(=CC=C1)S(=O)(=O)O)C(=O)O",
        "CC(C)(COP(=O)(O)OP(=O)(O)OCC1C(C(C(O1)N2C=NC3=C(N=CN=C32)N)O)OP(=O)(O)O)C(C(=O)NCCC(=O)NCCS)O",
    ] {
        assert_eq!(class_of(smi), None, "expected non-lipid for {smi}");
    }
}

#[test]
fn formula_fallback_matches_and_rejects_boundaries() {
    assert_eq!(classify_formula("C16H32O2"), Some(LipidFamily::FattyAcyls));
    assert_eq!(classify_formula("C18H36O2"), Some(LipidFamily::FattyAcyls));
    assert_eq!(classify_formula("C7H14O2"), Some(LipidFamily::FattyAcyls));
    assert_eq!(classify_formula("C40H80O2"), Some(LipidFamily::FattyAcyls));
    assert_eq!(classify_formula("C6H12O2"), None);
    assert_eq!(classify_formula("O2"), None);
    assert_eq!(classify_formula("CH4"), None);
    assert_eq!(
        classify_formula("C20H38O8P"),
        Some(LipidFamily::Glycerophospholipids)
    );
    assert_eq!(
        classify_formula("C39H74O6"),
        Some(LipidFamily::Glycerolipids)
    );
    assert_eq!(classify_formula("C27H46O"), None);
    assert_eq!(classify_formula("C10H15N5O9P2"), None);
    assert_eq!(classify_formula("C21H36N7O16P3S"), None);
    assert_eq!(classify_formula("C6H12O6"), None);
    assert_eq!(classify_formula(""), None);
    assert_eq!(classify_formula("not a formula"), None);
    assert_eq!(classify_formula("C"), None);
    assert_eq!(classify_formula("XYZ123"), None);
}

#[test]
fn spectrum_formula_fallback_and_missing_annotations_work_as_expected()
-> Result<(), Box<dyn std::error::Error>> {
    let classes = crate::lmsd_classes();
    let mut from_none = crate::parser::block::SpectrumBlock::new(1);
    from_none.formula = Some("C16H32O2".to_string());
    from_none.classify_and_match(classes);
    let cls = from_none
        .classification
        .as_ref()
        .ok_or("missing formula classification")?;
    assert_eq!(cls.family, LipidFamily::FattyAcyls);
    assert!(!cls.derived_from_smiles);

    let mut from_blank = crate::parser::block::SpectrumBlock::new(2);
    from_blank.psm_smiles = Some("  ".to_string());
    from_blank.formula = Some("C16H32O2".to_string());
    from_blank.classify_and_match(classes);
    assert_eq!(
        from_blank.classification.as_ref().map(|c| c.family),
        Some(LipidFamily::FattyAcyls)
    );

    let mut neither = crate::parser::block::SpectrumBlock::new(3);
    neither.classify_and_match(classes);
    assert!(neither.classification.is_none());

    let mut map = HashMap::from([
        ("C".to_string(), 10),
        ("F".to_string(), 1),
        ("Cl".to_string(), 2),
        ("Br".to_string(), 1),
        ("I".to_string(), 1),
        ("Fe".to_string(), 1),
    ]);
    let hal = formula_counts(&map);
    assert_eq!(
        (hal.carbon, hal.halogens, hal.oxygen, hal.other_elements),
        (10, 5, 0, 1),
        "halogens and non-organic elements counted accurately"
    );
    map.clear();
    assert_eq!(formula_counts(&map).carbon, 0);

    // Non-lipid aromatic acid must not fall back to FORMULA= when valid SMILES matched 0 classes.
    let mut benzoic = crate::parser::block::SpectrumBlock::new(1);
    benzoic.psm_smiles = Some("c1ccccc1C(=O)O".to_string());
    benzoic.formula = Some("C7H6O2".to_string());
    benzoic.classify_and_match(crate::lmsd_classes());
    assert!(!benzoic.is_lipid());
    assert!(benzoic.classification.is_none());

    // Double-bond equivalents include phosphorus: C20H38O8P -> 20 - 19 + 0.5 + 1 = 2.5
    let gp = formula_counts(&HashMap::from([
        ("C".to_string(), 20),
        ("H".to_string(), 38),
        ("O".to_string(), 8),
        ("P".to_string(), 1),
    ]));
    assert!((gp.double_bond_equivalent() - 2.5).abs() < 1e-12);
    assert_eq!(classify_formula("C7H6O2"), None);
    Ok(())
}

#[test]
fn extreme_formula_counts_do_not_overflow() {
    let map = HashMap::from([
        ("C".to_string(), u32::MAX),
        ("H".to_string(), u32::MAX),
        ("O".to_string(), u32::MAX),
        ("F".to_string(), u32::MAX),
        ("Cl".to_string(), u32::MAX),
    ]);
    let counts = formula_counts(&map);
    assert_eq!(counts.halogens, u32::MAX);
    assert_eq!(classify_formula_map(&map), None);
}

#[test]
fn lipid_family_and_class_match_set_invariants() {
    use crate::ClassMatchSet;
    for (rank, fam) in LipidFamily::ALL.iter().enumerate() {
        assert_eq!(fam.rank(), rank, "rank matches index");
        assert_eq!(fam.code().len(), 2, "two-letter family code");
        assert!(!fam.name().is_empty(), "non-empty display name");
        assert!(
            fam.category().contains(fam.code()),
            "category contains family code"
        );
        assert!(
            fam.fallback_code().contains(fam.code()),
            "fallback code contains family code"
        );
        assert_eq!(fam.palette().len(), 5, "five-shade palette");
    }

    assert!(ClassMatchSet::empty().is_empty(), "empty set is empty");
    assert_eq!(ClassMatchSet::empty().len(), 0, "empty set length is 0");
    assert_eq!(ClassMatchSet::all(0).len(), 0, "all(0) is empty");
    assert_eq!(ClassMatchSet::all(86).len(), 86, "all(86) sets 86 bits");
    assert_eq!(
        ClassMatchSet::all(200).len(),
        128,
        "all(200) clamps at 128 bits"
    );

    let mut mask = ClassMatchSet::empty();
    mask.insert(3);
    mask.insert(130);
    assert!(
        mask.contains(3) && !mask.contains(130),
        "out-of-range insert is ignored"
    );
    mask.toggle(3);
    assert!(!mask.contains(3), "toggle clears present bit");
    mask.toggle(5);
    assert!(mask.contains(5), "toggle sets absent bit");
    mask.remove(5);
    assert!(mask.is_empty(), "remove clears last bit");
    assert!(
        !ClassMatchSet::from_indices([1, 2]).intersects(ClassMatchSet::from_indices([3, 4])),
        "disjoint sets do not intersect"
    );
    assert!(
        ClassMatchSet::from_indices([1, 2]).intersects(ClassMatchSet::from_indices([2, 4])),
        "overlapping sets intersect"
    );
}

#[test]
fn complex_cyclic_and_n_free_glycerophospholipids_are_not_hijacked_to_fatty_acyls()
-> Result<(), Box<dyn std::error::Error>> {
    let classes = crate::lmsd_classes();
    let cases = [
        (
            "PI 16:0/18:1(9Z)",
            "[C@]([H])(OC(CCCCCCC/C=C\\CCCCCCCC)=O)(COP(=O)(O)O[C@H]1[C@H](O)[C@@H](O)[C@H](O)[C@@H](O)[C@H]1O)COC(CCCCCCCCCCCCCCC)=O",
            LipidFamily::Glycerophospholipids,
        ),
        // PAT16 (acyltrehalose) is not listed: its only matching rule, SL03,
        // was a degenerate evolved SMARTS and is disabled until a curated
        // acyltrehalose rule replaces it (see `DISABLED_CLASS_CODES`).
        (
            "Cholesterol",
            "CC(C)CCCC(C)C1CCC2C1(CCC3C2CC=C4C3(CCC(C4)O)C)C",
            LipidFamily::SterolLipids,
        ),
        (
            "Strongylosterol",
            "C1[C@]2(C)[C@@]3([H])CC[C@]4(C)[C@@]([H])([C@]([H])(C)CC[C@@H](CC)C(CC)=C)CC[C@@]4([H])[C@]3([H])CC=C2C[C@@H](O)C1",
            LipidFamily::SterolLipids,
        ),
        (
            "GlcCer(d18:1/16:0)",
            "CCCCCCCCCCCCCCC(=O)NC(CO[C@@H]1O[C@H](CO)[C@@H](O)[C@H](O)[C@H]1O)C(O)/C=C/CCCCCCCCCCCCC",
            LipidFamily::Sphingolipids,
        ),
        (
            "PA 16:0/16:0",
            "CCCCCCCCCCCCCCCC(=O)OCC(COP(=O)(O)O)OC(=O)CCCCCCCCCCCCCCC",
            LipidFamily::Glycerophospholipids,
        ),
        (
            "PG 12:0/13:0",
            "[C@](COP(=O)(O)OCC(O)CO)([H])(OC(CCCCCCCCCCCC)=O)COC(CCCCCCCCCCC)=O",
            LipidFamily::Glycerophospholipids,
        ),
        (
            "CL(1'-[18:0/18:0],3'-[16:0/20:0])",
            "P(OC[C@]([H])(OC(CCCCCCCCCCCCCCCCC)=O)COC(CCCCCCCCCCCCCCCCC)=O)(O)(OC[C@](O)([H])COP(OC[C@]([H])(OC(=O)CCCCCCCCCCCCCCCCCCC)COC(=O)CCCCCCCCCCCCCCC)(O)=O)=O",
            LipidFamily::Glycerophospholipids,
        ),
    ];

    for (label, smi, expected_family) in cases {
        let mut block = crate::parser::block::SpectrumBlock::new(1);
        block.title = Some(label.to_string());
        block.psm_smiles = Some(smi.to_string());
        block.classify_and_match(classes);
        let cls = block
            .classification
            .ok_or_else(|| format!("missing classification for {label}"))?;
        assert_eq!(
            cls.family, expected_family,
            "{label} classification hijacked to {:?}",
            cls.family
        );
        let tags = crate::export::class_tags_from_block(&block, classes);
        assert!(
            tags.category.contains(expected_family.code()),
            "{label} exported CATEGORY `{}` lacked {}",
            tags.category,
            expected_family.code()
        );
    }

    // Cholesteryl ester must match ST01 and never be hijacked into FattyAcyls (SL05 overlaps).
    let mut ce = crate::parser::block::SpectrumBlock::new(2);
    ce.psm_smiles = Some(
        "C(=C/C/C=C\\CC(OO)/C=C/C=C\\CCCCC)/CCCC(O[C@@H]1CC2=CC[C@@]3([H])[C@]4([H])CC[C@]([H])([C@]([H])(C)CCCC(C)C)[C@@]4(C)CC[C@]3([H])[C@@]2(C)CC1)=O"
            .to_string(),
    );
    ce.classify_and_match(classes);
    let ce_cls = ce.classification.ok_or("missing cholesteryl ester class")?;
    assert_ne!(
        ce_cls.family,
        LipidFamily::FattyAcyls,
        "cholesteryl ester must not be hijacked to FattyAcyls"
    );
    assert!(
        classes
            .iter()
            .any(|c| c.family == LipidFamily::SterolLipids && ce.class_matches().contains(c.index)),
        "cholesteryl ester must match at least one ST LMSD class"
    );
    Ok(())
}

#[test]
fn formula_fallback_rejects_heteroatom_and_metal_formulas() {
    for formula in ["C16H32O2Fe", "C16H32O2Si", "C16H32O2As"] {
        assert_eq!(
            classify_formula(formula),
            None,
            "formula {formula} containing metal/metalloid must not match FattyAcyls"
        );
    }
}

#[test]
fn acyclic_classifier_rejects_non_lipid_organophosphates_and_polyols() {
    for (smi, reason) in [
        (
            "CCCCCCCCCOP(=O)(O)O",
            "alkyl phosphate without glycerol backbone (P>=1, O>=4, C>=8) is not GP",
        ),
        (
            "CCCP(=O)(C)C",
            "short phosphine oxide (P>=1, O<4) is not GP",
        ),
        (
            "OCC(O)C(O)C(O)C",
            "polyol without ester/acid (O>=4) is not GL",
        ),
    ] {
        let mol = chem_depict::parse_smiles_safe(smi).ok();
        let fam = mol.as_ref().and_then(|m| {
            let summary = MoleculeSummary::from_molecule(m);
            classify_acyclic_molecule_with_summary(m, &summary)
        });
        assert_eq!(fam, None, "{reason}: got {fam:?} for {smi}");
    }
}
