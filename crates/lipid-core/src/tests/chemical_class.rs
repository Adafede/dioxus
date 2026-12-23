// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

use chem_depict::parse_smiles_safe;

use crate::{LipidFamily, lmsd_classes};

#[test]
fn lmsd_classes_cover_all_families_with_valid_palettes_in_order() {
    let classes = lmsd_classes();
    let mut seen = Vec::new();
    for c in classes {
        assert!(!c.name.is_empty() && !c.smarts.is_empty() && c.color.starts_with('#'));
        assert!(c.family.palette().contains(&c.color));
        if seen.last() != Some(&c.family) {
            assert!(!seen.contains(&c.family), "non-contiguous family order");
            seen.push(c.family);
        }
    }
    assert_eq!(seen, LipidFamily::ALL);
}

#[test]
fn all_86_lmsd_classes_compile_and_reject_non_lipid_decoys()
-> Result<(), Box<dyn std::error::Error>> {
    let classes = lmsd_classes();
    assert_eq!(classes.len(), 86, "Expected all 86 LMSD main classes");
    for (idx, class) in classes.iter().enumerate() {
        assert_eq!(class.index, idx);
        assert!(
            class.is_compiled(),
            "LMSD class {} failed to compile SMARTS: {}",
            class.name,
            class.smarts
        );
    }

    let decoys = [
        "CC1=C(C(=CC=C1)S(=O)(=O)O)C(=O)O",
        "C(C1C(C(C(C(O1)O)O)O)O)O",
        "CN1C=NC2=C1C(=O)N(C)C(=O)N2C",
        "CC1C(C(C(O1)OP(=O)(O)O)OP(=O)(O)O)N2C=NC3=C2N=CN=C3N",
        "C[N+](C)(C)CCO",
        "CCO",
        "CC(=O)O",
        "NCC(=O)O",
        "c1ccccc1C(=O)O",
        "OC(=O)CC(O)(CC(=O)O)C(=O)O",
        "NC(CO)C(=O)O",
        "NC(C(O)C)C(=O)O",
    ];
    for decoy_smiles in decoys {
        let mol = parse_smiles_safe(decoy_smiles)?;
        for class in classes {
            assert!(
                !class.matches(&mol),
                "Decoy {decoy_smiles} falsely matched LMSD class {}",
                class.name
            );
        }
    }
    Ok(())
}

#[test]
fn lmsd_classes_match_all_eight_lipid_families() -> Result<(), Box<dyn std::error::Error>> {
    let classes = lmsd_classes();
    let cases = [
        (LipidFamily::FattyAcyls, "CCCCCCCCCCCCCCCC(=O)O"),
        (
            LipidFamily::Glycerolipids,
            "CCCCCCCCCCCCCCCC(=O)OCC(O)COC(=O)CCCCCCCCCCCCCCC",
        ),
        (
            LipidFamily::Glycerophospholipids,
            "CCCCCCCCCCCCCCCC(=O)OCC(COP(=O)([O-])OCC[N+](C)(C)C)OC(=O)CCCCCCCCCCCCCCC",
        ),
        (
            LipidFamily::Sphingolipids,
            "CCCCCCCCCCCCCC=CC(O)C(CO)NC(=O)CCCCCCCCCCCCCCC",
        ),
        (
            LipidFamily::SterolLipids,
            "CC(C)CCCC(C)C1CCC2C1(CCC3C2CC=C4C3(CCC(C4)O)C)C",
        ),
        (LipidFamily::PrenolLipids, "CC(=CCCC(=CCCC(=CCO)C)C)C"),
        (
            LipidFamily::Saccharolipids,
            "CCCCCCCCCCCC(O)CC(=O)NC1C(O)C(O)C(CO)OC1O",
        ),
        (LipidFamily::Polyketides, "O=C1CC(c2ccccc2)Oc2ccccc12"),
    ];

    for (expected_family, smi) in cases {
        let mol = parse_smiles_safe(smi)?;
        assert!(
            classes
                .iter()
                .any(|c| c.family == expected_family && c.matches(&mol)),
            "Expected {smi} to match at least one class in {}",
            expected_family.name()
        );
    }

    // Verify LMSD rules distinguish real lipids from structurally adjacent decoys per family.
    for (family, real_smi, decoy_smi) in [
        (
            LipidFamily::Glycerolipids,
            "CC(=O)OCC(OC(=O)C)COC(=O)C",
            "CC(=O)OC(OC(=O)C)(OC(=O)C)C",
        ),
        (
            LipidFamily::Glycerophospholipids,
            "CC(=O)OCC(OC(=O)C)COP(=O)([O-])OCC[N+](C)(C)C",
            "CP(=O)(O)(O)[N+](C)(C)C",
        ),
        (
            LipidFamily::SterolLipids,
            "CC12CCC3C(C1CCC2O)CCC4=CC(=O)CCC34C",
            "C1CCC2C(C1)CCC2(C)C",
        ),
    ] {
        let real_mol = parse_smiles_safe(real_smi)?;
        assert!(
            classes
                .iter()
                .any(|c| c.family == family && c.matches(&real_mol)),
            "real {real_smi} failed to match {}",
            family.name()
        );
        let decoy_mol = parse_smiles_safe(decoy_smi)?;
        assert!(
            !classes
                .iter()
                .any(|c| c.family == family && c.matches(&decoy_mol)),
            "adjacent decoy {decoy_smi} falsely matched {}",
            family.name()
        );
    }
    Ok(())
}

#[test]
fn smarts_set_and_summary_match_per_class_smarts_across_all_204_example_lipids()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::bitset::ClassMatchSet;
    use crate::chemical_class::lmsd::lmsd_smarts_set;
    use crate::chemical_class::prefilter::MoleculeSummary;

    let classes = lmsd_classes();
    let (smarts_set, class_indices) = lmsd_smarts_set();
    let ring_query = chematic::smarts::parse_smarts("[R]")?;
    let examples = crate::example_smiles();
    assert_eq!(examples.len(), 204, "expected 204 example lipids");

    for line in examples {
        let smiles = line.split('\t').next().unwrap_or(&line).trim();
        let mol = parse_smiles_safe(smiles)?;
        let summary = MoleculeSummary::from_molecule(&mol);
        let has_ring = chematic::smarts::has_match_with_config(
            &ring_query,
            &mol,
            &chematic::smarts::MatchConfig::default(),
        );
        assert_eq!(
            summary.is_acyclic(),
            !has_ring,
            "cyclomatic acyclic parity failed for {smiles}"
        );

        let mut expected = ClassMatchSet::empty();
        for class in classes {
            if class.matches(&mol) {
                expected.insert(class.index);
            }
        }

        let mut batched = ClassMatchSet::empty();
        for idx in smarts_set.matching_indices(&mol) {
            if let Some(&class_index) = class_indices.get(idx) {
                batched.insert(class_index);
            }
        }
        assert_eq!(batched, expected, "SmartsSet parity mismatch for {smiles}");
    }
    Ok(())
}

/// Returns the reasons a SMARTS rule is syntactically degenerate, i.e. built
/// from tokens that encode artefacts of an evolved training sample rather than
/// chemistry.
///
/// This is a token heuristic scoped to the patterns it lists (range
/// quantifiers, isotope wildcards, impossible counts, exotic chirality
/// classes, fewer than three atoms). It is not a complete degeneracy check: a
/// rule that avoids these tokens can still be overly broad, and an empty
/// result does not validate a rule as chemically meaningful.
fn degeneracy_reasons(smarts: &str) -> Vec<String> {
    let mut reasons = Vec::new();
    if smarts.contains('{') {
        reasons.push("range quantifier".to_owned());
    }
    for class in ["@OH", "@TB", "@SP"] {
        if smarts.contains(class) {
            reasons.push(format!("chirality class {class}"));
        }
    }
    let chars: Vec<char> = smarts.chars().collect();
    let mut depth = 0_usize;
    let mut atoms = 0_usize;
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let prev = i.checked_sub(1).and_then(|p| chars.get(p)).copied();
        match c {
            '[' => {
                atoms += 1;
                depth += 1;
            }
            ']' => depth = depth.saturating_sub(1),
            '*' | 'B' | 'C' | 'N' | 'O' | 'P' | 'S' | 'F' | 'I' | 'c' | 'n' | 'o' | 's' | 'p'
                if depth == 0 =>
            {
                atoms += 1;
            }
            _ if depth > 0 => {
                let mut end = i + 1;
                while chars.get(end).is_some_and(char::is_ascii_digit) {
                    end += 1;
                }
                let digits: String = chars.get(i + 1..end).unwrap_or_default().iter().collect();
                if c.is_ascii_digit() && matches!(prev, Some('[' | '!' | ',' | ';' | '&')) {
                    let mut iso_end = i;
                    while chars.get(iso_end).is_some_and(char::is_ascii_digit) {
                        iso_end += 1;
                    }
                    if chars
                        .get(iso_end)
                        .is_some_and(|&n| n == '*' || n.is_ascii_uppercase())
                    {
                        reasons.push("isotope primitive".to_owned());
                    }
                    i = iso_end;
                    continue;
                }
                let limit = match c {
                    'H' | 'h' | 'x' => Some(4),
                    'X' | 'D' | 'R' => Some(6),
                    _ => None,
                };
                if let (Some(limit), Ok(count)) = (limit, digits.parse::<u32>())
                    && prev != Some('#')
                    && count > limit
                {
                    reasons.push(format!("impossible count {c}{count}"));
                }
            }
            _ => {}
        }
        i += 1;
    }
    if atoms < 3 {
        reasons.push(format!("only {atoms} atoms"));
    }
    reasons
}

#[test]
fn degeneracy_detector_flags_known_bad_tokens_and_accepts_curated_rules() {
    for bad in [
        r"*#,-,=[As]",
        r"[#6]/[x4]",
        r"*=[!224*]-[#6].C=[#6]",
        r"[#6][#6][!D{-11}]",
        r"[#6][#6][!H14]",
        r"[#6][#6][!#27&@OH23]",
        r"[#6][#6][#6,R14]",
    ] {
        assert!(
            !degeneracy_reasons(bad).is_empty(),
            "{bad} should be degenerate"
        );
    }
    for good in [
        r"[#6;A;!R]~[#6;A;!R][CX3](=[OX1])[OX2H1,OX1-]",
        r"[CH2X4;!R][CH2X4;!R][CH3X4;!R]",
        r"[CHX4;$([CHX4]([OX2H1])[CH2X4][OX2])]",
        r"[#6;r6]1~[#6;r6]~[#6;r6]~[#6;r6]~[#6;r6]~[#6;r6]1",
    ] {
        assert_eq!(degeneracy_reasons(good), Vec::<String>::new(), "{good}");
    }
}

#[test]
fn disabled_lmsd_rules_match_degenerate_token_heuristic() -> Result<(), Box<dyn std::error::Error>>
{
    use crate::chemical_class::lmsd::DISABLED_CLASS_CODES;

    for class in lmsd_classes() {
        let reasons = degeneracy_reasons(class.smarts);
        assert_eq!(
            class.is_disabled(),
            !reasons.is_empty(),
            "class {} must be disabled exactly when its SMARTS is degenerate \
             (reasons: {reasons:?}; DISABLED_CLASS_CODES must match)",
            class.name,
        );
        assert_eq!(
            class.is_disabled(),
            DISABLED_CLASS_CODES.contains(&class.code)
        );
    }

    // Disabled classes must never be assigned, even to molecules their
    // degenerate SMARTS would match (FA00 matches any arsenic compound and
    // PK11 any carbon bonded to a spiro/fused ring atom).
    for smiles in ["C[As](C)C", "CCCCCCCCCC(=O)O", "C1CCC2(CC1)CCCC2C"] {
        let mol = parse_smiles_safe(smiles)?;
        for class in lmsd_classes().iter().filter(|c| c.is_disabled()) {
            assert!(
                !class.matches(&mol),
                "disabled {} matched {smiles}",
                class.name
            );
        }
        // The production path batches through the shared SmartsSet index.
        let mut block = crate::parser::block::SpectrumBlock::new(1);
        block.psm_smiles = Some(smiles.to_owned());
        block.classify_and_match(lmsd_classes());
        let matches = block.gallery_item_matches.unwrap_or_default();
        for class in lmsd_classes().iter().filter(|c| c.is_disabled()) {
            assert!(
                !matches.contains(class.index),
                "pipeline assigned disabled {} to {smiles}",
                class.name
            );
        }
    }
    Ok(())
}

#[test]
fn curated_rules_compile_and_name_known_classes() {
    use crate::chemical_class::curated::{curated_rules, parse_rules};
    let rules = curated_rules();
    assert!(rules.len() > 50, "only {} curated rules", rules.len());
    let codes: Vec<&str> = crate::lmsd_classes()
        .iter()
        .map(crate::ChemicalClass::code)
        .collect();
    for rule in rules {
        assert!(
            codes.contains(&rule.code.as_str()),
            "curated rule names unknown class {}",
            rule.code
        );
    }
    let error = parse_rules("rule GP01\nall [C\n").err();
    assert_eq!(
        error.map(|e| e.line),
        Some(2),
        "bad SMARTS reports its line"
    );
    assert!(
        parse_rules("frobnicate x\n").is_err(),
        "unknown keyword is rejected"
    );
}

#[test]
fn curated_rules_assign_textbook_main_classes() -> Result<(), Box<dyn std::error::Error>> {
    use crate::chemical_class::curated::classify_curated;
    for (smiles, code) in [
        ("CCCCCCCCCCCCCCCC(=O)O", "FA01"),
        (
            "CCCCCCCCCCCCCCCC(=O)OCC(OC(=O)CCCCCCC)COC(=O)CCCCCCCCC",
            "GL03",
        ),
        (
            "CCCCCCCCCCCCCCCC(=O)OCC(OC(=O)CCCCCCCCCCCCCCC)COP(=O)([O-])OCC[N+](C)(C)C",
            "GP01",
        ),
        (
            "CCCCCCCCCCCCCCCC(=O)OCC(OC(=O)CCCCCCCCCCCCCCC)COP(=O)(O)OCCN",
            "GP02",
        ),
        (
            "CCCCCCCCCCCCCCC(=O)N[C@@H](CO)[C@H](O)/C=C/CCCCCCCCCCCCC",
            "SP02",
        ),
        ("CC(C)CCCC(C)C1CCC2C1(CCC3C2CC=C4C3(CCC(C4)O)C)C", "ST01"),
    ] {
        let mol = chem_depict::parse_smiles_safe(smiles)?;
        assert_eq!(classify_curated(&mol), Some(code), "{smiles}");
    }
    Ok(())
}

#[test]
fn curated_class_does_not_depend_on_how_aromatic_rings_are_written()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::chemical_class::curated::classify_curated;
    for (kekule, aromatic, code) in [
        // 4-nonylphenol, as LMSD writes its alkyl phenols and as most tools do.
        ("C1C=C(CCCCCCCCC)C=CC=1O", "CCCCCCCCCc1ccc(O)cc1", "PK15"),
        // Emodin, an anthraquinone.
        (
            "CC1=CC2=C(C(=C1)O)C(=O)C3=C(C2=O)C=C(C=C3O)O",
            "Cc1cc2c(c(c1)O)C(=O)c1c(C2=O)cc(cc1O)O",
            "PK13",
        ),
        // CDP-diacylglycerol.
        (
            "C(OC(CCCCCCCCCCC)=O)(COP(=O)(O)OP(=O)(O)OCC1C(O)C(O)C(N2C(=O)N=C(N)C=C2)O1)COC(CCCCCCCCCCC)=O",
            "C(OC(CCCCCCCCCCC)=O)(COP(=O)(O)OP(=O)(O)OCC1C(O)C(O)C(n2c(=O)nc(N)cc2)O1)COC(CCCCCCCCCCC)=O",
            "GP13",
        ),
    ] {
        for smiles in [kekule, aromatic] {
            let mol = chem_depict::parse_smiles_safe(smiles)?;
            assert_eq!(classify_curated(&mol), Some(code), "{smiles}");
        }
    }
    Ok(())
}

#[test]
fn aryl_amides_are_fatty_amides_only_with_a_long_acyl_chain()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::chemical_class::curated::classify_curated;
    for (smiles, code) in [
        // Capsaicin: an 8-methylnon-6-enoyl amide of vanillylamine.
        ("COc1cc(CNC(=O)CCCC/C=C/C(C)C)ccc1O", Some("FA08")),
        // Hexananilide.
        ("CCCCCC(=O)Nc1ccccc1", None),
    ] {
        let mol = chem_depict::parse_smiles_safe(smiles)?;
        assert_eq!(classify_curated(&mol), code, "{smiles}");
    }
    Ok(())
}

#[test]
fn custom_class_slice_uses_per_class_smarts_matching() {
    let custom: Vec<_> = lmsd_classes().to_vec();
    let mut blocks = crate::tests::extract_blocks("CCCCCCCCCCCCCCCC(=O)O\tpalmitic_acid\n");
    crate::classify_blocks(&mut blocks, &custom);
    let block = &blocks[0];
    assert!(block.is_lipid());
    assert_eq!(
        block
            .classification
            .map(|c| (c.family, c.derived_from_smiles)),
        Some((crate::LipidFamily::FattyAcyls, true))
    );
    assert!(!block.class_matches().is_empty());
}
