// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Adduct chemical family classification and display metadata.

use super::parse::{compact_ascii_upper, is_mol_prefix, signed_terms, split_leading_u32};

/// Coarse chemical family assigned to an adduct annotation.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum AdductFamily {
    /// Protonated ions such as `[M+H]+` or `[M+2H]2+`.
    Protonated,
    /// Deprotonated ions such as `[M-H]-` or `[M-2H]2-`.
    Deprotonated,
    /// Alkali metal or ammonium adducts (`Na`, `K`, `NH4`).
    AlkaliAmmonium,
    /// Divalent/trivalent metal complexes (`Mg`, `Ca`, `Fe`).
    MetalComplex,
    /// Halide adducts (`Cl`, `Br`).
    Halide,
    /// Unclassified, mixed, or radical adduct forms.
    Other,
}

impl AdductFamily {
    #[must_use]
    pub(crate) fn from_label(label: &str) -> Self {
        const POS_H: u8 = 0x01;
        const NEG_H: u8 = 0x02;
        const ALKALI: u8 = 0x04;
        const METAL: u8 = 0x08;
        const HALIDE: u8 = 0x10;
        const OTHER: u8 = 0x20;

        match label {
            "[M+H]+" | "[M+2H]2+" | "M+H" | "M+2H" => return Self::Protonated,
            "[M-H]-" | "[M-2H]2-" | "M-H" | "M-2H" => return Self::Deprotonated,
            "[M+Na]+" | "[M+K]+" | "[M+NH4]+" | "[M+2Na]2+" => return Self::AlkaliAmmonium,
            "[M]+" | "[M]-" | "[M]2+" => return Self::Other,
            _ => {}
        }

        let upper = compact_ascii_upper(label);
        let body = upper
            .strip_prefix('[')
            .and_then(|rest| rest.split_once(']').map(|(inner, _)| inner))
            .unwrap_or(&upper);
        if body.is_empty() {
            return Self::Other;
        }

        let mut flags = 0u8;
        let mut pending_mol = true;
        for (tok, is_plus) in signed_terms(body, true) {
            if pending_mol && is_plus && is_mol_prefix(tok) {
                pending_mol = false;
                continue;
            }
            if tok.is_empty() {
                continue;
            }
            let sym = split_leading_u32(tok).map_or(tok, |(_, s)| s);
            flags |= match sym {
                "MG" | "CA" | "FE" => METAL,
                "CL" | "BR" => HALIDE,
                "H" if is_plus => POS_H,
                "NA" | "K" | "NH4" if is_plus => ALKALI,
                "H" => NEG_H,
                "H2O" | "NH3" | "CO" | "CO2" | "MEOH" | "CH3OH" | "ACN" | "CH3CN" if !is_plus => 0,
                _ => OTHER,
            };
        }

        if flags & METAL != 0 {
            Self::MetalComplex
        } else if flags & HALIDE != 0 {
            Self::Halide
        } else {
            match flags {
                POS_H => Self::Protonated,
                NEG_H => Self::Deprotonated,
                ALKALI => Self::AlkaliAmmonium,
                _ => Self::Other,
            }
        }
    }

    /// Display label used in legends and diagnostic summaries.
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

    /// Stable ordering rank in `0..=5`.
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
