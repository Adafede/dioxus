// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

//! Typed domain enums and value objects for natural-product screening.

use serde::{Deserialize, Deserializer};
use std::fmt;

/// Whether Ertl's tables find a functional group more often in natural products or synthetic molecules.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SourceClass {
    /// Natural-product origin.
    Natural,
    /// Synthetic origin.
    Synthetic,
    /// Unclassified or unknown origin.
    #[default]
    Unknown,
}

impl SourceClass {
    /// Canonical lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Natural => "natural",
            Self::Synthetic => "synthetic",
            Self::Unknown => "unknown",
        }
    }
}

impl From<&str> for SourceClass {
    fn from(raw: &str) -> Self {
        match raw {
            "natural" => Self::Natural,
            "synthetic" => Self::Synthetic,
            _ => Self::Unknown,
        }
    }
}

impl fmt::Display for SourceClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for SourceClass {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(Self::from(raw.as_str()))
    }
}

/// Chemist checklist outcome status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckStatus {
    /// Criterion satisfied cleanly.
    Pass,
    /// Borderline or incomplete evidence.
    Warn,
    /// Negative or missing-evidence flag.
    Fail,
}

impl CheckStatus {
    /// CSS/CSV lowercase status string (`"pass"`, `"warn"`, `"fail"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Warn => "warn",
            Self::Fail => "fail",
        }
    }
}

impl fmt::Display for CheckStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Ertl NP-likeness score together with its Morgan-fingerprint model coverage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NpScore {
    /// Ertl NP-likeness score (approximately −5 to +5).
    pub score: f64,
    /// Fraction of molecule Morgan bits present in the model (`0.0..=1.0`).
    pub confidence: f64,
}

impl NpScore {
    /// CSS badge class reflecting the Ertl score threshold (`"chip good"`,
    /// `"chip warn"`, or `"chip fail"`). Non-finite scores report `"chip warn"`.
    #[must_use]
    pub const fn chip_class(self) -> &'static str {
        if !self.score.is_finite() {
            "chip warn"
        } else if self.score >= crate::evidence::ERTL_MODERATE {
            "chip good"
        } else if self.score >= crate::evidence::ERTL_AMBIGUOUS {
            "chip warn"
        } else {
            "chip fail"
        }
    }
}

/// First 14-character skeleton connectivity layer of an `InChIKey`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct InChIKey14(String);

impl InChIKey14 {
    /// Extracts the 14-character connectivity layer from a valid 27-character `InChIKey`.
    #[must_use]
    pub(crate) fn from_inchikey(inchikey: &str) -> Option<Self> {
        let trimmed = inchikey.trim();
        let mut parts = trimmed.split('-');
        let (Some(layer1), Some(layer2), Some(layer3), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        if layer1.len() == 14
            && layer1.bytes().all(|b| b.is_ascii_uppercase())
            && layer2.len() == 10
            && layer2.bytes().all(|b| b.is_ascii_uppercase())
            && layer3.len() == 1
            && layer3.bytes().all(|b| b.is_ascii_uppercase())
        {
            Some(Self(layer1.to_string()))
        } else {
            None
        }
    }

    /// Underlying connectivity layer string slice.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// Consumes the wrapper and returns the underlying owned string.
    #[must_use]
    pub(crate) fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for InChIKey14 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A matched LOTUS/Wikidata compound QID and whether it has taxon annotations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LotusCompound {
    /// Wikidata Q-identifier (for example `"Q60235"`).
    pub qid: String,
    /// Whether LOTUS/Wikidata returned at least one source taxon for this item.
    pub has_taxa: bool,
}

#[cfg(test)]
mod tests {
    use super::NpScore;

    #[test]
    fn np_score_chip_class_handles_thresholds_and_non_finite() {
        let chip = |score| {
            NpScore {
                score,
                confidence: 0.5,
            }
            .chip_class()
        };
        assert_eq!(chip(1.5), "chip good");
        assert_eq!(chip(1.0), "chip good");
        assert_eq!(chip(0.99), "chip warn");
        assert_eq!(chip(0.0), "chip warn");
        assert_eq!(chip(-0.01), "chip fail");
        assert_eq!(chip(f64::NAN), "chip warn");
        assert_eq!(chip(f64::INFINITY), "chip warn");
        assert_eq!(chip(f64::NEG_INFINITY), "chip warn");
    }
}
