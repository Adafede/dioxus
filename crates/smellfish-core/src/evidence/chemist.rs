// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Chemist visual audit checks and structural motif classification counters.

use super::{ERTL_AMBIGUOUS, ERTL_MODERATE, RING_FAMILY_MOTIFS};
use crate::model::{
    CheckStatus, ChemistCheck, MoleculeRow, RdkitMotifHit, SourceClass, contains_ignore_ascii_case,
    matches_any,
};

const EXTRA_SCAFFOLD_MOTIFS: &[&str] =
    &["morpholine", "piperidine", "piperazine", "tetrahydropyran"];

const ERTL_NP_CORE_TOKENS: &[&str] = &["[Oar]", "[Oar+]", "[R]OCO[R]", "[R]OCOCO[R]", "[R]OCO"];

const ERTL_DECORATION_TOKENS: &[&str] = &[
    "O[Cal]", "O[Car]", "[R]O[R]", "[R]OC=C", "=O", "O=[Car]", "N[Cal]", "N[Car]", "[R]N[R]",
    "[R]N(", "[R]N=", "C#N", "[R]S", "S(", "[R]OS(", "[R]Cl", "[R]Br", "[R]F", "[R]I", "[R]OO",
    "C=C", "C#C",
];

const DECORATION_MOTIFS: &[&str] = &[
    "aldehyde",
    "ketone",
    "carboxylic acid",
    "ester",
    "amide",
    "carbamate",
    "urea",
    "sulfonamide",
    "sulfone",
    "sulfoxide",
    "alcohol",
    "phenol",
    "ether",
    "methoxy",
    "amine",
    "halogen",
    "nitrile",
    "nitro",
    "thiol",
    "phosphate",
    "acetal",
    "epoxide",
    "allyl",
];

/// Runs the three visual chemist checks (NP-likeness score, skeleton, database presence).
#[must_use]
pub(crate) fn run_checks(row: &MoleculeRow) -> Vec<ChemistCheck> {
    let (np_status, np_detail) = match row.np_score.filter(|np| np.score.is_finite()) {
        None => (CheckStatus::Warn, "Ertl model unavailable".into()),
        Some(np) if np.score >= ERTL_MODERATE => {
            (CheckStatus::Pass, format!("Ertl score {:+.2}", np.score))
        }
        Some(np) if np.score >= ERTL_AMBIGUOUS => (
            CheckStatus::Warn,
            format!("Ertl score {:+.2} — borderline", np.score),
        ),
        Some(np) => (
            CheckStatus::Fail,
            format!("Ertl score {:+.2} — synthetic-leaning", np.score),
        ),
    };

    let skel_status = if row.ring_family.is_polyaromatic() {
        CheckStatus::Fail
    } else if row.ring_family.is_np_skeleton() {
        CheckStatus::Pass
    } else {
        CheckStatus::Warn
    };

    let (db_status, db_detail) = match (
        !row.lotus_taxa.is_empty(),
        row.lotus_stereo_mismatch,
        !row.pubchem_cids.is_empty(),
    ) {
        (true, true, _) => (
            CheckStatus::Warn,
            "LOTUS connectivity-only (stereoisomer differs)",
        ),
        (true, false, true) => (CheckStatus::Pass, "LOTUS + PubChem"),
        (true, false, false) => (CheckStatus::Pass, "LOTUS taxa"),
        (false, _, true) if row.lotus_unchecked => {
            (CheckStatus::Warn, "In PubChem, LOTUS not checked")
        }
        (false, _, true) => (CheckStatus::Warn, "PubChem only"),
        (false, _, false) => match (row.lotus_unchecked, row.pubchem_unchecked) {
            (true, true) => (CheckStatus::Warn, "LOTUS and PubChem not checked"),
            (true, false) => (CheckStatus::Warn, "Not in PubChem, LOTUS not checked"),
            (false, true) => (CheckStatus::Warn, "Not in LOTUS, PubChem not checked"),
            (false, false) => (CheckStatus::Fail, "Not in LOTUS or PubChem"),
        },
    };

    vec![
        ChemistCheck {
            name: "NP-likeness",
            status: np_status,
            detail: np_detail,
        },
        ChemistCheck {
            name: "Skeleton",
            status: skel_status,
            detail: row.ring_family.as_str().to_string(),
        },
        ChemistCheck {
            name: "Database",
            status: db_status,
            detail: db_detail.into(),
        },
    ]
}

fn has_ertl_ring_closure(label: &str) -> bool {
    let mut counts = [0u8; 9];
    let mut after_atom = false;
    for &byte in label.as_bytes() {
        match byte {
            b'C' | b'c' | b'N' | b'n' | b'O' | b'o' | b'S' | b's' | b'P' | b'p' | b']' => {
                after_atom = true;
            }
            b'1'..=b'9' if after_atom => {
                if let Some(slot) = counts.get_mut(usize::from(byte - b'1')) {
                    *slot = slot.saturating_add(1);
                    if *slot >= 2 {
                        return true;
                    }
                }
            }
            _ => after_atom = false,
        }
    }
    false
}

/// Returns `true` when `label` names a scaffold motif known to be enriched in natural products.
#[must_use]
pub(crate) fn is_known_np_motif(label: &str) -> bool {
    RING_FAMILY_MOTIFS
        .iter()
        .any(|(_, keywords)| matches_any(label, keywords))
        || matches_any(label, EXTRA_SCAFFOLD_MOTIFS)
        || matches_any(label, ERTL_NP_CORE_TOKENS)
        || has_ertl_ring_closure(label)
}

/// Returns `true` for scaffold ring systems characteristic of natural products.
#[must_use]
pub(crate) fn is_scaffold_motif(label: &str) -> bool {
    RING_FAMILY_MOTIFS
        .iter()
        .any(|(_, keywords)| matches_any(label, keywords))
        || matches_any(label, EXTRA_SCAFFOLD_MOTIFS)
        || contains_ignore_ascii_case(label, "ring")
        || contains_ignore_ascii_case(label, "cyclohexane")
        || has_ertl_ring_closure(label)
}

/// Returns `true` for side-chain / functional-group decoration motifs.
#[must_use]
pub(crate) fn is_decoration_motif(label: &str) -> bool {
    matches_any(label, DECORATION_MOTIFS) || matches_any(label, ERTL_DECORATION_TOKENS)
}

/// Per-molecule structural evidence counts computed once and shared across assessment and verdict.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EvidenceCounts {
    /// Ertl NP-typical scaffold motifs found in `motif_hits`.
    pub(crate) np_core: usize,
    /// Scaffold ring motif hits.
    pub(crate) scaffold: usize,
    /// Side-chain / decoration motifs found in `motif_hits`.
    pub(crate) decoration: usize,
    /// Motif hits classified as natural origin.
    pub(crate) natural: usize,
    /// Motif hits classified as synthetic origin.
    pub(crate) synthetic: usize,
    /// Motif hits with unclassified origin.
    pub(crate) unknown: usize,
    /// Natural motif hits carrying at least one kingdom annotation.
    pub(crate) kingdom_enriched: usize,
}

/// Returns `true` when `hit` is a non-synthetic Ertl NP-core motif hit.
#[must_use]
pub(crate) fn is_np_core_hit(hit: &RdkitMotifHit) -> bool {
    hit.source_class != SourceClass::Synthetic && is_known_np_motif(&hit.label)
}

/// Computes structural evidence counts for a molecule once from `motif_hits`.
#[must_use]
pub(crate) fn count_evidence(motif_hits: &[RdkitMotifHit]) -> EvidenceCounts {
    let mut counts = EvidenceCounts::default();

    for hit in motif_hits {
        if is_np_core_hit(hit) {
            counts.np_core += 1;
        }
        if is_decoration_motif(&hit.label) {
            counts.decoration += 1;
        }
        if is_scaffold_motif(&hit.label) {
            counts.scaffold += 1;
        }
        match hit.source_class {
            SourceClass::Natural => {
                counts.natural += 1;
                if !hit.kingdoms.is_empty() {
                    counts.kingdom_enriched += 1;
                }
            }
            SourceClass::Synthetic => counts.synthetic += 1,
            SourceClass::Unknown => counts.unknown += 1,
        }
    }

    counts
}
