// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project

//! Checked numeric conversions, total-order float wrapper, and deterministic reservoir hashing.

use std::cmp::Ordering;

/// Converts `usize` into `f64`, saturating counts above `u32::MAX`.
#[must_use]
pub fn usize_to_f64(count: usize) -> f64 {
    let clamped = u32::try_from(count).unwrap_or(u32::MAX);
    f64::from(clamped)
}

/// Floors finite positive floats into `usize`, mapping non-positive or non-finite inputs to `0`.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "input is verified finite and clamped within [0.0, u32::MAX] after floor()"
)]
pub fn floor_to_usize(x: f64) -> usize {
    if x.is_finite() && x > 0.0 {
        x.floor().min(f64::from(u32::MAX)) as usize
    } else {
        0
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct OrderedF64(pub(crate) f64);

impl PartialEq for OrderedF64 {
    fn eq(&self, rhs: &Self) -> bool {
        self.0.total_cmp(&rhs.0).is_eq()
    }
}

impl Eq for OrderedF64 {}

impl Ord for OrderedF64 {
    fn cmp(&self, rhs: &Self) -> Ordering {
        self.0.total_cmp(&rhs.0)
    }
}

impl PartialOrd for OrderedF64 {
    fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> {
        Some(self.cmp(rhs))
    }
}

#[must_use]
pub(crate) const fn da_to_ppm(delta_da: f64, reference_mz: f64) -> f64 {
    if reference_mz > 0.0 {
        delta_da * 1.0e6 / reference_mz
    } else {
        0.0
    }
}

// Deterministic SplitMix64 hash into 0..seen.max(1) for reproducible reservoir sampling.
#[must_use]
pub(crate) fn reservoir_index(seen: usize) -> usize {
    let n = u64::try_from(seen).unwrap_or(u64::MAX).max(1);
    let mut state = n.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    state = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    state = (state ^ (state >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    let mixed = state ^ (state >> 31);
    usize::try_from(mixed % n).unwrap_or(0)
}

pub(crate) fn write_reservoir_slot(buf: &mut [f64], slot_idx: usize, val: f64) {
    if let Some(cell) = buf.get_mut(slot_idx) {
        *cell = val;
    }
}
