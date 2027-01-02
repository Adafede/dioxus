// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smarts-evoliposuction project

//! TSV parsing and positive/negative SMILES splitting for `smarts-evolution`.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

mod slug;
#[cfg(test)]
mod tests;
mod types;

use self::slug::{category_of_main, category_rank, dedupe_slug, slugify, target_negative_count};

pub use self::types::{
    ClassSplit, Dataset, DatasetRow, Level, SkippedClass, SplitConfig, SplitResult,
    SubclassNegatives,
};

/// Parse an LMSD TSV export containing `SMILES`, `MAIN_CLASS`, `SUB_CLASS`,
/// and optional `CATEGORY` columns.
///
/// # Errors
///
/// Returns [`CliError::EmptyInput`] if the input has no header line, or
/// [`CliError::MissingColumn`] if a required column is missing.
pub fn parse_lmsd_tsv(tsv_text: &str) -> Result<Dataset, crate::CliError> {
    let text = tsv_text.strip_prefix('\u{feff}').unwrap_or(tsv_text);
    let mut lines = text.lines();
    let Some(header_line) = lines.next() else {
        return Err(crate::CliError::EmptyInput);
    };
    let header: Vec<&str> = header_line.split('\t').collect();
    let find = |name| header.iter().position(|&col| col == name);
    let smiles_idx = find("SMILES").ok_or(crate::CliError::MissingColumn("SMILES"))?;
    let category_idx = find("CATEGORY");
    let main_idx = find("MAIN_CLASS").ok_or(crate::CliError::MissingColumn("MAIN_CLASS"))?;
    let sub_idx = find("SUB_CLASS").ok_or(crate::CliError::MissingColumn("SUB_CLASS"))?;
    let inchi_key_idx = find("INCHI_KEY");

    let mut cols: Vec<&str> = Vec::with_capacity(header.len());
    let mut rows = Vec::new();
    for line in lines {
        cols.clear();
        cols.extend(line.split('\t'));
        let Some(smiles) = cols.get(smiles_idx).map(|v| v.trim()) else {
            continue;
        };
        let Some(main_class) = cols.get(main_idx).map(|v| v.trim()) else {
            continue;
        };
        if smiles.is_empty() || main_class.is_empty() {
            continue;
        }
        let subclass = cols.get(sub_idx).map_or("", |v| v.trim());
        let category = category_idx
            .and_then(|idx| cols.get(idx))
            .map_or("", |val| val.trim());
        let inchi_key = inchi_key_idx
            .and_then(|idx| cols.get(idx))
            .map(|val| val.trim())
            .filter(|val| !val.is_empty())
            .map(str::to_string);
        rows.push(DatasetRow {
            smiles: smiles.to_string(),
            category: category.to_string(),
            main_class: main_class.to_string(),
            subclass: subclass.to_string(),
            inchi_key,
        });
    }
    Ok(Dataset { rows })
}

type MoleculeSample<'a> = (&'a str, &'a str);

struct SplitSpec<'a> {
    level: Level,
    label: String,
    owner_key: String,
    category: &'a str,
    main_class: &'a str,
    subclass: &'a str,
    slug_base: String,
    positives: Vec<MoleculeSample<'a>>,
    neg_pool_source: &'a [MoleculeSample<'a>],
}

struct SplitEmitter<'a> {
    config: &'a SplitConfig,
    max_positives: Option<usize>,
    slug_owner: HashMap<String, String>,
    rng: StdRng,
    classes: Vec<ClassSplit>,
    skipped: Vec<SkippedClass>,
}

impl<'a> SplitEmitter<'a> {
    fn new(config: &'a SplitConfig, max_positives: Option<usize>) -> Self {
        Self {
            config,
            max_positives,
            slug_owner: HashMap::new(),
            rng: StdRng::seed_from_u64(config.seed),
            classes: Vec::new(),
            skipped: Vec::new(),
        }
    }

    fn emit(&mut self, specs: Vec<SplitSpec<'_>>) {
        let mut pos_keys: HashSet<&str> = HashSet::new();
        let mut neg_pool: Vec<&str> = Vec::new();
        let mut all_pos_smiles: Vec<&str> = Vec::new();
        let mut remaining: Vec<&str> = Vec::new();

        for spec in specs {
            let skip_label = if spec.level == Level::Subclass {
                format!("{}/{}", spec.main_class, spec.subclass)
            } else {
                spec.label.clone()
            };
            if spec.positives.len() < self.config.min_positive || self.max_positives == Some(0) {
                self.skipped.push(SkippedClass {
                    level: spec.level,
                    label: skip_label,
                    count: spec.positives.len(),
                });
                continue;
            }
            // Exclude every member of the uncapped positive pool (by InChIKey block / SMILES) so capped-out or isomeric positives never leak into negatives.
            pos_keys.clear();
            pos_keys.extend(spec.positives.iter().map(|&(_, key)| key));
            neg_pool.clear();
            neg_pool.extend(
                spec.neg_pool_source
                    .iter()
                    .copied()
                    .filter(|&(_, key)| !pos_keys.contains(key))
                    .map(|(smi, _)| smi),
            );
            all_pos_smiles.clear();
            all_pos_smiles.extend(spec.positives.iter().map(|&(smi, _)| smi));
            let positive = match self.max_positives {
                Some(cap) if all_pos_smiles.len() > cap => {
                    sample_strs_into(&all_pos_smiles, cap, &mut self.rng, &mut remaining)
                }
                _ => all_pos_smiles.iter().copied().map(str::to_string).collect(),
            };
            let target = target_negative_count(positive.len(), self.config);
            let negative = sample_strs_into(&neg_pool, target, &mut self.rng, &mut remaining);
            if positive.is_empty() || negative.is_empty() {
                self.skipped.push(SkippedClass {
                    level: spec.level,
                    label: skip_label,
                    count: positive.len(),
                });
                continue;
            }

            let slug = dedupe_slug(spec.slug_base, &spec.owner_key, &mut self.slug_owner);
            self.classes.push(ClassSplit {
                level: spec.level,
                label: spec.label,
                category: spec.category.to_string(),
                main_class: spec.main_class.to_string(),
                subclass: spec.subclass.to_string(),
                slug,
                positive,
                negative,
            });
        }
    }
}

fn resolve_main_category<'a>(main: &str, main_to_cat: &HashMap<&'a str, &'a str>) -> &'a str {
    if let Some(&cat) = main_to_cat.get(main) {
        return cat;
    }
    match category_of_main(main) {
        "Other" => "",
        cat => cat,
    }
}

/// Build deterministic `CATEGORY`, `MAIN_CLASS`, and `SUB_CLASS` splits without intermediate string clones.
#[must_use]
pub fn split_dataset(dataset: &Dataset, config: &SplitConfig) -> SplitResult {
    split_dataset_with_positive_cap(dataset, config, None)
}

/// Build deterministic `CATEGORY`, `MAIN_CLASS`, and `SUB_CLASS` splits with an optional cap on positives per class.
///
/// When `max_positives` is `Some(cap)`, full unique class membership still governs `min_positive` filtering
/// and negative-pool exclusion, while sampled negative counts scale against the capped positive count.
#[must_use]
pub fn split_dataset_with_positive_cap(
    dataset: &Dataset,
    config: &SplitConfig,
    max_positives: Option<usize>,
) -> SplitResult {
    let (all_smiles, by_cat, by_main, by_sub, main_to_cat) = index_dataset(dataset);
    let mut emitter = SplitEmitter::new(config, max_positives);

    let mut cat_keys: Vec<&str> = by_cat.keys().copied().collect();
    cat_keys.sort_by_key(|c| (category_rank(c), *c));
    emitter.emit(
        cat_keys
            .into_iter()
            .map(|cat| SplitSpec {
                level: Level::Category,
                label: cat.to_string(),
                owner_key: format!("category:{cat}"),
                category: cat,
                main_class: "",
                subclass: "",
                slug_base: slugify(cat),
                positives: by_cat.get(cat).cloned().unwrap_or_default(),
                neg_pool_source: &all_smiles,
            })
            .collect(),
    );

    let mut main_keys: Vec<&str> = by_main.keys().copied().collect();
    main_keys.sort_by(|a, b| {
        category_rank(category_of_main(a))
            .cmp(&category_rank(category_of_main(b)))
            .then_with(|| a.cmp(b))
    });
    emitter.emit(
        main_keys
            .into_iter()
            .map(|main| SplitSpec {
                level: Level::MainClass,
                label: main.to_string(),
                owner_key: format!("main_class:{main}"),
                category: resolve_main_category(main, &main_to_cat),
                main_class: main,
                subclass: "",
                slug_base: slugify(main),
                positives: by_main.get(main).cloned().unwrap_or_default(),
                neg_pool_source: &all_smiles,
            })
            .collect(),
    );

    let mut sub_keys: Vec<(&str, &str)> = by_sub.keys().copied().collect();
    sub_keys.sort_unstable();
    emitter.emit(
        sub_keys
            .into_iter()
            .map(|(main, sub)| {
                let source = match config.subclass_negatives {
                    SubclassNegatives::Siblings => by_main.get(main).map_or(&[][..], Vec::as_slice),
                    SubclassNegatives::Global => &all_smiles,
                };
                SplitSpec {
                    level: Level::Subclass,
                    label: sub.to_string(),
                    owner_key: format!("subclass:{main}/{sub}"),
                    category: resolve_main_category(main, &main_to_cat),
                    main_class: main,
                    subclass: sub,
                    slug_base: format!("{}_{}", slugify(main), slugify(sub)),
                    positives: by_sub.get(&(main, sub)).cloned().unwrap_or_default(),
                    neg_pool_source: source,
                }
            })
            .collect(),
    );

    emitter
        .classes
        .sort_by(|a, b| (a.level as u8, &a.slug).cmp(&(b.level as u8, &b.slug)));
    SplitResult {
        classes: emitter.classes,
        skipped: emitter.skipped,
    }
}

type SplitIndex<'a> = (
    Vec<MoleculeSample<'a>>,
    HashMap<&'a str, Vec<MoleculeSample<'a>>>,
    HashMap<&'a str, Vec<MoleculeSample<'a>>>,
    HashMap<(&'a str, &'a str), Vec<MoleculeSample<'a>>>,
    HashMap<&'a str, &'a str>,
);

fn push_unique<'a, K: Eq + Hash + Copy>(
    buckets: &mut HashMap<K, Vec<MoleculeSample<'a>>>,
    seen_map: &mut HashMap<K, HashSet<&'a str>>,
    key: K,
    sample: MoleculeSample<'a>,
) {
    if seen_map.entry(key).or_default().insert(sample.1) {
        buckets.entry(key).or_default().push(sample);
    }
}

/// Unique molecules per class. Stereoisomers share their `InChIKey` connectivity
/// block and count as one molecule: `SMARTS` without chirality cannot tell them
/// apart, so one on each side of a split would be scored on a structure already seen.
fn index_dataset(dataset: &Dataset) -> SplitIndex<'_> {
    let mut all_smiles: Vec<MoleculeSample<'_>> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut by_cat: HashMap<&str, Vec<MoleculeSample<'_>>> = HashMap::new();
    let mut by_main: HashMap<&str, Vec<MoleculeSample<'_>>> = HashMap::new();
    let mut by_sub: HashMap<(&str, &str), Vec<MoleculeSample<'_>>> = HashMap::new();
    let mut seen_cat: HashMap<&str, HashSet<&str>> = HashMap::new();
    let mut seen_main: HashMap<&str, HashSet<&str>> = HashMap::new();
    let mut seen_sub: HashMap<(&str, &str), HashSet<&str>> = HashMap::new();
    let mut main_to_cat: HashMap<&str, &str> = HashMap::new();

    for row in &dataset.rows {
        let smi = row.smiles.as_str();
        let dedup_key = row
            .inchi_key
            .as_deref()
            .filter(|k| !k.is_empty())
            .map_or(smi, |k| k.split_once('-').map_or(k, |(block, _)| block));
        let sample = (smi, dedup_key);
        if seen.insert(dedup_key) {
            all_smiles.push(sample);
        }
        if !row.category.is_empty() {
            push_unique(&mut by_cat, &mut seen_cat, row.category.as_str(), sample);
            main_to_cat
                .entry(row.main_class.as_str())
                .or_insert(row.category.as_str());
        }
        push_unique(
            &mut by_main,
            &mut seen_main,
            row.main_class.as_str(),
            sample,
        );
        if !row.subclass.is_empty() {
            let key = (row.main_class.as_str(), row.subclass.as_str());
            push_unique(&mut by_sub, &mut seen_sub, key, sample);
        }
    }
    (all_smiles, by_cat, by_main, by_sub, main_to_cat)
}

fn sample_strs_into<'a>(
    pool: &[&'a str],
    k: usize,
    rng: &mut StdRng,
    remaining: &mut Vec<&'a str>,
) -> Vec<String> {
    remaining.clear();
    remaining.extend_from_slice(pool);
    let count = k.min(remaining.len());
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let j = rng.random_range(0..remaining.len());
        out.push(remaining.swap_remove(j).to_string());
    }
    out
}
