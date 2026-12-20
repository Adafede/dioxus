// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Collection-level classification, summarization, and gallery construction.

use super::block::SpectrumBlock;
use crate::bitset::ClassMatchSet;
use crate::chemical_class::ChemicalClass;
use crate::family::LipidFamily;
use crate::filter::{FilterCriteria, passes_item_filters};
use crate::lipids::types::LipidClassification;

/// Aggregate counts produced by collection summarization.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Total number of blocks parsed from the input.
    pub total_items: usize,
    /// Blocks whose structure matched at least one LMSD chemical class.
    pub lipid_items: usize,
    /// Blocks whose structure was found in the LMSD index.
    pub lmsd_matches: usize,
    /// Spectra showing the head-group fragment of their assigned class.
    pub msms_supported: usize,
    /// Spectra with a head-group rule whose fragment is absent.
    pub msms_not_observed: usize,
    /// Blocks with only a lipid family guessed from `FORMULA` (no structure).
    pub formula_only_guesses: usize,
    /// Annotated blocks that matched zero lipid classes.
    pub unclassified: usize,
    /// Blocks missing both `SMILES` and `FORMULA` metadata.
    pub skipped: usize,
}

/// Summarize classification counts across `blocks`.
#[must_use]
pub(crate) fn summarize(blocks: &[SpectrumBlock]) -> Summary {
    let mut summary = Summary {
        total_items: blocks.len(),
        ..Summary::default()
    };
    for block in blocks {
        let annotated = block
            .psm_smiles
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || block
                .formula
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty());
        if block.lmsd_hit.is_some() {
            summary.lmsd_matches += 1;
        }
        match block.msms {
            crate::msms::HeadGroupCheck::Supported(_) => summary.msms_supported += 1,
            crate::msms::HeadGroupCheck::NotObserved(_) => summary.msms_not_observed += 1,
            crate::msms::HeadGroupCheck::NoRule => {}
        }
        if !annotated {
            summary.skipped += 1;
        } else if block.is_lipid() {
            summary.lipid_items += 1;
        } else if block.is_formula_only_guess() {
            summary.formula_only_guesses += 1;
        } else {
            summary.unclassified += 1;
        }
    }
    summary
}

/// Lightweight view of one classified spectrum for gallery cards.
#[derive(Clone, Debug, PartialEq)]
pub struct GalleryItem {
    /// 1-based block index linking back to [`SpectrumBlock::index`].
    pub block_index: usize,
    /// Spectrum or compound title.
    pub title: Option<String>,
    /// Annotated SMILES string.
    pub smiles: Option<String>,
    /// Precomputed monoisotopic mass.
    pub exact_mass: f64,
    /// Observed precursor m/z, if available.
    pub precursor_mz: Option<f64>,
    /// Adduct annotation, if present.
    pub adduct: Option<String>,
    /// Pre-rendered compact 2D SVG diagram.
    pub svg: String,
    /// Compact bitset of matched LMSD classes.
    pub class_matches: ClassMatchSet,
    /// Microshades color of the highest-priority matched class.
    pub primary_class_color: &'static str,
    /// Display name of the highest-priority matched class.
    pub primary_class_name: Option<String>,
    /// Broad lipid classification assignment.
    pub classification: Option<LipidClassification>,
    /// LMSD record the structure was found as, when an index was supplied.
    pub lmsd_hit: Option<crate::lookup::LmsdHit>,
    /// Head-group MS/MS check against the assigned class.
    pub msms: crate::msms::HeadGroupCheck,
}

/// Specificity priority when multiple LMSD classes match: prefer complex
/// lipid families (e.g. `GP`, `SP`, `GL`, `ST`) over `FattyAcyls` (`FA`).
const fn specificity_priority(family: LipidFamily) -> u8 {
    match family {
        LipidFamily::Glycerophospholipids => 7,
        LipidFamily::Sphingolipids => 6,
        LipidFamily::Saccharolipids => 5,
        LipidFamily::SterolLipids => 4,
        LipidFamily::Glycerolipids => 3,
        LipidFamily::Polyketides => 2,
        LipidFamily::PrenolLipids => 1,
        LipidFamily::FattyAcyls => 0,
    }
}

/// Select the highest-specificity matched LMSD class for gallery/export display.
#[must_use]
pub(crate) fn primary_class(
    classes: &[ChemicalClass],
    class_matches: ClassMatchSet,
    broad_family: Option<LipidFamily>,
) -> Option<&ChemicalClass> {
    classes
        .iter()
        .filter(|c| class_matches.contains(c.index))
        .max_by_key(|c| {
            let matches_broad = u8::from(broad_family == Some(c.family));
            (
                matches_broad,
                specificity_priority(c.family),
                std::cmp::Reverse(c.index),
            )
        })
}

/// Look up a pre-rendered [`GalleryItem`] in an ascending `block_index` slice.
#[must_use]
pub(crate) fn find_gallery_item(
    gallery: &[GalleryItem],
    block_index: usize,
) -> Option<&GalleryItem> {
    gallery
        .binary_search_by_key(&block_index, |item| item.block_index)
        .ok()
        .and_then(|pos| gallery.get(pos))
}

/// Project one classified [`SpectrumBlock`] into a [`GalleryItem`] without re-parsing SMILES.
#[must_use]
pub(crate) fn gallery_item(block: &SpectrumBlock, classes: &[ChemicalClass]) -> GalleryItem {
    let class_matches = block.class_matches();
    let broad = block.classification.map(|c| c.family);
    let first_class = primary_class(classes, class_matches, broad);
    let primary_class_color = first_class.map_or("#f1f5f9", |c| c.color);
    let primary_class_name = first_class.map(|c| c.name.clone());

    let svg = block.parsed_molecule.as_ref().map_or_else(
        || {
            block.psm_smiles.as_deref().map_or_else(
                chem_depict::empty_compact_svg,
                chem_depict::render_smiles_svg_compact,
            )
        },
        chem_depict::render_molecule_svg_compact,
    );

    GalleryItem {
        block_index: block.index,
        title: block.title.clone(),
        smiles: block.psm_smiles.clone(),
        exact_mass: block.exact_mass,
        precursor_mz: block.precursor_mz,
        adduct: block.adduct.clone(),
        svg,
        class_matches,
        primary_class_color,
        primary_class_name,
        classification: block.classification,
        lmsd_hit: block.lmsd_hit.clone(),
        msms: block.msms,
    }
}

/// Build up to `limit` gallery items from lipid-positive blocks.
#[must_use]
pub(crate) fn build_gallery(
    blocks: &[SpectrumBlock],
    limit: usize,
    classes: &[ChemicalClass],
) -> Vec<GalleryItem> {
    blocks
        .iter()
        .filter(|block| block.has_class_match())
        .take(limit)
        .map(|block| gallery_item(block, classes))
        .collect()
}

/// Count blocks in `blocks` that have a class match and satisfy `criteria`.
#[must_use]
pub fn count_filtered_blocks(blocks: &[SpectrumBlock], criteria: &FilterCriteria<'_>) -> usize {
    blocks
        .iter()
        .filter(|block| {
            block.has_class_match()
                && passes_item_filters(
                    block.class_matches(),
                    block.exact_mass,
                    block.precursor_mz,
                    block.adduct.as_deref(),
                    criteria,
                )
        })
        .count()
}

/// Build up to `limit` [`GalleryItem`] cards from `blocks` matching `criteria`.
///
/// Filters all blocks before applying the `limit` cap so lipids outside the
/// unfiltered top `limit` remain visible when narrowing classes, mass, or adducts.
/// Reuses pre-rendered items from `cached_gallery` (ordered ascending by
/// `block_index`) before rendering additional blocks on demand.
#[must_use]
pub fn build_filtered_gallery(
    blocks: &[SpectrumBlock],
    cached_gallery: &[GalleryItem],
    criteria: &FilterCriteria<'_>,
    limit: usize,
    classes: &[ChemicalClass],
) -> Vec<GalleryItem> {
    blocks
        .iter()
        .filter(|block| {
            block.has_class_match()
                && passes_item_filters(
                    block.class_matches(),
                    block.exact_mass,
                    block.precursor_mz,
                    block.adduct.as_deref(),
                    criteria,
                )
        })
        .take(limit)
        .map(|block| {
            find_gallery_item(cached_gallery, block.index)
                .map_or_else(|| gallery_item(block, classes), Clone::clone)
        })
        .collect()
}

/// Complete analysis bundle produced from uploaded spectra.
#[derive(Clone, Debug)]
pub struct Analysis {
    /// Aggregate summary counts.
    pub summary: Summary,
    /// Capped gallery cards with pre-rendered 2D SVGs.
    pub gallery: Vec<GalleryItem>,
    /// All parsed blocks for interactive re-filtering and export.
    pub blocks: Vec<SpectrumBlock>,
    /// Shared static slice of precompiled LMSD classes (zero cloning).
    pub all_classes: &'static [ChemicalClass],
}

/// Classify `blocks` against `classes` in place.
pub fn classify_blocks(blocks: &mut [SpectrumBlock], classes: &[ChemicalClass]) {
    for block in blocks {
        block.classify_and_match(classes);
    }
}

/// Classify `blocks`, looking each structure up in the LMSD `index` first.
pub fn classify_blocks_with_index(
    blocks: &mut [SpectrumBlock],
    classes: &[ChemicalClass],
    index: &crate::lookup::LmsdIndex,
) {
    for block in blocks {
        block.classify_with_index(classes, Some(index));
    }
}

/// Assemble an [`Analysis`] from already-classified blocks.
#[must_use]
pub fn build_analysis_from_classified(
    blocks: Vec<SpectrumBlock>,
    gallery_limit: usize,
    all_classes: &'static [ChemicalClass],
) -> Analysis {
    let mut blocks = blocks;
    let summary = summarize(&blocks);
    let gallery = build_gallery(&blocks, gallery_limit, all_classes);
    for block in &mut blocks {
        block.parsed_molecule = None;
    }
    Analysis {
        summary,
        gallery,
        blocks,
        all_classes,
    }
}
