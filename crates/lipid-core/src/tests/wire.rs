// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

use super::EXAMPLE_MGF;
use crate::lookup::{IndexRecord, LmsdIndex, write_index};
use crate::msms::HeadGroupCheck;
use crate::{
    BlockExtractor, SpectrumBlock, apply_response, classify_blocks_with_index, classify_request,
    encode_request, example_smiles, lmsd_classes,
};

/// PC 34:1 with its phosphocholine head-group fragment.
const PC_MGF: &str = "\
BEGIN IONS
TITLE=pc_34_1
PEPMASS=760.5851
ADDUCT=[M+H]+
SMILES=CCCCCCCCCCCCCCCC(=O)OCC(COP(=O)([O-])OCC[N+](C)(C)C)OC(=O)CCCCCCC/C=C\\CCCCCCCC
184.0733 100.0
760.5851 40.0
END IONS
";

fn index() -> Option<LmsdIndex> {
    let bytes = write_index(
        "test",
        &[IndexRecord {
            lm_id: "LMFA01010001".into(),
            main_class: ("FA01".into(), "Fatty Acids and Conjugates".into()),
            sub_class: Some(("FA0101".into(), "Straight chain fatty acids".into())),
            smiles: "CCCCCCCCCCCCCCCC(=O)O".into(),
            inchikey: "IPCSVZSSVZVIGE-UHFFFAOYSA-N".into(),
        }],
    );
    LmsdIndex::from_bytes(&bytes).ok()
}

fn blocks() -> Vec<SpectrumBlock> {
    let mut out = Vec::new();
    for text in [
        EXAMPLE_MGF.to_owned(),
        PC_MGF.to_owned(),
        example_smiles().join("\n"),
    ] {
        let mut extractor = BlockExtractor::default();
        for line in text.lines() {
            extractor.push_line(line);
        }
        out.extend(extractor.finish());
    }
    out
}

fn snapshot(b: &SpectrumBlock) -> String {
    format!(
        "{b:?} raw={:?} hit={:?} msms={:?}",
        b.raw, b.lmsd_hit, b.msms
    )
}

#[test]
fn classifying_through_the_wire_matches_classifying_in_place() {
    let index = index();
    assert!(index.is_some(), "test index must parse");
    let classes = lmsd_classes();

    let mut direct = blocks();
    classify_blocks_with_index(
        &mut direct,
        classes,
        index.as_ref().unwrap_or_else(|| unreachable!()),
    );

    let mut remote = blocks();
    let response = classify_request(&encode_request(&remote), classes, index.as_ref());
    let Ok(response) = response else {
        unreachable!("request must decode: {response:?}")
    };
    assert_eq!(apply_response(&mut remote, &response), Ok(()));

    assert!(direct.len() > 200, "fixture covers the example lipids");
    assert!(
        direct.iter().any(|b| b.lmsd_hit.is_some()),
        "fixture exercises an LMSD hit"
    );
    assert!(
        direct
            .iter()
            .any(|b| matches!(b.msms, HeadGroupCheck::Supported(_))),
        "fixture exercises a head-group check"
    );
    let direct: Vec<String> = direct.iter().map(snapshot).collect();
    let remote: Vec<String> = remote.iter().map(snapshot).collect();
    assert_eq!(direct, remote);
}

#[test]
fn malformed_messages_are_rejected() {
    let mut blocks = blocks();
    assert!(classify_request(&[1, 0], lmsd_classes(), None).is_err());
    assert!(classify_request(&[1, 0, 0, 0], lmsd_classes(), None).is_err());
    assert!(apply_response(&mut blocks, &[0, 0, 0, 0]).is_err());
    let Ok(mut response) = classify_request(&encode_request(&blocks), lmsd_classes(), None) else {
        unreachable!("valid request")
    };
    response.push(0);
    assert!(apply_response(&mut blocks, &response).is_err());
}
