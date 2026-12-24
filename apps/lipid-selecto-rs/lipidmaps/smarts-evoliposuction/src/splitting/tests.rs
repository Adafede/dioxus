// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smarts-evoliposuction project

#[expect(
    clippy::unwrap_used,
    reason = "tests unwrap controlled fixtures to fail fast"
)]
#[expect(
    clippy::indexing_slicing,
    reason = "tests assert exact length before indexing fixtures"
)]
mod cases {
    use super::super::slug::{
        category_of_main, dedupe_slug, slugify, slugify_with_len, target_negative_count,
    };
    use super::super::*;
    use std::collections::HashMap;

    #[test]
    fn parse_lmsd_tsv_basic_and_skips_empty_smiles() {
        let tsv = "SMILES\tCATEGORY\tMAIN_CLASS\tSUB_CLASS\n\
                   C(C)C\tFatty Acyls\tFA\tFA01\n\
                   \t\tFA\t\n\
                   CCO\tGlycerolipids\tGL\t\n";
        let dataset = parse_lmsd_tsv(tsv).unwrap();
        assert_eq!(dataset.rows.len(), 2);
        assert_eq!(dataset.rows[0].smiles, "C(C)C");
        assert_eq!(dataset.rows[0].category, "Fatty Acyls");
        assert_eq!(dataset.rows[0].main_class, "FA");
        assert_eq!(dataset.rows[0].subclass, "FA01");
        assert_eq!(dataset.rows[1].smiles, "CCO");
    }

    #[test]
    fn split_dataset_with_categories() {
        use std::fmt::Write;
        let mut tsv = "SMILES\tCATEGORY\tMAIN_CLASS\tSUB_CLASS\n".to_string();
        for i in 0..50 {
            writeln!(tsv, "C{i}({i})C\tFatty Acyls\tFA01\tFA01").unwrap();
        }
        for i in 0..50 {
            writeln!(tsv, "C{i}O\tGlycerolipids\tGL01\t").unwrap();
        }

        let dataset = parse_lmsd_tsv(&tsv).unwrap();
        let config = SplitConfig {
            min_positive: 20,
            neg_ratio: 1.0,
            max_negatives: 100,
            ..Default::default()
        };
        let result = split_dataset(&dataset, &config);
        assert_eq!(result.classes.len(), 4);
        assert_eq!(result.skipped.len(), 1);
        assert_eq!(result.skipped[0].level, Level::Subclass);
        assert_eq!(result.skipped[0].label, "FA01/FA01");

        let fa = result
            .classes
            .iter()
            .find(|c| c.level == Level::Category && c.label == "Fatty Acyls")
            .unwrap();
        assert_eq!(fa.positive_count(), 50);
        assert_eq!(fa.negative_count(), 50);
    }

    #[test]
    fn split_dataset_skips_small_classes() {
        let mut tsv =
            "SMILES\tCATEGORY\tMAIN_CLASS\tSUB_CLASS\nC1\tFatty Acyls\tFAAA\t\n".to_string();
        for _ in 0..10 {
            tsv.push_str("C1\tFatty Acyls\tFAAA\t\n");
        }
        let dataset = parse_lmsd_tsv(&tsv).unwrap();
        let config = SplitConfig {
            min_positive: 20,
            ..Default::default()
        };
        let result = split_dataset(&dataset, &config);
        assert_eq!(result.classes.len(), 0);
        assert_eq!(result.skipped.len(), 2);
    }

    #[test]
    fn slugify_basic_and_long_truncation() {
        assert_eq!(slugify("Fatty Acyls [FA01]"), "fatty_acyls_fa01");
        assert_eq!(slugify("  Spaced  "), "spaced");
        assert_eq!(slugify("!!!"), "unlabeled");
        let slug = slugify(&"a".repeat(100));
        assert!(slug.len() <= 60 && slug.starts_with('a'));
    }

    #[test]
    fn target_negative_count_and_dedupe_slug() {
        let config = SplitConfig {
            neg_ratio: 2.0,
            max_negatives: 10,
            ..Default::default()
        };
        assert_eq!(target_negative_count(100, &config), 10);
        assert_eq!(target_negative_count(3, &config), 6);

        let mut owner = HashMap::new();
        assert_eq!(dedupe_slug("test".to_string(), "a", &mut owner), "test");
        assert_eq!(dedupe_slug("test".to_string(), "b", &mut owner), "test_2");
    }

    #[test]
    fn split_dataset_subclass_siblings() {
        use std::fmt::Write as _;
        let mut tsv = "SMILES\tMAIN_CLASS\tSUB_CLASS\n".to_string();
        for i in 1..=25 {
            let _ = writeln!(tsv, "{}\tGP\tSUB1", "C".repeat(i));
            let _ = writeln!(tsv, "{}O\tGP\tSUB2", "C".repeat(i));
        }

        let dataset = parse_lmsd_tsv(&tsv).unwrap();
        let config = SplitConfig {
            min_positive: 20,
            neg_ratio: 1.0,
            max_negatives: 100,
            subclass_negatives: SubclassNegatives::Siblings,
            ..Default::default()
        };
        let result = split_dataset(&dataset, &config);
        let sub1 = result
            .classes
            .iter()
            .find(|c| c.level == Level::Subclass && c.label == "SUB1")
            .unwrap();
        assert_eq!(sub1.positive_count(), 25);
        assert!(sub1.negative_count() > 0);
    }

    #[test]
    fn category_and_slugify_handle_multibyte_utf8_safely() {
        assert_eq!(category_of_main("FA01"), "Fatty Acyls");
        assert_eq!(
            category_of_main("Fatty Acids and Conjugates [FA01]"),
            "Fatty Acyls"
        );
        assert_eq!(category_rank("Fatty Acyls [FA]"), 0);
        assert_eq!(category_of_main("Aµ01"), "Other");
        assert_eq!(category_of_main("µA01"), "Other");
        assert_eq!(category_of_main(""), "Other");

        let unicode_label = format!("Fatty Acyls {} {}", "α".repeat(30), "b".repeat(80));
        let truncated = slugify_with_len(&unicode_label, 30);
        assert!(
            truncated.len() <= 30,
            "truncated exceeded maxlen: {truncated}"
        );

        let short_cap = slugify_with_len("very_long_lipid_class_name", 5);
        assert!(
            short_cap.len() <= 5 && !short_cap.starts_with('_'),
            "short_cap exceeded maxlen or started with underscore: {short_cap}"
        );
    }

    #[test]
    fn split_dataset_deduplicates_duplicate_smiles_within_class() {
        use std::fmt::Write as _;
        let mut tsv = "SMILES\tCATEGORY\tMAIN_CLASS\tSUB_CLASS\n".to_string();
        for _ in 0..30 {
            tsv.push_str("CCCC\tFatty Acyls [FA]\tFatty Acids and Conjugates [FA01]\t\n");
        }
        for i in 0..25 {
            let _ = writeln!(
                tsv,
                "C{}O\tGlycerolipids [GL]\tMonoradylglycerols [GL01]\t",
                "C".repeat(i + 1)
            );
        }
        let dataset = crate::parse_lmsd_tsv(&tsv).unwrap();
        let result = split_dataset(&dataset, &SplitConfig::default());
        assert!(
            result
                .classes
                .iter()
                .all(|c| c.main_class != "Fatty Acids and Conjugates [FA01]"),
            "30 duplicates of 1 SMILES must not meet min_positive=20"
        );
        assert!(
            result
                .classes
                .iter()
                .any(|c| c.category == "Glycerolipids [GL]" && c.positive_count() == 25)
        );
    }

    #[test]
    fn parse_lmsd_tsv_handles_empty_missing_columns_and_optional_category() {
        assert!(matches!(
            crate::parse_lmsd_tsv(""),
            Err(crate::CliError::EmptyInput)
        ));
        assert!(matches!(
            crate::parse_lmsd_tsv("SMILES\tCATEGORY\nCCO\tFA\n"),
            Err(crate::CliError::MissingColumn("MAIN_CLASS"))
        ));
        let tsv = "SMILES\tMAIN_CLASS\tSUB_CLASS\n  CCO  \t FA01 \t \n \t FA01 \t \n CCC \t \t \n";
        let ds = crate::parse_lmsd_tsv(tsv).unwrap();
        assert_eq!(ds.rows.len(), 1);
        assert_eq!(ds.rows[0].smiles, "CCO");
        assert_eq!(ds.rows[0].category, "");
        assert_eq!(ds.rows[0].main_class, "FA01");
    }

    #[test]
    fn split_dataset_with_positive_cap_balances_and_prevents_leakage() {
        use std::collections::HashSet;
        use std::fmt::Write as _;

        let mut tsv = "SMILES\tCATEGORY\tMAIN_CLASS\tSUB_CLASS\n".to_string();
        let mut class_a_smiles = HashSet::new();
        for i in 1..=20 {
            let smi = format!("{}O", "C".repeat(i));
            class_a_smiles.insert(smi.clone());
            let _ = writeln!(tsv, "{smi}\tFatty Acyls [FA]\tFA01\t");
            let _ = writeln!(tsv, "{}N\tGlycerolipids [GL]\tGL01\t", "C".repeat(i));
        }

        let dataset = parse_lmsd_tsv(&tsv).unwrap();
        let config = SplitConfig {
            min_positive: 1,
            max_negatives: 50,
            neg_ratio: 1.0,
            seed: 42,
            ..Default::default()
        };

        let capped_a = split_dataset_with_positive_cap(&dataset, &config, Some(5));
        let capped_b = split_dataset_with_positive_cap(&dataset, &config, Some(5));
        assert_eq!(
            capped_a.classes, capped_b.classes,
            "capped split must be deterministic for fixed seed"
        );

        let fa = capped_a
            .classes
            .iter()
            .find(|c| c.level == Level::MainClass && c.label == "FA01")
            .unwrap();
        assert_eq!(fa.positive_count(), 5, "positives must be capped at 5");
        assert_eq!(
            fa.negative_count(),
            5,
            "negatives must scale against capped positive count for 1:1 balance"
        );
        assert!(
            fa.negative.iter().all(|s| !class_a_smiles.contains(s)),
            "negatives must exclude all 20 original positives before capping"
        );

        let uncapped = split_dataset_with_positive_cap(&dataset, &config, None);
        assert_eq!(
            uncapped.classes,
            split_dataset(&dataset, &config).classes,
            "None cap must match uncapped split_dataset"
        );
    }

    #[test]
    fn main_and_subclass_splits_populate_category() {
        let dataset = Dataset {
            rows: vec![
                DatasetRow {
                    smiles: "CC".to_string(),
                    category: "Fatty Acyls [FA]".to_string(),
                    main_class: "CustomMain".to_string(),
                    subclass: "SubA".to_string(),
                    inchi_key: None,
                },
                DatasetRow {
                    smiles: "CCC".to_string(),
                    category: String::new(),
                    main_class: "FA01".to_string(),
                    subclass: "SubB".to_string(),
                    inchi_key: None,
                },
                DatasetRow {
                    smiles: "CCCC".to_string(),
                    category: String::new(),
                    main_class: "UnknownMain".to_string(),
                    subclass: "SubC".to_string(),
                    inchi_key: None,
                },
            ],
        };
        let config = SplitConfig {
            min_positive: 1,
            subclass_negatives: SubclassNegatives::Global,
            ..Default::default()
        };
        let result = split_dataset(&dataset, &config);

        let custom_main = result
            .classes
            .iter()
            .find(|c| c.level == Level::MainClass && c.label == "CustomMain")
            .unwrap();
        assert_eq!(
            custom_main.category, "Fatty Acyls [FA]",
            "observed TSV CATEGORY must populate MainClass split"
        );

        let custom_sub = result
            .classes
            .iter()
            .find(|c| c.level == Level::Subclass && c.label == "SubA")
            .unwrap();
        assert_eq!(
            custom_sub.category, "Fatty Acyls [FA]",
            "observed TSV CATEGORY must populate Subclass split"
        );

        let inferred_main = result
            .classes
            .iter()
            .find(|c| c.level == Level::MainClass && c.label == "FA01")
            .unwrap();
        assert_eq!(
            inferred_main.category, "Fatty Acyls",
            "empty TSV CATEGORY must fall back to category_of_main"
        );

        let inferred_sub = result
            .classes
            .iter()
            .find(|c| c.level == Level::Subclass && c.label == "SubB")
            .unwrap();
        assert_eq!(
            inferred_sub.category, "Fatty Acyls",
            "empty TSV CATEGORY on Subclass must fall back to category_of_main"
        );

        let unknown_main = result
            .classes
            .iter()
            .find(|c| c.level == Level::MainClass && c.label == "UnknownMain")
            .unwrap();
        assert_eq!(
            unknown_main.category, "",
            "unknown main class with empty TSV CATEGORY must remain empty"
        );
    }

    #[test]
    fn parse_lmsd_tsv_handles_utf8_bom_and_omitted_trailing_subclass() {
        let tsv = "\u{feff}SMILES\tCATEGORY\tMAIN_CLASS\tSUB_CLASS\nCC\tFatty Acyls [FA]\tFA01\n";
        let ds = parse_lmsd_tsv(tsv).unwrap();
        assert_eq!(ds.rows.len(), 1);
        assert_eq!(ds.rows[0].smiles, "CC");
        assert_eq!(ds.rows[0].main_class, "FA01");
        assert_eq!(ds.rows[0].subclass, "");
    }

    #[test]
    fn split_dataset_prevents_cross_level_slug_collision_and_handles_edge_configs() {
        use std::fmt::Write as _;
        let mut tsv = "SMILES\tCATEGORY\tMAIN_CLASS\tSUB_CLASS\n".to_string();
        for i in 1..=25 {
            writeln!(tsv, "{}C\tOmega\tOmega\t", "C".repeat(i)).unwrap();
            writeln!(tsv, "{}N\tAlpha\tAlpha\t", "C".repeat(i)).unwrap();
        }
        let ds = parse_lmsd_tsv(&tsv).unwrap();
        let res = split_dataset(&ds, &SplitConfig::default());
        let slugs: HashSet<&str> = res.classes.iter().map(|c| c.slug.as_str()).collect();
        assert_eq!(
            slugs.len(),
            res.classes.len(),
            "cross-level slug collision detected in {:?}",
            res.classes
                .iter()
                .map(|c| (c.level, &c.label, &c.slug))
                .collect::<Vec<_>>()
        );

        let zero_pos = split_dataset_with_positive_cap(&ds, &SplitConfig::default(), Some(0));
        assert!(
            zero_pos.classes.is_empty(),
            "Some(0) max_positives must not emit 0-positive splits"
        );

        let one_class =
            parse_lmsd_tsv("SMILES\tCATEGORY\tMAIN_CLASS\tSUB_CLASS\nCC\tSolo\tSoloMain\t\n")
                .unwrap();
        let cfg_one = SplitConfig {
            min_positive: 1,
            ..Default::default()
        };
        let solo_res = split_dataset(&one_class, &cfg_one);
        assert!(
            solo_res.classes.is_empty(),
            "classes with zero negatives must be skipped rather than emitted"
        );

        for bad_ratio in [f64::NAN, -1.0, f64::INFINITY, f64::NEG_INFINITY] {
            let bad_cfg = SplitConfig {
                neg_ratio: bad_ratio,
                max_negatives: 50,
                ..Default::default()
            };
            assert_eq!(
                target_negative_count(10, &bad_cfg),
                0,
                "non-finite or negative neg_ratio {bad_ratio} must yield 0 negatives"
            );
        }
    }

    #[test]
    fn split_dataset_deduplicates_and_excludes_by_inchi_key() {
        let tsv = "SMILES\tINCHI_KEY\tCATEGORY\tMAIN_CLASS\tSUB_CLASS\n\
                   CC\tKEY_SHARED\tCatA\tMainA\t\n\
                   [CH3][CH3]\tKEY_SHARED\tCatA\tMainA\t\n\
                   CCC\tKEY_POS2\tCatA\tMainA\t\n\
                   CC\tKEY_SHARED\tCatB\tMainB\t\n\
                   CCCC\tKEY_NEG\tCatB\tMainB\t\n";
        let ds = parse_lmsd_tsv(tsv).unwrap();
        let res = split_dataset(
            &ds,
            &SplitConfig {
                min_positive: 1,
                neg_ratio: 10.0,
                max_negatives: 50,
                ..Default::default()
            },
        );
        let main_a = res
            .classes
            .iter()
            .find(|c| c.level == Level::MainClass && c.label == "MainA")
            .unwrap();
        assert_eq!(
            main_a.positive_count(),
            2,
            "identical INCHI_KEY entries must be deduplicated within class"
        );
        assert_eq!(
            main_a.negative,
            vec!["CCCC".to_string()],
            "negative pool must exclude molecules sharing an INCHI_KEY with positives"
        );
    }

    #[test]
    fn split_dataset_treats_stereoisomers_as_one_molecule() {
        let tsv = "SMILES\tINCHI_KEY\tCATEGORY\tMAIN_CLASS\tSUB_CLASS\n\
                   C[C@H](N)O\tAAAAAAAAAAAAAA-BBBBBBBBSA-N\tCatA\tMainA\t\n\
                   C[C@@H](N)O\tAAAAAAAAAAAAAA-CCCCCCCCSA-N\tCatA\tMainA\t\n\
                   CC(N)O\tAAAAAAAAAAAAAA-UHFFFAOYSA-N\tCatB\tMainB\t\n\
                   CCCC\tDDDDDDDDDDDDDD-UHFFFAOYSA-N\tCatB\tMainB\t\n";
        let config = SplitConfig {
            min_positive: 1,
            neg_ratio: 10.0,
            ..Default::default()
        };
        let res = split_dataset(&parse_lmsd_tsv(tsv).unwrap(), &config);
        let main_a = res.classes.iter().find(|c| c.label == "MainA").unwrap();
        assert_eq!(
            main_a.positive,
            ["C[C@H](N)O"],
            "a second stereoisomer could land in another fold"
        );
        assert_eq!(
            main_a.negative,
            ["CCCC"],
            "a stereoisomer of a positive is not a negative"
        );
    }
}
