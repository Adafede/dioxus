// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Adduct notation such as `[M+H]+`, `[2M+Na]+`, `[M+H-H2O]+` or `[M+2H]2+`.

use std::str::FromStr;

use crate::formula::Formula;

/// A precursor ion type: `multimer` copies of M, atoms gained and lost, and
/// the charge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adduct {
    /// Copies of the neutral molecule (`2` for `[2M+H]+`).
    pub multimer: u32,
    /// Atoms added to the molecule.
    pub gained: Formula,
    /// Atoms removed from the molecule.
    pub lost: Formula,
    /// Signed charge of the ion.
    pub charge: i32,
}

impl Adduct {
    /// Atoms of the ion formed from `neutral`; `None` when it lacks the atoms
    /// the adduct removes.
    #[must_use]
    pub fn ion_formula(&self, neutral: &Formula) -> Option<Formula> {
        neutral
            .checked_mul(self.multimer)?
            .checked_add(&self.gained)?
            .checked_sub(&self.lost)
    }

    /// `m/z` of the ion formed from `neutral`.
    #[must_use]
    pub fn ion_mz(&self, neutral: &Formula) -> Option<f64> {
        self.ion_formula(neutral)?.ion_mz(self.charge)
    }
}

fn parse_charge(text: &str) -> Option<i32> {
    let bytes = text.as_bytes();
    let &last = bytes.last()?;
    let sign = match last {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let body = text.get(..text.len() - 1)?;
    if !body.is_empty() && body.bytes().all(|b| b == last) {
        // Uniform `++` or `--` (reject mixed-sign forms such as `-+`).
        return i32::try_from(text.len()).ok().map(|n| sign * n);
    }
    let magnitude: i32 = if body.is_empty() {
        1
    } else if body.bytes().all(|b| b.is_ascii_digit()) {
        body.parse().ok()?
    } else {
        return None;
    };
    (magnitude > 0).then_some(sign * magnitude)
}

/// Splits `n` + `Formula` (`2H`, `H2O`, `NH4`) into count and formula.
fn parse_term(term: &str) -> Option<(u32, Formula)> {
    let digit_len = term.bytes().take_while(u8::is_ascii_digit).count();
    let count = if digit_len == 0 {
        1
    } else {
        term.get(..digit_len)?.parse().ok()?
    };
    let formula: Formula = term.get(digit_len..)?.parse().ok()?;
    formula.checked_mul(count).map(|f| (count, f))
}

impl FromStr for Adduct {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let bad = || format!("cannot read adduct `{text}`");
        let trimmed = text.trim();
        let (core, charge) = if let Some(rest) = trimmed.strip_prefix('[') {
            let (core, charge) = rest.split_once(']').ok_or_else(bad)?;
            (core, parse_charge(charge.trim()).ok_or_else(bad)?)
        } else {
            let at = trimmed
                .rfind(|c: char| c != '+' && c != '-' && !c.is_ascii_digit())
                .ok_or_else(bad)?;
            let split = at + 1;
            let charge = trimmed.get(split..).ok_or_else(bad)?;
            (
                trimmed.get(..split).ok_or_else(bad)?,
                parse_charge(charge).ok_or_else(bad)?,
            )
        };
        let m_at = core.find('M').ok_or_else(bad)?;
        let multimer_text = core.get(..m_at).ok_or_else(bad)?;
        let multimer = if multimer_text.is_empty() {
            1
        } else {
            multimer_text.parse().map_err(|_| bad())?
        };
        let mut gained = Formula::empty();
        let mut lost = Formula::empty();
        let mut rest = core.get(m_at + 1..).ok_or_else(bad)?;
        while !rest.is_empty() {
            let sign = rest.chars().next().ok_or_else(bad)?;
            let tail = rest.get(1..).ok_or_else(bad)?;
            let end = tail.find(['+', '-']).unwrap_or(tail.len());
            let (_, formula) = parse_term(tail.get(..end).ok_or_else(bad)?).ok_or_else(bad)?;
            let target = match sign {
                '+' => &mut gained,
                '-' => &mut lost,
                _ => return Err(bad()),
            };
            *target = target.checked_add(&formula).ok_or_else(bad)?;
            rest = tail.get(end..).ok_or_else(bad)?;
        }
        if multimer == 0 {
            return Err(bad());
        }
        Ok(Self {
            multimer,
            gained,
            lost,
            charge,
        })
    }
}
