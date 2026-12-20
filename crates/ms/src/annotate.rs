// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Sub-formula annotation of fragment peaks.
//!
//! A fragment of a singly charged precursor ion is made of a subset of the
//! precursor ion's atoms. For each peak, every sub-formula of the precursor
//! ion whose singly charged `m/z` lies within the tolerance is a candidate.
//! Candidates whose ring-and-double-bond count is below −0.5 are impossible
//! and dropped. Even-electron candidates (half-integer count) rank before
//! radical ones, then by absolute error.

use crate::formula::{Element, Formula};

/// Mass tolerance: the larger of a relative and an absolute bound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerance {
    /// Relative bound (ppm).
    pub ppm: f64,
    /// Absolute floor (Da), for low `m/z` where ppm bounds are tiny.
    pub da: f64,
}

impl Tolerance {
    /// Half-width of the window at `mz`.
    #[must_use]
    pub fn at(&self, mz: f64) -> f64 {
        (mz.abs() * self.ppm * 1e-6).max(self.da)
    }
}

impl Default for Tolerance {
    /// 10 ppm with a 2 mDa floor.
    fn default() -> Self {
        Self {
            ppm: 10.0,
            da: 0.002,
        }
    }
}

/// One sub-formula explaining a peak.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    /// Atoms of the fragment ion.
    pub formula: Formula,
    /// Theoretical `m/z` of the fragment ion.
    pub mz: f64,
    /// `(observed − theoretical) / theoretical`, in ppm.
    pub ppm: f64,
    /// Ring-and-double-bond count of the fragment ion.
    pub rdbe: f64,
    /// `true` when the ion is even-electron (half-integer count for a
    /// singly charged ion).
    pub even_electron: bool,
}

/// A peak and the sub-formulas that explain it, best first.
#[derive(Clone, Debug, PartialEq)]
pub struct PeakAnnotation {
    /// Observed `m/z`.
    pub mz: f64,
    /// Observed intensity (`0.0` when the file gives none).
    pub intensity: f64,
    /// Candidates, best first.
    pub candidates: Vec<Candidate>,
}

impl PeakAnnotation {
    /// The best candidate, if any.
    #[must_use]
    pub fn best(&self) -> Option<&Candidate> {
        self.candidates.first()
    }

    /// `true` when exactly one even-electron candidate explains the peak.
    #[must_use]
    pub fn is_unique(&self) -> bool {
        self.candidates.iter().filter(|c| c.even_electron).count() == 1
    }
}

/// Annotation of a whole spectrum.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpectrumAnnotation {
    /// One entry per input peak, in input order.
    pub peaks: Vec<PeakAnnotation>,
}

impl SpectrumAnnotation {
    /// Fraction of the total intensity in peaks with at least one candidate
    /// (`0.0` for an empty or zero-intensity spectrum).
    #[must_use]
    pub fn explained_intensity(&self) -> f64 {
        let total: f64 = self.peaks.iter().map(|p| p.intensity).sum();
        if total <= 0.0 {
            return 0.0;
        }
        self.peaks
            .iter()
            .filter(|p| p.best().is_some())
            .map(|p| p.intensity)
            .sum::<f64>()
            / total
    }

    /// Peaks with exactly one even-electron candidate.
    pub fn unique(&self) -> impl Iterator<Item = &PeakAnnotation> {
        self.peaks.iter().filter(|p| p.is_unique())
    }
}

/// Elements ordered by decreasing mass, hydrogen last.
fn search_order(precursor: &Formula) -> (Vec<(Element, u32)>, u32) {
    let mut heavy: Vec<(Element, u32)> = precursor
        .elements()
        .filter(|(e, _)| *e != Element::H)
        .collect();
    heavy.sort_by(|a, b| b.0.monoisotopic_mass().total_cmp(&a.0.monoisotopic_mass()));
    (heavy, precursor.count(Element::H))
}

struct Search<'a> {
    heavy: &'a [(Element, u32)],
    hydrogens: u32,
    low: f64,
    high: f64,
    out: Vec<Formula>,
}

impl Search<'_> {
    /// Neutral-atom mass window for a singly charged ion with `m/z` in
    /// `[low, high]`.
    fn visit(&mut self, depth: usize, partial: Formula, mass: f64) {
        if mass > self.high {
            return;
        }
        let Some(&(element, max)) = self.heavy.get(depth) else {
            let mut found = std::mem::take(&mut self.out);
            self.fill_hydrogen(partial, mass, &mut found);
            self.out = found;
            return;
        };
        let step = element.monoisotopic_mass();
        for n in 0..=max {
            let m = mass + step * f64::from(n);
            if m > self.high {
                break;
            }
            let mut next = partial;
            next.set(element, n);
            self.visit(depth + 1, next, m);
        }
    }

    fn fill_hydrogen(&self, partial: Formula, mass: f64, out: &mut Vec<Formula>) {
        let h = Element::H.monoisotopic_mass();
        let lowest = ((self.low - mass) / h).ceil().max(0.0);
        let highest = ((self.high - mass) / h)
            .floor()
            .min(f64::from(self.hydrogens));
        if highest < lowest {
            return;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "both bounds are whole numbers in 0..=hydrogens"
        )]
        let (lowest, highest) = (lowest as u32, highest as u32);
        for count in lowest..=highest {
            let mut f = partial;
            f.set(Element::H, count);
            if !f.is_empty() {
                out.push(f);
            }
        }
    }
}

/// Sub-formulas of `precursor_ion` whose singly charged `m/z` (sign of
/// `charge`) matches `mz` within `tolerance`, best first.
#[must_use]
pub fn candidates(
    precursor_ion: &Formula,
    charge: i32,
    mz: f64,
    tolerance: Tolerance,
) -> Vec<Candidate> {
    if charge == 0 || !mz.is_finite() || mz <= 0.0 {
        return Vec::new();
    }
    let sign = f64::from(charge.signum());
    let window = tolerance.at(mz);
    let electron = sign * crate::formula::ELECTRON_MASS;
    let (heavy, hydrogens) = search_order(precursor_ion);
    let mut search = Search {
        heavy: &heavy,
        hydrogens,
        low: mz - window + electron,
        high: mz + window + electron,
        out: Vec::new(),
    };
    search.visit(0, Formula::empty(), 0.0);
    let mut found: Vec<Candidate> = search
        .out
        .into_iter()
        .filter_map(|formula| {
            let theoretical = formula.ion_mz(charge.signum())?;
            let rdbe = formula.rdbe();
            (rdbe >= -0.5).then(|| Candidate {
                formula,
                mz: theoretical,
                ppm: (mz - theoretical) / theoretical * 1e6,
                rdbe,
                even_electron: (rdbe.fract().abs() - 0.5).abs() < 1e-9,
            })
        })
        .collect();
    found.sort_by(|a, b| {
        b.even_electron
            .cmp(&a.even_electron)
            .then(a.ppm.abs().total_cmp(&b.ppm.abs()))
            .then(a.formula.cmp(&b.formula))
    });
    found
}

/// Annotates every `(m/z, intensity)` peak of a spectrum of `precursor_ion`.
#[must_use]
pub fn annotate_spectrum(
    precursor_ion: &Formula,
    charge: i32,
    peaks: &[(f64, f64)],
    tolerance: Tolerance,
) -> SpectrumAnnotation {
    SpectrumAnnotation {
        peaks: peaks
            .iter()
            .map(|&(mz, intensity)| PeakAnnotation {
                mz,
                intensity: if intensity.is_finite() {
                    intensity
                } else {
                    0.0
                },
                candidates: candidates(precursor_ion, charge, mz, tolerance),
            })
            .collect(),
    }
}
