// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Calibrated probability that a structure is a natural product.
//!
//! The Ertl score ranks molecules but is not a probability, and its fixed
//! cut-offs were never fitted to data. This module combines it with a few
//! transparent descriptors in a logistic regression whose coefficients are
//! fitted by `bench np` on LOTUS natural products against `ChEMBL` molecules,
//! with a scaffold-grouped held-out fold (see `docs/benchmarks/np.md`).
//!
//! The training set holds as many natural products as non-natural ones, so
//! the probability assumes a 1:1 prior. A library where natural products are
//! rarer should shift the log-odds by `ln(prior / (1 - prior))`.

use std::fmt::Write as _;

use chematic::core::Molecule;

use crate::error::SmellfishError;
use crate::model::{NpScore, SourceClass};
use crate::np_score::{NpModel, NpScoringMode, parent_fragment};

/// Names of the [`NpFeatures`] columns, in [`NpFeatures::values`] order.
pub const FEATURE_NAMES: [&str; 12] = [
    "ertl_score",
    "ertl_confidence",
    "fsp3",
    "rings",
    "aromatic_fraction",
    "oxygen_fraction",
    "nitrogen_fraction",
    "halogen_fraction",
    "sulfur_phosphorus_fraction",
    "ln_heavy_atoms",
    "natural_groups",
    "synthetic_groups",
];

/// Transparent descriptors of the parent fragment of a structure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NpFeatures {
    values: [f64; 12],
}

impl NpFeatures {
    /// Wraps descriptor values given in [`FEATURE_NAMES`] order.
    #[must_use]
    pub const fn from_values(values: [f64; 12]) -> Self {
        Self { values }
    }

    /// Descriptor values in [`FEATURE_NAMES`] order.
    #[must_use]
    pub const fn values(&self) -> &[f64; 12] {
        &self.values
    }

    /// Ertl NP-likeness score of the parent fragment.
    #[must_use]
    pub const fn ertl_score(&self) -> f64 {
        self.values[0]
    }

    /// Fraction of the parent fragment's Ertl fragments found in the model.
    #[must_use]
    pub const fn ertl_confidence(&self) -> f64 {
        self.values[1]
    }

    /// Computes the descriptors of the parent fragment of `molecule`.
    ///
    /// # Errors
    ///
    /// Returns the Ertl scoring error when the parent fragment has no heavy
    /// atoms or the model is empty.
    pub fn compute(ertl: &NpModel, molecule: &Molecule) -> Result<Self, SmellfishError> {
        Self::compute_inner(ertl, molecule, None)
    }

    fn compute_inner(
        ertl: &NpModel,
        molecule: &Molecule,
        precomputed_groups: Option<(u32, u32)>,
    ) -> Result<Self, SmellfishError> {
        let parent = parent_fragment(molecule);
        let has_h = parent
            .atoms()
            .any(|(_, atom)| atom.element.atomic_number() == 1);
        let mol: std::borrow::Cow<'_, Molecule> = if has_h {
            std::borrow::Cow::Owned(chematic::chem::hydrogen::remove_hydrogens(&parent))
        } else {
            std::borrow::Cow::Borrowed(&parent)
        };
        let ertl_score = ertl.score_molecule(&parent, NpScoringMode::default())?;
        let mut has_aromatic = false;
        for (_, atom) in mol.atoms() {
            has_aromatic |= atom.aromatic;
        }
        let mut bond_count = 0usize;
        for (_, bond) in mol.bonds() {
            has_aromatic |= bond.order == chematic::core::BondOrder::Aromatic;
            bond_count += 1;
        }
        let perceived: std::borrow::Cow<'_, Molecule> =
            if has_aromatic || bond_count >= mol.atom_count() {
                let mut owned = mol.clone().into_owned();
                chematic::perception::aromatize(&mut owned);
                std::borrow::Cow::Owned(owned)
            } else {
                std::borrow::Cow::Borrowed(&*mol)
            };
        let mut heavy = 0_u32;
        let mut aromatic = 0_u32;
        let mut oxygen = 0_u32;
        let mut nitrogen = 0_u32;
        let mut halogen = 0_u32;
        let mut sulfur_phosphorus = 0_u32;
        for (_, atom) in perceived.atoms() {
            let z = atom.element.atomic_number();
            if z <= 1 {
                continue;
            }
            heavy += 1;
            aromatic += u32::from(atom.aromatic);
            match z {
                8 => oxygen += 1,
                7 => nitrogen += 1,
                9 | 17 | 35 | 53 => halogen += 1,
                15 | 16 => sulfur_phosphorus += 1,
                _ => {}
            }
        }
        let heavy_f = f64::from(heavy.max(1));
        let (natural_groups, synthetic_groups) =
            precomputed_groups.unwrap_or_else(|| crate::motifs::count_group_sources(&mol));
        let rings = u32::try_from(chematic::chem::ring_count(&mol)).unwrap_or(u32::MAX);
        Ok(Self {
            values: [
                ertl_score.score,
                ertl_score.confidence,
                chematic::chem::fsp3(&mol),
                f64::from(rings),
                f64::from(aromatic) / heavy_f,
                f64::from(oxygen) / heavy_f,
                f64::from(nitrogen) / heavy_f,
                f64::from(halogen) / heavy_f,
                f64::from(sulfur_phosphorus) / heavy_f,
                heavy_f.ln(),
                f64::from(natural_groups),
                f64::from(synthetic_groups),
            ],
        })
    }
}

/// One standardised logistic-regression coefficient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefficient {
    /// Training mean of the feature.
    pub mean: f64,
    /// Training standard deviation of the feature (never zero).
    pub scale: f64,
    /// Weight of the standardised feature.
    pub weight: f64,
}

/// Logistic regression over standardised [`NpFeatures`].
#[derive(Clone, Debug, PartialEq)]
pub struct ProbabilityModel {
    /// Log-odds at the training mean of every feature.
    pub intercept: f64,
    /// One coefficient per [`FEATURE_NAMES`] entry.
    pub coefficients: [Coefficient; 12],
}

/// The coefficients `bench np` fitted, embedded at build time.
const EMBEDDED: &str = include_str!("../data/np_probability.tsv");

impl ProbabilityModel {
    /// The model shipped with this crate.
    ///
    /// # Panics
    ///
    /// Never: a test parses the embedded table.
    #[must_use]
    pub fn embedded() -> Self {
        Self::parse(EMBEDDED).unwrap_or_else(|err| unreachable!("embedded NP model: {err}"))
    }

    /// Parses the tab-separated table `bench np` writes: `#` comments, then
    /// `name mean scale weight` rows, with `intercept` carrying its value
    /// in the weight column.
    ///
    /// # Errors
    ///
    /// Returns a message when a feature is missing, repeated or unknown, a
    /// number does not parse, or a scale is not positive.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut intercept = None;
        let mut coefficients: [Option<Coefficient>; 12] = [None; 12];
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let [name, mean, scale, weight] = fields.as_slice() else {
                return Err(format!("expected 4 columns: {line}"));
            };
            let number = |raw: &str| {
                raw.parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| format!("bad number `{raw}` for {name}"))
            };
            if *name == "intercept" {
                intercept = Some(number(weight)?);
                continue;
            }
            let slot = FEATURE_NAMES
                .iter()
                .position(|f| f == name)
                .and_then(|i| coefficients.get_mut(i))
                .ok_or_else(|| format!("unknown feature `{name}`"))?;
            if slot.is_some() {
                return Err(format!("feature `{name}` repeated"));
            }
            let scale = number(scale)?;
            if scale <= 0.0 {
                return Err(format!("scale of `{name}` must be positive"));
            }
            *slot = Some(Coefficient {
                mean: number(mean)?,
                scale,
                weight: number(weight)?,
            });
        }
        let mut out = [Coefficient {
            mean: 0.0,
            scale: 1.0,
            weight: 0.0,
        }; 12];
        for ((slot, coefficient), name) in out.iter_mut().zip(coefficients).zip(FEATURE_NAMES) {
            *slot = coefficient.ok_or_else(|| format!("feature `{name}` missing"))?;
        }
        Ok(Self {
            intercept: intercept.ok_or("intercept missing")?,
            coefficients: out,
        })
    }

    /// Writes the table [`Self::parse`] reads, after the `header` comment lines.
    #[must_use]
    pub fn to_tsv(&self, header: &[&str]) -> String {
        let mut out = String::new();
        for line in header {
            out.push_str("# ");
            out.push_str(line);
            out.push('\n');
        }
        out.push_str("# feature\tmean\tscale\tweight\n");
        let _ = writeln!(out, "intercept\t0\t1\t{:.6}", self.intercept);
        for (name, c) in FEATURE_NAMES.iter().zip(&self.coefficients) {
            let _ = writeln!(
                out,
                "{name}\t{:.6}\t{:.6}\t{:.6}",
                c.mean, c.scale, c.weight
            );
        }
        out
    }

    /// Log-odds that `features` describe a natural product (1:1 prior).
    #[must_use]
    pub fn log_odds(&self, features: &NpFeatures) -> f64 {
        self.coefficients
            .iter()
            .zip(features.values())
            .fold(self.intercept, |acc, (c, x)| {
                acc + c.weight * (x - c.mean) / c.scale
            })
    }

    /// Probability that `features` describe a natural product (1:1 prior).
    #[must_use]
    pub fn probability(&self, features: &NpFeatures) -> f64 {
        sigmoid(self.log_odds(features))
    }
}

/// The embedded model, parsed once.
static EMBEDDED_MODEL: std::sync::LazyLock<ProbabilityModel> =
    std::sync::LazyLock::new(ProbabilityModel::embedded);

/// Ertl score and calibrated probability of `smiles` with the embedded model.
///
/// # Errors
///
/// Returns [`SmellfishError::InvalidSmiles`] when `smiles` does not parse or
/// has no heavy atoms, and the Ertl scoring error otherwise.
pub fn score_smiles(ertl: &NpModel, smiles: &str) -> Result<(NpScore, f64), SmellfishError> {
    let mol = chematic::smiles::parse(smiles.trim())
        .map_err(|err| SmellfishError::InvalidSmiles(format!("{err:?}")))?;
    let features = NpFeatures::compute(ertl, &mol)?;
    Ok((
        NpScore {
            score: features.ertl_score(),
            confidence: features.ertl_confidence(),
        },
        EMBEDDED_MODEL.probability(&features),
    ))
}

/// Parses `smiles` once, computes its motif inspection, and scores its Ertl
/// NP-likeness and calibrated probability using the embedded model.
///
/// For single-fragment molecules, the natural and synthetic group counts from
/// the inspection are reused directly instead of running functional-group
/// perception a second time.
///
/// # Errors
///
/// Returns [`SmellfishError::InvalidSmiles`] when `smiles` does not parse or
/// exceeds size guards, and the Ertl scoring error otherwise.
pub fn inspect_and_score_smiles(
    ertl: &NpModel,
    smiles: &str,
) -> Result<(crate::motifs::MotifInspection, NpScore, f64), SmellfishError> {
    let mol = chem_depict::parse_smiles_safe(smiles.trim())
        .map_err(|err| SmellfishError::InvalidSmiles(err.to_string()))?;
    let inspection = crate::motifs::inspect_molecule(&mol);
    let precomputed = if mol.fragments().len() <= 1 {
        let mut natural = 0_u32;
        let mut synthetic = 0_u32;
        for hit in &inspection.motifs {
            if hit.source_class == SourceClass::Natural {
                natural += 1;
            } else {
                synthetic += 1;
            }
        }
        Some((natural, synthetic))
    } else {
        None
    };
    let features = NpFeatures::compute_inner(ertl, &mol, precomputed)?;
    Ok((
        inspection,
        NpScore {
            score: features.ertl_score(),
            confidence: features.ertl_confidence(),
        },
        EMBEDDED_MODEL.probability(&features),
    ))
}

/// The logistic function.
#[must_use]
pub fn sigmoid(z: f64) -> f64 {
    1.0 / (1.0 + (-z).exp())
}
