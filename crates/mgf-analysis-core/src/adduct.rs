// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Adduct family classification, polarity resolution, and precursor `m/z` calculation.

mod family;
pub(crate) mod parse;

use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::BuildHasher;

pub use family::AdductFamily;

const CANONICAL_FORMS: &[(&str, &[&str], &str)] = &[
    ("M", &["+"], "[M]+"),
    ("M", &["-", "1-"], "[M]-"),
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

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Polarity {
    Positive,
    Negative,
}

fn bracketed_polarity(adduct: Option<&str>) -> Option<Polarity> {
    let (_, tail) = adduct?.trim().split_once(']')?;
    let tail = tail.trim();
    if tail.contains('-') {
        Some(Polarity::Negative)
    } else if tail.contains('+') {
        Some(Polarity::Positive)
    } else {
        None
    }
}

/// Polarity from an adduct label: the bracket tail sign when present, else the
/// net ionic charge of the terms (so an unsigned `[M+H]` still reads as
/// positive while an unsigned `[M+FA]` stays ambiguous).
#[must_use]
pub(crate) fn parse_adduct_polarity(adduct: Option<&str>) -> Option<Polarity> {
    let trimmed = adduct?.trim();
    if trimmed.contains(']') {
        bracketed_polarity(Some(trimmed)).or_else(|| {
            let (body, _) = trimmed.strip_prefix('[')?.split_once(']')?;
            parse::net_charge_polarity(body)
        })
    } else {
        parse::parse_unbracketed_polarity(trimmed)
    }
}

#[must_use]
pub(crate) fn effective_polarity(
    adduct: Option<&str>,
    charge: Option<&str>,
    ion_mode: Option<&str>,
) -> Option<Polarity> {
    bracketed_polarity(adduct)
        .or_else(|| parse::parse_polarity_tokens(charge, ion_mode))
        .or_else(|| parse_adduct_polarity(adduct))
}

#[must_use]
pub(crate) fn expected_precursor_mz_with_spec(
    neutral_mass: f64,
    adduct_spec: Option<(f64, f64)>,
    adduct: Option<&str>,
    charge: Option<&str>,
    ion_mode: Option<&str>,
) -> f64 {
    let z = parse::parse_charge_value(charge, adduct).unwrap_or(1.0);
    let pol = effective_polarity(adduct, charge, ion_mode);
    let (mult, shift) = adduct_spec.unwrap_or(match pol {
        Some(Polarity::Positive) => (1.0, parse::HYDROGEN_MASS * z),
        Some(Polarity::Negative) => (1.0, -parse::HYDROGEN_MASS * z),
        None => (1.0, 0.0),
    });
    let electron_delta = match pol {
        Some(Polarity::Positive) => -parse::ELECTRON_MASS * z,
        Some(Polarity::Negative) => parse::ELECTRON_MASS * z,
        None => 0.0,
    };
    (neutral_mass.mul_add(mult, shift) + electron_delta) / z.max(1.0)
}

#[cfg(test)]
#[must_use]
pub(crate) fn expected_precursor_mz(
    neutral_mass: f64,
    adduct: Option<&str>,
    charge: Option<&str>,
    ion_mode: Option<&str>,
) -> f64 {
    let pol = effective_polarity(adduct, charge, ion_mode);
    let spec = adduct
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| parse::parse_adduct_mass_components_with_context(s, pol, charge));
    expected_precursor_mz_with_spec(neutral_mass, spec, adduct, charge, ion_mode)
}

fn fast_canonical_adduct_spec(trimmed: &str) -> Option<(f64, f64)> {
    match trimmed {
        "[M+H]+" | "M+H" => Some((1.0, parse::HYDROGEN_MASS)),
        "[M-H]-" | "M-H" => Some((1.0, -parse::HYDROGEN_MASS)),
        "[M+Na]+" | "M+Na" => Some((1.0, parse::SODIUM_MASS)),
        "[M+K]+" | "M+K" => Some((1.0, parse::POTASSIUM_MASS)),
        "[M+NH4]+" | "M+NH4" => Some((1.0, parse::AMMONIUM_MASS)),
        "[M+2H]2+" | "[M+2H]++" | "M+2H" => Some((1.0, 2.0 * parse::HYDROGEN_MASS)),
        "[M-2H]2-" | "[M-2H]--" | "M-2H" => Some((1.0, -2.0 * parse::HYDROGEN_MASS)),
        "[M]+" | "[M]-" | "[M]2+" => Some((1.0, 0.0)),
        _ => None,
    }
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
    if let Some(spec) = fast_canonical_adduct_spec(trimmed) {
        return Some(spec);
    }
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    let tag = match ion_polarity {
        Some(Polarity::Negative) => "N",
        Some(Polarity::Positive) => "P",
        None => "_",
    };
    let z = parse::parse_charge_value_u32(charge, Some(&compact)).unwrap_or(1);
    let key = format!("{compact}|{tag}|{z}");
    if let Some(&hit) = cache.get(&key) {
        return hit;
    }
    let parsed = parse::parse_adduct_mass_components_with_context(&compact, ion_polarity, charge);
    cache.insert(key, parsed);
    parsed
}

#[must_use]
pub(crate) fn normalize_adduct_label(adduct: &str) -> Cow<'_, str> {
    let trimmed = adduct.trim();
    if trimmed.is_empty() {
        return Cow::Borrowed("unknown");
    }
    let compact = if trimmed.chars().any(char::is_whitespace) {
        Cow::Owned(trimmed.split_whitespace().collect())
    } else {
        Cow::Borrowed(trimmed)
    };
    let s = compact.as_ref();
    let (body, suffix) = if s.contains('[') || s.contains(']') {
        let Some((inner, tail)) = s.strip_prefix('[').and_then(|r| r.split_once(']')) else {
            return compact;
        };
        if inner.is_empty() || inner.contains('[') || tail.contains('[') || tail.contains(']') {
            return compact;
        }
        (inner, tail)
    } else {
        (s, "")
    };
    for &(canon_body, suffixes, canonical) in CANONICAL_FORMS {
        if body.eq_ignore_ascii_case(canon_body) && suffixes.contains(&suffix) {
            return Cow::Borrowed(canonical);
        }
    }
    compact
}

#[cfg(test)]
#[must_use]
pub(crate) fn is_supported_adduct(adduct: &str) -> bool {
    parse::parse_adduct_mass_components(adduct).is_some()
}
