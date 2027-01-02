// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

use crate::lookup::{IndexRecord, LmsdIndex, MatchKind, write_index};

fn record(id: &str, main: &str, sub: Option<&str>, smiles: &str, inchikey: &str) -> IndexRecord {
    IndexRecord {
        lm_id: id.into(),
        main_class: (main.into(), format!("{main} name")),
        sub_class: sub.map(|code| (code.into(), format!("{code} name"))),
        smiles: smiles.into(),
        inchikey: inchikey.into(),
    }
}

/// Palmitic acid, and the two lactic acids filed under different main classes.
fn index_bytes() -> Vec<u8> {
    write_index(
        "test",
        &[
            record(
                "LM1",
                "FA01",
                Some("FA0101"),
                "CCCCCCCCCCCCCCCC(=O)O",
                "IPCSVZSSVZVIGE-UHFFFAOYSA-N",
            ),
            record(
                "LM2",
                "FA01",
                None,
                "C[C@H](O)C(=O)O",
                "JVTAAEKCZFNVCJ-REOHJBGISA-N",
            ),
            record(
                "LM3",
                "FA02",
                None,
                "C[C@@H](O)C(=O)O",
                "JVTAAEKCZFNVCJ-UWTATZPHSA-N",
            ),
        ],
    )
}

fn index() -> LmsdIndex {
    LmsdIndex::from_bytes(&index_bytes()).unwrap_or_else(|e| unreachable!("{e}"))
}

#[test]
fn a_full_inchikey_is_an_exact_match_in_any_letter_case() {
    let Some(hit) = index().lookup(None, Some(" ipcsvzssvzvige-uhfffaoysa-n ")) else {
        unreachable!("palmitic acid is indexed")
    };
    assert_eq!(hit.lm_id, "LM1");
    assert_eq!(hit.main_code, "FA01");
    assert_eq!(
        hit.sub_class,
        Some(("FA0101".to_string(), "FA0101 name".to_string()))
    );
    assert_eq!((hit.records, hit.ambiguous), (1, false));
    assert_eq!(hit.kind, MatchKind::InChIKey);
    assert!(hit.kind.is_exact(), "a full InChIKey match is exact");
    assert_eq!(hit.kind.label(), "exact InChIKey");
    assert_eq!(
        index().lookup(None, Some("IPCSVZSSVZVIGE")),
        None,
        "a string that is not a 27-character InChIKey matches nothing"
    );
}

#[test]
fn a_match_without_stereo_reports_the_records_that_disagree() {
    let index = index();
    // A lactic acid with a third, unindexed stereo block.
    let Some(by_block) = index.lookup(None, Some("JVTAAEKCZFNVCJ-AAAAAAAAAA-N")) else {
        unreachable!("the first block is indexed")
    };
    assert_eq!(by_block.kind, MatchKind::InChIKeyFirstBlock);
    assert!(
        !by_block.kind.is_exact(),
        "a first-block match is not exact"
    );
    assert_eq!(
        (
            by_block.lm_id.as_str(),
            by_block.records,
            by_block.ambiguous
        ),
        ("LM2", 2, true)
    );
    assert_eq!(by_block.sub_class, None);

    let Some(by_structure) = index.lookup_smiles("CC(O)C(=O)O") else {
        unreachable!("lactic acid without stereo matches by connectivity")
    };
    assert_eq!(by_structure.kind, MatchKind::Connectivity);
    assert_eq!((by_structure.records, by_structure.ambiguous), (2, true));

    let exact = index.lookup_smiles("C[C@@H](O)C(=O)O");
    assert_eq!(
        exact.map(|h| (h.lm_id, h.main_code, h.kind, h.ambiguous)),
        Some((
            "LM3".to_string(),
            "FA02".to_string(),
            MatchKind::Isomeric,
            false
        ))
    );
}

#[test]
fn an_index_reports_its_source_and_size() {
    let index = index();
    assert_eq!(
        (index.source(), index.len(), index.is_empty()),
        ("test", 3, false)
    );
    let empty = LmsdIndex::from_bytes(&write_index("none", &[]));
    assert_eq!(
        empty.map(|i| (i.len(), i.is_empty())),
        Ok((0, true)),
        "an index without records parses and is empty"
    );
}

#[test]
fn a_damaged_index_is_refused() {
    let bytes = index_bytes();
    for cut in 0..bytes.len() {
        assert!(
            LmsdIndex::from_bytes(bytes.get(..cut).unwrap_or_default()).is_err(),
            "an index cut at byte {cut} must not parse"
        );
    }
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(
        LmsdIndex::from_bytes(&trailing)
            .err()
            .map(|e| e.to_string())
            .as_deref(),
        Some("invalid LMSD index: 1 trailing bytes")
    );
    // The first entry is two class references, then its identifier.
    let first_entry = bytes
        .windows(5)
        .position(|w| w == b"\x03\x00LM1")
        .and_then(|at| at.checked_sub(4));
    for class_reference in [0, 2] {
        let mut unknown_class = bytes.clone();
        if let Some(byte) = first_entry.and_then(|at| unknown_class.get_mut(at + class_reference)) {
            *byte = 3;
        }
        assert_eq!(
            LmsdIndex::from_bytes(&unknown_class)
                .err()
                .map(|e| e.to_string())
                .as_deref(),
            Some("invalid LMSD index: entry 0 names an unknown class")
        );
    }
    let mut magic = bytes;
    if let Some(first) = magic.first_mut() {
        *first ^= 1;
    }
    assert!(
        LmsdIndex::from_bytes(&magic).is_err(),
        "wrong magic bytes must not parse"
    );
}

#[test]
fn lookup_molecule_checks_inchikey_exact_and_first_block_fallbacks() -> Result<(), String> {
    let idx = index();
    let water = chem_depict::parse_smiles_safe("O").map_err(|e| e.to_string())?;
    let exact_ik = idx
        .lookup_molecule(&water, Some("IPCSVZSSVZVIGE-UHFFFAOYSA-N"))
        .ok_or("full InChIKey fallback must hit")?;
    assert_eq!(
        exact_ik.kind,
        MatchKind::InChIKey,
        "expected exact InChIKey"
    );

    let first_block = idx
        .lookup_molecule(&water, Some("JVTAAEKCZFNVCJ-AAAAAAAAAA-N"))
        .ok_or("first-block InChIKey fallback must hit")?;
    assert_eq!(
        first_block.kind,
        MatchKind::InChIKeyFirstBlock,
        "expected first-block fallback"
    );

    assert!(
        idx.lookup_molecule(&water, Some("ZZZZZZZZZZZZZZ-AAAAAAAAAA-N"))
            .is_none(),
        "unknown molecule and InChIKey must return None"
    );
    Ok(())
}
