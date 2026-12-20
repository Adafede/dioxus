// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Class-diagnostic MS/MS fragments for glycero- and sphingophospholipids.
//!
//! Each rule names a main class, the precursor adduct it applies to, and a
//! fragment ion or neutral loss that the head group gives under collision
//! (e.g. phosphocholine at m/z 184.0733 for protonated PC and SM). A spectrum
//! either shows the fragment, which supports the assigned class, or does not;
//! a missing fragment is reported as not observed, not as a contradiction,
//! because low collision energy or a narrow scan range can hide it.
//!
//! ```rust
//! use lipid_core::msms::{HeadGroupCheck, check_peaks};
//!
//! // [M+H]+ of PC 34:1 with the phosphocholine head-group ion.
//! let peaks = [(184.0733, 100.0), (760.5851, 40.0)];
//! let check = check_peaks("GP01", "[M+H]+", 760.5851, &peaks);
//! assert!(matches!(check, HeadGroupCheck::Supported(_)));
//! assert_eq!(check_peaks("FA01", "[M-H]-", 255.2330, &peaks), HeadGroupCheck::NoRule);
//! ```

/// Fragment-matching tolerance: the larger of this many ppm ...
const TOLERANCE_PPM: f64 = 10.0;
/// ... and this many Da, for unit-resolution data.
const TOLERANCE_DA: f64 = 0.005;

/// What a rule looks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Diagnostic {
    /// A fragment ion at this m/z.
    Ion(f64),
    /// A neutral loss of this mass from the precursor.
    NeutralLoss(f64),
}

/// One head-group rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadGroupRule {
    /// LMSD main-class code.
    pub class_code: &'static str,
    /// Precursor adduct, as written in `ADDUCT=`/`PRECURSOR_TYPE=`.
    pub adduct: &'static str,
    /// Expected fragment.
    pub diagnostic: Diagnostic,
    /// Short description, e.g. `phosphocholine m/z 184.0733`.
    pub label: &'static str,
}

/// The built-in rules.
pub const HEAD_GROUP_RULES: &[HeadGroupRule] = &[
    HeadGroupRule {
        class_code: "GP01",
        adduct: "[M+H]+",
        diagnostic: Diagnostic::Ion(184.0733),
        label: "phosphocholine m/z 184.0733",
    },
    HeadGroupRule {
        class_code: "SP03",
        adduct: "[M+H]+",
        diagnostic: Diagnostic::Ion(184.0733),
        label: "phosphocholine m/z 184.0733",
    },
    HeadGroupRule {
        class_code: "GP02",
        adduct: "[M+H]+",
        diagnostic: Diagnostic::NeutralLoss(141.0191),
        label: "loss of phosphoethanolamine (141.0191)",
    },
    HeadGroupRule {
        class_code: "GP02",
        adduct: "[M-H]-",
        diagnostic: Diagnostic::Ion(140.0118),
        label: "phosphoethanolamine m/z 140.0118",
    },
    HeadGroupRule {
        class_code: "GP03",
        adduct: "[M+H]+",
        diagnostic: Diagnostic::NeutralLoss(185.0089),
        label: "loss of phosphoserine (185.0089)",
    },
    HeadGroupRule {
        class_code: "GP03",
        adduct: "[M-H]-",
        diagnostic: Diagnostic::NeutralLoss(87.0320),
        label: "loss of serine (87.0320)",
    },
    HeadGroupRule {
        class_code: "GP06",
        adduct: "[M-H]-",
        diagnostic: Diagnostic::Ion(241.0119),
        label: "inositol phosphate m/z 241.0119",
    },
];

/// Outcome of [`check_peaks`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadGroupCheck {
    /// No rule covers this class and adduct.
    NoRule,
    /// The diagnostic fragment is present.
    Supported(&'static str),
    /// The diagnostic fragment is absent.
    NotObserved(&'static str),
}

fn within(observed: f64, expected: f64) -> bool {
    let tolerance = (expected.abs() * TOLERANCE_PPM * 1e-6).max(TOLERANCE_DA);
    (observed - expected).abs() <= tolerance
}

/// Checks `peaks` (`(m/z, intensity)`) of a precursor at `precursor_mz` with
/// `adduct` against the rules for `class_code`. A rule is satisfied when any
/// of its fragments is present.
#[must_use]
pub fn check_peaks(
    class_code: &str,
    adduct: &str,
    precursor_mz: f64,
    peaks: &[(f64, f64)],
) -> HeadGroupCheck {
    let adduct = adduct.trim();
    let mut first_label = None;
    for rule in HEAD_GROUP_RULES
        .iter()
        .filter(|r| r.class_code == class_code && r.adduct == adduct)
    {
        first_label.get_or_insert(rule.label);
        let target = match rule.diagnostic {
            Diagnostic::Ion(mz) => mz,
            Diagnostic::NeutralLoss(loss) => precursor_mz - loss,
        };
        if peaks
            .iter()
            .any(|&(mz, intensity)| intensity > 0.0 && within(mz, target))
        {
            return HeadGroupCheck::Supported(rule.label);
        }
    }
    first_label.map_or(HeadGroupCheck::NoRule, HeadGroupCheck::NotObserved)
}

/// Fragment peaks from the body of an MGF block (`m/z intensity` lines).
#[must_use]
pub fn peaks_from_mgf(raw: &str) -> Vec<(f64, f64)> {
    raw.lines()
        .filter_map(|line| {
            let mut cols = line.split_whitespace();
            let mz = cols.next()?.parse::<f64>().ok()?;
            let intensity = cols.next().map_or(Some(1.0), |c| c.parse::<f64>().ok())?;
            (mz.is_finite() && mz > 0.0 && intensity.is_finite()).then_some((mz, intensity))
        })
        .collect()
}
