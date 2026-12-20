// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::model::SourceClass;
use crate::motifs::library::{
    ERTL_KINGDOM_TABLE, ERTL_SOURCE_TABLE, classify_source, enriched_kingdoms, functional_groups,
    parse_table,
};
use crate::motifs::{MotifInspection, inspect_smiles, library_failures, library_sizes};

fn inspect(smiles: &str) -> MotifInspection {
    inspect_smiles(smiles).unwrap_or_else(|err| unreachable!("{smiles}: {err}"))
}

fn group_labels(smiles: &str) -> Vec<String> {
    inspect(smiles)
        .motifs
        .into_iter()
        .map(|hit| hit.label)
        .collect()
}

#[test]
fn every_embedded_label_and_scaffold_compiles() {
    assert_eq!(library_failures(), Vec::<String>::new());
    // 25 of the 45 LOTUS scaffolds have a ring and at least seven heavy atoms.
    assert_eq!(library_sizes(), (267, 2003, 25));
}

#[test]
fn a_group_is_reported_only_under_the_label_that_describes_all_of_it() {
    let cases: [(&str, &[&str]); 12] = [
        ("CCOC(C)=O", &["[R]OC([R])=O"]),
        ("CC(=O)O", &["[R]C(O)=O"]),
        ("CCOCC", &["[R]O[R]"]),
        ("CCO", &["O[Cal]"]),
        ("Oc1ccccc1", &["O[Car]"]),
        ("CC=O", &["[R]C=O"]),
        ("CC(C)=O", &["[R]C([R])=O"]),
        ("c1ccoc1", &["[Oar]"]),
        ("c1ccncc1", &["[Nar]"]),
        ("C=CC=O", &["C=CC=O"]),
        ("C[N+](C)(C)C", &["[R][N+]([R])([R])[R]"]),
        ("CC(=O)Oc1ccccc1C(=O)O", &["[R]C(O)=O", "[R]OC([R])=O"]),
    ];
    for (smiles, expected) in cases {
        assert_eq!(group_labels(smiles), expected, "{smiles}");
    }
}

#[test]
fn groups_absent_from_the_tables_report_nothing() {
    // An alkane has no group; toluene has no heteroatom or marked carbon.
    assert_eq!(group_labels("CCCCCC"), Vec::<String>::new());
    assert_eq!(group_labels("Cc1ccccc1"), Vec::<String>::new());
}

#[test]
fn substituents_are_whole_branches_on_ring_atoms() {
    assert_eq!(inspect("Cc1ccccc1").substituents, ["[R]C"]);
    assert_eq!(inspect("COc1ccccc1").substituents, ["[R]OC"]);
    assert_eq!(inspect("CCc1ccccc1").substituents, ["[R]CC"]);
    // A chain not attached to a ring is no substituent.
    assert_eq!(inspect("CCCCO").substituents, Vec::<String>::new());
    let apigenin = inspect("O=c1cc(-c2ccc(O)cc2)oc2cc(O)cc(O)c12").substituents;
    assert_eq!(apigenin.iter().filter(|s| *s == "[R]O").count(), 3);
    assert!(apigenin.iter().any(|s| s == "[R]c1ccc(O)cc1"));
}

#[test]
fn lotus_scaffolds_match_by_equality_not_substructure() {
    // Flavone written with a Kekulé pyranone still equals the listed flavone.
    let apigenin = inspect("O=c1cc(-c2ccc(O)cc2)oc2cc(O)cc(O)c12").lotus_scaffolds;
    assert!(apigenin.iter().any(|s| s == "O=C1C=C(Oc2ccccc12)c3ccccc3"));
    assert!(apigenin.iter().any(|s| s == "O=C1C=COc2ccccc12"));
    // Isopropyl is a listed fragment but never a Murcko scaffold.
    assert!(
        inspect("CC(C)Cc1ccccc1")
            .lotus_scaffolds
            .iter()
            .all(|s| s != "CC(C)C")
    );
    // Benzene equals toluene's scaffold but is too common to report.
    assert_eq!(inspect("Cc1ccccc1").lotus_scaffolds, Vec::<String>::new());
    assert_eq!(inspect("Cc1ccccc1").highlight.atoms, Vec::new());
    // An acyclic molecule has no scaffold at all.
    assert_eq!(
        inspect("CCCCCCCCCCCCCCCC(=O)O").lotus_scaffolds,
        Vec::<String>::new()
    );
}

#[test]
fn highlights_index_atoms_after_hydrogen_removal() {
    let found = inspect("[H]OC([H])([H])C");
    assert_eq!(found.highlight.elements, [8, 6, 6]);
    let json = found.highlight.to_json();
    assert!(
        json.starts_with("{\"elements\":[8,6,6],\"atoms\":["),
        "{json}"
    );
    assert!(found.highlight.atoms.iter().any(|a| a.atom == 0));
}

#[test]
fn source_table_settles_the_six_source_class_conflicts() {
    let source = parse_table(ERTL_SOURCE_TABLE);
    let kingdom = parse_table(ERTL_KINGDOM_TABLE);
    let mut conflicts: Vec<&str> = source
        .iter()
        .filter_map(|s| {
            let k = kingdom.iter().find(|k| k.label == s.label)?;
            (classify_source(&s.values) != classify_source(&k.values)).then_some(s.label.as_str())
        })
        .collect();
    conflicts.sort_unstable();
    assert_eq!(
        conflicts,
        [
            "[R]Br",
            "[R]N([R])C(=O)C=C",
            "[R]N[R]",
            "[R]OC(=O)N([R])[R]",
            "[R]O[R]",
            "[R]S([R])=O",
        ]
    );
    let (groups, _) = functional_groups();
    let class_of = |label: &str| {
        groups
            .iter()
            .find(|g| g.pattern.label == label)
            .map(|g| g.source_class)
    };
    // Bromination is frequent in marine animals, but DNP and OpenNP both
    // contain it less often than synthetic molecules.
    assert_eq!(class_of("[R]Br"), Some(SourceClass::Synthetic));
    assert_eq!(class_of("[R]O[R]"), Some(SourceClass::Natural));
}

#[test]
fn kingdom_enrichment_needs_frequency_margin_and_ratio() {
    let animals = |values: &[f64]| enriched_kingdoms(values);
    assert_eq!(
        animals(&[6.82, 0.84, 0.2, 0.85, 6.32]),
        Vec::<String>::new()
    );
    assert_eq!(animals(&[12.0, 0.0, 0.0, 0.0, 2.0]), ["animals"]);
    assert_eq!(animals(&[12.0, 12.0, 0.0, 0.0, 0.0]), ["animals", "plants"]);
}
