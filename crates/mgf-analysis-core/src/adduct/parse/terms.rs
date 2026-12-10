// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Neutral adduct term mass table and signed-token scanner.

use super::{AMMONIUM_MASS, HYDROGEN_MASS, MASS_N, POTASSIUM_MASS, SODIUM_MASS};

const M_C: f64 = 12.0;
const M_O: f64 = 15.994_914_619_57;
const M_F: f64 = 18.998_403_162_73;
const M_S: f64 = 31.972_071_174_4;
const M_MG: f64 = 23.985_041_7;
const M_CL: f64 = 34.968_852_68;
const M_CA: f64 = 39.962_590_98;
const M_FE: f64 = 55.934_937_5;
const M_BR: f64 = 78.918_337_1;

const M_FA: f64 = M_C + 2.0 * HYDROGEN_MASS + 2.0 * M_O;
const M_HCOO: f64 = M_C + HYDROGEN_MASS + 2.0 * M_O;
const M_HCOONA: f64 = M_C + HYDROGEN_MASS + SODIUM_MASS + 2.0 * M_O;
const M_HAC: f64 = 2.0 * M_C + 4.0 * HYDROGEN_MASS + 2.0 * M_O;
const M_OAC: f64 = 2.0 * M_C + 3.0 * HYDROGEN_MASS + 2.0 * M_O;
const M_ACN: f64 = 2.0 * M_C + 3.0 * HYDROGEN_MASS + MASS_N;
const M_DMSO: f64 = 2.0 * M_C + 6.0 * HYDROGEN_MASS + M_O + M_S;
const M_IPA: f64 = 3.0 * M_C + 8.0 * HYDROGEN_MASS + M_O;
const M_TFA: f64 = 2.0 * M_C + HYDROGEN_MASS + 3.0 * M_F + 2.0 * M_O;
const M_CF3COO: f64 = 2.0 * M_C + 3.0 * M_F + 2.0 * M_O;
const M_MEOH: f64 = M_C + 4.0 * HYDROGEN_MASS + M_O;
const M_H2O: f64 = 2.0 * HYDROGEN_MASS + M_O;
const M_NH3: f64 = MASS_N + 3.0 * HYDROGEN_MASS;
const M_CO: f64 = M_C + M_O;
const M_CO2: f64 = M_C + 2.0 * M_O;
const M_C2H4: f64 = 2.0 * M_C + 4.0 * HYDROGEN_MASS;
const M_OH: f64 = M_O + HYDROGEN_MASS;

#[derive(Clone, Copy)]
struct TermSpec {
    mass: f64,
    ionic_charge: i32,
    shorthand_acid: bool,
}

const fn term(mass: f64, ionic_charge: i32, shorthand_acid: bool) -> TermSpec {
    TermSpec {
        mass,
        ionic_charge,
        shorthand_acid,
    }
}

fn lookup_term(sym: &str) -> Option<TermSpec> {
    let spec = match sym {
        "FA" | "HCOOH" | "FORMICACID" | "HFA" => term(M_FA, 0, true),
        "HCOO" | "FORMAT" | "FORMATE" => term(M_HCOO, -1, false),
        "HCOONA" | "NACHO2" | "NAHCOO" | "NAHCO2" | "CHNAO2" => term(M_HCOONA, 0, false),
        "HAC" | "HACETIC" | "ACETICACID" | "CH3COOH" => term(M_HAC, 0, true),
        "CH3COO" | "ACETATE" | "OAC" => term(M_OAC, -1, false),
        "ACN" | "CH3CN" => term(M_ACN, 0, false),
        "DMSO" => term(M_DMSO, 0, false),
        "ISOPROP" | "IPA" | "C3H8O" => term(M_IPA, 0, false),
        "TFA" | "CF3COOH" => term(M_TFA, 0, true),
        "CF3COO" => term(M_CF3COO, -1, false),
        "MEOH" | "CH3OH" => term(M_MEOH, 0, false),
        "H2O" => term(M_H2O, 0, false),
        "NH3" => term(M_NH3, 0, false),
        "CO" => term(M_CO, 0, false),
        "CO2" => term(M_CO2, 0, false),
        "O" => term(M_O, 0, false),
        "C2H4" => term(M_C2H4, 0, false),
        "H" => term(HYDROGEN_MASS, 1, false),
        "NA" => term(SODIUM_MASS, 1, false),
        "K" => term(POTASSIUM_MASS, 1, false),
        "NH4" => term(AMMONIUM_MASS, 1, false),
        "MG" => term(M_MG, 2, false),
        "CA" => term(M_CA, 2, false),
        "FE" => term(M_FE, 2, false),
        "CL" => term(M_CL, -1, false),
        "BR" => term(M_BR, -1, false),
        "OH" => term(M_OH, -1, false),
        _ => return None,
    };
    Some(spec)
}

pub(in crate::adduct) struct SignedTerms<'a> {
    rest: &'a str,
    next_plus: bool,
    done: bool,
}

impl<'a> Iterator for SignedTerms<'a> {
    type Item = (&'a str, bool);

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let sign = self.next_plus;
        let Some(pos) = self.rest.bytes().position(|b| matches!(b, b'+' | b'-')) else {
            self.done = true;
            return Some((self.rest, sign));
        };
        let seg = self.rest.get(..pos).unwrap_or("");
        self.next_plus = self.rest.as_bytes().get(pos) == Some(&b'+');
        self.rest = self.rest.get(pos + 1..).unwrap_or("");
        Some((seg, sign))
    }
}

pub(in crate::adduct) const fn signed_terms(body: &str, init_plus: bool) -> SignedTerms<'_> {
    SignedTerms {
        rest: body,
        next_plus: init_plus,
        done: false,
    }
}

pub(in crate::adduct) fn split_leading_u32(text: &str) -> Option<(Option<u32>, &str)> {
    let split = text
        .bytes()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(text.len());
    if split == 0 {
        return Some((None, text));
    }
    let n = text.get(..split)?.parse::<u32>().ok()?;
    if n == 0 {
        return None;
    }
    Some((Some(n), text.get(split..).unwrap_or("").trim()))
}

pub(in crate::adduct) fn is_mol_prefix(tok: &str) -> bool {
    tok == "M" || split_leading_u32(tok).is_some_and(|(n, s)| n.is_some() && s == "M")
}

pub(super) fn fold_charge_and_acid(tok: &str, is_plus: bool, charge: &mut i32, acids: &mut u32) {
    let Some((n_opt, sym)) = split_leading_u32(tok.trim()) else {
        return;
    };
    let Some(spec) = lookup_term(sym) else {
        return;
    };
    let count = n_opt.unwrap_or(1);
    if spec.ionic_charge != 0 {
        let signed_unit = if is_plus {
            spec.ionic_charge
        } else {
            -spec.ionic_charge
        };
        let delta = signed_unit.saturating_mul(i32::try_from(count).unwrap_or(i32::MAX));
        *charge = charge.saturating_add(delta);
    }
    if is_plus && spec.shorthand_acid {
        *acids = acids.saturating_add(count);
    }
}

pub(super) fn lookup_term_mass(sym: &str) -> Option<f64> {
    lookup_term(sym).map(|spec| spec.mass)
}
