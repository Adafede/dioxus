// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Molecular formulas over the elements of small-molecule mass spectrometry.

use std::fmt;
use std::str::FromStr;

/// Mass of the electron (Da, CODATA 2018).
pub const ELECTRON_MASS: f64 = 0.000_548_579_909_065;

/// Elements a [`Formula`] can hold, in Hill order after C and H.
pub const ELEMENTS: [Element; 15] = [
    Element::C,
    Element::H,
    Element::B,
    Element::Br,
    Element::Cl,
    Element::F,
    Element::I,
    Element::K,
    Element::N,
    Element::Na,
    Element::O,
    Element::P,
    Element::S,
    Element::Se,
    Element::Si,
];

/// A chemical element supported by [`Formula`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Element {
    /// Carbon.
    C,
    /// Hydrogen.
    H,
    /// Boron.
    B,
    /// Bromine.
    Br,
    /// Chlorine.
    Cl,
    /// Fluorine.
    F,
    /// Iodine.
    I,
    /// Potassium.
    K,
    /// Nitrogen.
    N,
    /// Sodium.
    Na,
    /// Oxygen.
    O,
    /// Phosphorus.
    P,
    /// Sulfur.
    S,
    /// Selenium.
    Se,
    /// Silicon.
    Si,
}

impl Element {
    /// Element symbol.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::C => "C",
            Self::H => "H",
            Self::B => "B",
            Self::Br => "Br",
            Self::Cl => "Cl",
            Self::F => "F",
            Self::I => "I",
            Self::K => "K",
            Self::N => "N",
            Self::Na => "Na",
            Self::O => "O",
            Self::P => "P",
            Self::S => "S",
            Self::Se => "Se",
            Self::Si => "Si",
        }
    }

    /// Mass of the most abundant isotope (Da; AME2012, as tabulated in the NIST
    /// Atomic Weights and Isotopic Compositions database).
    #[must_use]
    pub const fn monoisotopic_mass(self) -> f64 {
        match self {
            Self::C => 12.0,
            Self::H => 1.007_825_032_23,
            Self::B => 11.009_305_36,
            Self::Br => 78.918_337_6,
            Self::Cl => 34.968_852_682,
            Self::F => 18.998_403_162_73,
            Self::I => 126.904_471_9,
            Self::K => 38.963_706_486_4,
            Self::N => 14.003_074_004_43,
            Self::Na => 22.989_769_282_0,
            Self::O => 15.994_914_619_57,
            Self::P => 30.973_761_998_42,
            Self::S => 31.972_071_174_4,
            Self::Se => 79.916_521_8,
            Self::Si => 27.976_926_534_65,
        }
    }

    /// Valence used by the ring-and-double-bond count.
    #[must_use]
    pub const fn valence(self) -> u32 {
        match self {
            Self::C | Self::Si => 4,
            Self::N | Self::P | Self::B => 3,
            Self::O | Self::S | Self::Se => 2,
            Self::H | Self::F | Self::Cl | Self::Br | Self::I | Self::Na | Self::K => 1,
        }
    }

    const fn slot(self) -> usize {
        self as usize
    }
}

/// Element counts of a neutral molecule or of an ion's atoms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Formula {
    counts: [u32; 15],
}

/// Why a formula string was rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormulaError {
    /// A symbol is not in [`ELEMENTS`].
    UnknownElement(String),
    /// The text holds something other than element symbols and counts.
    Syntax(String),
    /// A count does not fit.
    Overflow,
}

impl fmt::Display for FormulaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownElement(s) => write!(f, "unknown element `{s}`"),
            Self::Syntax(s) => write!(f, "cannot read formula `{s}`"),
            Self::Overflow => f.write_str("element count too large"),
        }
    }
}

impl std::error::Error for FormulaError {}

/// Monoisotopic masses (Da) aligned with [`ELEMENTS`].
const MASSES: [f64; 15] = [
    12.0,
    1.007_825_032_23,
    11.009_305_36,
    78.918_337_6,
    34.968_852_682,
    18.998_403_162_73,
    126.904_471_9,
    38.963_706_486_4,
    14.003_074_004_43,
    22.989_769_282_0,
    15.994_914_619_57,
    30.973_761_998_42,
    31.972_071_174_4,
    79.916_521_8,
    27.976_926_534_65,
];

/// `valence - 2` aligned with [`ELEMENTS`] for exact integer `2 * RDBE`.
const VALENCE_MINUS_TWO: [i64; 15] = [2, -1, 1, -1, -1, -1, -1, -1, 1, -1, 0, 1, 0, 0, 2];

fn i64_to_f64_exact(val: i64) -> f64 {
    if let Ok(small) = i32::try_from(val) {
        return f64::from(small);
    }
    let mag = val.unsigned_abs().min(1_u64 << 53);
    let hi = u32::try_from(mag >> 32).unwrap_or(0);
    let lo = u32::try_from(mag & u64::from(u32::MAX)).unwrap_or(0);
    let f = f64::from(hi).mul_add(4_294_967_296.0, f64::from(lo));
    if val < 0 { -f } else { f }
}

impl Formula {
    /// The empty formula.
    #[must_use]
    pub const fn empty() -> Self {
        Self { counts: [0; 15] }
    }

    /// Count of `element`.
    #[must_use]
    pub fn count(&self, element: Element) -> u32 {
        self.counts.get(element.slot()).copied().unwrap_or(0)
    }

    /// Sets the count of `element`.
    pub fn set(&mut self, element: Element, count: u32) {
        if let Some(slot) = self.counts.get_mut(element.slot()) {
            *slot = count;
        }
    }

    /// `(element, count)` pairs with a non-zero count, in Hill order.
    pub fn elements(&self) -> impl Iterator<Item = (Element, u32)> + '_ {
        ELEMENTS
            .into_iter()
            .zip(self.counts)
            .filter(|&(_, n)| n > 0)
    }

    /// `true` when no element is present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.counts.iter().all(|&n| n == 0)
    }

    /// Monoisotopic mass of the neutral atoms (Da), evaluated as a branchless
    /// 15-lane dot product.
    #[must_use]
    pub fn monoisotopic_mass(&self) -> f64 {
        self.counts
            .iter()
            .zip(MASSES)
            .fold(0.0_f64, |acc, (&n, m)| m.mul_add(f64::from(n), acc))
    }

    /// `m/z` of this formula carrying `charge` (electrons removed for a
    /// positive charge, added for a negative one); `None` for zero charge.
    #[must_use]
    pub fn ion_mz(&self, charge: i32) -> Option<f64> {
        if charge == 0 {
            return None;
        }
        let z = f64::from(charge);
        Some((self.monoisotopic_mass() - z * ELECTRON_MASS) / z.abs())
    }

    /// Exact integer `2 * RDBE = 2 + Σ n_i (v_i − 2)`.
    ///
    /// An even-electron ion has odd `twice_rdbe`; a closed-shell neutral has
    /// even `twice_rdbe`. Evaluating parity in integer arithmetic avoids
    /// floating-point rounding drift.
    #[must_use]
    pub fn twice_rdbe(&self) -> i64 {
        self.counts
            .iter()
            .zip(VALENCE_MINUS_TWO)
            .fold(2_i64, |acc, (&n, dv)| {
                acc.saturating_add(i64::from(n).saturating_mul(dv))
            })
    }

    /// Rings plus double bonds, `1 + Σ n (v − 2) / 2`. An even-electron ion
    /// has a half-integer value, a neutral closed-shell molecule an integer.
    #[must_use]
    pub fn rdbe(&self) -> f64 {
        0.5 * i64_to_f64_exact(self.twice_rdbe())
    }

    /// Element-wise sum; `None` on overflow.
    #[must_use]
    pub fn checked_add(&self, other: &Self) -> Option<Self> {
        let mut out = *self;
        for (a, b) in out.counts.iter_mut().zip(other.counts) {
            *a = a.checked_add(b)?;
        }
        Some(out)
    }

    /// Element-wise difference; `None` when `other` is not contained in `self`.
    #[must_use]
    pub fn checked_sub(&self, other: &Self) -> Option<Self> {
        let mut out = *self;
        for (a, b) in out.counts.iter_mut().zip(other.counts) {
            *a = a.checked_sub(b)?;
        }
        Some(out)
    }

    /// Multiplies every count by `factor`; `None` on overflow.
    #[must_use]
    pub fn checked_mul(&self, factor: u32) -> Option<Self> {
        let mut out = *self;
        for a in &mut out.counts {
            *a = a.checked_mul(factor)?;
        }
        Some(out)
    }

    /// `true` when every count of `self` is at most that of `other`.
    #[must_use]
    pub fn is_subformula_of(&self, other: &Self) -> bool {
        self.counts.iter().zip(other.counts).all(|(a, b)| *a <= b)
    }
}

const fn element_from_bytes(symbol: &[u8]) -> Option<Element> {
    match symbol {
        b"C" => Some(Element::C),
        b"H" => Some(Element::H),
        b"B" => Some(Element::B),
        b"Br" => Some(Element::Br),
        b"Cl" => Some(Element::Cl),
        b"F" => Some(Element::F),
        b"I" => Some(Element::I),
        b"K" => Some(Element::K),
        b"N" => Some(Element::N),
        b"Na" => Some(Element::Na),
        b"O" => Some(Element::O),
        b"P" => Some(Element::P),
        b"S" => Some(Element::S),
        b"Se" => Some(Element::Se),
        b"Si" => Some(Element::Si),
        _ => None,
    }
}

fn skip_ws_bytes(bytes: &[u8], mut idx: usize) -> usize {
    while let Some(&b) = bytes.get(idx) {
        if b.is_ascii_whitespace() {
            idx += 1;
        } else {
            break;
        }
    }
    idx
}

fn parse_formula_bytes(text: &str) -> Result<Formula, FormulaError> {
    let bytes = text.as_bytes();
    let mut out = Formula::empty();
    let mut idx = skip_ws_bytes(bytes, 0);
    if idx >= bytes.len() {
        return Err(FormulaError::Syntax(text.to_string()));
    }
    while idx < bytes.len() {
        let Some(&first) = bytes.get(idx) else {
            break;
        };
        if !first.is_ascii_uppercase() {
            // Fall back to Unicode whitespace skipping if a multi-byte char appears.
            if first >= 0x80
                && let Some(ch) = text.get(idx..).and_then(|s| s.chars().next())
                && ch.is_whitespace()
            {
                idx = skip_ws_bytes(bytes, idx + ch.len_utf8());
                continue;
            }
            return Err(FormulaError::Syntax(text.to_string()));
        }
        let sym_start = idx;
        idx += 1;
        let next_after_ws = skip_ws_bytes(bytes, idx);
        let sym_buf;
        let sym_slice = if let Some(&lower) = bytes.get(next_after_ws)
            && lower.is_ascii_lowercase()
        {
            sym_buf = [first, lower];
            idx = next_after_ws + 1;
            sym_buf.as_slice()
        } else {
            bytes.get(sym_start..idx).unwrap_or_default()
        };
        let element = element_from_bytes(sym_slice).ok_or_else(|| {
            FormulaError::UnknownElement(String::from_utf8_lossy(sym_slice).into_owned())
        })?;
        idx = skip_ws_bytes(bytes, idx);
        let mut count = 0_u32;
        let mut saw_digit = false;
        while let Some(&b) = bytes.get(idx) {
            if b.is_ascii_digit() {
                saw_digit = true;
                count = count
                    .checked_mul(10)
                    .and_then(|c| c.checked_add(u32::from(b - b'0')))
                    .ok_or(FormulaError::Overflow)?;
                idx += 1;
                idx = skip_ws_bytes(bytes, idx);
            } else {
                break;
            }
        }
        let n = if saw_digit { count } else { 1 };
        let total = out
            .count(element)
            .checked_add(n)
            .ok_or(FormulaError::Overflow)?;
        out.set(element, total);
    }
    Ok(out)
}

impl FromStr for Formula {
    type Err = FormulaError;

    /// Reads element symbols with optional counts, such as `C8H10N4O2`.
    /// Whitespace is ignored and a symbol may repeat (`CH3COOH`).
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        parse_formula_bytes(text)
    }
}

impl fmt::Display for Formula {
    /// Hill notation: C, then H, then the rest alphabetically.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (element, n) in self.elements() {
            f.write_str(element.symbol())?;
            if n > 1 {
                write!(f, "{n}")?;
            }
        }
        Ok(())
    }
}
