// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Screening verdict: a LOTUS organism record when there is one, otherwise
//! the calibrated natural-product probability of [`crate::np_probability`].
//!
//! The probability bands are fixed cut points on a calibrated scale, so a
//! verdict says how often molecules scored like this one were natural
//! products in `docs/benchmarks/np.md`, under a 1:1 prior. Motif counts
//! inform the evidence notes, not the verdict: the probability model already
//! weighs them.

use crate::model::{MoleculeRow, Verdict, VerdictCategory};

use super::ERTL_MIN_CONFIDENCE;

/// Lowest probability reported as NP-like.
pub(crate) const P_LIKELY: f64 = 0.8;
/// Lowest probability reported as leaning NP-like.
pub(crate) const P_NEUTRAL: f64 = 0.5;
/// Lowest probability reported as leaning synthetic-like; below is synthetic-like.
pub(crate) const P_CAUTION: f64 = 0.2;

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
/// What LOTUS says about a molecule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LotusRecord {
    /// The molecule itself has an organism record.
    Exact,
    /// Only another stereoisomer, sharing the 14-character connectivity, has one.
    OtherStereoisomer,
    /// LOTUS answered and holds none.
    #[default]
    Absent,
    /// LOTUS was not consulted, so a record may exist.
    Unchecked,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct EvidenceSignals {
    /// Calibrated natural-product probability (`None` when unavailable).
    pub(crate) probability: Option<f64>,
    /// Fraction of the Ertl fragments found in the model (`None` when unscored).
    pub(crate) ertl_confidence: Option<f64>,
    /// LOTUS organism record of the molecule.
    pub(crate) lotus: LotusRecord,
    /// Molecule is a known `PubChem` compound. Not natural-product evidence:
    /// it only changes wording.
    pub(crate) has_pubchem: bool,
}

/// Derives the screening verdict for a molecule row.
#[must_use]
pub(crate) fn row_verdict(row: &MoleculeRow) -> Verdict {
    if let Some(err) = row.error.as_deref() {
        return Verdict::error(err);
    }
    classify_np_evidence(&EvidenceSignals {
        probability: row.np_probability.filter(|p| p.is_finite()),
        ertl_confidence: row
            .np_score
            .map(|np| np.confidence)
            .filter(|c| c.is_finite()),
        lotus: match (row.lotus_taxa.is_empty(), row.lotus_stereo_mismatch) {
            (false, false) => LotusRecord::Exact,
            (false, true) => LotusRecord::OtherStereoisomer,
            (true, _) if row.lotus_unchecked => LotusRecord::Unchecked,
            (true, _) => LotusRecord::Absent,
        },
        has_pubchem: !row.pubchem_cids.is_empty(),
    })
}

fn probability_text(signals: &EvidenceSignals) -> String {
    signals.probability.map_or_else(
        || "no NP probability".to_string(),
        |p| format!("p(NP) {p:.2}"),
    )
}

/// Pure evidence classifier returning both a [`VerdictCategory`] and explanation message.
#[must_use]
pub(crate) fn classify_np_evidence(signals: &EvidenceSignals) -> Verdict {
    let p_text = probability_text(signals);
    let unchecked = match signals.lotus {
        LotusRecord::Exact | LotusRecord::OtherStereoisomer => {
            return classify_with_lotus(signals, &p_text);
        }
        LotusRecord::Absent => false,
        LotusRecord::Unchecked => true,
    };
    let Some(p) = signals.probability else {
        return Verdict::new(
            VerdictCategory::Skeptical,
            if unchecked {
                "LOTUS not checked and no NP probability (Ertl model unavailable)"
            } else {
                "No organism record and no NP probability (Ertl model unavailable)"
            },
        );
    };
    let db = match (unchecked, signals.has_pubchem) {
        (true, true) => "LOTUS not checked, in PubChem",
        (true, false) => "LOTUS not checked",
        (false, true) => "no organism record, in PubChem",
        (false, false) => "no organism record",
    };
    if let Some(confidence) = signals.ertl_confidence.filter(|c| *c < ERTL_MIN_CONFIDENCE) {
        return Verdict::new(
            VerdictCategory::Skeptical,
            format!(
                "Outside the model's coverage ({:.0}% of fragments known), {db} ({p_text})",
                confidence * 100.0
            ),
        );
    }
    let (category, what) = if p >= P_LIKELY {
        (VerdictCategory::Likely, "NP-like structure")
    } else if p >= P_NEUTRAL {
        (VerdictCategory::Neutral, "Leans NP-like")
    } else if p >= P_CAUTION {
        (VerdictCategory::Caution, "Leans synthetic-like")
    } else {
        (VerdictCategory::Synthetic, "Synthetic-like structure")
    };
    Verdict::new(category, format!("{what}, {db} ({p_text})"))
}

fn classify_with_lotus(signals: &EvidenceSignals, p_text: &str) -> Verdict {
    if signals.lotus == LotusRecord::OtherStereoisomer {
        return Verdict::new(
            VerdictCategory::Caution,
            format!("LOTUS record for another stereoisomer only, verify provenance ({p_text})"),
        );
    }
    if signals.probability.is_some_and(|p| p < P_CAUTION) {
        return Verdict::new(
            VerdictCategory::Caution,
            format!(
                "Known NP (LOTUS record), but synthetic-like structure, check the record ({p_text})"
            ),
        );
    }
    Verdict::new(
        VerdictCategory::Likely,
        format!("Known NP (LOTUS record) ({p_text})"),
    )
}
