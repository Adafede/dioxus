// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Exact `O(n log^2 n)`-time, `O(n)`-memory Theil–Sen slope selection via
//! dual-line inversion counting with error-free double-double coordinates.
//!
//! # Mathematical Formulation
//!
//! Given points `{(x_i, y_i)}_{i=0}^{n-1}` sorted ascending in `x`, define the
//! valid pair set
//!
//! `P = { (i, j) : i < j and x_j - x_i > eps * max(|x_i|, |x_j|, 1) }`
//!
//! and the IEEE-754 pairwise slope `s(i, j) = fl((y_j - y_i) / (x_j - x_i))`.
//! Because the threshold function `g(x_i, x_j) = (x_j - x_i) - eps * max(|x_i|, |x_j|, 1)`
//! is strictly increasing in `x_j` and strictly decreasing in `x_i`, every `i`
//! admits a unique cutoff `start_j[i] > i` that is monotonically non-decreasing
//! in `i`.
//!
//! For any candidate slope `tau`, `s(i, j) <= tau` is dual to
//! `d_j(tau) <= d_i(tau)` where `d_k(tau) = y_k - tau * x_k`. Evaluating
//! `d_k(tau)` with Knuth's `TwoSum` and Dekker/FMA `TwoProd` eliminates
//! cancellation down to ~106 bits (~`10^{-31}`). Coordinate-compressing `d_k`
//! and sweeping `i` downward with a Fenwick tree counts inversions restricted to
//! `j >= start_j[i]` in `O(n log n)` time and `O(n)` space.
//!
//! By Sterbenz's Lemma and IEEE-754 correct rounding, each floating-point
//! slope satisfies `|fl((y_j - y_i)/(x_j - x_i)) - (y_j - y_i)/(x_j - x_i)|
//! <= 2 * eps * |slope|` (plus subnormal slack). Expanding the bisection
//! bracket `[l_lo, r_hi]` by `±8 * eps * |tau|` therefore captures every pair
//! capable of affecting the exact `k_lo` and `k_hi` order statistics, which are
//! then extracted directly by bottom-up merge-sort inversion reporting (or a
//! stack ULP histogram for massive collinear ties) to match brute-force
//! selection to **0 ULPs**.

use std::cmp::Ordering;

use crate::types::RegressionWorkspace;

const FAST_PATH_N: usize = 96;
const MAX_CANDIDATES: usize = 16_384;
const MAX_ULP_HIST: u64 = 64;
const OVERFLOW_GUARD: f64 = 1e150;

#[inline]
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    let e = (a - (s - bb)) + (b - bb);
    (s, e)
}

#[inline]
fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    let e = a.mul_add(b, -p);
    (p, e)
}

#[inline]
fn dd_cmp(a: (f64, f64), b: (f64, f64)) -> Ordering {
    a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1))
}

#[inline]
fn eval_d(x: f64, y: f64, tau: f64) -> Option<(f64, f64)> {
    let (p_hi, p_lo) = two_prod(-tau, x);
    let (s_hi, s_lo) = two_sum(y, p_hi);
    let (d_hi, d_lo) = two_sum(s_hi, s_lo + p_lo);
    (d_hi.is_finite() && d_lo.is_finite()).then_some((d_hi, d_lo))
}

#[inline]
fn f64_to_ord(x: f64) -> u64 {
    let normalized = if x == 0.0 { 0.0 } else { x };
    let b = normalized.to_bits();
    if b >> 63 != 0 { !b } else { b ^ (1_u64 << 63) }
}

#[inline]
fn midpoint_slope(lo: f64, hi: f64) -> f64 {
    if lo < 0.0 && hi > 0.0 {
        return 0.0;
    }
    if lo > 0.0 && hi / lo > 16.0 {
        return (lo * hi).sqrt();
    }
    if hi < 0.0 && lo / hi > 16.0 {
        return -(lo * hi).sqrt();
    }
    lo.midpoint(hi)
}

#[inline]
fn pair_valid_tol(xi: f64, xj: f64) -> f64 {
    f64::EPSILON * xi.abs().max(xj.abs()).max(1.0)
}

#[inline]
fn bit_add(bit: &mut [u64], mut idx: usize, delta: u64) {
    let len = bit.len();
    while idx < len {
        if let Some(cell) = bit.get_mut(idx) {
            *cell += delta;
        }
        idx += idx.isolate_lowest_one();
    }
}

#[inline]
fn bit_sum(bit: &[u64], mut idx: usize) -> u64 {
    let mut sum = 0_u64;
    while idx > 0 {
        if let Some(&cell) = bit.get(idx) {
            sum += cell;
        }
        idx -= idx.isolate_lowest_one();
    }
    sum
}

/// Builds monotone valid-pair cutoffs `start_j` on `x`-sorted `pts`.
///
/// Returns `(total_valid_pairs, min_dx, max_abs_x, y_span, max_abs_y)`.
fn build_pair_bounds(pts: &[(f64, f64)], start_j: &mut Vec<usize>) -> (u64, f64, f64, f64, f64) {
    start_j.clear();
    let n = pts.len();
    start_j.reserve(n.saturating_sub(start_j.capacity()));

    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut max_abs_x = 0.0_f64;
    let mut max_abs_y = 0.0_f64;
    for &(x, y) in pts {
        min_y = min_y.min(y);
        max_y = max_y.max(y);
        max_abs_x = max_abs_x.max(x.abs());
        max_abs_y = max_abs_y.max(y.abs());
    }

    let mut j = 1_usize;
    let mut total_pairs = 0_u64;
    let mut min_dx = f64::INFINITY;
    for (i, &(xi, _)) in pts.iter().enumerate() {
        if j <= i {
            j = i + 1;
        }
        while let Some(&(xj, _)) = pts.get(j) {
            if xj - xi > pair_valid_tol(xi, xj) {
                break;
            }
            j += 1;
        }
        start_j.push(j);
        if let Some(&(xj, _)) = pts.get(j) {
            let dx = xj - xi;
            if dx < min_dx {
                min_dx = dx;
            }
            total_pairs += u64::try_from(n - j).unwrap_or(0);
        }
    }
    (total_pairs, min_dx, max_abs_x, max_y - min_y, max_abs_y)
}

/// Evaluates `d_k(tau)` and compresses into `1..=m` ranks inside `ws`.
fn prepare_ranks(
    pts: &[(f64, f64)],
    tau: f64,
    out_d: &mut Vec<(f64, f64)>,
    order: &mut Vec<usize>,
    ranks: &mut Vec<usize>,
) -> Option<usize> {
    let n = pts.len();
    out_d.clear();
    out_d.reserve(n.saturating_sub(out_d.capacity()));
    for &(x, y) in pts {
        out_d.push(eval_d(x, y, tau)?);
    }
    order.clear();
    order.extend(0..n);
    order.sort_by(|&a, &b| {
        let da = out_d.get(a).copied().unwrap_or((0.0, 0.0));
        let db = out_d.get(b).copied().unwrap_or((0.0, 0.0));
        dd_cmp(da, db)
    });
    ranks.clear();
    ranks.resize(n, 0);
    let mut prev: Option<(f64, f64)> = None;
    let mut rank = 0_usize;
    for &idx in order.iter() {
        let d = out_d.get(idx).copied().unwrap_or((0.0, 0.0));
        if prev.is_none_or(|p| dd_cmp(p, d) != Ordering::Equal) {
            rank += 1;
            prev = Some(d);
        }
        if let Some(slot) = ranks.get_mut(idx) {
            *slot = rank;
        }
    }
    Some(rank)
}

/// Counts valid pairs with `d_j(tau) <= d_i(tau)` (or strictly `<` when `strict`).
fn count_inversions_dd(
    ws: &mut RegressionWorkspace,
    tau: f64,
    strict: bool,
    use_hi_buf: bool,
) -> Option<u64> {
    let n = ws.ts_pts.len();
    let max_rank = if use_hi_buf {
        prepare_ranks(&ws.ts_pts, tau, &mut ws.d_hi, &mut ws.order, &mut ws.ranks)?
    } else {
        prepare_ranks(&ws.ts_pts, tau, &mut ws.d_lo, &mut ws.order, &mut ws.ranks)?
    };
    ws.bit.clear();
    ws.bit.resize(max_rank + 1, 0);
    let mut ptr = n;
    let mut count = 0_u64;
    for i in (0..n).rev() {
        let sj = ws.start_j.get(i).copied().unwrap_or(n);
        while ptr > sj {
            ptr -= 1;
            let r = ws.ranks.get(ptr).copied().unwrap_or(0);
            bit_add(&mut ws.bit, r, 1);
        }
        let r = ws.ranks.get(i).copied().unwrap_or(0);
        let q = if strict { r.saturating_sub(1) } else { r };
        count += bit_sum(&ws.bit, q);
    }
    Some(count)
}

/// Selects exact median from `ws.slopes` using `select_nth_unstable_by`.
fn select_median_pair(slopes: &mut [f64], k_lo: usize, k_hi: usize) -> Option<f64> {
    if slopes.is_empty() || k_hi >= slopes.len() {
        return None;
    }
    let (_, hi_ref, _) = slopes.select_nth_unstable_by(k_hi, f64::total_cmp);
    let hi = *hi_ref;
    if k_lo == k_hi {
        return Some(hi);
    }
    let lo = slopes.get(..k_hi)?.iter().copied().max_by(f64::total_cmp)?;
    Some(lo.midpoint(hi))
}

/// Direct `O(n^2)` fast path for small `n <= FAST_PATH_N` (fits in L1 cache).
fn median_slope_direct(
    pts: &[(f64, f64)],
    start_j: &[usize],
    k_lo: u64,
    k_hi: u64,
    slopes: &mut Vec<f64>,
) -> Option<f64> {
    slopes.clear();
    for (i, &(xi, yi)) in pts.iter().enumerate() {
        let sj = start_j.get(i).copied().unwrap_or(pts.len());
        for &(xj, yj) in pts.get(sj..)? {
            slopes.push((yj - yi) / (xj - xi));
        }
    }
    let lo = usize::try_from(k_lo).ok()?;
    let hi = usize::try_from(k_hi).ok()?;
    select_median_pair(slopes, lo, hi)
}

/// Counts valid pairs with exact IEEE-754 slope `<= tau` in `O(1)` extra space.
fn count_exact_fl_le(pts: &[(f64, f64)], start_j: &[usize], tau: f64) -> u64 {
    let mut count = 0_u64;
    for (i, &(xi, yi)) in pts.iter().enumerate() {
        let sj = start_j.get(i).copied().unwrap_or(pts.len());
        if let Some(tail) = pts.get(sj..) {
            for &(xj, yj) in tail {
                let s = (yj - yi) / (xj - xi);
                if s.total_cmp(&tau) != Ordering::Greater {
                    count += 1;
                }
            }
        }
    }
    count
}

/// `O(1)`-extra-memory fallback for extreme-exponent or non-finite-span inputs.
fn median_slope_exact_fallback(
    pts: &[(f64, f64)],
    start_j: &[usize],
    k_lo: u64,
    k_hi: u64,
) -> Option<f64> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut saw_nan = false;
    'scan: for (i, &(xi, yi)) in pts.iter().enumerate() {
        let sj = start_j.get(i).copied().unwrap_or(pts.len());
        for &(xj, yj) in pts.get(sj..)? {
            let s = (yj - yi) / (xj - xi);
            if s.is_nan() {
                saw_nan = true;
                break 'scan;
            }
            lo = lo.min(s);
            hi = hi.max(s);
        }
    }
    if saw_nan || !lo.is_finite() || !hi.is_finite() {
        let mut all = Vec::new();
        return median_slope_direct(pts, start_j, k_lo, k_hi, &mut all);
    }
    let pick_rank = |target: u64| -> f64 {
        let (mut a, mut b) = (lo, hi);
        if count_exact_fl_le(pts, start_j, a) > target {
            return a;
        }
        while f64_to_ord(b).saturating_sub(f64_to_ord(a)) > 1 {
            let mid = midpoint_slope(a, b);
            if mid.total_cmp(&a) == Ordering::Equal || mid.total_cmp(&b) == Ordering::Equal {
                break;
            }
            if count_exact_fl_le(pts, start_j, mid) > target {
                b = mid;
            } else {
                a = mid;
            }
        }
        b
    };
    let v_lo = pick_rank(k_lo);
    let v_hi = if k_hi == k_lo { v_lo } else { pick_rank(k_hi) };
    Some(v_lo.midpoint(v_hi))
}

/// Merges two sorted runs of `order` ordered by `d_hi` using `scratch`.
fn merge_sorted_halves(
    order: &mut [usize],
    scratch: &mut [usize],
    d_hi: &[(f64, f64)],
    start: usize,
    mid: usize,
    end: usize,
) {
    let mut left_pos = start;
    let mut right_pos = mid;
    let mut out_pos = start;
    while left_pos < mid && right_pos < end {
        let li = order.get(left_pos).copied().unwrap_or(0);
        let ri = order.get(right_pos).copied().unwrap_or(0);
        let ul = d_hi.get(li).copied().unwrap_or((0.0, 0.0));
        let ur = d_hi.get(ri).copied().unwrap_or((0.0, 0.0));
        let take_left = dd_cmp(ul, ur) != Ordering::Greater;
        if let Some(dst) = scratch.get_mut(out_pos) {
            *dst = if take_left { li } else { ri };
        }
        if take_left {
            left_pos += 1;
        } else {
            right_pos += 1;
        }
        out_pos += 1;
    }
    while left_pos < mid {
        if let (Some(dst), Some(&val)) = (scratch.get_mut(out_pos), order.get(left_pos)) {
            *dst = val;
        }
        left_pos += 1;
        out_pos += 1;
    }
    while right_pos < end {
        if let (Some(dst), Some(&val)) = (scratch.get_mut(out_pos), order.get(right_pos)) {
            *dst = val;
        }
        right_pos += 1;
        out_pos += 1;
    }
    if let (Some(dst), Some(src)) = (order.get_mut(start..end), scratch.get(start..end)) {
        dst.copy_from_slice(src);
    }
}

/// Visits every valid pair `(l, r)` with `d_L[r] >= d_L[l]` and `d_U[r] <= d_U[l]`
/// once in `O(n log n + K)` time via bottom-up merge sort on `order`.
fn visit_bracket_pairs<F: FnMut(f64)>(
    pts: &[(f64, f64)],
    start_j: &[usize],
    d_lo: &[(f64, f64)],
    d_hi: &[(f64, f64)],
    order: &mut Vec<usize>,
    scratch: &mut Vec<usize>,
    mut emit: F,
) {
    let len = pts.len();
    order.clear();
    order.extend(0..len);
    order.sort_by(|&lhs, &rhs| {
        let la = d_lo.get(lhs).copied().unwrap_or((0.0, 0.0));
        let lb = d_lo.get(rhs).copied().unwrap_or((0.0, 0.0));
        let ord_l = dd_cmp(la, lb);
        if ord_l != Ordering::Equal {
            return ord_l;
        }
        let ua = d_hi.get(lhs).copied().unwrap_or((0.0, 0.0));
        let ub = d_hi.get(rhs).copied().unwrap_or((0.0, 0.0));
        dd_cmp(ub, ua)
    });

    scratch.clear();
    scratch.resize(len, 0);
    let mut width = 1_usize;
    while width < len {
        let mut start = 0_usize;
        while start < len {
            let mid = (start + width).min(len);
            let end = (start + width * 2).min(len);
            if mid < end {
                let mut scan_l = start;
                for r_pos in mid..end {
                    let right_idx = order.get(r_pos).copied().unwrap_or(0);
                    let ur = d_hi.get(right_idx).copied().unwrap_or((0.0, 0.0));
                    let lr = d_lo.get(right_idx).copied().unwrap_or((0.0, 0.0));
                    while scan_l < mid {
                        let left_idx = order.get(scan_l).copied().unwrap_or(0);
                        if dd_cmp(d_hi.get(left_idx).copied().unwrap_or((0.0, 0.0)), ur)
                            != Ordering::Less
                        {
                            break;
                        }
                        scan_l += 1;
                    }
                    for l_pos in scan_l..mid {
                        let left_idx = order.get(l_pos).copied().unwrap_or(0);
                        let sl = start_j.get(left_idx).copied().unwrap_or(len);
                        let sr = start_j.get(right_idx).copied().unwrap_or(len);
                        let (lo_idx, hi_idx) = if right_idx >= sl {
                            (left_idx, right_idx)
                        } else if left_idx >= sr
                            && dd_cmp(d_lo.get(left_idx).copied().unwrap_or((0.0, 0.0)), lr)
                                == Ordering::Equal
                            && dd_cmp(d_hi.get(left_idx).copied().unwrap_or((0.0, 0.0)), ur)
                                == Ordering::Equal
                        {
                            (right_idx, left_idx)
                        } else {
                            continue;
                        };
                        if let (Some(&(xi, yi)), Some(&(xj, yj))) =
                            (pts.get(lo_idx), pts.get(hi_idx))
                        {
                            emit((yj - yi) / (xj - xi));
                        }
                    }
                }
                merge_sorted_halves(order, scratch, d_hi, start, mid, end);
            }
            start += width * 2;
        }
        width *= 2;
    }
}

/// Jointly brackets exact 106-bit order statistics `k_lo` and `k_hi` inside `[-bound, bound]`.
fn bracket_ranks(
    ws: &mut RegressionWorkspace,
    bound: f64,
    k_lo: u64,
    k_hi: u64,
) -> Option<(f64, f64)> {
    let (mut l_lo, mut r_lo) = (-bound, bound);
    let (mut l_hi, mut r_hi) = (-bound, bound);
    while f64_to_ord(r_lo).saturating_sub(f64_to_ord(l_lo)) > 1 {
        let mid = midpoint_slope(l_lo, r_lo);
        if mid.total_cmp(&l_lo) == Ordering::Equal || mid.total_cmp(&r_lo) == Ordering::Equal {
            break;
        }
        let c = count_inversions_dd(ws, mid, false, false)?;
        if c <= k_lo {
            l_lo = mid;
        } else {
            r_lo = mid;
        }
        if mid.total_cmp(&l_hi) == Ordering::Greater && mid.total_cmp(&r_hi) == Ordering::Less {
            if c <= k_hi {
                l_hi = mid;
            } else {
                r_hi = mid;
            }
        }
    }
    if l_hi < l_lo {
        l_hi = l_lo;
    }
    while f64_to_ord(r_hi).saturating_sub(f64_to_ord(l_hi)) > 1 {
        let mid = midpoint_slope(l_hi, r_hi);
        if mid.total_cmp(&l_hi) == Ordering::Equal || mid.total_cmp(&r_hi) == Ordering::Equal {
            break;
        }
        let c = count_inversions_dd(ws, mid, false, false)?;
        if c <= k_hi {
            l_hi = mid;
        } else {
            r_hi = mid;
        }
    }
    Some((l_lo, r_hi))
}

/// Resolves exact median slope from a massive collinear tie via a zero-heap stack ULP histogram.
fn resolve_ulp_histogram(
    ws: &mut RegressionWorkspace,
    bracket_lo: f64,
    bracket_hi: f64,
    c_in: u64,
    local_lo: u64,
    local_hi: u64,
) -> Option<f64> {
    let ord_lo = f64_to_ord(bracket_lo);
    let ord_hi = f64_to_ord(bracket_hi);
    let mut hist = [0_u64; 65];
    let mut below_ord_lo = 0_u64;
    let mut emitted = 0_u64;
    visit_bracket_pairs(
        &ws.ts_pts,
        &ws.start_j,
        &ws.d_lo,
        &ws.d_hi,
        &mut ws.order,
        &mut ws.merge_scratch,
        |slope| {
            emitted += 1;
            let ord = f64_to_ord(slope);
            if ord < ord_lo {
                below_ord_lo += 1;
            } else if ord <= ord_hi
                && let Ok(idx) = usize::try_from(ord - ord_lo)
                && let Some(bucket) = hist.get_mut(idx)
            {
                *bucket += 1;
            }
        },
    );
    if emitted != c_in {
        return None;
    }
    let (mut acc, mut v_lo, mut v_hi) = (below_ord_lo, None, None);
    for (offset, &count) in hist.iter().enumerate() {
        if count == 0 {
            continue;
        }
        let next_acc = acc + count;
        let val = ord_to_f64(ord_lo + u64::try_from(offset).unwrap_or(0));
        if v_lo.is_none() && local_lo < next_acc {
            v_lo = Some(val);
        }
        if v_hi.is_none() && local_hi < next_acc {
            v_hi = Some(val);
        }
        acc = next_acc;
    }
    let (a, b) = (v_lo?, v_hi?);
    Some(a.midpoint(b))
}

/// Computes the exact median pairwise slope of `ws.ts_pts` (already sorted by `x`)
/// to 0 ULPs relative to brute-force enumeration and sorting.
pub(crate) fn exact_median_slope(ws: &mut RegressionWorkspace) -> Option<f64> {
    let n = ws.ts_pts.len();
    if n < 2 {
        return None;
    }
    let (total_pairs, min_dx, max_abs_x, y_span, max_abs_y) =
        build_pair_bounds(&ws.ts_pts, &mut ws.start_j);
    if total_pairs == 0 {
        return None;
    }
    let k_lo = (total_pairs - 1) / 2;
    let k_hi = total_pairs / 2;

    if n <= FAST_PATH_N {
        return median_slope_direct(&ws.ts_pts, &ws.start_j, k_lo, k_hi, &mut ws.slopes);
    }
    if y_span == 0.0 {
        return Some(0.0);
    }
    let bound = (y_span / min_dx).mul_add(1.0 + 1e-12, 4.0 * f64::MIN_POSITIVE);
    if !bound.is_finite()
        || !min_dx.is_finite()
        || !y_span.is_finite()
        || bound * max_abs_x > OVERFLOW_GUARD
        || max_abs_y > OVERFLOW_GUARD
    {
        return median_slope_exact_fallback(&ws.ts_pts, &ws.start_j, k_lo, k_hi);
    }

    let Some((l_lo, r_hi)) = bracket_ranks(ws, bound, k_lo, k_hi) else {
        return median_slope_exact_fallback(&ws.ts_pts, &ws.start_j, k_lo, k_hi);
    };

    // Include Sterbenz-bounded IEEE-754 slope rounding (8 * eps * |tau|),
    // 106-bit double-double eval_d cancellation error, and subnormal dy slack.
    let eps2 = f64::EPSILON * f64::EPSILON;
    let subnormal_guard = (4.0 * f64::from_bits(1) / min_dx).max(4.0 * f64::MIN_POSITIVE);
    let guard_lo = (8.0 * f64::EPSILON).mul_add(
        l_lo.abs(),
        4.0 * eps2 * l_lo.abs().mul_add(max_abs_x, max_abs_y) / min_dx + subnormal_guard,
    );
    let guard_hi = (8.0 * f64::EPSILON).mul_add(
        r_hi.abs(),
        4.0 * eps2 * r_hi.abs().mul_add(max_abs_x, max_abs_y) / min_dx + subnormal_guard,
    );
    let bracket_lo = l_lo - guard_lo;
    let bracket_hi = r_hi + guard_hi;
    if !bracket_lo.is_finite()
        || !bracket_hi.is_finite()
        || bracket_lo.abs().max(bracket_hi.abs()) * max_abs_x > OVERFLOW_GUARD
    {
        return median_slope_exact_fallback(&ws.ts_pts, &ws.start_j, k_lo, k_hi);
    }

    let Some(c_below) = count_inversions_dd(ws, bracket_lo, true, false) else {
        return median_slope_exact_fallback(&ws.ts_pts, &ws.start_j, k_lo, k_hi);
    };
    let Some(c_le_hi) = count_inversions_dd(ws, bracket_hi, false, true) else {
        return median_slope_exact_fallback(&ws.ts_pts, &ws.start_j, k_lo, k_hi);
    };
    if c_below > k_lo || c_le_hi <= k_hi {
        return median_slope_exact_fallback(&ws.ts_pts, &ws.start_j, k_lo, k_hi);
    }
    let c_in = c_le_hi - c_below;
    let local_lo = k_lo - c_below;
    let local_hi = k_hi - c_below;

    if c_in > MAX_CANDIDATES as u64
        && f64_to_ord(bracket_hi).saturating_sub(f64_to_ord(bracket_lo)) <= MAX_ULP_HIST
    {
        return resolve_ulp_histogram(ws, bracket_lo, bracket_hi, c_in, local_lo, local_hi)
            .or_else(|| median_slope_exact_fallback(&ws.ts_pts, &ws.start_j, k_lo, k_hi));
    }

    ws.slopes.clear();
    if let Ok(cap) = usize::try_from(c_in) {
        ws.slopes.reserve(cap.saturating_sub(ws.slopes.capacity()));
    }
    visit_bracket_pairs(
        &ws.ts_pts,
        &ws.start_j,
        &ws.d_lo,
        &ws.d_hi,
        &mut ws.order,
        &mut ws.merge_scratch,
        |s| ws.slopes.push(s),
    );
    if u64::try_from(ws.slopes.len()).ok() != Some(c_in) {
        return median_slope_exact_fallback(&ws.ts_pts, &ws.start_j, k_lo, k_hi);
    }
    let idx_lo = usize::try_from(local_lo).ok()?;
    let idx_hi = usize::try_from(local_hi).ok()?;
    select_median_pair(&mut ws.slopes, idx_lo, idx_hi)
}

#[inline]
const fn ord_to_f64(ord: u64) -> f64 {
    let bits = if ord >> 63 != 0 {
        ord ^ (1_u64 << 63)
    } else {
        !ord
    };
    f64::from_bits(bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midpoint_slope_handles_wide_positive_and_negative_ratios() {
        let pos = midpoint_slope(1.0, 100.0);
        assert!(
            (pos - 10.0).abs() < 1e-12,
            "positive geometric midpoint should equal sqrt(100)=10, got {pos}"
        );
        let neg = midpoint_slope(-100.0, -1.0);
        assert!(
            (neg + 10.0).abs() < 1e-12,
            "negative geometric midpoint should equal -10, got {neg}"
        );
        assert_eq!(
            midpoint_slope(-5.0, 5.0).to_bits(),
            0.0_f64.to_bits(),
            "straddling interval should bisect at 0.0"
        );
    }

    #[test]
    fn median_slope_exact_fallback_handles_nan_and_constant_slopes() {
        let pts = vec![(0.0, 0.0), (1.0, 3.0), (2.0, 6.0)];
        let start_j = vec![1, 2, 3];
        assert_eq!(
            median_slope_exact_fallback(&pts, &start_j, 0, 0).map(f64::to_bits),
            Some(3.0_f64.to_bits()),
            "constant-slope fallback must return exact slope 3.0"
        );

        let nan_pts = vec![(0.0, f64::INFINITY), (1.0, f64::INFINITY)];
        let nan_start = vec![1, 2];
        assert!(
            median_slope_exact_fallback(&nan_pts, &nan_start, 0, 0).is_some_and(f64::is_nan),
            "inf-minus-inf fallback hits NaN scan branch cleanly"
        );

        let empty_start = vec![3, 3, 3];
        assert_eq!(
            count_inversions_dd(&mut RegressionWorkspace::default(), 1.0, false, false),
            Some(0),
            "empty workspace inversion count is 0"
        );
        assert!(
            median_slope_exact_fallback(&pts, &empty_start, 0, 0).is_none(),
            "empty pair set returns None"
        );
    }
}
