// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Atomic mass constants, adduct polarity/charge parsing, and mass-shift grammar.

mod terms;

use self::terms::{fold_charge_and_acid, lookup_term_mass};
use super::{Polarity, parse_adduct_polarity};

pub(super) use self::terms::{is_mol_prefix, signed_terms, split_leading_u32};

// CODATA 2022 electron rest mass and CIAAW monoisotopic atomic masses (Da).
pub(crate) const ELECTRON_MASS: f64 = 0.000_548_579_909_044_1;
pub(crate) const HYDROGEN_MASS: f64 = 1.007_825_032_2;
pub(super) const MASS_N: f64 = 14.003_074_004;
pub(crate) const AMMONIUM_MASS: f64 = MASS_N + 4.0 * HYDROGEN_MASS;
pub(crate) const SODIUM_MASS: f64 = 22.989_769_28;
pub(crate) const POTASSIUM_MASS: f64 = 38.963_706_49;

pub(crate) fn compact_ascii_upper(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

#[must_use]
pub(crate) fn parse_unbracketed_polarity(adduct: &str) -> Option<Polarity> {
    let compact = compact_ascii_upper(adduct);
    if compact.is_empty() || compact.contains('[') || compact.contains(']') {
        return None;
    }
    let mut net_charge = 0i32;
    let mut acids = 0u32;
    for (idx, (tok, is_plus)) in signed_terms(&compact, false).enumerate() {
        if idx == 0 && !is_plus {
            continue;
        }
        fold_charge_and_acid(tok, is_plus, &mut net_charge, &mut acids);
    }
    if net_charge > 0 {
        Some(Polarity::Positive)
    } else if net_charge < 0 || acids > 0 {
        Some(Polarity::Negative)
    } else {
        None
    }
}

#[must_use]
pub(crate) fn parse_polarity_tokens(
    charge: Option<&str>,
    ion_mode: Option<&str>,
) -> Option<Polarity> {
    let ch = charge.unwrap_or("").trim();
    let edges = (ch.bytes().next(), ch.bytes().next_back());
    if edges.0 == Some(b'-') || edges.1 == Some(b'-') {
        return Some(Polarity::Negative);
    }
    if edges.0 == Some(b'+') || edges.1 == Some(b'+') {
        return Some(Polarity::Positive);
    }
    let mode = ion_mode.unwrap_or("").trim();
    if mode.eq_ignore_ascii_case("negative") || mode.eq_ignore_ascii_case("neg") || mode == "-" {
        Some(Polarity::Negative)
    } else if mode.eq_ignore_ascii_case("positive")
        || mode.eq_ignore_ascii_case("pos")
        || mode == "+"
    {
        Some(Polarity::Positive)
    } else {
        None
    }
}

fn unwrap_brackets(upper: &str) -> Option<&str> {
    if !upper.contains('[') && !upper.contains(']') {
        return Some(upper);
    }
    let (body, tail) = upper.strip_prefix('[')?.split_once(']')?;
    let valid_tail = tail
        .bytes()
        .all(|b| b.is_ascii_digit() || b == b'+' || b == b'-')
        && !(tail.contains('+') && tail.contains('-'));
    if body.is_empty()
        || body.contains('[')
        || tail.contains('[')
        || tail.contains(']')
        || !valid_tail
    {
        return None;
    }
    Some(body)
}

fn parse_mol_multiplier(tok: &str) -> Option<f64> {
    let trimmed = tok.trim();
    if trimmed.eq_ignore_ascii_case("M") {
        return Some(1.0);
    }
    let (Some(n), rem) = split_leading_u32(trimmed)? else {
        return None;
    };
    rem.eq_ignore_ascii_case("M").then_some(f64::from(n))
}

#[must_use]
pub(crate) fn parse_adduct_term_mass(token: &str) -> Option<f64> {
    let trimmed = token.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("M") {
        return None;
    }
    let (n_opt, sym) = split_leading_u32(trimmed)?;
    let mass = lookup_term_mass(sym)?;
    Some(mass * n_opt.map_or(1.0, f64::from))
}

#[cfg(test)]
pub(crate) fn parse_adduct_mass_components(adduct: &str) -> Option<(f64, f64)> {
    parse_adduct_mass_components_with_polarity(adduct, None)
}

#[cfg(test)]
pub(crate) fn parse_adduct_mass_components_with_polarity(
    adduct: &str,
    ion_polarity: Option<Polarity>,
) -> Option<(f64, f64)> {
    parse_adduct_mass_components_with_context(adduct, ion_polarity, None)
}

pub(crate) fn parse_adduct_mass_components_with_context(
    adduct: &str,
    ion_polarity: Option<Polarity>,
    charge: Option<&str>,
) -> Option<(f64, f64)> {
    let trimmed = adduct.trim();
    if trimmed.is_empty() {
        return None;
    }
    let upper = compact_ascii_upper(trimmed);
    let body = unwrap_brackets(&upper)?;
    if body.is_empty() {
        return None;
    }

    let explicit_pol = parse_adduct_polarity(Some(trimmed));
    let neg_mode = explicit_pol == Some(Polarity::Negative)
        || (explicit_pol.is_none() && ion_polarity == Some(Polarity::Negative));

    let mut mult = 1.0f64;
    let mut shift = 0.0f64;
    let mut saw_mol = false;
    let mut net_charge = 0i32;
    let mut acids = 0u32;

    for (tok, is_plus) in signed_terms(body, true) {
        if tok.is_empty() {
            return None;
        }
        if let Some(m) = parse_adduct_term_mass(tok) {
            let sign: f64 = if is_plus { 1.0 } else { -1.0 };
            shift = sign.mul_add(m, shift);
            fold_charge_and_acid(tok, is_plus, &mut net_charge, &mut acids);
        } else if is_plus
            && !saw_mol
            && let Some(m) = parse_mol_multiplier(tok)
        {
            mult = m;
            saw_mol = true;
        } else {
            return None;
        }
    }
    if !saw_mol {
        return None;
    }

    // Negative-mode shorthand acids (e.g. [M+FA]-) lose protons to satisfy net negative charge.
    if neg_mode && acids > 0 {
        let z = parse_charge_value_u32(charge, Some(trimmed)).unwrap_or(1);
        let target = -i32::try_from(z).unwrap_or(i32::MAX);
        if net_charge > target {
            let deficit = u32::try_from(net_charge.saturating_sub(target)).unwrap_or(0);
            let lost = f64::from(deficit.min(acids));
            shift = lost.mul_add(-HYDROGEN_MASS, shift);
        }
    }
    Some((mult, shift))
}

fn first_digit_run_u32(text: &str) -> Option<u32> {
    let mut acc = 0u64;
    let mut active = false;
    for b in text.bytes() {
        if b.is_ascii_digit() {
            active = true;
            acc = acc.saturating_mul(10).saturating_add(u64::from(b - b'0'));
        } else if active {
            break;
        }
    }
    (active && acc > 0).then(|| u32::try_from(acc).unwrap_or(u32::MAX))
}

fn charge_magnitude(text: &str) -> Option<u32> {
    let trimmed = text.trim();
    if trimmed.bytes().any(|b| b.is_ascii_digit()) {
        return first_digit_run_u32(trimmed);
    }
    let plus = trimmed.bytes().filter(|&b| b == b'+').count();
    let minus = trimmed.bytes().filter(|&b| b == b'-').count();
    match (plus, minus) {
        (n, 0) | (0, n) if n > 0 => Some(u32::try_from(n).unwrap_or(u32::MAX)),
        _ => None,
    }
}

// Net ionic charge of the adduct terms (`M+2H` is `+2`, `M+FA-H` is `-1`).
fn body_net_charge(body: &str) -> i32 {
    let mut net = 0i32;
    let mut acids = 0u32;
    for (tok, is_plus) in signed_terms(body, true) {
        fold_charge_and_acid(tok, is_plus, &mut net, &mut acids);
    }
    net
}

/// Charge magnitude an adduct label states or implies on its own.
///
/// `[M+2H]2+` states `2` in its tail; an unsigned `[M+2H]` and an unbracketed
/// `M+2H` imply `2` through their terms. Returns `None` when the label carries
/// no charge information (for example `[M+FA]`, which needs the polarity).
pub(crate) fn adduct_charge(adduct: &str) -> Option<u32> {
    let upper = compact_ascii_upper(adduct);
    let (body, tail) = match upper.strip_prefix('[').and_then(|r| r.split_once(']')) {
        Some((body, tail)) => (body, Some(tail)),
        None if upper.contains(']') || upper.contains('[') => return None,
        None => (upper.as_str(), None),
    };
    if let Some(magnitude) = tail.and_then(charge_magnitude) {
        return Some(magnitude);
    }
    let net = body_net_charge(body);
    (net != 0).then(|| net.unsigned_abs())
}

/// Polarity from the net ionic charge of an adduct body alone; acid shorthand
/// such as `M+FA` carries no net charge and stays ambiguous (`None`).
pub(crate) fn net_charge_polarity(body: &str) -> Option<Polarity> {
    match body_net_charge(&compact_ascii_upper(body)) {
        n if n > 0 => Some(Polarity::Positive),
        n if n < 0 => Some(Polarity::Negative),
        _ => None,
    }
}

/// Charge magnitude from a `CHARGE=` header alone.
pub(crate) fn header_charge_value(charge: Option<&str>) -> Option<u32> {
    charge.and_then(charge_magnitude)
}

/// Charge used for `m/z`: the `CHARGE` header, else what the adduct states or
/// implies (see [`adduct_charge`]).
pub(crate) fn parse_charge_value_u32(charge: Option<&str>, adduct: Option<&str>) -> Option<u32> {
    header_charge_value(charge).or_else(|| adduct.and_then(adduct_charge))
}

pub(crate) fn parse_charge_value(charge: Option<&str>, adduct: Option<&str>) -> Option<f64> {
    parse_charge_value_u32(charge, adduct).map(f64::from)
}
