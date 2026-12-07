// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Const atomic/adduct masses and low-level adduct token parsing.

use std::ops::ControlFlow;

use super::{Polarity, parse_adduct_polarity};

/// 2022 CODATA electron rest mass (Da).
pub(crate) const ELECTRON_MASS: f64 = 0.000_548_579_909_044_1;
/// Monoisotopic hydrogen mass (CIAAW, Da).
pub(crate) const HYDROGEN_MASS: f64 = 1.007_825_032_2;
const NITROGEN_MASS: f64 = 14.003_074_004;
/// Neutral NH4 radical mass (electron charge adjusted separately per z).
pub(crate) const AMMONIUM_MASS: f64 = NITROGEN_MASS + (4.0 * HYDROGEN_MASS);
/// Monoisotopic sodium-23 mass (CIAAW, Da).
pub(crate) const SODIUM_MASS: f64 = 22.989_769_28;
/// Monoisotopic potassium-39 mass (CIAAW, Da).
pub(crate) const POTASSIUM_MASS: f64 = 38.963_706_49;

const CARBON_MASS: f64 = 12.0;
const OXYGEN_MASS: f64 = 15.994_914_619_57;
const FLUORINE_MASS: f64 = 18.998_403_162_73;
const SULFUR_MASS: f64 = 31.972_071_174_4;
/// Monoisotopic magnesium-24 mass (CIAAW, Da).
const MAGNESIUM_MASS: f64 = 23.985_041_7;
/// Monoisotopic chlorine-35 mass (CIAAW, Da).
const CHLORINE_MASS: f64 = 34.968_852_68;
/// Monoisotopic calcium-40 mass (CIAAW, Da).
const CALCIUM_MASS: f64 = 39.962_590_98;
/// Monoisotopic iron-56 mass (CIAAW, Da).
const IRON_MASS: f64 = 55.934_937_5;
/// Monoisotopic bromine-79 mass (CIAAW, Da).
const BROMINE_MASS: f64 = 78.918_337_1;
const ETHYLENE_MASS: f64 = 2.0 * CARBON_MASS + 4.0 * HYDROGEN_MASS;
const HYDROXYL_MASS: f64 = OXYGEN_MASS + HYDROGEN_MASS;

const FORMIC_ACID_MASS: f64 = CARBON_MASS + 2.0 * HYDROGEN_MASS + 2.0 * OXYGEN_MASS;
const FORMATE_MASS: f64 = CARBON_MASS + HYDROGEN_MASS + 2.0 * OXYGEN_MASS;
const SODIUM_FORMATE_MASS: f64 = CARBON_MASS + HYDROGEN_MASS + SODIUM_MASS + 2.0 * OXYGEN_MASS;
const ACETIC_ACID_MASS: f64 = 2.0 * CARBON_MASS + 4.0 * HYDROGEN_MASS + 2.0 * OXYGEN_MASS;
const ACETATE_MASS: f64 = 2.0 * CARBON_MASS + 3.0 * HYDROGEN_MASS + 2.0 * OXYGEN_MASS;
const ACETONITRILE_MASS: f64 = 2.0 * CARBON_MASS + 3.0 * HYDROGEN_MASS + NITROGEN_MASS;
const DMSO_MASS: f64 = 2.0 * CARBON_MASS + 6.0 * HYDROGEN_MASS + OXYGEN_MASS + SULFUR_MASS;
const ISOPROPANOL_MASS: f64 = 3.0 * CARBON_MASS + 8.0 * HYDROGEN_MASS + OXYGEN_MASS;
const TFA_MASS: f64 = 2.0 * CARBON_MASS + HYDROGEN_MASS + 3.0 * FLUORINE_MASS + 2.0 * OXYGEN_MASS;
const TRIFLUOROACETATE_MASS: f64 = 2.0 * CARBON_MASS + 3.0 * FLUORINE_MASS + 2.0 * OXYGEN_MASS;
const METHANOL_MASS: f64 = CARBON_MASS + 4.0 * HYDROGEN_MASS + OXYGEN_MASS;
const WATER_MASS: f64 = 2.0 * HYDROGEN_MASS + OXYGEN_MASS;
const AMMONIA_MASS: f64 = NITROGEN_MASS + 3.0 * HYDROGEN_MASS;
const CO_MASS: f64 = CARBON_MASS + OXYGEN_MASS;
const CO2_MASS: f64 = CARBON_MASS + 2.0 * OXYGEN_MASS;

pub(crate) fn compact_ascii_upper(text: &str) -> String {
    text.chars()
        .filter(|ch| !ch.is_whitespace())
        .map(|ch| ch.to_ascii_uppercase())
        .collect()
}

fn is_shorthand_acid_symbol(symbol: &str) -> bool {
    matches!(
        symbol,
        "FA" | "HCOOH"
            | "FORMICACID"
            | "HFA"
            | "HAC"
            | "HACETIC"
            | "ACETICACID"
            | "CH3COOH"
            | "TFA"
            | "CF3COOH"
    )
}

fn explicit_ionic_charge_per_unit(symbol: &str) -> i32 {
    match symbol {
        "H" | "NA" | "K" | "NH4" => 1,
        "MG" | "CA" | "FE" => 2,
        "CL" | "BR" | "HCOO" | "FORMAT" | "FORMATE" | "CH3COO" | "ACETATE" | "OAC" | "CF3COO"
        | "OH" => -1,
        _ => 0,
    }
}

/// Infers polarity for unbracketed adduct forms like `"M+H"` or `"M-H"`.
#[must_use]
pub(crate) fn parse_unbracketed_polarity(adduct: &str) -> Option<Polarity> {
    let compact = compact_ascii_upper(adduct);
    if compact.contains('[') || compact.contains(']') || compact.is_empty() {
        return None;
    }
    let mut explicit_charge = 0i32;
    let mut positive_acid_count = 0u32;
    let mut is_first = true;
    for_each_signed_token(&compact, false, |token, is_plus| {
        if is_first && !is_plus {
            is_first = false;
            return ControlFlow::Continue(());
        }
        is_first = false;
        accumulate_charge_and_acid(
            token,
            is_plus,
            &mut explicit_charge,
            &mut positive_acid_count,
        );
        ControlFlow::Continue(())
    });
    if explicit_charge > 0 {
        Some(Polarity::Positive)
    } else if explicit_charge < 0 || positive_acid_count > 0 {
        Some(Polarity::Negative)
    } else {
        None
    }
}

fn for_each_signed_token(
    body: &str,
    initial_plus: bool,
    mut visit: impl FnMut(&str, bool) -> ControlFlow<()>,
) {
    let mut start = 0usize;
    let mut is_plus = initial_plus;
    for (idx, byte) in body.bytes().enumerate() {
        if matches!(byte, b'+' | b'-') {
            if visit(body.get(start..idx).unwrap_or(""), is_plus).is_break() {
                return;
            }
            start = idx + 1;
            is_plus = byte == b'+';
        }
    }
    let _ = visit(body.get(start..).unwrap_or(""), is_plus);
}

fn accumulate_charge_and_acid(
    token: &str,
    is_plus: bool,
    explicit_charge: &mut i32,
    positive_acid_count: &mut u32,
) {
    let Some((count_opt, symbol)) = split_leading_u32(token.trim()) else {
        return;
    };
    let count = count_opt.unwrap_or(1);
    let unit_charge = explicit_ionic_charge_per_unit(symbol);
    if unit_charge != 0 {
        let count_i32 = i32::try_from(count).unwrap_or(i32::MAX);
        let signed_charge = if is_plus {
            unit_charge.saturating_mul(count_i32)
        } else {
            (-unit_charge).saturating_mul(count_i32)
        };
        *explicit_charge = explicit_charge.saturating_add(signed_charge);
    }
    if is_plus && is_shorthand_acid_symbol(symbol) {
        *positive_acid_count = positive_acid_count.saturating_add(count);
    }
}

/// Resolves ion [`Polarity`] from `CHARGE=` signs or fallback `IONMODE=`.
#[must_use]
pub(crate) fn parse_polarity_tokens(
    charge: Option<&str>,
    ion_mode: Option<&str>,
) -> Option<Polarity> {
    let charge_text = charge.unwrap_or("").trim();
    let first = charge_text.bytes().next();
    let last = charge_text.bytes().next_back();
    if first == Some(b'-') || last == Some(b'-') {
        return Some(Polarity::Negative);
    }
    if first == Some(b'+') || last == Some(b'+') {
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

fn split_leading_u32(trimmed: &str) -> Option<(Option<u32>, &str)> {
    let digits_end = trimmed
        .bytes()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(trimmed.len());
    if digits_end == 0 {
        return Some((None, trimmed));
    }
    let count = trimmed.get(..digits_end)?.parse::<u32>().ok()?;
    if count == 0 {
        return None;
    }
    let rem = trimmed.get(digits_end..).unwrap_or("").trim();
    Some((Some(count), rem))
}

pub(super) fn split_leading_count(trimmed: &str) -> Option<(Option<f64>, &str)> {
    split_leading_u32(trimmed).map(|(count, rem)| (count.map(f64::from), rem))
}

/// Computes the exact neutral/ionic mass contribution of an adduct token (e.g. `"2H"`, `"ACN"`).
#[must_use]
pub(crate) fn parse_adduct_term_mass(token: &str) -> Option<f64> {
    let trimmed = token.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("M") {
        return None;
    }
    let (count_opt, symbol) = split_leading_count(trimmed)?;
    let multiplier = count_opt.unwrap_or(1.0);
    let term_mass = match symbol {
        "FA" | "HCOOH" | "FORMICACID" | "HFA" => FORMIC_ACID_MASS,
        "HCOO" | "FORMAT" | "FORMATE" => FORMATE_MASS,
        "HCOONA" | "NACHO2" | "NAHCOO" | "NAHCO2" | "CHNAO2" => SODIUM_FORMATE_MASS,
        "HAC" | "HACETIC" | "ACETICACID" | "CH3COOH" => ACETIC_ACID_MASS,
        "CH3COO" | "ACETATE" | "OAC" => ACETATE_MASS,
        "ACN" | "CH3CN" => ACETONITRILE_MASS,
        "DMSO" => DMSO_MASS,
        "ISOPROP" | "IPA" | "C3H8O" => ISOPROPANOL_MASS,
        "TFA" | "CF3COOH" => TFA_MASS,
        "CF3COO" => TRIFLUOROACETATE_MASS,
        "MEOH" | "CH3OH" => METHANOL_MASS,
        "H2O" => WATER_MASS,
        "NH3" => AMMONIA_MASS,
        "CO" => CO_MASS,
        "CO2" => CO2_MASS,
        "O" => OXYGEN_MASS,
        "C2H4" => ETHYLENE_MASS,
        "H" => HYDROGEN_MASS,
        "NA" => SODIUM_MASS,
        "K" => POTASSIUM_MASS,
        "MG" => MAGNESIUM_MASS,
        "CA" => CALCIUM_MASS,
        "FE" => IRON_MASS,
        "CL" => CHLORINE_MASS,
        "BR" => BROMINE_MASS,
        "NH4" => AMMONIUM_MASS,
        "OH" => HYDROXYL_MASS,
        _ => return None,
    };
    Some(term_mass * multiplier)
}

struct AdductAccumulator {
    multiplier: f64,
    shift: f64,
    saw_molecule_term: bool,
    saw_unsupported_token: bool,
    positive_acid_count: u32,
    explicit_charge: i32,
}

impl AdductAccumulator {
    const fn new() -> Self {
        Self {
            multiplier: 1.0,
            shift: 0.0,
            saw_molecule_term: false,
            saw_unsupported_token: false,
            positive_acid_count: 0,
            explicit_charge: 0,
        }
    }

    fn apply_token(&mut self, token: &str, is_plus: bool) {
        if token.is_empty() {
            self.saw_unsupported_token = true;
            return;
        }
        if let Some(token_mass) = parse_adduct_term_mass(token) {
            let sign: f64 = if is_plus { 1.0 } else { -1.0 };
            self.shift = sign.mul_add(token_mass, self.shift);
            accumulate_charge_and_acid(
                token,
                is_plus,
                &mut self.explicit_charge,
                &mut self.positive_acid_count,
            );
        } else if let Some(token_multiplier) = parse_multiplicity_token(token)
            && is_plus
            && !self.saw_molecule_term
        {
            self.multiplier = token_multiplier;
            self.saw_molecule_term = true;
        } else {
            self.saw_unsupported_token = true;
        }
    }
}

fn strip_adduct_brackets(normalized: &str) -> Option<&str> {
    if !normalized.contains('[') && !normalized.contains(']') {
        return Some(normalized);
    }
    let inner = normalized.strip_prefix('[')?;
    let (body, suffix) = inner.split_once(']')?;
    if body.is_empty()
        || body.contains('[')
        || suffix.contains('[')
        || suffix.contains(']')
        || !is_valid_adduct_suffix(suffix)
    {
        return None;
    }
    Some(body)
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
    let normalized = compact_ascii_upper(trimmed);
    let body = strip_adduct_brackets(&normalized)?;
    if body.is_empty() {
        return None;
    }
    let bracket_polarity = parse_adduct_polarity(Some(trimmed));
    let is_negative = bracket_polarity == Some(Polarity::Negative)
        || (bracket_polarity.is_none() && ion_polarity == Some(Polarity::Negative));

    let mut acc = AdductAccumulator::new();
    for_each_signed_token(body, true, |token, is_plus| {
        acc.apply_token(token, is_plus);
        ControlFlow::Continue(())
    });

    if acc.saw_unsupported_token || !acc.saw_molecule_term {
        return None;
    }

    if is_negative && acc.positive_acid_count > 0 {
        let charge_mag = parse_charge_value_u32(charge, Some(trimmed)).unwrap_or(1);
        let target_charge = -i32::try_from(charge_mag).unwrap_or(i32::MAX);
        if acc.explicit_charge > target_charge {
            let deficit =
                u32::try_from(acc.explicit_charge.saturating_sub(target_charge)).unwrap_or(0);
            let deprotonated = deficit.min(acc.positive_acid_count);
            acc.shift -= f64::from(deprotonated) * HYDROGEN_MASS;
        }
    }

    Some((acc.multiplier, acc.shift))
}

fn is_valid_adduct_suffix(suffix: &str) -> bool {
    suffix
        .chars()
        .all(|c| c.is_ascii_digit() || c == '+' || c == '-')
        && !(suffix.contains('+') && suffix.contains('-'))
}

fn parse_multiplicity_token(token: &str) -> Option<f64> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.eq_ignore_ascii_case("M") {
        return Some(1.0);
    }
    let (Some(mult), rem) = split_leading_count(trimmed)? else {
        return None;
    };
    rem.eq_ignore_ascii_case("M").then_some(mult)
}

pub(crate) fn parse_charge_value_u32(charge: Option<&str>, adduct: Option<&str>) -> Option<u32> {
    charge.and_then(parse_charge_magnitude_u32).or_else(|| {
        adduct?
            .trim()
            .split_once(']')
            .and_then(|(_, suffix)| parse_charge_magnitude_u32(suffix))
    })
}

pub(crate) fn parse_charge_value(charge: Option<&str>, adduct: Option<&str>) -> Option<f64> {
    parse_charge_value_u32(charge, adduct).map(f64::from)
}

fn parse_charge_magnitude_u32(text: &str) -> Option<u32> {
    let trimmed = text.trim();
    if let Some(parsed) = parse_ascii_digits_u32(trimmed) {
        return Some(parsed);
    }
    let plus_count = trimmed.bytes().filter(|&b| b == b'+').count();
    let minus_count = trimmed.bytes().filter(|&b| b == b'-').count();
    if plus_count > 0 && minus_count == 0 {
        return Some(u32::try_from(plus_count).unwrap_or(u32::MAX));
    }
    if minus_count > 0 && plus_count == 0 {
        return Some(u32::try_from(minus_count).unwrap_or(u32::MAX));
    }
    None
}

fn parse_ascii_digits_u32(text: &str) -> Option<u32> {
    let mut acc = 0u64;
    let mut saw_digit = false;
    for byte in text.bytes() {
        if byte.is_ascii_digit() {
            saw_digit = true;
            acc = acc
                .saturating_mul(10)
                .saturating_add(u64::from(byte - b'0'));
        } else if saw_digit {
            break;
        }
    }
    (saw_digit && acc > 0).then(|| u32::try_from(acc).unwrap_or(u32::MAX))
}
