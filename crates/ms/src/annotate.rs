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

/// Stack-allocated heavy-element enumeration plan ordered by decreasing mass.
#[derive(Clone, Copy)]
struct HeavyPlan {
    elems: [(Element, u32, f64); 14],
    suffix_max: [f64; 15],
    len: usize,
    hydrogens: u32,
    max_h_mass: f64,
}

impl HeavyPlan {
    fn from_precursor(precursor: &Formula) -> Self {
        let mut elems = [(Element::C, 0_u32, 0.0_f64); 14];
        let mut len = 0_usize;
        for (element, max) in precursor.elements() {
            if element != Element::H
                && let Some(slot) = elems.get_mut(len)
            {
                *slot = (element, max, element.monoisotopic_mass());
                len += 1;
            }
        }
        if let Some(slice) = elems.get_mut(..len) {
            slice.sort_by(|a, b| b.2.total_cmp(&a.2));
        }
        let mut suffix_max = [0.0_f64; 15];
        for i in (0..len).rev() {
            let next = suffix_max.get(i + 1).copied().unwrap_or(0.0);
            let contrib = elems
                .get(i)
                .map_or(0.0, |&(_, max, mass)| mass * f64::from(max));
            if let Some(slot) = suffix_max.get_mut(i) {
                *slot = next + contrib;
            }
        }
        let hydrogens = precursor.count(Element::H);
        Self {
            elems,
            suffix_max,
            len,
            hydrogens,
            max_h_mass: Element::H.monoisotopic_mass() * f64::from(hydrogens),
        }
    }

    #[inline]
    fn rem_max(&self, depth: usize) -> f64 {
        self.suffix_max.get(depth).copied().unwrap_or(0.0) + self.max_h_mass
    }
}

#[derive(Clone, Copy)]
struct PeakWindow {
    orig_idx: usize,
    mz: f64,
    low: f64,
    high: f64,
}

fn eval_candidate(formula: Formula, sign: i32, observed_mz: f64) -> Option<Candidate> {
    let tr = formula.twice_rdbe();
    if tr < -1 {
        return None;
    }
    let theoretical = formula.ion_mz(sign)?;
    Some(Candidate {
        formula,
        mz: theoretical,
        ppm: (observed_mz - theoretical) / theoretical * 1e6,
        rdbe: formula.rdbe(),
        even_electron: (tr & 1) != 0,
    })
}

fn sort_candidates(found: &mut [Candidate]) {
    found.sort_by(|a, b| {
        b.even_electron
            .cmp(&a.even_electron)
            .then(a.ppm.abs().total_cmp(&b.ppm.abs()))
            .then(a.formula.cmp(&b.formula))
    });
}

fn hydrogen_range(mass: f64, low: f64, high: f64, max_h: u32) -> Option<(u32, u32)> {
    let h_mass = Element::H.monoisotopic_mass();
    let lowest = ((low - mass) / h_mass).ceil().max(0.0);
    let highest = ((high - mass) / h_mass).floor().min(f64::from(max_h));
    if highest < lowest {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "both bounds are whole numbers in 0..=max_h"
    )]
    Some((lowest as u32, highest as u32))
}

fn visit_single(
    plan: &HeavyPlan,
    depth: usize,
    partial: Formula,
    mass: f64,
    win: PeakWindow,
    sign: i32,
    out: &mut Vec<Candidate>,
) {
    if mass > win.high || mass + plan.rem_max(depth) + 1e-9 < win.low {
        return;
    }
    if depth >= plan.len {
        if let Some((lo, hi)) = hydrogen_range(mass, win.low, win.high, plan.hydrogens) {
            for count in lo..=hi {
                let mut f = partial;
                f.set(Element::H, count);
                if !f.is_empty()
                    && let Some(cand) = eval_candidate(f, sign, win.mz)
                {
                    out.push(cand);
                }
            }
        }
        return;
    }
    let Some(&(element, max, step)) = plan.elems.get(depth) else {
        return;
    };
    let child_rem = plan.rem_max(depth + 1) + 1e-9;
    let start_n = if mass + child_rem < win.low {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "lower bound is clamped to >= 0.0 and checked against max"
        )]
        let need = ((win.low - mass - child_rem) / step).ceil().max(0.0) as u32;
        if need > max {
            return;
        }
        need
    } else {
        0
    };
    for n in start_n..=max {
        let m = step.mul_add(f64::from(n), mass);
        if m > win.high {
            break;
        }
        let mut next = partial;
        next.set(element, n);
        visit_single(plan, depth + 1, next, m, win, sign, out);
    }
}

struct MultiSearch<'a> {
    plan: &'a HeavyPlan,
    windows: &'a [PeakWindow],
    max_high_prefix: &'a [f64],
    sign: i32,
}

impl MultiSearch<'_> {
    fn narrow(&self, lo: usize, hi: usize, r_min: f64, r_max: f64) -> (usize, usize) {
        let sub_win = self.windows.get(lo..hi).unwrap_or(&[]);
        let sub_mh = self.max_high_prefix.get(lo..hi).unwrap_or(&[]);
        let add_lo = sub_mh.partition_point(|&mh| mh < r_min);
        let new_hi = lo + sub_win.partition_point(|w| w.low <= r_max);
        (lo + add_lo, new_hi)
    }

    fn visit<F: FnMut(usize, Candidate)>(
        &self,
        depth: usize,
        partial: Formula,
        mass: f64,
        lo: usize,
        hi: usize,
        emit: &mut F,
    ) {
        let r_max = mass + self.plan.rem_max(depth) + 1e-9;
        let (lo, hi) = self.narrow(lo, hi, mass - 1e-9, r_max);
        if lo >= hi {
            return;
        }
        if depth >= self.plan.len {
            let Some(active) = self.windows.get(lo..hi) else {
                return;
            };
            for w in active {
                if mass > w.high || mass + self.plan.max_h_mass + 1e-9 < w.low {
                    continue;
                }
                if let Some((h_lo, h_hi)) = hydrogen_range(mass, w.low, w.high, self.plan.hydrogens)
                {
                    for count in h_lo..=h_hi {
                        let mut f = partial;
                        f.set(Element::H, count);
                        if !f.is_empty()
                            && let Some(cand) = eval_candidate(f, self.sign, w.mz)
                        {
                            emit(w.orig_idx, cand);
                        }
                    }
                }
            }
            return;
        }
        let Some(&(element, max, step)) = self.plan.elems.get(depth) else {
            return;
        };
        let max_win_high = self.max_high_prefix.get(hi - 1).copied().unwrap_or(0.0);
        for n in 0..=max {
            let m = step.mul_add(f64::from(n), mass);
            if m > max_win_high {
                break;
            }
            let mut next = partial;
            next.set(element, n);
            self.visit(depth + 1, next, m, lo, hi, emit);
        }
    }
}

fn build_sorted_windows(
    peak_mzs: impl Iterator<Item = f64>,
    charge: i32,
    tolerance: Tolerance,
) -> (Vec<PeakWindow>, Vec<f64>) {
    let electron = f64::from(charge.signum()) * crate::formula::ELECTRON_MASS;
    let mut windows = Vec::new();
    for (orig_idx, mz) in peak_mzs.enumerate() {
        if mz.is_finite() && mz > 0.0 {
            let half = tolerance.at(mz);
            windows.push(PeakWindow {
                orig_idx,
                mz,
                low: mz - half + electron,
                high: mz + half + electron,
            });
        }
    }
    windows.sort_by(|a, b| a.low.total_cmp(&b.low));
    let mut max_high_prefix = Vec::with_capacity(windows.len());
    let mut running = f64::NEG_INFINITY;
    for w in &windows {
        running = running.max(w.high);
        max_high_prefix.push(running);
    }
    (windows, max_high_prefix)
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
    let sign = charge.signum();
    let window = tolerance.at(mz);
    let electron = f64::from(sign) * crate::formula::ELECTRON_MASS;
    let plan = HeavyPlan::from_precursor(precursor_ion);
    let win = PeakWindow {
        orig_idx: 0,
        mz,
        low: mz - window + electron,
        high: mz + window + electron,
    };
    let mut found = Vec::new();
    visit_single(&plan, 0, Formula::empty(), 0.0, win, sign, &mut found);
    sort_candidates(&mut found);
    found
}

/// Finds every peak in `peak_mzs` explained by exactly one even-electron
/// sub-formula of `precursor_ion`, sharing one heavy-element DFS across all
/// peaks with zero per-peak candidate vector allocation.
///
/// Returned `(mz, candidate)` pairs preserve the order of `peak_mzs`.
#[must_use]
pub fn unique_even_electron_peaks(
    precursor_ion: &Formula,
    charge: i32,
    peak_mzs: &[f64],
    tolerance: Tolerance,
) -> Vec<(f64, Candidate)> {
    #[derive(Clone, Copy)]
    enum Slot {
        Empty,
        One(Candidate),
        Many,
    }
    if charge == 0 || peak_mzs.is_empty() {
        return Vec::new();
    }
    let (windows, max_high_prefix) =
        build_sorted_windows(peak_mzs.iter().copied(), charge, tolerance);
    if windows.is_empty() {
        return Vec::new();
    }
    let plan = HeavyPlan::from_precursor(precursor_ion);
    let mut slots = vec![Slot::Empty; peak_mzs.len()];
    let search = MultiSearch {
        plan: &plan,
        windows: &windows,
        max_high_prefix: &max_high_prefix,
        sign: charge.signum(),
    };
    search.visit(
        0,
        Formula::empty(),
        0.0,
        0,
        windows.len(),
        &mut |idx, cand| {
            if !cand.even_electron {
                return;
            }
            if let Some(slot) = slots.get_mut(idx) {
                *slot = match *slot {
                    Slot::Empty => Slot::One(cand),
                    Slot::One(_) | Slot::Many => Slot::Many,
                };
            }
        },
    );
    peak_mzs
        .iter()
        .zip(slots)
        .filter_map(|(&mz, slot)| match slot {
            Slot::One(cand) => Some((mz, cand)),
            Slot::Empty | Slot::Many => None,
        })
        .collect()
}

/// Annotates every `(m/z, intensity)` peak of a spectrum of `precursor_ion`
/// using one shared heavy-element DFS over all peak windows.
#[must_use]
pub fn annotate_spectrum(
    precursor_ion: &Formula,
    charge: i32,
    peaks: &[(f64, f64)],
    tolerance: Tolerance,
) -> SpectrumAnnotation {
    let mut out: Vec<PeakAnnotation> = peaks
        .iter()
        .map(|&(mz, intensity)| PeakAnnotation {
            mz,
            intensity: if intensity.is_finite() {
                intensity
            } else {
                0.0
            },
            candidates: Vec::new(),
        })
        .collect();
    if charge == 0 || peaks.is_empty() {
        return SpectrumAnnotation { peaks: out };
    }
    let (windows, max_high_prefix) =
        build_sorted_windows(peaks.iter().map(|&(mz, _)| mz), charge, tolerance);
    if windows.is_empty() {
        return SpectrumAnnotation { peaks: out };
    }
    let plan = HeavyPlan::from_precursor(precursor_ion);
    let search = MultiSearch {
        plan: &plan,
        windows: &windows,
        max_high_prefix: &max_high_prefix,
        sign: charge.signum(),
    };
    search.visit(
        0,
        Formula::empty(),
        0.0,
        0,
        windows.len(),
        &mut |idx, cand| {
            if let Some(peak) = out.get_mut(idx) {
                peak.candidates.push(cand);
            }
        },
    );
    for peak in &mut out {
        sort_candidates(&mut peak.candidates);
    }
    SpectrumAnnotation { peaks: out }
}
