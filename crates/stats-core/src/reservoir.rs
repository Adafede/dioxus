// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Seeded uniform reservoir sampling (Vitter's Algorithm R).

/// `SplitMix64` pseudo-random generator (Steele, Lea & Flood, 2014).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Creates a generator from `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Next 64-bit output.
    pub const fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform integer in `0..bound` (Lemire's multiply-shift; `0` when `bound == 0`).
    pub fn below(&mut self, bound: u64) -> u64 {
        if bound == 0 {
            return 0;
        }
        let wide = u128::from(self.next_u64()) * u128::from(bound);
        u64::try_from(wide >> 64).unwrap_or(0)
    }
}

/// Fixed-capacity uniform sample of a stream.
///
/// After `n` pushes every item has probability `cap / n` of being retained,
/// independent of its position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reservoir<T> {
    cap: usize,
    seen: u64,
    items: Vec<T>,
    rng: SplitMix64,
}

impl<T> Reservoir<T> {
    /// Creates an empty reservoir holding at most `cap` items, seeded with `seed`.
    #[must_use]
    pub fn new(cap: usize, seed: u64) -> Self {
        Self {
            cap,
            seen: 0,
            items: Vec::with_capacity(cap.min(4096)),
            rng: SplitMix64::new(seed),
        }
    }

    /// Offers one item to the sample.
    pub fn push(&mut self, item: T) {
        self.seen = self.seen.saturating_add(1);
        if self.items.len() < self.cap {
            self.items.push(item);
            return;
        }
        let slot = self.rng.below(self.seen);
        if let Some(dest) = usize::try_from(slot)
            .ok()
            .and_then(|idx| self.items.get_mut(idx))
        {
            *dest = item;
        }
    }

    /// Number of items offered so far.
    #[must_use]
    pub const fn seen(&self) -> u64 {
        self.seen
    }

    /// Retained items, in no particular order.
    #[must_use]
    pub fn items(&self) -> &[T] {
        &self.items
    }

    /// Consumes the reservoir and returns the retained items.
    #[must_use]
    pub fn into_items(self) -> Vec<T> {
        self.items
    }
}
