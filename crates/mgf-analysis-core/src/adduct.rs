// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Adduct-token grammar, polarity classification, and theoretical precursor *m/z*.

pub(crate) mod parse;

use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::BuildHasher;

const CANONICAL_ADDUCTS: &[(&str, &[&str], &str)] = &[
    ("M", &["", "+"], "[M]+"),
    ("M", &["++", "2+"], "[M]2+"),
    ("M+2NA", &["", "2+", "++"], "[M+2Na]2+"),
    ("M+H", &["", "+"], "[M+H]+"),
    ("M+K", &["", "+"], "[M+K]+"),
    ("M+NH4", &["", "+"], "[M+NH4]+"),
    ("M+NA", &["", "+"], "[M+Na]+"),
    ("M+2H", &["", "++", "2+"], "[M+2H]2+"),
    ("M-H", &["", "-", "1-"], "[M-H]-"),
    ("M-2H", &["", "2-", "--"], "[M-2H]2-"),
    ("4M-H", &["", "-", "1-"], "[4M-H]-"),
];

/// Ion polarity mode (`+` / `positive` vs `-` / `negative`).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Polarity {
    /// Positively charged ion mode.
    Positive,
    /// Negatively charged ion mode.
    Negative,
}

/// Coarse chemical grouping of adduct forms for scatter legends and diagnostics.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum AdductFamily {
    /// `[M+H]+` / `[M+2H]2+` protonated species.
    Protonated,
    /// `[M-H]-` / `[M-2H]2-` deprotonated species.
    Deprotonated,
    /// `[M+Na]+` / `[M+K]+` / `[M+NH4]+` alkali/ammonium adducts.
    AlkaliAmmonium,
    /// `Mg` / `Ca` / `Fe` metal complexes.
    MetalComplex,
    /// `Cl` / `Br` halide adducts.
    Halide,
    /// Uncategorized or complex adduct annotations.
    Other,
}

fn is_neutral_loss_term(symbol: &str) -> bool {
    matches!(
        symbol,
        "H2O" | "NH3" | "CO" | "CO2" | "MEOH" | "CH3OH" | "ACN" | "CH3CN"
    )
}

fn is_molecule_prefix_term(term: &str) -> bool {
    if term == "M" {
        return true;
    }
    parse::split_leading_count(term).is_some_and(|(count, sym)| count.is_some() && sym == "M")
}

impl AdductFamily {
    /// Classify a raw or normalized adduct label into its [`AdductFamily`].
    #[must_use]
    pub(crate) fn from_label(label: &str) -> Self {
        let upper = parse::compact_ascii_upper(label);
        let body = if upper.starts_with('[')
            && let Some(end) = upper.find(']')
        {
            upper.get(1..end).unwrap_or(&upper)
        } else {
            upper.as_str()
        };
        if body.is_empty() {
            return Self::Other;
        }

        let mut saw_positive_h = false;
        let mut saw_negative_h = false;
        let mut saw_alkali_or_nh4 = false;
        let mut saw_metal = false;
        let mut saw_halide = false;
        let mut saw_non_standard_term = false;

        let mut start = 0usize;
        let mut is_plus = true;
        let mut is_first = true;
        for idx in body
            .bytes()
            .enumerate()
            .filter_map(|(i, b)| matches!(b, b'+' | b'-').then_some(i))
            .chain(std::iter::once(body.len()))
        {
            let tok = body.get(start..idx).unwrap_or("");
            if is_first && is_plus && is_molecule_prefix_term(tok) {
                is_first = false;
            } else if !tok.is_empty() {
                let symbol = parse::split_leading_count(tok).map_or(tok, |(_, sym)| sym);
                if matches!(symbol, "MG" | "CA" | "FE") {
                    saw_metal = true;
                } else if matches!(symbol, "CL" | "BR") {
                    saw_halide = true;
                } else if is_plus {
                    match symbol {
                        "H" => saw_positive_h = true,
                        "NA" | "K" | "NH4" => saw_alkali_or_nh4 = true,
                        _ => saw_non_standard_term = true,
                    }
                } else if symbol == "H" {
                    saw_negative_h = true;
                } else if !is_neutral_loss_term(symbol) {
                    saw_non_standard_term = true;
                }
            }
            if idx < body.len() {
                start = idx + 1;
                is_plus = body.as_bytes().get(idx) == Some(&b'+');
            }
        }

        if saw_metal {
            Self::MetalComplex
        } else if saw_halide {
            Self::Halide
        } else if !saw_non_standard_term {
            if saw_positive_h && !saw_alkali_or_nh4 && !saw_negative_h {
                return Self::Protonated;
            }
            if saw_negative_h && !saw_positive_h && !saw_alkali_or_nh4 {
                return Self::Deprotonated;
            }
            if saw_alkali_or_nh4 && !saw_positive_h && !saw_negative_h {
                return Self::AlkaliAmmonium;
            }
            Self::Other
        } else {
            Self::Other
        }
    }

    /// Canonical display name for legends and diagnostic tables.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Protonated => "Protonated",
            Self::Deprotonated => "Deprotonated",
            Self::AlkaliAmmonium => "Alkali / ammonium",
            Self::MetalComplex => "Metal / complex",
            Self::Halide => "Halide",
            Self::Other => "Other",
        }
    }

    /// Stable legend ordering rank (`0..=5`).
    #[must_use]
    pub const fn rank(self) -> usize {
        match self {
            Self::Protonated => 0,
            Self::Deprotonated => 1,
            Self::AlkaliAmmonium => 2,
            Self::MetalComplex => 3,
            Self::Halide => 4,
            Self::Other => 5,
        }
    }
}

fn fallback_proton_spec(polarity: Option<Polarity>, charge_value: f64) -> (f64, f64) {
    let shift = match polarity {
        Some(Polarity::Negative) => -parse::HYDROGEN_MASS * charge_value,
        Some(Polarity::Positive) => parse::HYDROGEN_MASS * charge_value,
        None => 0.0,
    };
    (1.0, shift)
}

pub(crate) fn effective_polarity(
    adduct: Option<&str>,
    charge: Option<&str>,
    ion_mode: Option<&str>,
) -> Option<Polarity> {
    parse_bracketed_adduct_polarity(adduct)
        .or_else(|| parse::parse_polarity_tokens(charge, ion_mode))
        .or_else(|| parse_adduct_polarity(adduct))
}

/// Computes expected precursor *m/z* using an already-resolved `(multiplier, shift)` spec.
#[must_use]
pub(crate) fn expected_precursor_mz_with_spec(
    neutral_mass: f64,
    adduct_spec: Option<(f64, f64)>,
    adduct: Option<&str>,
    charge: Option<&str>,
    ion_mode: Option<&str>,
) -> f64 {
    let charge_value = parse::parse_charge_value(charge, adduct).unwrap_or(1.0);
    let polarity = effective_polarity(adduct, charge, ion_mode);

    let (multiplier, shift) =
        adduct_spec.unwrap_or_else(|| fallback_proton_spec(polarity, charge_value));
    let electron_adjustment = match polarity {
        Some(Polarity::Positive) => -parse::ELECTRON_MASS * charge_value,
        Some(Polarity::Negative) => parse::ELECTRON_MASS * charge_value,
        None => 0.0,
    };

    let base_mz = neutral_mass.mul_add(multiplier, shift) + electron_adjustment;
    base_mz / charge_value.max(1.0)
}

/// Computes expected precursor *m/z* from neutral mass and optional adduct, charge, and ion mode.
#[cfg(test)]
#[must_use]
pub(crate) fn expected_precursor_mz(
    neutral_mass: f64,
    adduct: Option<&str>,
    charge: Option<&str>,
    ion_mode: Option<&str>,
) -> f64 {
    let polarity = effective_polarity(adduct, charge, ion_mode);
    let adduct_spec = adduct
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|value| {
            parse::parse_adduct_mass_components_with_context(value, polarity, charge)
        });
    expected_precursor_mz_with_spec(neutral_mass, adduct_spec, adduct, charge, ion_mode)
}

fn parse_bracketed_adduct_polarity(adduct: Option<&str>) -> Option<Polarity> {
    let adduct = adduct?.trim();
    let (_, suffix) = adduct.split_once(']')?;
    let suffix = suffix.trim();
    if suffix.contains('-') {
        Some(Polarity::Negative)
    } else if suffix.contains('+') {
        Some(Polarity::Positive)
    } else {
        None
    }
}

/// Extracts [`Polarity`] from an adduct string (suffix after `]` or known unbracketed suffix).
#[must_use]
pub(crate) fn parse_adduct_polarity(adduct: Option<&str>) -> Option<Polarity> {
    let adduct = adduct?.trim();
    if adduct.contains(']') {
        return parse_bracketed_adduct_polarity(Some(adduct));
    }
    parse::parse_unbracketed_polarity(adduct)
}

pub(crate) fn resolve_adduct_mass_spec_cached(
    adduct: &str,
    ion_polarity: Option<Polarity>,
    charge: Option<&str>,
    cache: &mut HashMap<String, Option<(f64, f64)>, impl BuildHasher>,
) -> Option<(f64, f64)> {
    let trimmed = adduct.trim();
    if trimmed.is_empty() {
        return None;
    }
    let compact: String = trimmed.chars().filter(|ch| !ch.is_whitespace()).collect();
    let suffix = match ion_polarity {
        Some(Polarity::Negative) => "|N",
        Some(Polarity::Positive) => "|P",
        None => "|_",
    };
    let charge_mag = parse::parse_charge_value_u32(charge, Some(&compact)).unwrap_or(1);
    let key = format!("{compact}{suffix}|{charge_mag}");
    if let Some(&mass_spec) = cache.get(&key) {
        return mass_spec;
    }
    let mass_spec =
        parse::parse_adduct_mass_components_with_context(&compact, ion_polarity, charge);
    cache.insert(key, mass_spec);
    mass_spec
}

/// Normalizes common adduct spellings into canonical notation (`[M+H]+`, `[M+Na]+`, etc.).
#[must_use]
pub(crate) fn normalize_adduct_label(adduct: &str) -> Cow<'_, str> {
    let trimmed = adduct.trim();
    if trimmed.is_empty() {
        return Cow::Borrowed("unknown");
    }
    let compacted: Cow<'_, str> = if trimmed.chars().any(char::is_whitespace) {
        Cow::Owned(trimmed.split_whitespace().collect())
    } else {
        Cow::Borrowed(trimmed)
    };
    let s = compacted.as_ref();
    let (body, suffix) = if s.contains('[') || s.contains(']') {
        let Some(idx) = s.find(']') else {
            return compacted;
        };
        if !s.starts_with('[') || idx <= 1 {
            return compacted;
        }
        let Some(body) = s.get(1..idx) else {
            return compacted;
        };
        let Some(suffix) = s.get(idx + 1..) else {
            return compacted;
        };
        if body.contains('[') || suffix.contains('[') || suffix.contains(']') {
            return compacted;
        }
        (body, suffix)
    } else {
        (s, "")
    };

    for &(canonical_body, valid_suffixes, normalized) in CANONICAL_ADDUCTS {
        if body.eq_ignore_ascii_case(canonical_body) && valid_suffixes.contains(&suffix) {
            return Cow::Borrowed(normalized);
        }
    }
    compacted
}

/// Returns `true` when `adduct` parses into a valid mass transformation.
#[cfg(test)]
#[must_use]
pub(crate) fn is_supported_adduct(adduct: &str) -> bool {
    parse::parse_adduct_mass_components(adduct).is_some()
}
