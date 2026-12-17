// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Typed verdict derivation combining Ertl NP-likeness, database hits, and motif evidence.

use crate::model::{MoleculeRow, Verdict, VerdictCategory};

use super::chemist::EvidenceCounts;
use super::{ERTL_AMBIGUOUS, ERTL_FISHY, ERTL_MODERATE, ERTL_STRONG};

/// Minimum heavy-atom count for a LOTUS scaffold to count as evidence.
///
/// The LOTUS 1%-prevalence list contains tiny, ubiquitous fragments
/// (isopropyl `CC(C)C`, isopropanol `OC(C)C`, cyclohexane `C1CCCCC1`,
/// tetrahydrofuran `O1CCCC1`) that occur as substructures in most synthetic
/// molecules; matching them says nothing about natural-product origin.
pub(crate) const MIN_LOTUS_SCAFFOLD_HEAVY_ATOMS: usize = 7;

/// Returns `true` when a LOTUS scaffold SMILES is specific enough to be used as
/// natural-product evidence: it must contain at least one ring and at least
/// [`MIN_LOTUS_SCAFFOLD_HEAVY_ATOMS`] heavy atoms. Unparsable SMILES are rejected.
#[must_use]
pub(crate) fn is_informative_lotus_scaffold(smiles: &str) -> bool {
    let Ok(mol) = chematic::smiles::parse(smiles.trim()) else {
        return false;
    };
    let heavy_atoms = mol
        .atoms()
        .filter(|(_, atom)| atom.element.atomic_number() > 1)
        .count();
    // A ring exists in some component iff the cyclomatic number
    // (bonds - atoms + components) is positive; counting components keeps
    // disconnected scaffolds such as `C1CCCCC1.CC` consistent with RDKit's
    // `NumRings` used by the browser-side filter.
    let has_ring = mol.bonds().count() + mol.fragments().len() > mol.atom_count();
    has_ring && heavy_atoms >= MIN_LOTUS_SCAFFOLD_HEAVY_ATOMS
}

/// Flat evidence inputs consumed by [`classify_np_evidence`].
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct EvidenceSignals {
    /// Ertl NP-likeness score (`None` when unloaded).
    pub(crate) np_score: Option<f64>,
    /// Molecule itself is backed by a LOTUS organism record.
    pub(crate) has_lotus: bool,
    /// LOTUS record matched only via 14-char connectivity across stereoisomers.
    pub(crate) lotus_stereo_mismatch: bool,
    /// Molecule is backed by `PubChem` records.
    pub(crate) has_pubchem: bool,
    /// Number of informative LOTUS 1%-prevalence scaffold matches
    /// (see [`is_informative_lotus_scaffold`]).
    pub(crate) lotus_scaffolds: usize,
    /// Structural motif counts shared with assessment.
    pub(crate) counts: EvidenceCounts,
}

impl EvidenceSignals {
    const fn natural_dominant(self) -> bool {
        self.counts.natural > 0 && self.counts.natural >= self.counts.synthetic
    }

    const fn synthetic_majority(self) -> bool {
        self.counts.synthetic > 0 && self.counts.synthetic > self.counts.natural
    }

    const fn structural_support(self) -> bool {
        self.counts.scaffold > 0 && self.counts.np_core > 0 && self.natural_dominant()
    }
}

/// Derives the screening verdict for a molecule row, computing motif counts directly.
#[cfg(test)]
#[must_use]
pub(crate) fn row_verdict(row: &MoleculeRow) -> Verdict {
    let counts = super::chemist::count_evidence(&row.motif_hits);
    row_verdict_with_counts(row, counts)
}

/// Derives the screening verdict for a molecule row reusing precomputed [`EvidenceCounts`].
#[must_use]
pub(crate) fn row_verdict_with_counts(row: &MoleculeRow, counts: EvidenceCounts) -> Verdict {
    if let Some(err) = row.error.as_deref() {
        return Verdict::error(err);
    }

    classify_np_evidence(&EvidenceSignals {
        np_score: row.np_score.map(|np| np.score),
        has_lotus: !row.lotus_taxa.is_empty(),
        lotus_stereo_mismatch: row.lotus_stereo_mismatch,
        has_pubchem: !row.pubchem_cids.is_empty(),
        lotus_scaffolds: row
            .lotus_scaffolds
            .iter()
            .filter(|s| is_informative_lotus_scaffold(s))
            .count(),
        counts,
    })
}

/// Pure evidence classifier returning both a [`VerdictCategory`] and explanation message.
#[must_use]
pub(crate) fn classify_np_evidence(signals: &EvidenceSignals) -> Verdict {
    let Some(score) = signals.np_score.filter(|s| s.is_finite()) else {
        return classify_without_model(*signals);
    };
    if score <= ERTL_FISHY {
        if signals.has_lotus {
            return Verdict::new(
                VerdictCategory::Caution,
                format!(
                    "Possible contaminant review — LOTUS record with highly synthetic structure (Ertl {score:+.2})"
                ),
            );
        }
        return Verdict::new(
            VerdictCategory::Fishy,
            format!("Smells fishy — highly synthetic (Ertl {score:+.2})"),
        );
    }
    let synthetic_lean = signals.synthetic_majority() || score < ERTL_AMBIGUOUS;
    if signals.has_lotus && score < ERTL_AMBIGUOUS {
        return Verdict::new(
            VerdictCategory::Caution,
            format!(
                "Possible contaminant review — LOTUS record with synthetic-leaning score (Ertl {score:+.2})"
            ),
        );
    }
    if synthetic_lean && !signals.has_lotus {
        return Verdict::new(
            VerdictCategory::Caution,
            format!("Synthetic-leaning structure (Ertl {score:+.2})"),
        );
    }
    if signals.has_lotus {
        return classify_with_lotus(*signals, score);
    }
    if signals.lotus_scaffolds > 0 {
        return classify_with_lotus_scaffold(*signals, score);
    }
    if signals.has_pubchem {
        return classify_with_pubchem(*signals, score);
    }
    classify_unbacked(*signals, score)
}

fn classify_without_model(signals: EvidenceSignals) -> Verdict {
    if signals.lotus_scaffolds > 0 && signals.structural_support() {
        return Verdict::new(
            VerdictCategory::Likely,
            "LOTUS-prevalent scaffold + NP structure — supporting evidence (Ertl unavailable)",
        );
    }
    if signals.has_lotus && signals.structural_support() {
        return Verdict::new(
            VerdictCategory::Likely,
            "LOTUS + NP structure (Ertl unavailable)",
        );
    }
    if signals.has_lotus {
        if signals.lotus_stereo_mismatch {
            return Verdict::new(
                VerdictCategory::Caution,
                "LOTUS connectivity-only match (stereoisomer differs, Ertl unavailable)",
            );
        }
        return Verdict::new(
            VerdictCategory::Likely,
            "LOTUS organism record (Ertl unavailable)",
        );
    }
    Verdict::new(
        VerdictCategory::Skeptical,
        "Citation needed — no Ertl model and no structural evidence",
    )
}

fn classify_with_lotus(signals: EvidenceSignals, score: f64) -> Verdict {
    if signals.lotus_stereo_mismatch {
        if score >= ERTL_STRONG && signals.structural_support() {
            return Verdict::new(
                VerdictCategory::Likely,
                format!("LOTUS connectivity-only + strong NP evidence (Ertl {score:+.2})"),
            );
        }
        return Verdict::new(
            VerdictCategory::Caution,
            format!(
                "LOTUS connectivity-only match (stereoisomer differs) — verify provenance (Ertl {score:+.2})"
            ),
        );
    }
    if score >= ERTL_STRONG && signals.structural_support() {
        Verdict::new(
            VerdictCategory::Likely,
            format!("LOTUS + strong NP evidence (Ertl {score:+.2})"),
        )
    } else if score >= ERTL_MODERATE && signals.structural_support() {
        Verdict::new(
            VerdictCategory::Likely,
            format!("LOTUS-backed NP evidence (Ertl {score:+.2})"),
        )
    } else {
        Verdict::new(
            VerdictCategory::Likely,
            format!("LOTUS organism record (Ertl {score:+.2})"),
        )
    }
}

fn classify_with_lotus_scaffold(signals: EvidenceSignals, score: f64) -> Verdict {
    let corroborates = signals.counts.natural > 0
        || signals.counts.kingdom_enriched > 0
        || signals.counts.scaffold > 0
        || signals.counts.np_core > 0;

    if score >= ERTL_STRONG && corroborates {
        Verdict::new(
            VerdictCategory::Likely,
            format!(
                "Likely NP — LOTUS-prevalent scaffold + strong Ertl + natural motifs (Ertl {score:+.2})"
            ),
        )
    } else if score >= ERTL_STRONG {
        Verdict::new(
            VerdictCategory::Skeptical,
            format!(
                "Citation needed — LOTUS scaffold hint, no natural corroboration (Ertl {score:+.2})"
            ),
        )
    } else if score >= ERTL_MODERATE && corroborates {
        Verdict::new(
            VerdictCategory::Likely,
            format!(
                "Likely NP — LOTUS-prevalent scaffold + Ertl + natural motifs (Ertl {score:+.2})"
            ),
        )
    } else if score >= ERTL_MODERATE {
        Verdict::new(
            VerdictCategory::Skeptical,
            format!("Citation needed — LOTUS scaffold hint, Ertl-only (Ertl {score:+.2})"),
        )
    } else {
        Verdict::new(
            VerdictCategory::Skeptical,
            format!(
                "Citation needed — LOTUS scaffold hint, insufficient corroboration (Ertl {score:+.2})"
            ),
        )
    }
}

fn classify_with_pubchem(signals: EvidenceSignals, score: f64) -> Verdict {
    if score >= ERTL_STRONG && signals.structural_support() {
        Verdict::new(
            VerdictCategory::Likely,
            format!("PubChem + strong NP evidence (Ertl {score:+.2})"),
        )
    } else if score >= ERTL_MODERATE && signals.structural_support() {
        Verdict::new(
            VerdictCategory::Neutral,
            format!("PubChem hit + moderate NP structure (Ertl {score:+.2})"),
        )
    } else if score >= ERTL_MODERATE {
        Verdict::new(
            VerdictCategory::Skeptical,
            format!("Citation needed — PubChem hit, unsupported structure (Ertl {score:+.2})"),
        )
    } else {
        Verdict::new(
            VerdictCategory::Caution,
            format!("PubChem hit — weak or ambiguous NP signals (Ertl {score:+.2})"),
        )
    }
}

fn classify_unbacked(signals: EvidenceSignals, score: f64) -> Verdict {
    let strong = score >= ERTL_STRONG;
    let confident = score >= ERTL_MODERATE;

    if strong
        && signals.counts.np_core >= 2
        && signals.counts.scaffold > 0
        && signals.natural_dominant()
        && signals.counts.kingdom_enriched > 0
    {
        return Verdict::new(
            VerdictCategory::Likely,
            format!("Likely novel NP (Ertl {score:+.2})"),
        );
    }

    let message = if strong && signals.structural_support() {
        format!("Citation needed — strong NP-likeness, no DB (Ertl {score:+.2})")
    } else if strong {
        format!("Citation needed — strong Ertl but unsupported structure (Ertl {score:+.2})")
    } else if confident && signals.structural_support() {
        format!("Citation needed — moderate NP-likeness, no DB (Ertl {score:+.2})")
    } else {
        format!("Citation needed — ambiguous NP-likeness (Ertl {score:+.2})")
    };
    Verdict::new(VerdictCategory::Skeptical, message)
}
