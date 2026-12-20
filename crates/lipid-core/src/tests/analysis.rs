// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

use super::{EXAMPLE_MGF, analyze, build_analysis, extract_blocks, wide_criteria};
use crate::parser::analysis::summarize;
use crate::{
    BlockExtractor, ClassMatchSet, LipidFamily, LipidFormat, build_filtered_gallery,
    build_filtered_mgf_content, example_smiles, is_smiles_record, lmsd_classes,
};

#[test]
fn extracts_analyzes_and_summarizes_mgf() {
    let blocks = extract_blocks(EXAMPLE_MGF);
    assert_eq!(blocks.len(), 3);
    assert_eq!(blocks[0].index, 1);
    assert_eq!(
        blocks[0].psm_smiles.as_deref(),
        Some("CCCCCCCCCCCCCCCC(=O)O")
    );
    assert_eq!(blocks[0].title.as_deref(), Some("palmitic_acid"));
    assert!(blocks[0].raw.starts_with("BEGIN IONS") && blocks[0].raw.contains("END IONS"));

    let (analyzed, summary) = analyze(EXAMPLE_MGF);
    assert!(analyzed[0].is_lipid());
    assert!(!analyzed[1].is_lipid());
    assert!(!analyzed[2].is_lipid());
    assert_eq!(
        (summary.total_items, summary.lipid_items, summary.skipped),
        (3, 1, 1)
    );

    let full = build_analysis(analyzed, 16);
    assert_eq!(full.gallery.len(), 1);
    assert!(!full.gallery[0].class_matches.is_empty());

    let all_mask = ClassMatchSet::all(full.all_classes.len());
    let criteria = wide_criteria(all_mask);
    let filtered =
        build_filtered_mgf_content(&full.blocks, &full.gallery, full.all_classes, &criteria);
    assert!(filtered.contains("palmitic_acid"));
    assert!(!filtered.contains("non_lipid_example"));
    assert!(!filtered.contains("missing_annotation"));
}

#[test]
fn mgf_edge_cases_and_stray_end_ions() {
    let stray = extract_blocks("CCCO\nEND IONS\nCCO\n");
    assert_eq!(stray.len(), 2);
    assert_eq!(stray[0].index, 1);
    assert_eq!(stray[1].psm_smiles.as_deref(), Some("CCO"));

    // Unclosed BEGIN IONS flushed by finish() + lowercase IONMODE + PRECURSOR_MZ + inline PEPMASS
    let edge = "PRE_COMMENT=ignored\nBEGIN IONS\nTITLE=edge1\nIONMODE=Positive\nPRECURSOR_MZ=300.5\nPEPMASS=299.1 1000\nFORMULA=C16H32O2\n";
    let mut ext = BlockExtractor::with_format(None);
    for line in edge.lines() {
        ext.push_line(line);
    }
    assert_eq!(ext.detected_format(), Some(LipidFormat::Mgf));
    let parsed = ext.finish();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].title.as_deref(), Some("edge1"));
    assert_eq!(parsed[0].ion_mode.as_deref(), Some("positive"));
    assert_eq!(parsed[0].precursor_mz, Some(299.1));

    let invalid_follow = "BEGIN IONS\nTITLE=keep_pepmass\nPEPMASS=500.25 1000\nPRECURSOR_MZ=invalid\nPRECURSOR_MZ=NaN\nEND IONS\n";
    let kept = extract_blocks(invalid_follow);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].precursor_mz, Some(500.25));
}

#[test]
fn cyclic_lipids_and_space_or_tab_titles() {
    let input = "\
CC(C)CCCC(C)C1CCC2C1(CCC3C2CC=C4C3(CCC(C4)O)C)C\tCholesterol standard
Colneleic acid\tOC(=O)CCCCCC/C=C/O/C=C/C=C\\CCCCC
CCCCCCCCCCCCCCCC(=O)O palmitic_acid
";
    let (blocks, summary) = analyze(input);
    assert_eq!(blocks.len(), 3);
    assert_eq!(blocks[0].title.as_deref(), Some("Cholesterol standard"));
    assert_eq!(blocks[1].title.as_deref(), Some("Colneleic acid"));
    assert_eq!(blocks[2].title.as_deref(), Some("palmitic_acid"));
    assert_eq!(
        blocks[0].classification.as_ref().map(|c| c.family),
        Some(LipidFamily::SterolLipids)
    );
    assert_eq!(summary.lipid_items, 3);
}

#[test]
fn example_smiles_parse_classify_and_depict() {
    let example_text = example_smiles().join("\n");
    let (blocks, summary) = analyze(&example_text);
    assert_eq!(blocks.len(), 204);
    assert_eq!(summary.total_items, 204);
    // Curated rules (`chemical_class/curated.rules`), no LMSD index. The six
    // unclassified examples are a ferrocene conjugate, a furan fatty acid, an
    // epoxy amide, malonyl-CoA, a short glycoside ester and 4-methylpentanol.
    assert_eq!(summary.lipid_items, 198);
    assert_eq!(summary.unclassified, 6);

    for block in &blocks {
        let smi = block.psm_smiles.as_deref().unwrap_or("");
        let svg = chem_depict::render_smiles_svg_compact(smi);
        assert!(
            svg.trim_start().starts_with("<svg") && !svg.contains("no structure"),
            "failed to depict example SMILES {smi}: {svg}"
        );
    }
}

#[test]
fn formula_only_mgf_blocks_classify_compute_mass_and_filter()
-> Result<(), Box<dyn std::error::Error>> {
    let mgf = "\
BEGIN IONS
TITLE=fa_only
FORMULA=C16H32O2
END IONS
BEGIN IONS
TITLE=gl_only
FORMULA=C39H74O6
END IONS
BEGIN IONS
TITLE=gp_only
FORMULA=C20H38O8P
END IONS
";
    let (blocks, summary) = analyze(mgf);
    assert_eq!(blocks.len(), 3);
    assert!(
        blocks
            .iter()
            .all(|b| b.is_formula_only_guess() && !b.is_lipid()),
        "a family guessed from FORMULA alone is a labelled guess, not a lipid assignment"
    );
    assert!((blocks[0].exact_mass - 256.240_23).abs() < 0.01);
    assert!(blocks[1].exact_mass > 600.0 && blocks[2].exact_mass > 400.0);
    assert_eq!(
        (
            summary.lipid_items,
            summary.formula_only_guesses,
            summary.unclassified
        ),
        (0, 3, 0)
    );

    let classes = lmsd_classes();
    for (idx, name) in [
        (0, "Other Fatty Acyls [FA00]"),
        (1, "Other Glycerolipids [GL00]"),
        (2, "Other Glycerophospholipids [GP00]"),
    ] {
        let cls = classes
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| format!("missing class {name}"))?;
        assert!(
            blocks[idx].class_matches().contains(cls.index),
            "missing {name}"
        );
    }

    let analysis = build_analysis(blocks, 16);
    assert_eq!(summarize(&analysis.blocks).formula_only_guesses, 3);
    let criteria = wide_criteria(ClassMatchSet::all(classes.len()));
    let filtered =
        build_filtered_mgf_content(&analysis.blocks, &analysis.gallery, classes, &criteria);
    assert!(
        filtered.contains("TITLE=fa_only")
            && filtered.contains("TITLE=gl_only")
            && filtered.contains("TITLE=gp_only")
    );
    Ok(())
}

#[test]
fn filtered_gallery_includes_classes_beyond_initial_cache_cap() {
    let input = example_smiles().join("\n");
    let analysis = build_analysis(extract_blocks(&input), 16);
    let first_st_block = analysis.blocks.iter().find(|b| {
        b.classification
            .as_ref()
            .is_some_and(|c| c.family == LipidFamily::SterolLipids)
    });
    assert!(
        first_st_block.is_some_and(|b| b.index > 16),
        "example dataset must contain a sterol lipid beyond cap 16"
    );
    let st_only = analysis
        .all_classes
        .iter()
        .filter(|c| c.family == LipidFamily::SterolLipids)
        .fold(ClassMatchSet::empty(), |mut set, c| {
            set.insert(c.index);
            set
        });
    let criteria = wide_criteria(st_only);
    let filtered = build_filtered_gallery(
        &analysis.blocks,
        &analysis.gallery,
        &criteria,
        16,
        analysis.all_classes,
    );
    assert!(
        !filtered.is_empty(),
        "sterols beyond cap 16 must appear when filtering by ST"
    );
}

#[test]
fn mgf_handles_case_insensitive_keys_title_priority_empty_smiles_and_memory_cleanup() {
    let mgf = "\
BEGIN IONS
scans=42
name=NameWinsOverScans
smiles=
formula=C16H32O2
pepmass=255.23 1000
END IONS
BEGIN IONS
scans=99
title=TitleWinsOverAll
smiles=CCCCCCCCCCCCCCCC(=O)O
pepmass=257.24 1000
END IONS
BEGIN IONS
NAME=NonLipid
SMILES=c1ccccc1C(=O)O
100.0 50.0
END IONS
";
    let mut blocks = extract_blocks(mgf);
    assert_eq!(
        blocks[0].title.as_deref(),
        Some("NameWinsOverScans"),
        "NAME must take priority over earlier SCANS"
    );
    assert_eq!(
        blocks[0].psm_smiles, None,
        "empty SMILES= must be ignored rather than stored as Some(\"\")"
    );
    assert_eq!(blocks[0].precursor_mz, Some(255.23));
    assert_eq!(
        blocks[1].title.as_deref(),
        Some("TitleWinsOverAll"),
        "TITLE must take priority over earlier SCANS"
    );

    crate::classify_blocks(&mut blocks, lmsd_classes());
    assert!(
        blocks[0].is_formula_only_guess(),
        "empty SMILES= fell back to a labelled FORMULA= guess"
    );
    assert!(
        !blocks[2].is_lipid() && blocks[2].raw.is_empty(),
        "non-lipid raw block buffer must be cleared after classification"
    );

    let full = crate::build_analysis_from_classified(blocks, 1, lmsd_classes());
    assert!(
        full.blocks.iter().all(|b| b.parsed_molecule.is_none()),
        "parsed ASTs must be dropped after gallery projection"
    );
}

#[test]
fn parser_rejects_non_finite_non_positive_precursors_empty_titles_and_keeps_valid_smiles_named_smiles()
 {
    let mgf = "\
BEGIN IONS
SCANS=1
TITLE=
PEPMASS=0.0
PEPMASS=-5.0
PEPMASS=NaN
PEPMASS=inf
END IONS
";
    let mut ext = BlockExtractor::default();
    for line in mgf.lines() {
        ext.push_line(line);
    }
    let mgf_blocks = ext.finish();
    assert_eq!(mgf_blocks.len(), 1, "one MGF block");
    assert_eq!(
        mgf_blocks[0].title.as_deref(),
        Some("1"),
        "empty TITLE= must not overwrite existing SCANS title"
    );
    assert_eq!(
        mgf_blocks[0].precursor_mz, None,
        "zero, negative, NaN, and Inf PEPMASS must be ignored"
    );

    let mut smi_ext = BlockExtractor::default();
    smi_ext.push_line("CCO\tsmiles");
    let smi_blocks = smi_ext.finish();
    assert_eq!(
        smi_blocks.len(),
        1,
        "valid SMILES row with title 'smiles' must not be skipped as a TSV header"
    );
    assert_eq!(smi_blocks[0].psm_smiles.as_deref(), Some("CCO"));
    assert_eq!(smi_blocks[0].title.as_deref(), Some("smiles"));
}

#[test]
fn strips_leading_utf8_bom_across_mgf_and_smiles_inputs() {
    let single_mgf = "\u{feff}BEGIN IONS\nTITLE=first\nSMILES=CCCCCCCCCCCCCCCC(=O)O\nEND IONS\n";
    let mut forced = BlockExtractor::with_format(Some(LipidFormat::Mgf));
    for line in single_mgf.lines() {
        forced.push_line(line);
    }
    let forced_blocks = forced.finish();
    assert_eq!(
        forced_blocks.len(),
        1,
        "BOM-prefixed single MGF block must not be dropped when format is forced"
    );
    assert_eq!(forced_blocks[0].title.as_deref(), Some("first"));

    let multi_mgf = "\u{feff}BEGIN IONS\nTITLE=one\nSMILES=CCO\nEND IONS\nBEGIN IONS\nTITLE=two\nSMILES=CCC\nEND IONS\n";
    let mut auto = BlockExtractor::default();
    for line in multi_mgf.lines() {
        auto.push_line(line);
    }
    assert_eq!(auto.detected_format(), Some(LipidFormat::Mgf));
    let auto_blocks = auto.finish();
    assert_eq!(
        auto_blocks.len(),
        2,
        "BOM-prefixed multi-block MGF must retain the first block"
    );
    assert_eq!(auto_blocks[0].title.as_deref(), Some("one"));
    assert_eq!(auto_blocks[1].title.as_deref(), Some("two"));

    let smi_header = "\u{feff}SMILES\tTitle\nCCCCCCCCCCCCCCCC(=O)O\tpalmitic\n";
    let header_blocks = extract_blocks(smi_header);
    assert_eq!(
        header_blocks.len(),
        1,
        "BOM before SMILES header must still skip the header line"
    );
    assert_eq!(
        header_blocks[0].psm_smiles.as_deref(),
        Some("CCCCCCCCCCCCCCCC(=O)O")
    );
    assert_eq!(header_blocks[0].title.as_deref(), Some("palmitic"));

    let smi_bare = "\u{feff}CCCCCCCCCCCCCCCC(=O)O\tpalmitic\n";
    let (bare_blocks, bare_summary) = analyze(smi_bare);
    assert_eq!(bare_blocks.len(), 1, "one headerless BOM SMILES row");
    assert_eq!(
        bare_blocks[0].psm_smiles.as_deref(),
        Some("CCCCCCCCCCCCCCCC(=O)O"),
        "leading BOM must be stripped before parsing SMILES"
    );
    assert_eq!(
        bare_summary.lipid_items, 1,
        "BOM-stripped palmitic acid SMILES must classify as a lipid"
    );
}

#[test]
fn head_group_fragments_are_checked_against_the_assigned_class() {
    use crate::msms::HeadGroupCheck;
    let pc = "CCCCCCCCCCCCCCCC(=O)OCC(COP(=O)([O-])OCC[N+](C)(C)C)OC(=O)CCCCCCC/C=C\\CCCCCCCC";
    let input = format!(
        "BEGIN IONS\nTITLE=pc with head group\nPEPMASS=760.5851\nADDUCT=[M+H]+\nSMILES={pc}\n\
         184.0733 100\n577.5190 20\nEND IONS\n\
         BEGIN IONS\nTITLE=pc without\nPEPMASS=760.5851\nADDUCT=[M+H]+\nSMILES={pc}\n\
         577.5190 20\nEND IONS\n\
         BEGIN IONS\nTITLE=palmitate\nPEPMASS=255.2330\nADDUCT=[M-H]-\n\
         SMILES=CCCCCCCCCCCCCCCC(=O)O\n255.2330 100\nEND IONS\n"
    );
    let (blocks, summary) = analyze(&input);
    assert_eq!(
        blocks.iter().map(|b| b.msms).collect::<Vec<_>>(),
        [
            HeadGroupCheck::Supported("phosphocholine m/z 184.0733"),
            HeadGroupCheck::NotObserved("phosphocholine m/z 184.0733"),
            HeadGroupCheck::NoRule,
        ]
    );
    assert_eq!((summary.msms_supported, summary.msms_not_observed), (1, 1));
}

#[test]
fn taking_blocks_mid_stream_keeps_indices_and_format() {
    let mut extractor = crate::BlockExtractor::default();
    extractor.push_line("CCCCCCCCCCCCCCCC(=O)O\tpalmitic");
    extractor.push_line("CCO\tethanol");
    assert_eq!(extractor.pending_blocks(), 2);
    let first = extractor.take_blocks();
    assert_eq!(extractor.pending_blocks(), 0);
    extractor.push_line("smiles\tname");
    extractor.push_line("CCCC(=O)O\tbutyric");
    let rest = extractor.finish();
    let indices: Vec<usize> = first.iter().chain(&rest).map(|b| b.index).collect();
    assert_eq!(
        indices,
        [1, 2, 3, 4],
        "indices continue; later lines are records, not a header"
    );
}

#[test]
fn smiles_slices_extract_like_one_extractor() {
    let lines = [
        "smiles\tname",
        "CCCCCCCCCCCCCCCC(=O)O\tpalmitic",
        "",
        "# comment",
        "not a smiles\tbroken",
        "CCCCCCCCC=CCCCCCCCC(=O)O\toleic",
        "OCC(O)CO\tglycerol",
    ];
    let mut whole = BlockExtractor::default();
    for line in lines {
        whole.push_line(line);
    }
    let whole: Vec<(usize, Option<String>)> = whole
        .finish()
        .into_iter()
        .map(|b| (b.index, b.title))
        .collect();

    let (head, tail) = lines.split_at(2);
    let mut first = BlockExtractor::default();
    for line in head {
        first.push_line(line);
    }
    let before = first.records_seen();
    assert_eq!(before, 1, "the header is not a record");
    let (mid, last) = tail.split_at(3);
    let mid_before = before + mid.iter().filter(|l| is_smiles_record(l)).count();
    let mut sliced: Vec<(usize, Option<String>)> = Vec::new();
    for (slice, start) in [(mid, before), (last, mid_before)] {
        let mut ext = BlockExtractor::smiles_continuing(start);
        for line in slice {
            ext.push_line(line);
        }
        sliced.extend(ext.finish().into_iter().map(|b| (b.index, b.title)));
    }
    sliced.splice(0..0, first.finish().into_iter().map(|b| (b.index, b.title)));
    assert_eq!(sliced, whole, "slices number records as one extractor does");
}
